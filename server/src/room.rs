//! The one match that a server hosts, and the people in it. Nothing here knows about sockets.

use sim::{
    Event, HZ, Input, Vec2,
    lan::{Lobby, NAME, Snapshot, ToPage, ToServer, pack},
    raid::{MAPS, ROUNDS, Raid, SHOP, Stage, TEAM, UNITS, USUAL_ROUNDS, team},
};
use tokio::sync::mpsc::Sender;

/// Ticks without input after which a player stands still, for example because the tab is hidden.
const SILENCE: u32 = HZ / 2;

pub type Id = u64;

struct Person {
    id: Id,
    name: String,
    place: Option<usize>,
    out: Sender<Vec<u8>>,
    input: Input,
    /// Whether `act` was pressed since the last tick, even if it is up again.
    acted: bool,
    /// Ticks since the last input.
    silent: u32,
    ready: bool,
    /// The lobby changed and this person has not been told yet.
    stale: bool,
    /// Events that did not get through yet.
    events: Vec<Event>,
    face: Option<f32>,
}

impl Person {
    /// What to do in the next tick. Jump, reload and a change of weapons count once.
    fn take_input(&mut self) -> Input {
        self.silent += 1;
        if self.silent > SILENCE {
            self.input = Input { yaw: self.input.yaw, pitch: self.input.pitch, ..Input::default() };
        }
        let now = Input { act: std::mem::take(&mut self.acted) || self.input.act, ..self.input };
        (self.input.jump, self.input.reload, self.input.swap) = (false, false, None);
        now
    }

    fn set_input(&mut self, new: Input) {
        self.acted |= new.act;
        let sound = |x: f32| if x.is_finite() { x } else { 0.0 };
        self.input = Input {
            mv: Vec2::new(sound(new.mv.x), sound(new.mv.y)).clamp_length_max(1.0),
            yaw: sim::wrap(sound(new.yaw)),
            pitch: sound(new.pitch),
            jump: new.jump || self.input.jump,
            reload: new.reload || self.input.reload,
            swap: new.swap.or(self.input.swap),
            ..new
        };
        self.silent = 0;
    }

    /// Put into the match, or into the next round of it.
    fn enter(&mut self, yaw: f32) {
        self.events = vec![Event::RoundStart];
        self.face = Some(yaw);
        self.input = Input { yaw, ..Input::default() };
    }
}

pub struct Room {
    people: Vec<Person>,
    raid: Option<Raid>,
    /// For the next match, like `rounds`.
    map: usize,
    rounds: u32,
}

impl Default for Room {
    fn default() -> Self {
        Self { people: vec![], raid: None, map: 0, rounds: USUAL_ROUNDS }
    }
}

impl Room {
    pub fn connect(&mut self, id: Id, out: Sender<Vec<u8>>) {
        self.people.push(Person {
            id,
            name: format!("Player {id}"),
            place: None,
            out,
            input: Input::default(),
            acted: false,
            silent: 0,
            ready: false,
            stale: true,
            events: vec![],
            face: None,
        });
    }

    pub fn disconnect(&mut self, id: Id) {
        self.leave(id);
        self.people.retain(|p| p.id != id);
    }

    pub fn hear(&mut self, id: Id, message: ToServer) {
        let Some(k) = self.people.iter().position(|p| p.id == id) else { return };
        let place = self.people[k].place;
        match message {
            ToServer::Name(name) => {
                let name: String = name.chars().filter(|c| !c.is_control()).take(NAME).collect();
                if !name.trim().is_empty() {
                    self.people[k].name = name.trim().into();
                    self.tell_lobby();
                }
            }
            ToServer::Join(side) => self.join(k, side),
            ToServer::Leave => self.leave(id),
            ToServer::Map(map) => {
                if place.is_some() && !self.playing() && map < MAPS.len() {
                    self.map = map;
                    self.tell_lobby();
                }
            }
            ToServer::Rounds(rounds) => {
                if place.is_some() && !self.playing() && ROUNDS.contains(&rounds) {
                    self.rounds = rounds;
                    self.tell_lobby();
                }
            }
            ToServer::Start => {
                if place.is_some() && !self.playing() {
                    self.start(std::collections::hash_map::RandomState::new());
                }
            }
            ToServer::Act(input) => self.people[k].set_input(input),
            ToServer::Buy(entry) => {
                if let (Some(raid), Some(i), Some(item)) = (&mut self.raid, place, SHOP.get(entry)) {
                    raid.buy(i, *item);
                }
            }
            ToServer::Ready => {
                self.people[k].ready = place.is_some() && self.raid.as_ref().is_some_and(|r| r.stage == Stage::Buy);
            }
        }
    }

    fn playing(&self) -> bool {
        self.raid.as_ref().is_some_and(|r| r.stage != Stage::Done)
    }

    fn join(&mut self, k: usize, side: usize) {
        let old = self.people[k].place;
        if side > 1 || old.is_some_and(|i| team(i) == side) {
            return;
        }
        let taken = |i: &usize| self.people.iter().any(|p| p.place == Some(*i));
        let Some(place) = (side * TEAM..(side + 1) * TEAM).find(|i| !taken(i)) else { return };
        let me = &mut self.people[k];
        (me.place, me.ready) = (Some(place), false);
        if let Some(raid) = &mut self.raid {
            if let Some(old) = old {
                raid.humans[old] = false;
            }
            raid.humans[place] = true;
            me.enter(raid.units[place].yaw);
        }
        self.tell_lobby();
    }

    fn leave(&mut self, id: Id) {
        let Some(me) = self.people.iter_mut().find(|p| p.id == id) else { return };
        let Some(place) = me.place.take() else { return };
        me.ready = false;
        if let Some(raid) = &mut self.raid {
            raid.humans[place] = false;
        }
        if self.people.iter().all(|p| p.place.is_none()) {
            self.raid = None;
        }
        self.tell_lobby();
    }

    fn start(&mut self, random: impl std::hash::BuildHasher) {
        let mut humans = [false; UNITS];
        for i in self.people.iter().filter_map(|p| p.place) {
            humans[i] = true;
        }
        let mut raid = Raid::with_humans(self.map, random.hash_one(0) as u32, humans);
        raid.rounds = self.rounds;
        raid.events.clear();
        for p in &mut self.people {
            p.ready = false;
            if let Some(i) = p.place {
                p.enter(raid.units[i].yaw);
            }
        }
        self.raid = Some(raid);
        self.tell_lobby();
    }

    fn tell_lobby(&mut self) {
        self.people.iter_mut().for_each(|p| p.stale = true);
    }

    fn lobby_for(&self, you: Option<usize>) -> Lobby {
        let mut places = [const { None }; UNITS];
        for p in &self.people {
            if let Some(i) = p.place {
                places[i] = Some(p.name.clone());
            }
        }
        Lobby { places, you, playing: self.playing(), map: self.map, rounds: self.rounds }
    }

    /// Move the match on by a tick and tell everybody what changed.
    pub fn step(&mut self) {
        let was_playing = self.playing();
        if let Some(raid) = &mut self.raid {
            let seated = || self.people.iter().filter(|p| p.place.is_some());
            let ready = (seated().filter(|p| p.ready).count() as u32, seated().count() as u32);
            if was_playing {
                let mut inputs = [Input::default(); UNITS];
                for p in &mut self.people {
                    if let Some(i) = p.place {
                        inputs[i] = p.take_input();
                    }
                }
                if raid.stage == Stage::Buy && ready.0 == ready.1 {
                    raid.ready();
                }
                let round = raid.round;
                raid.step_all(&inputs);
                for p in &mut self.people {
                    let Some(i) = p.place else { continue };
                    p.ready &= raid.stage == Stage::Buy;
                    if raid.round != round {
                        p.enter(raid.units[i].yaw);
                    } else {
                        p.events.extend(raid.events_for(i));
                    }
                }
                raid.events.clear();
            }
            for p in &mut self.people {
                let Some(i) = p.place else { continue };
                // Once the match is over, only those who have not heard of it yet get another picture.
                if !was_playing && !p.events.iter().any(|e| matches!(e, Event::MatchOver)) {
                    continue;
                }
                // Somebody whose connection is stuck gets the events later, with a newer picture.
                if let Ok(slot) = p.out.try_reserve() {
                    let (events, face) = (std::mem::take(&mut p.events), p.face.take());
                    let snapshot = Snapshot { events, face, ready, ..raid.seen_by(i) };
                    slot.send(pack(&ToPage::Snapshot(Box::new(snapshot))));
                } else if p.events.len() > 500 {
                    p.events.drain(..250);
                }
            }
        }
        if was_playing != self.playing() {
            self.tell_lobby();
        }
        for k in 0..self.people.len() {
            let p = &self.people[k];
            if p.stale && let Ok(slot) = p.out.clone().try_reserve_owned() {
                slot.send(pack(&ToPage::Lobby(self.lobby_for(p.place))));
                self.people[k].stale = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::{Slot, Swap, lan::{Mirror, unpack}, raid::{Drop, Loaded}};
    use tokio::sync::mpsc::{Receiver, channel};

    /// A page without a screen.
    struct Page {
        id: Id,
        net: Receiver<Vec<u8>>,
        lobby: Lobby,
        raid: Raid,
        mirror: Mirror,
        faced: u32,
        heard: Vec<Event>,
    }

    impl Page {
        fn open(room: &mut Room, id: Id) -> Self {
            let (out, net) = channel(64);
            room.connect(id, out);
            let mut raid = Raid::new(0, 1);
            raid.events.clear();
            Page { id, net, lobby: Lobby::default(), raid, mirror: Mirror::default(), faced: 0, heard: vec![] }
        }

        fn read(&mut self) {
            while let Ok(bytes) = self.net.try_recv() {
                match unpack(&bytes).unwrap() {
                    ToPage::Lobby(l) => self.lobby = l,
                    ToPage::Snapshot(s) => {
                        self.mirror.push(*s);
                        self.faced += self.mirror.tick(&mut self.raid).is_some() as u32;
                        self.heard.extend(self.raid.events.drain(..).map(|(_, e)| e));
                    }
                }
            }
        }
    }

    fn two_players() -> (Room, Page, Page) {
        let mut room = Room::default();
        let (mut a, mut b) = (Page::open(&mut room, 1), Page::open(&mut room, 2));
        room.hear(1, ToServer::Name("  Ann\n ".into()));
        room.hear(1, ToServer::Join(0));
        room.hear(2, ToServer::Join(1));
        room.step();
        a.read();
        b.read();
        assert_eq!(a.lobby.places[0].as_deref(), Some("Ann"));
        assert_eq!(a.lobby.places[TEAM].as_deref(), Some("Player 2"));
        assert_eq!((a.lobby.you, b.lobby.you, a.lobby.playing), (Some(0), Some(TEAM), false));
        room.hear(2, ToServer::Start);
        room.step();
        a.read();
        b.read();
        assert!(a.lobby.playing && b.lobby.playing);
        assert_eq!((a.faced, b.faced), (1, 1));
        assert!(a.raid.attacking(0) && !b.raid.attacking(0));
        (room, a, b)
    }

    #[test]
    fn the_round_starts_once_everybody_is_ready() {
        let (mut room, mut a, _b) = two_players();
        room.hear(1, ToServer::Buy(0));
        room.hear(1, ToServer::Buy(99));
        room.hear(1, ToServer::Ready);
        room.step();
        a.read();
        assert_eq!((a.raid.units[0].held(), a.raid.stage, a.mirror.ready), (1, Stage::Buy, (1, 2)));
        room.hear(2, ToServer::Ready);
        room.step();
        room.step();
        a.read();
        assert_eq!(a.raid.stage, Stage::Live);
    }

    #[test]
    fn both_see_each_other_move_and_bad_numbers_do_no_harm() {
        let (mut room, mut a, mut b) = two_players();
        room.hear(1, ToServer::Ready);
        room.hear(2, ToServer::Ready);
        room.step();
        room.step();
        a.read();
        let start = a.raid.units[0].pos;
        for _ in 0..30 {
            let mv = Vec2::new(0.0, 1e9);
            room.hear(1, ToServer::Act(Input { mv, ..Input::default() }));
            room.hear(2, ToServer::Act(Input { mv: Vec2::NAN, yaw: f32::INFINITY, pitch: f32::NAN, ..Input::default() }));
            room.step();
        }
        a.read();
        b.read();
        // A change of weapons counts even if more input comes before the next tick.
        room.hear(1, ToServer::Act(Input { swap: Some(Swap::To(Slot::Knife)), ..Input::default() }));
        room.hear(1, ToServer::Act(Input::default()));
        room.step();
        a.read();
        b.read();
        assert_eq!((a.raid.units[0].slot, b.raid.units[TEAM].slot), (Slot::Knife, Slot::Knife));
        let moved = start.distance(a.raid.units[0].pos);
        assert!((1.0..3.5).contains(&moved), "{moved}");
        assert_eq!(a.raid.units[0].pos, b.raid.units[TEAM].pos);
        assert!(a.raid.units.iter().all(|u| u.pos.is_finite() && u.yaw.is_finite()));
        // Silence lets go of the keys.
        for _ in 0..HZ * 2 {
            room.step();
        }
        a.read();
        assert!(a.raid.units[0].vel.length() < 0.5);
    }

    #[test]
    fn players_choose_the_map_and_the_rounds_between_matches() {
        let mut room = Room::default();
        let (mut a, mut b) = (Page::open(&mut room, 1), Page::open(&mut room, 2));
        // Only people in a team have a say, and only about maps that exist.
        room.hear(1, ToServer::Map(1));
        room.hear(1, ToServer::Rounds(4));
        room.hear(1, ToServer::Join(0));
        room.hear(1, ToServer::Map(MAPS.len()));
        for rounds in [0, 1, 31, u32::MAX] {
            room.hear(1, ToServer::Rounds(rounds));
        }
        room.step();
        b.read();
        assert_eq!((b.lobby.map, b.lobby.rounds), (0, USUAL_ROUNDS));
        room.hear(1, ToServer::Map(1));
        room.hear(1, ToServer::Rounds(4));
        room.hear(1, ToServer::Start);
        room.hear(1, ToServer::Map(0));
        room.hear(1, ToServer::Rounds(20));
        room.step();
        a.read();
        b.read();
        assert_eq!((a.lobby.map, b.lobby.map, a.raid.map, a.faced), (1, 1, 1, 1));
        assert_eq!((a.lobby.rounds, b.lobby.rounds, a.raid.rounds), (4, 4, 4));
        assert!(a.raid.attacking(0) && a.raid.units[0].pos == room.raid.as_ref().unwrap().units[0].pos);
    }

    #[test]
    fn a_short_press_picks_up_a_gun_and_everybody_sees_it() {
        let (mut room, mut a, mut b) = two_players();
        room.hear(1, ToServer::Ready);
        room.hear(2, ToServer::Ready);
        room.step();
        room.step();
        let raid = room.raid.as_mut().unwrap();
        raid.drops.push(Drop { pos: raid.units[0].pos, gun: Loaded { arm: 5, ammo: 7 } });
        room.step();
        b.read();
        assert_eq!(b.raid.drops.len(), 1);
        room.hear(1, ToServer::Act(Input { act: true, ..Input::default() }));
        room.hear(1, ToServer::Act(Input::default()));
        room.step();
        a.read();
        b.read();
        assert_eq!((a.raid.units[0].held(), a.raid.units[0].ammo()), (5, Some(7)));
        assert_eq!((b.raid.units[TEAM].held(), b.raid.drops.len()), (5, 0));
    }

    #[test]
    fn bots_fill_in_and_an_empty_room_ends_the_match() {
        let (mut room, mut a, _b) = two_players();
        room.disconnect(2);
        room.step();
        a.read();
        assert_eq!(a.lobby.places.iter().flatten().count(), 1);
        assert_eq!(a.mirror.ready.1, 1);
        // Change sides during the match, which the bots keep playing.
        room.hear(1, ToServer::Join(1));
        room.step();
        a.read();
        assert_eq!((a.lobby.you, a.faced), (Some(TEAM), 2));
        assert!(!a.raid.attacking(0));
        room.hear(1, ToServer::Leave);
        room.step();
        a.read();
        assert!(!a.lobby.playing && a.lobby.you.is_none());
    }

    /// A whole match in which nobody presses anything, with a connection that hangs for a while.
    #[test]
    fn a_match_ends_and_another_can_start() {
        let (mut room, mut a, mut b) = two_players();
        let mut ticks = 0;
        while a.lobby.playing {
            room.step();
            a.read();
            if ticks % 2000 > 300 {
                b.read();
            }
            ticks += 1;
            assert!(ticks < HZ * 60 * 60);
        }
        // The connection may have been stuck at the very end.
        b.read();
        room.step();
        b.read();
        for p in [&a, &b] {
            let rounds = p.raid.score[0] + p.raid.score[1];
            assert_eq!(rounds, USUAL_ROUNDS);
            let count = |f: fn(&Event) -> bool| p.heard.iter().filter(|e| f(e)).count() as u32;
            assert_eq!(count(|e| matches!(e, Event::MatchOver)), 1);
            assert_eq!(count(|e| matches!(e, Event::RoundStart)), rounds);
            assert_eq!(p.faced, rounds);
        }
        assert_eq!(a.raid.score[0], b.raid.score[1]);
        room.hear(a.id, ToServer::Start);
        room.step();
        a.read();
        assert!(a.lobby.playing);
        assert_eq!((a.raid.round, a.raid.score), (1, [0, 0]));
    }
}
