//! What the LAN server and the players' pages tell each other about a bomb-mode match.
//!
//! The server runs the match. Every tick it sends each player a [`Snapshot`], renumbered so that
//! the player is unit 0 on team 0, just as in a match without a network. The page keeps a [`Raid`]
//! that it never steps itself and only overwrites with snapshots.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    Event, Input,
    raid::{Bomb, Drop, MAPS, Raid, Stage, To, UNITS, USUAL_ROUNDS, Unit, Why, renumber, team},
};

/// Longest name, in characters.
pub const NAME: usize = 16;
/// A page that falls this many snapshots behind skips ahead.
const LATE: usize = 30;
/// A page in a hidden tab keeps this many.
const KEEP: usize = 120;
/// How often to check whether snapshots pile up, in ticks.
const WINDOW: u32 = 60;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ToServer {
    Name(String),
    /// Take a free place in this team. Works during a match too: the player replaces a bot.
    Join(usize),
    /// Hand the place back to a bot.
    Leave,
    /// Choose one of [`MAPS`](crate::raid::MAPS) for the next match.
    Map(usize),
    /// Choose how many of [`ROUNDS`](crate::raid::ROUNDS) the next match has.
    Rounds(u32),
    /// Begin a match.
    Start,
    Act(Input),
    /// Buy this entry of [`SHOP`](crate::raid::SHOP).
    Buy(usize),
    /// Done shopping.
    Ready,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum ToPage {
    Lobby(Lobby),
    Snapshot(Box<Snapshot>),
}

/// Who is in, in the server's numbering.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Lobby {
    /// The person at each place, or `None` for a bot.
    pub places: [Option<String>; UNITS],
    pub you: Option<usize>,
    pub playing: bool,
    /// Index in [`MAPS`](crate::raid::MAPS).
    pub map: usize,
    pub rounds: u32,
}

impl Default for Lobby {
    fn default() -> Self {
        Self { places: Default::default(), you: None, playing: false, map: 0, rounds: USUAL_ROUNDS }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub map: usize,
    pub tick: u32,
    pub units: Vec<Unit>,
    pub stage: Stage,
    pub left: u32,
    pub round: u32,
    pub rounds: u32,
    pub score: [u32; 2],
    pub attackers: usize,
    pub bomb: Bomb,
    pub drops: Vec<Drop>,
    pub last: Option<(usize, Why)>,
    pub events: Vec<Event>,
    /// Where the player has to look, when just placed somewhere.
    pub face: Option<f32>,
    /// How many people are done shopping, and how many there are.
    pub ready: (u32, u32),
}

pub fn pack<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_stdvec(message).expect("messages have nothing that cannot be written")
}

pub fn unpack<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    // Left-over bytes come from a different version.
    postcard::take_from_bytes(bytes).ok().filter(|(_, rest)| rest.is_empty()).map(|(message, _)| message)
}

impl Raid {
    /// The match as unit `me` sees it, without events.
    pub fn seen_by(&self, me: usize) -> Snapshot {
        let side = |t: usize| if team(me) == 1 { 1 - t } else { t };
        let mut units = self.units.clone();
        for (i, u) in self.units.iter().enumerate() {
            let seen = &mut units[renumber(me, i)];
            *seen = u.clone();
            seen.killer = u.killer.map(|(k, arm)| (renumber(me, k), arm));
        }
        Snapshot {
            map: self.map,
            tick: self.tick,
            units,
            stage: self.stage,
            left: self.left,
            round: self.round,
            rounds: self.rounds,
            score: [self.score[side(0)], self.score[side(1)]],
            attackers: side(self.attackers),
            bomb: match self.bomb {
                Bomb::Carried(i) => Bomb::Carried(renumber(me, i)),
                other => other,
            },
            drops: self.drops.clone(),
            last: self.last.map(|(winner, why)| (side(winner), why)),
            events: vec![],
            face: None,
            ready: (0, 0),
        }
    }

    /// Become what the snapshot shows.
    pub fn show(&mut self, s: Snapshot) {
        if s.map != self.map && s.map < MAPS.len() {
            let events = std::mem::take(&mut self.events);
            *self = Raid::new(s.map, 0);
            self.events = events;
        }
        let new_round = s.round != self.round;
        for (old, mut new) in self.units.iter_mut().zip(s.units) {
            // Glide from tick to tick, but not across the map.
            let jump = new_round || old.pos.distance(new.pos) > 1.5;
            new.prev = if jump { new.pos } else { old.pos };
            *old = new;
        }
        (self.tick, self.stage, self.left) = (s.tick, s.stage, s.left);
        (self.round, self.rounds) = (s.round, s.rounds);
        (self.score, self.attackers, self.bomb, self.last) = (s.score, s.attackers, s.bomb, s.last);
        self.drops = s.drops;
        self.events.extend(s.events.into_iter().map(|e| (To::All, e)));
    }
}

/// Snapshots on their way from the network to the screen. They arrive unevenly and are shown evenly.
#[derive(Default)]
pub struct Mirror {
    queue: VecDeque<Snapshot>,
    /// Fewest left over after a tick in this window, and the ticks left in it.
    spare: usize,
    window: u32,
    pub ready: (u32, u32),
}

impl Mirror {
    pub fn push(&mut self, s: Snapshot) {
        self.queue.push_back(s);
        while self.queue.len() > KEEP {
            let old = self.queue.pop_front();
            if let (Some(Snapshot { face: face @ Some(_), .. }), Some(next)) = (old, self.queue.front_mut())
                && next.face.is_none()
            {
                next.face = face;
                next.events.insert(0, Event::RoundStart);
            }
        }
    }

    /// Show the next snapshot, or several to catch up. Returns where the player has to look, if that
    /// changed.
    pub fn tick(&mut self, raid: &mut Raid) -> Option<f32> {
        let mut count = 1;
        if self.queue.len() > LATE {
            count = self.queue.len() - 2;
        } else if self.window == 0 {
            // Some always lie waiting: that is only delay.
            count += self.spare.saturating_sub(1);
            (self.spare, self.window) = (usize::MAX, WINDOW);
        }
        let mut face = None;
        if self.queue.is_empty() {
            for u in &mut raid.units {
                u.prev = u.pos;
            }
        }
        for _ in 0..count {
            let Some(s) = self.queue.pop_front() else { break };
            self.ready = s.ready;
            face = s.face.or(face);
            raid.show(s);
        }
        self.spare = self.spare.min(self.queue.len());
        self.window = self.window.saturating_sub(1);
        face
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raid::TEAM;

    #[test]
    fn everybody_is_unit_0_with_their_own_team_around() {
        for me in 0..UNITS {
            let mut seen: Vec<_> = (0..UNITS).map(|i| renumber(me, i)).collect();
            assert_eq!(seen[me], 0);
            for (i, &j) in seen.iter().enumerate() {
                assert_eq!(team(i) == team(me), team(j) == 0);
            }
            seen.sort();
            assert_eq!(seen, Vec::from_iter(0..UNITS));
        }
    }

    /// Plays a bot match and compares what the page of one place on each team shows with the truth.
    #[test]
    fn pages_show_the_match() {
        let mut g = Raid::with_humans(1, 5, [false; UNITS]);
        g.rounds = 7;
        let places = [3, TEAM + 2];
        let mut pages = places.map(|_| (Raid::new(0, 1), Mirror::default()));
        let mut largest = 0;
        for _ in 0..crate::HZ * 120 {
            g.step_all(&[Input::default(); UNITS]);
            for (me, (page, mirror)) in places.into_iter().zip(&mut pages) {
                let sent = pack(&ToPage::Snapshot(Box::new(Snapshot { events: g.events_for(me), ..g.seen_by(me) })));
                largest = largest.max(sent.len());
                let Some(ToPage::Snapshot(s)) = unpack(&sent) else { panic!("unreadable") };
                mirror.push(*s);
                mirror.tick(page);
                assert_eq!((page.map, page.solids.len()), (g.map, g.solids.len()));
                assert_eq!(page.units[0].pos, g.units[me].pos);
                assert_eq!(page.units[0].spread(), g.units[me].spread());
                assert_eq!(page.attacking(0), g.attacking(me));
                assert_eq!((page.round, page.rounds), (g.round, g.rounds));
                assert_eq!(page.score[0], g.score[team(me)]);
                assert_eq!(page.job(0), g.job(me));
                assert_eq!(page.drops, g.drops);
                for (_, e) in page.events.drain(..) {
                    match e {
                        Event::RoundOver { won } => assert_eq!(won, g.last.unwrap().0 == team(me)),
                        Event::Shot { from, ghost: false, .. } => assert_eq!(from.with_y(0.0), g.units[me].pos.with_y(0.0)),
                        Event::Died { .. } => assert!(!page.units[0].alive()),
                        _ => {}
                    }
                }
            }
            g.events.clear();
        }
        assert!(g.round > 1);
        println!("largest snapshot {largest} bytes");
    }

    #[test]
    fn a_page_catches_up_and_still_turns_the_player() {
        let g = Raid::new(0, 1);
        let (mut page, mut mirror) = (Raid::new(0, 2), Mirror::default());
        for tick in 0..500 {
            mirror.push(Snapshot { tick, face: (tick == 3).then_some(1.0), ..g.seen_by(0) });
        }
        assert_eq!(mirror.tick(&mut page), Some(1.0));
        assert!(page.events.iter().any(|(_, e)| matches!(e, Event::RoundStart)));
        assert!(page.tick >= 495);
        // A few that always wait are worked off too.
        for tick in 500..800 {
            mirror.push(Snapshot { tick, ..g.seen_by(0) });
            mirror.tick(&mut page);
        }
        assert!(page.tick >= 798, "{}", page.tick);
    }
}
