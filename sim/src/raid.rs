//! Bomb mode: five against five over several rounds, on one of several maps. Attackers
//! plant a bomb at one of two sites and guard it until it goes off; defenders stop them or defuse it.
//! Money buys guns between rounds.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::{
    Body, DT, EYE, Event, HZ, Input, Kind, Slot, Solid, Swap, Vec2, Vec3, dir, dust, footstep,
    io::{Gun, HALF, PARTS, Rng, gun},
    knife, nav::Grid, ray_sphere, town, wall_dist, wrap, yaw_of,
};

mod bots;
mod fight;
mod map;
mod shop;

pub use map::{MAPS, Map, Patch, Reach};
pub use shop::{ARMS, Arm, Item, KNIFE, SHOP};
use bots::Mind;
use shop::slot_for;

pub const TEAM: usize = 5;
pub const UNITS: usize = TEAM * 2;
/// How many rounds a match can have.
pub const ROUNDS: RangeInclusive<u32> = 2..=30;
/// How many it has unless somebody chooses.
pub const USUAL_ROUNDS: u32 = 10;
pub const FUSE: u32 = HZ * 35;
const BUY: u32 = HZ * 15;
const LIVE: u32 = HZ * 90;
const OVER: u32 = HZ * 4;
const PLANT: u32 = HZ * 3;
const DEFUSE: u32 = HZ * 7;
const PURSE: u32 = 800;
const MOST: u32 = 12_000;
pub const KILL: u32 = 300;
const SPEED: f32 = 6.2;
const HEAD: f32 = 4.0;
/// Share of the damage that gets through armor.
const ARMOR: f32 = 0.75;
const REACH: f32 = 1.8;
/// How far bots go out of their way for a better gun on the ground.
const DETOUR: f32 = 9.0;
/// Things further up or down than this are on another floor.
const FLOOR: f32 = 2.0;
const BLAST: f32 = 16.0;

/// Half the side of a site.
pub const SITE: f32 = 4.5;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Stage {
    /// Nobody can move yet and the shop is open.
    Buy,
    Live,
    /// The round is decided.
    Over,
    /// So is the match.
    Done,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Bomb {
    Carried(usize),
    Dropped(Vec3),
    Planted { at: Vec3, left: u32 },
    Defused(Vec3),
    Exploded(Vec3),
}

/// How a round was decided.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Why {
    Exploded,
    Defused,
    TimeUp,
    AllDown,
}

/// Distance along the ground.
fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec2::new(a.x - b.x, a.z - b.z).length()
}

/// Whether `b` can be reached with the hands from `a`.
fn close(a: Vec3, b: Vec3, reach: f32) -> bool {
    flat(a, b) < reach && (a.y - b.y).abs() < FLOOR
}

/// The sides swap after this many of `rounds` rounds.
pub fn half_time(rounds: u32) -> u32 {
    rounds / 2
}

/// Ticks between two beeps with `left` ticks on the fuse.
pub fn beep_gap(left: u32) -> u32 {
    (left / 12).clamp(8, HZ)
}

/// A gun somebody carries, as an index in [`ARMS`], with the rounds in it.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Loaded {
    pub arm: usize,
    pub ammo: u32,
}

/// A gun on the ground.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Drop {
    pub pos: Vec3,
    pub gun: Loaded,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Unit {
    pub pos: Vec3,
    #[serde(skip)]
    pub prev: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub hp: f32,
    pub armor: f32,
    pub kit: bool,
    /// What is carried in the first two of [`Slot::ALL`].
    pub guns: [Option<Loaded>; 2],
    /// The weapon in hand.
    pub slot: Slot,
    #[serde(skip)]
    last: Slot,
    /// Ticks until the weapon in hand is ready.
    pub draw: u32,
    pub reload: u32,
    pub money: u32,
    pub kills: u32,
    pub deaths: u32,
    pub hit_at: u32,
    /// How far recoil has pushed the aim: right-to-left and up, in radians.
    pub recoil: Vec2,
    /// Ticks spent on planting or defusing.
    pub work: u32,
    /// Whether `act` was already held in the last tick: a gun is picked up when it goes down.
    #[serde(skip)]
    acting: bool,
    /// Who took it down in this round, and with which of [`ARMS`].
    pub killer: Option<(usize, usize)>,
    /// Shots in the current spray.
    spray: f32,
    grounded: bool,
    /// Metres since the last footstep.
    #[serde(skip)]
    stride: f32,
    cool: u32,
    #[serde(skip)]
    last_hurt: u32,
    #[serde(skip)]
    hurt_by: Option<usize>,
    #[serde(skip)]
    mind: Mind,
}

impl Unit {
    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * EYE
    }

    pub fn alive(&self) -> bool {
        self.hp > 0.0
    }

    /// The gun in a slot.
    pub fn gun(&self, slot: Slot) -> Option<Loaded> {
        self.guns.get(slot as usize).copied().flatten()
    }

    /// The weapon in hand, as an index in [`ARMS`].
    pub fn held(&self) -> usize {
        self.gun(self.slot).map_or(KNIFE, |g| g.arm)
    }

    pub fn arm(&self) -> &'static Arm {
        &ARMS[self.held()]
    }

    /// Rounds in the gun in hand.
    pub fn ammo(&self) -> Option<u32> {
        self.gun(self.slot).map(|g| g.ammo)
    }

    /// 1 when a slash with the knife begins, 0 once it is over.
    pub fn swing(&self) -> f32 {
        if self.slot == Slot::Knife && self.draw == 0 { self.cool as f32 / knife::GAP as f32 } else { 0.0 }.min(1.0)
    }

    fn has(&self, slot: Slot) -> bool {
        slot == Slot::Knife || self.gun(slot).is_some()
    }

    fn best(&self) -> Slot {
        Slot::ALL.into_iter().find(|&s| self.has(s)).unwrap_or(Slot::Knife)
    }

    fn load(&mut self, ammo: u32) {
        if let Some(Some(gun)) = self.guns.get_mut(self.slot as usize) {
            gun.ammo = ammo;
        }
    }

    /// True if that changes the weapon in hand.
    fn swap(&mut self, swap: Swap) -> bool {
        let steps = |step: usize| {
            (1..3).map(|k| Slot::ALL[(self.slot as usize + k * step) % 3]).find(|&s| self.has(s)).unwrap_or(self.slot)
        };
        let new = match swap {
            Swap::To(slot) => slot,
            Swap::Next => steps(1),
            Swap::Back => steps(2),
            Swap::Last if self.last != self.slot && self.has(self.last) => self.last,
            Swap::Last => steps(1),
        };
        if new == self.slot || !self.has(new) {
            return false;
        }
        (self.last, self.slot) = (self.slot, new);
        // A magazine that was not in yet has to wait.
        (self.draw, self.reload) = (knife::DRAW, 0);
        true
    }

    /// Where a shot goes now, recoil included, as yaw and pitch.
    pub fn aim(&self) -> (f32, f32) {
        (self.yaw + self.recoil.x, (self.pitch + self.recoil.y).min(1.5))
    }

    /// Largest angle by which a shot can miss the aim now. Running and jumping spoil it.
    pub fn spread(&self) -> f32 {
        let unsteady = if self.grounded { self.vel.with_y(0.0).length() / SPEED * 0.028 } else { 0.09 };
        let gun = &self.arm().gun;
        if self.slot == Slot::Knife {
            return 0.0;
        }
        gun.spread + unsteady * if gun.pellets > 1 { 0.3 } else { 1.0 }
    }

    /// Get a gun, full, in place of the one in its slot, and hold the best one.
    fn take(&mut self, arm: usize) {
        self.guns[slot_for(arm) as usize] = Some(Loaded { arm, ammo: ARMS[arm].gun.mag });
        (self.slot, self.last, self.draw, self.reload) = (self.best(), Slot::Knife, 0, 0);
    }
}

/// Whom an event is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum To {
    All,
    /// Everybody, but it looks and sounds different to the one who did it.
    By(usize),
    Only(usize),
}

/// Without a network the player is unit 0, on team 0, and everyone else is a bot.
pub struct Raid {
    /// Index in [`MAPS`].
    pub map: usize,
    pub tick: u32,
    /// Units steered by a person instead of a bot.
    pub humans: [bool; UNITS],
    pub units: Vec<Unit>,
    pub solids: Vec<Solid>,
    /// Numbered and coloured for unit 0; see [`Raid::events_for`].
    pub events: Vec<(To, Event)>,
    pub stage: Stage,
    /// Ticks until the stage ends.
    pub left: u32,
    pub round: u32,
    /// The match is over after this many, whatever the score.
    pub rounds: u32,
    pub score: [u32; 2],
    /// The team attacking in this half.
    pub attackers: usize,
    pub bomb: Bomb,
    /// Guns that fighters left behind when they went down. They stay until the round is over.
    pub drops: Vec<Drop>,
    /// How the last round ended, and who won it.
    pub last: Option<(usize, Why)>,
    losses: [u32; 2],
    site: usize,
    /// Site the defenders know to be under attack.
    alarm: Option<usize>,
    grid: Grid,
    rng: Rng,
}

pub fn team(i: usize) -> usize {
    i / TEAM
}

/// The number that unit `i` goes by for unit `me`, who is always 0 in its own eyes, on team 0.
pub fn renumber(me: usize, i: usize) -> usize {
    let mine = me % TEAM;
    match (i + team(me) * TEAM) % UNITS {
        i if i == mine => 0,
        0 => mine,
        i => i,
    }
}

impl Raid {
    pub fn new(map: usize, seed: u32) -> Self {
        Self::with_humans(map, seed, std::array::from_fn(|i| i == 0))
    }

    pub fn with_humans(map: usize, seed: u32, humans: [bool; UNITS]) -> Self {
        let solids = (MAPS[map].solids)();
        let mut g = Raid {
            map,
            tick: 0,
            humans,
            units: vec![Unit::default(); UNITS],
            grid: Grid::new(&solids, MAPS[map].half, true),
            solids,
            events: vec![],
            stage: Stage::Buy,
            left: BUY,
            round: 0,
            rounds: USUAL_ROUNDS,
            score: [0; 2],
            attackers: 0,
            bomb: Bomb::Carried(0),
            drops: vec![],
            last: None,
            losses: [0; 2],
            site: 0,
            alarm: None,
            rng: Rng(seed.wrapping_mul(2654435761) | 1),
        };
        for u in &mut g.units {
            u.money = PURSE;
            u.mind.skill = g.rng.unit();
            u.mind.phase = g.rng.unit() * 50.0;
        }
        g.begin_round();
        g
    }

    pub fn map(&self) -> &'static Map {
        MAPS[self.map]
    }

    pub fn attacking(&self, i: usize) -> bool {
        team(i) == self.attackers
    }

    pub fn alive(&self, side: usize) -> usize {
        self.units[side * TEAM..][..TEAM].iter().filter(|u| u.alive()).count()
    }

    /// Whose eyes the player sees through: their own, or a living teammate's after going down.
    pub fn watched(&self) -> usize {
        (0..TEAM).find(|&i| self.units[i].alive()).unwrap_or(0)
    }

    // ---- rounds ----

    fn begin_round(&mut self) {
        let new_half = self.round == half_time(self.rounds);
        if new_half {
            self.attackers = 1 - self.attackers;
            self.losses = [0; 2];
        }
        for i in 0..UNITS {
            let attacking = self.attacking(i);
            let (skill, phase) = (self.units[i].mind.skill, self.units[i].mind.phase);
            let u = &mut self.units[i];
            if new_half {
                u.money = PURSE;
            }
            if new_half || !u.alive() {
                (u.guns, u.armor, u.kit) = ([None; 2], 0.0, false);
            }
            let start = MAPS[self.map].starts[!attacking as usize];
            u.pos = start + Vec3::X * ((i % TEAM) as f32 * 2.4 - 4.8);
            u.prev = u.pos;
            u.vel = Vec3::ZERO;
            (u.yaw, u.pitch) = (if attacking { 0.0 } else { std::f32::consts::PI }, 0.0);
            (u.hp, u.recoil, u.work, u.spray, u.cool) = (100.0, Vec2::ZERO, 0, 0.0, 0);
            (u.hurt_by, u.killer, u.grounded) = (None, None, true);
            // Everybody starts with full guns, and at least with the free one.
            for arm in [u.gun(Slot::Side).map_or(0, |g| g.arm)].into_iter().chain(u.gun(Slot::Main).map(|g| g.arm)) {
                u.take(arm);
            }
            u.mind = Mind { skill, phase, ..Mind::default() };
        }
        self.drops.clear();
        self.site = self.rng.below(2);
        self.alarm = None;
        let routes = self.map().routes[self.site];
        let lanes = bots::split_team(&mut self.rng, routes.len(), None);
        let mut lane_size = [0usize; 4];
        for &l in &lanes {
            if l < lane_size.len() {
                lane_size[l] += 1;
            }
        }
        // Heavy rushes (4-5 attackers down one lane) move out quickly together; splits stagger more.
        let fast_rush = lane_size.into_iter().any(|n| n >= 4);
        let max_wait = if fast_rush { HZ as usize * 3 / 2 } else { HZ as usize * 5 };
        // Defenders split across A (0), B (1) and Mid (2), never stacking all 5 in Mid.
        let homes = bots::split_team(&mut self.rng, 3, Some(2));
        let post_off = [self.rng.below(3), self.rng.below(3), self.rng.below(3)];
        let mut zone_seen = [0usize; 3];
        // The shop has to be open before the bots go there.
        (self.stage, self.left) = (Stage::Buy, BUY);
        for i in 0..UNITS {
            let slot = i % TEAM;
            if self.attacking(i) {
                let via = routes[lanes[slot]];
                let wait = self.rng.below(max_wait) as u32;
                self.units[i].mind.via = Some(via);
                self.units[i].mind.wait = wait;
                self.units[i].mind.post = self.rng.below(3);
            } else {
                let home = homes[slot];
                self.units[i].mind.home = home;
                self.units[i].mind.post = (post_off[home] + zone_seen[home]) % 3;
                zone_seen[home] += 1;
            }
            if !self.humans[i] {
                self.shop_for(i);
            }
        }
        self.bomb = Bomb::Carried(self.attackers * TEAM + self.rng.below(TEAM));
        self.round += 1;
        self.tell(To::All, Event::RoundStart);
    }

    fn end_round(&mut self, winner: usize, why: Why) {
        if self.stage != Stage::Live {
            return;
        }
        self.last = Some((winner, why));
        self.score[winner] += 1;
        let loser = 1 - winner;
        let comfort = 1400 + 500 * self.losses[loser].min(3);
        self.losses[loser] += 1;
        self.losses[winner] = 0;
        for i in 0..UNITS {
            self.pay(i, if team(i) == winner { 3000 } else { comfort });
        }
        (self.stage, self.left) = (Stage::Over, OVER);
        self.tell(To::All, Event::RoundOver { won: winner == 0 });
    }

    // ---- events ----

    fn tell(&mut self, to: To, event: Event) {
        self.events.push((to, event));
    }

    /// The events as unit `me` perceives them, in the numbering of [`renumber`].
    pub fn events_for(&self, me: usize) -> Vec<Event> {
        let seen = |(to, event): &(To, Event)| {
            let mut event = event.clone();
            match *to {
                To::Only(i) if i != me => return None,
                To::By(i) => {
                    if let Event::Shot { ghost, .. } | Event::Slash { ghost, .. } | Event::Hit { ghost, .. } | Event::Kill { ghost, .. } = &mut event {
                        *ghost = i != me;
                    }
                }
                _ => {}
            }
            match &mut event {
                Event::RoundOver { won } => *won ^= team(me) == 1,
                Event::Step { who, .. } => *who = renumber(me, *who),
                Event::Died { by } => *by = renumber(me, *by),
                Event::Frag { killer, victim, .. } => {
                    (*killer, *victim) = (renumber(me, *killer), renumber(me, *victim));
                }
                _ => {}
            }
            Some(event)
        };
        self.events.iter().filter_map(seen).collect()
    }

    // ---- one tick ----

    /// One tick with a single player.
    pub fn step(&mut self, input: &Input) {
        let mut inputs = [Input::default(); UNITS];
        inputs[0] = *input;
        self.step_all(&inputs);
    }

    /// One tick. Bots ignore their inputs.
    pub fn step_all(&mut self, inputs: &[Input; UNITS]) {
        if self.stage == Stage::Done {
            return;
        }
        self.tick += 1;
        for i in 0..UNITS {
            self.units[i].prev = self.units[i].pos;
            if !self.units[i].alive() {
                continue;
            }
            let mut cmd = if self.humans[i] { inputs[i] } else { self.think(i) };
            if self.stage == Stage::Buy {
                cmd = Input { yaw: cmd.yaw, pitch: cmd.pitch, swap: cmd.swap, ..Input::default() };
            }
            self.act(i, &cmd);
        }
        self.bomb_ticks();
        if self.stage == Stage::Live {
            let defenders = 1 - self.attackers;
            let planted = matches!(self.bomb, Bomb::Planted { .. });
            if self.alive(defenders) == 0 {
                self.end_round(self.attackers, Why::AllDown);
            } else if self.alive(self.attackers) == 0 && !planted {
                self.end_round(defenders, Why::AllDown);
            }
        }
        // Once the bomb is planted only its own clock counts.
        if self.stage == Stage::Live && matches!(self.bomb, Bomb::Planted { .. }) {
            return;
        }
        self.left -= 1;
        if self.left > 0 {
            return;
        }
        match self.stage {
            Stage::Buy => {
                (self.stage, self.left) = (Stage::Live, LIVE);
                self.tell(To::All, Event::Go);
            }
            Stage::Live => self.end_round(1 - self.attackers, Why::TimeUp),
            Stage::Over if self.round >= self.rounds => {
                self.stage = Stage::Done;
                self.tell(To::All, Event::MatchOver);
            }
            Stage::Over => self.begin_round(),
            Stage::Done => {}
        }
    }

    /// Where something that is dropped at `p` ends up: on the floor, where bots can get at it.
    fn floor(&self, p: Vec3) -> Vec3 {
        let at = self.grid.spots[self.grid.near(p)];
        if flat(at, p) < 1.0 { p.with_y(at.y) } else { at }
    }

    fn bomb_ticks(&mut self) {
        match self.bomb {
            Bomb::Carried(i) if !self.units[i].alive() => {
                self.bomb = Bomb::Dropped(self.floor(self.units[i].pos));
            }
            Bomb::Dropped(p) => {
                let near = |i: &usize| self.attacking(*i) && self.units[*i].alive() && close(self.units[*i].pos, p, 1.2);
                if let Some(i) = (0..UNITS).find(near) {
                    self.bomb = Bomb::Carried(i);
                }
            }
            Bomb::Planted { at, left } => {
                let left = left - 1;
                self.bomb = Bomb::Planted { at, left };
                if left.is_multiple_of(beep_gap(left)) {
                    self.tell(To::All, Event::Beep { at });
                }
                if left == 0 {
                    self.bomb = Bomb::Exploded(at);
                    self.tell(To::All, Event::Exploded { at });
                    self.end_round(self.attackers, Why::Exploded);
                    for i in 0..UNITS {
                        let hurt = 160.0 * (1.0 - self.units[i].pos.distance(at) / BLAST);
                        let u = &mut self.units[i];
                        if u.alive() && hurt > 0.0 {
                            u.hp -= hurt;
                            if !u.alive() {
                                u.deaths += 1;
                                self.leave_gun(i);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Ticks of work in front of unit `i`, if it stands at the right spot for its job.
    pub fn job(&self, i: usize) -> Option<u32> {
        let u = &self.units[i];
        if self.stage != Stage::Live || !u.alive() || !u.grounded {
            return None;
        }
        match self.bomb {
            Bomb::Carried(j) if j == i && self.map().site_at(u.pos).is_some() => Some(PLANT),
            Bomb::Planted { at, .. } if !self.attacking(i) && close(at, u.pos, REACH) => {
                Some(if u.kit { DEFUSE / 2 } else { DEFUSE })
            }
            _ => None,
        }
    }

    /// Whoever goes down leaves their best gun behind.
    fn leave_gun(&mut self, i: usize) {
        let u = &self.units[i];
        if let Some(gun) = u.gun(u.best()) {
            self.drops.push(Drop { pos: self.floor(u.pos), gun });
        }
    }

    /// The closest gun within `reach` of unit `i` that passes `want`, as an index in `drops`.
    fn closest_drop(&self, i: usize, reach: f32, want: impl Fn(&Drop) -> bool) -> Option<usize> {
        let p = self.units[i].pos;
        (0..self.drops.len())
            .filter(|&k| close(self.drops[k].pos, p, reach) && want(&self.drops[k]))
            .min_by(|&a, &b| flat(self.drops[a].pos, p).total_cmp(&flat(self.drops[b].pos, p)))
    }

    /// The gun that unit `i` can pick up where it stands, as an index in `drops`. The bomb comes first.
    pub fn offer(&self, i: usize) -> Option<usize> {
        let u = &self.units[i];
        if !u.alive() || !matches!(self.stage, Stage::Live | Stage::Over) || self.job(i).is_some() {
            return None;
        }
        if !self.humans[i] {
            return self.upgrade(i, REACH);
        }
        // The same gun again is only worth it for more rounds.
        self.closest_drop(i, REACH, |d| {
            u.gun(slot_for(d.gun.arm)).is_none_or(|old| old.arm != d.gun.arm || old.ammo < d.gun.ammo)
        })
    }

    /// The closest gun within `reach` that is better than everything bot `i` has. People on its team who
    /// are closer go first.
    fn upgrade(&self, i: usize, reach: f32) -> Option<usize> {
        let u = &self.units[i];
        let best = u.gun(u.best()).map_or(0, |g| g.arm);
        let start = team(i) * TEAM;
        let taken = |p: Vec3| {
            (start..start + TEAM)
                .filter(|&j| j != i && self.humans[j] && self.units[j].alive())
                .any(|j| flat(self.units[j].pos, p) < flat(u.pos, p).min(DETOUR))
        };
        self.closest_drop(i, reach, |d| d.gun.arm > best && !taken(d.pos))
    }

    /// Take gun `k` off the ground and leave the one from the same slot there.
    fn pick_up(&mut self, i: usize, k: usize) {
        let pos = self.floor(self.units[i].pos);
        let gun = self.drops[k].gun;
        let u = &mut self.units[i];
        let slot = slot_for(gun.arm);
        match u.guns[slot as usize].replace(gun) {
            Some(gun) => self.drops[k] = Drop { pos, gun },
            None => {
                self.drops.swap_remove(k);
            }
        }
        if u.slot != slot {
            (u.last, u.slot) = (u.slot, slot);
        }
        (u.draw, u.reload) = (knife::DRAW, 0);
        self.tell(To::Only(i), Event::Swap);
    }

    fn act(&mut self, i: usize, input: &Input) {
        let pressed = input.act && !self.units[i].acting;
        self.units[i].acting = input.act;
        if let Some(k) = self.offer(i).filter(|_| pressed) {
            self.pick_up(i, k);
        }
        let job = self.job(i).filter(|_| input.act);
        let aimed = input.auto_fire && self.aimed(i);
        let tick = self.tick;
        let half = self.map().half;
        let u = &mut self.units[i];
        u.draw = u.draw.saturating_sub(1);
        if input.swap.is_some_and(|s| u.swap(s)) {
            self.events.push((To::Only(i), Event::Swap));
        }
        u.yaw = input.yaw;
        u.pitch = input.pitch.clamp(-1.5, 1.5);
        let old = Body { pos: u.pos, vel: u.vel, grounded: u.grounded };
        let mut body = old;
        // Hands are busy and feet still while at work on the bomb.
        let walk = if job.is_some() { Input { mv: Vec2::ZERO, jump: false, ..*input } } else { *input };
        let speed = SPEED * u.arm().pace;
        let jumped = body.walk(&walk, speed, &self.solids, half);
        if let Some(loud) = footstep(&mut u.stride, &old, &body, speed) {
            let hush = if u.slot == Slot::Knife { knife::HUSH } else { 1.0 };
            self.events.push((To::All, Event::Step { who: i, at: body.pos, loud: loud * hush }));
        }
        (u.pos, u.vel, u.grounded) = (body.pos, body.vel, body.grounded);

        let arm = u.arm();
        u.cool = u.cool.saturating_sub(1);
        if u.cool == 0 {
            u.spray = (u.spray - 0.25).max(0.0);
        }
        // The aim creeps back once the trigger is let go.
        u.recoil *= if u.cool == 0 { 0.88 } else { 0.985 };
        let (mut fire, mut slash, mut reloading) = (false, false, false);
        let ammo = u.ammo().unwrap_or(0);
        if let Some(needed) = job {
            u.work += 1;
            if u.work >= needed {
                u.work = 0;
                self.finish(i);
            }
            return;
        }
        u.work = 0;
        if u.draw > 0 {
        } else if u.slot == Slot::Knife {
            if (input.fire || aimed) && u.cool == 0 {
                u.cool = arm.gun.gap;
                slash = true;
            }
        } else if u.reload > 0 {
            u.reload -= 1;
            if u.reload == 0 {
                u.load(arm.gun.mag);
            }
        } else if ammo == 0 || (input.reload && ammo < arm.gun.mag) {
            u.reload = arm.gun.reload;
            reloading = true;
        } else if (input.fire || aimed) && u.cool == 0 {
            u.cool = arm.gun.gap;
            u.load(ammo - 1);
            fire = true;
        }
        if jumped {
            self.events.push((To::Only(i), Event::Jump));
        }
        if reloading {
            self.events.push((To::Only(i), Event::Reload));
        }
        if slash {
            return self.slash(i);
        }
        if fire {
            let (yaw, pitch) = u.aim();
            let spread = u.spread();
            let o = u.eye();
            // First straight up, then swinging from side to side.
            u.spray += 1.0;
            let climb = if u.spray < 9.0 { 1.0 } else { 0.25 };
            u.recoil.y += arm.kick * climb;
            u.recoil.x += arm.kick * 0.8 * (u.spray * 0.55).sin() * (u.spray / 9.0).min(1.0);
            u.hit_at = u.hit_at.min(tick);
            for _ in 0..arm.gun.pellets {
                let (a, r) = (self.rng.unit() * std::f32::consts::TAU, self.rng.unit() * spread);
                let d = dir(yaw + a.cos() * r / pitch.cos().max(0.3), pitch + a.sin() * r);
                self.shoot(i, o, d, &arm.gun);
            }
        }
    }

    fn finish(&mut self, i: usize) {
        match self.bomb {
            Bomb::Carried(_) => {
                let at = self.units[i].pos;
                self.bomb = Bomb::Planted { at, left: FUSE };
                self.alarm = self.map().site_at(at);
                self.pay(i, 300);
                self.tell(To::All, Event::Planted { at });
            }
            Bomb::Planted { at, .. } => {
                self.bomb = Bomb::Defused(at);
                self.pay(i, 300);
                self.tell(To::All, Event::Defused { at });
                self.end_round(1 - self.attackers, Why::Defused);
            }
            _ => {}
        }
    }

}

#[cfg(test)]
mod tests;
