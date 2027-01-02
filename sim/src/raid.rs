//! Bomb mode: five against five over several rounds, on one of several maps. Attackers
//! plant a bomb at one of two sites and guard it until it goes off; defenders stop them or defuse it.
//! Money buys guns between rounds.

use serde::{Deserialize, Serialize};

use crate::{
    Body, DT, EYE, Event, HZ, Input, Kind, Slot, Solid, Swap, Vec2, Vec3, dir, dust, footstep,
    io::{Gun, HALF, PARTS, Rng, gun},
    knife, nav::Grid, ray_sphere, town, wall_dist, wrap, yaw_of,
};

pub const TEAM: usize = 5;
pub const UNITS: usize = TEAM * 2;
/// Rounds needed to win.
pub const GOAL: u32 = 6;
/// The sides swap after this many rounds.
pub const HALF_TIME: u32 = 5;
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
/// Bots hurt people less than each other: this is meant to be a relaxed game.
const MERCY: f32 = 0.8;
const REACH: f32 = 1.8;
/// How far bots go out of their way for a better gun on the ground.
const DETOUR: f32 = 9.0;
/// Things further up or down than this are on another floor.
const FLOOR: f32 = 2.0;
const BLAST: f32 = 16.0;

/// Half the side of a site.
pub const SITE: f32 = 4.5;

pub struct Arm {
    pub gun: Gun,
    /// Which of `io::GUNS` it looks and sounds like, or the knife's number after those.
    pub model: usize,
    pub price: u32,
    /// Radians the barrel climbs per shot.
    pub kick: f32,
    /// Running speed with it.
    pub pace: f32,
}

const fn arm(gun: Gun, model: usize, price: u32, kick: f32, pace: f32) -> Arm {
    Arm { gun, model, price, kick, pace }
}

/// The first one is free, and nobody ever loses the last one.
pub const ARMS: [Arm; 9] = [
    arm(gun("Glock 17", 22.0, 1, 10, 17, 120, 0.007, 50.0), 0, 0, 0.011, 1.0),
    arm(gun("Desert Eagle", 48.0, 1, 18, 7, 130, 0.006, 60.0), 1, 700, 0.036, 0.97),
    arm(gun("Uzi", 20.0, 1, 5, 32, 130, 0.020, 38.0), 2, 1000, 0.011, 1.0),
    arm(gun("Remington 870", 15.0, 9, 50, 6, 170, 0.055, 24.0), 4, 1300, 0.040, 0.92),
    arm(gun("MP5", 25.0, 1, 5, 30, 140, 0.011, 48.0), 3, 1500, 0.010, 0.98),
    arm(gun("AK-47", 36.0, 1, 6, 30, 145, 0.006, 80.0), 5, 2700, 0.017, 0.90),
    arm(gun("M4A1", 31.0, 1, 5, 30, 150, 0.005, 80.0), 6, 2900, 0.013, 0.91),
    arm(gun("SCAR-H", 55.0, 1, 9, 20, 160, 0.003, 90.0), 9, 3900, 0.024, 0.87),
    arm(gun("Knife", knife::CUT * 100.0, 1, knife::GAP, 0, 0, 0.0, knife::REACH), knife::MODEL, 0, 0.0, knife::PACE),
];
/// Index in [`ARMS`].
pub const KNIFE: usize = ARMS.len() - 1;

/// Where a gun from [`ARMS`] is carried.
fn slot_for(arm: usize) -> Slot {
    if arm < 2 { Slot::Side } else { Slot::Main }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Arm(usize),
    Armor,
    Kit,
}

/// Everything in the shop.
pub const SHOP: [Item; 9] = [
    Item::Arm(1), Item::Arm(2), Item::Arm(3), Item::Arm(4), Item::Arm(5), Item::Arm(6), Item::Arm(7),
    Item::Armor, Item::Kit,
];

impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Item::Arm(a) => ARMS[a].gun.name,
            Item::Armor => "Body armor",
            Item::Kit => "Defuse kit",
        }
    }

    pub fn price(self) -> u32 {
        match self {
            Item::Arm(a) => ARMS[a].price,
            Item::Armor => 650,
            Item::Kit => 400,
        }
    }
}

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

/// A place to play, with what bots need to know about it. Attackers start at +z, defenders at -z.
pub struct Map {
    pub name: &'static str,
    pub about: &'static str,
    /// Half the side of the square map, in metres.
    pub half: f32,
    /// How far bots and the camera see on it.
    pub reach: Reach,
    pub solids: fn() -> Vec<Solid>,
    /// Height of its upper floor, if it has one.
    pub deck: Option<f32>,
    /// Where the middle of each team starts: attackers, then defenders.
    pub starts: [Vec3; 2],
    /// Centres of the two bomb sites, A and B.
    pub sites: [Vec3; 2],
    /// Ways towards each site, for the attacking bots.
    pub(crate) routes: [&'static [Vec3]; 2],
    /// Where defending bots wait, by site, then in the middle.
    pub(crate) posts: [[Vec3; 3]; 3],
    /// What they watch from there.
    pub(crate) watch: [Vec3; 3],
}

/// How far one sees on a map. Larger maps need more, so that they do not play as a fog of close fights.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reach {
    /// Bots notice somebody up to this far.
    pub sight: f32,
    /// Defenders are called to a site when an attacker shows up this close to it.
    pub alarm: f32,
    /// Where fog starts to hide things, and where it hides everything.
    pub fog: [f32; 2],
    /// How far away shadows are still drawn.
    pub shadow: f32,
}

impl Reach {
    /// For maps as large as the arena.
    pub const SMALL: Reach = Reach { sight: 48.0, alarm: 17.0, fog: [35.0, 190.0], shadow: 55.0 };
}

/// What a minimap shows where a solid stands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Patch {
    Wall,
    /// Low enough to see over.
    Cover,
    /// Floor of the upper storey.
    Upstairs,
}

impl Patch {
    /// For a map with an upper floor at `deck`. `None` where the floor below matters more.
    pub fn of(s: &Solid, deck: Option<f32>) -> Option<Self> {
        if deck == Some(s.max.y) {
            return Some(Patch::Upstairs);
        }
        let on_deck = deck == Some(s.min.y);
        if s.min.y > 1.9 && !on_deck {
            // A roof or an arch.
            return None;
        }
        // Cover upstairs is as tall as it looks from there.
        let tall = s.max.y - if on_deck { s.min.y } else { 0.0 };
        Some(if tall > 2.5 { Patch::Wall } else { Patch::Cover })
    }
}

pub static MAPS: [&Map; 3] = [&DEPOT, &town::MAP, &dust::MAP];
/// Index of the town in [`MAPS`].
pub const TOWN: usize = 1;
/// Index of the desert map in [`MAPS`].
pub const DUST: usize = 2;

static DEPOT: Map = Map {
    name: "Depot",
    about: "an open yard with containers, all on one level",
    half: HALF,
    reach: Reach::SMALL,
    solids: depot,
    deck: None,
    starts: [Vec3::new(0.0, 0.0, 31.5), Vec3::new(0.0, 0.0, -31.5)],
    sites: [Vec3::new(22.0, 0.0, -16.0), Vec3::new(-22.0, 0.0, -16.0)],
    routes: [
        &[Vec3::new(32.0, 0.0, 1.0), Vec3::new(11.0, 0.0, -7.0)],
        &[Vec3::new(-25.5, 0.0, 1.0), Vec3::new(-11.0, 0.0, -7.0)],
    ],
    posts: [
        [Vec3::new(30.0, 0.0, -21.0), Vec3::new(16.0, 0.0, -19.0), Vec3::new(24.0, 0.0, -9.0)],
        [Vec3::new(-32.0, 0.0, -21.0), Vec3::new(-15.0, 0.0, -17.0), Vec3::new(-23.0, 0.0, -9.0)],
        [Vec3::new(0.0, 0.0, -17.0), Vec3::new(5.0, 0.0, -14.0), Vec3::new(-5.0, 0.0, -14.0)],
    ],
    watch: [Vec3::new(31.0, 0.0, 2.0), Vec3::new(-25.0, 0.0, 2.0), Vec3::new(0.0, 0.0, 4.0)],
};

impl Map {
    /// The site around `p`, if any.
    pub fn site_at(&self, p: Vec3) -> Option<usize> {
        self.sites.iter().position(|s| {
            let d = (p - *s).abs();
            d.x < SITE && d.z < SITE && d.y < FLOOR
        })
    }
}

/// Boxes as (centre x, centre z, half x, half z, height).
fn depot() -> Vec<Solid> {
    [
        // the two blocks between the lanes and the middle
        (-16.0, 14.0, 7.0, 8.0, 5.0),
        (16.0, 14.0, 7.0, 8.0, 5.0),
        // gates
        (-5.5, 3.0, 3.5, 0.5, 4.0),
        (5.5, 3.0, 3.5, 0.5, 4.0),
        (-32.0, 0.0, 4.0, 0.75, 4.0),
        (26.0, 0.0, 3.0, 0.75, 4.0),
        (-18.0, -3.0, 5.0, 0.75, 4.0),
        (18.0, -3.0, 5.0, 0.75, 4.0),
        // between the middle and the sites
        (-11.0, -18.0, 2.0, 7.0, 5.0),
        (11.0, -18.0, 2.0, 7.0, 5.0),
        // middle
        (0.0, -12.0, 2.5, 2.0, 2.7),
        (4.0, 13.0, 1.5, 1.5, 1.1),
        (-5.0, 20.0, 1.5, 1.5, 2.7),
        (-3.5, -4.0, 1.0, 1.0, 1.1),
        (0.0, -25.0, 3.0, 0.5, 1.2),
        // site A
        (18.0, -12.5, 1.5, 1.0, 1.1),
        (27.0, -19.5, 1.5, 1.5, 2.7),
        (29.0, -11.0, 2.0, 0.5, 1.2),
        (21.0, -23.5, 3.0, 1.0, 2.7),
        // site B
        (-26.5, -11.5, 1.5, 1.5, 2.7),
        (-17.0, -20.5, 1.0, 1.5, 1.1),
        (-30.0, -18.0, 0.5, 3.0, 1.2),
        (-23.0, -24.0, 3.0, 1.0, 2.7),
        // lanes
        (30.0, 13.0, 1.2, 1.2, 1.1),
        (26.0, 20.0, 1.5, 2.5, 2.7),
        (33.0, 5.0, 1.0, 1.0, 1.1),
        (-31.0, 11.0, 1.5, 1.5, 1.1),
        (-26.0, 19.0, 1.5, 2.5, 2.7),
        (-25.0, 5.0, 1.0, 1.0, 1.1),
    ]
    .into_iter()
    .map(|(x, z, hx, hz, h): (f32, f32, f32, f32, f32)| Solid {
        min: Vec3::new(x - hx, 0.0, z - hz),
        max: Vec3::new(x + hx, h, z + hz),
    })
    .collect()
}

/// Distance along the ground.
fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec2::new(a.x - b.x, a.z - b.z).length()
}

/// Whether `b` can be reached with the hands from `a`.
fn close(a: Vec3, b: Vec3, reach: f32) -> bool {
    flat(a, b) < reach && (a.y - b.y).abs() < FLOOR
}

/// Ticks between two beeps with `left` ticks on the fuse.
pub fn beep_gap(left: u32) -> u32 {
    (left / 12).clamp(8, HZ)
}

#[derive(Clone, Default)]
struct Mind {
    path: Vec<Vec3>,
    goal: Option<Vec3>,
    target: Option<usize>,
    seen: u32,
    think: u32,
    strafe: f32,
    skill: f32,
    phase: f32,
    stuck: u32,
    /// Point to pass before going for the site.
    via: Option<Vec3>,
    /// Ticks to hang back at the start of a round.
    wait: u32,
    post: usize,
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

    // ---- rounds and money ----

    fn begin_round(&mut self) {
        if self.round == HALF_TIME {
            self.attackers = 1 - self.attackers;
            self.losses = [0; 2];
        }
        for i in 0..UNITS {
            let attacking = self.attacking(i);
            let new_half = self.round == HALF_TIME;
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
        for i in 0..UNITS {
            let ways = self.map().routes[self.site];
            let (way, wait) = (self.rng.below(ways.len()), self.rng.below(HZ as usize * 5) as u32);
            self.units[i].mind.post = self.rng.below(3);
            if self.attacking(i) {
                self.units[i].mind.via = Some(ways[way]);
                self.units[i].mind.wait = wait;
            }
            if !self.humans[i] {
                self.shop_for(i);
            }
        }
        self.bomb = Bomb::Carried(self.attackers * TEAM + self.rng.below(TEAM));
        self.round += 1;
        (self.stage, self.left) = (Stage::Buy, BUY);
        self.tell(To::All, Event::RoundStart);
    }

    /// Whether unit `i` may and can buy this now.
    pub fn can_buy(&self, i: usize, item: Item) -> bool {
        let u = &self.units[i];
        let useful = match item {
            Item::Arm(a) => u.gun(slot_for(a)).is_none_or(|g| g.arm != a),
            Item::Armor => u.armor < 100.0,
            Item::Kit => !u.kit && !self.attacking(i),
        };
        self.stage == Stage::Buy && useful && u.money >= item.price()
    }

    pub fn buy(&mut self, i: usize, item: Item) -> bool {
        if !self.can_buy(i, item) {
            return false;
        }
        let u = &mut self.units[i];
        u.money -= item.price();
        match item {
            Item::Arm(a) => u.take(a),
            Item::Armor => u.armor = 100.0,
            Item::Kit => u.kit = true,
        }
        true
    }

    /// Everybody is done shopping.
    pub fn ready(&mut self) {
        if self.stage == Stage::Buy {
            self.left = 1;
        }
    }

    fn shop_for(&mut self, i: usize) {
        let money = self.units[i].money;
        let old = self.units[i].gun(self.units[i].best()).map_or(0, |g| g.arm);
        if old < 5 {
            // The dearest gun that leaves something for armor, or now and then a cheaper one.
            let spare = money.saturating_sub(if money > 3000 { 650 } else { 0 });
            let can: Vec<usize> = (1..KNIFE).filter(|&a| ARMS[a].price <= spare).collect();
            if let Some(&best) = can.last() {
                let pick = if self.rng.unit() < 0.6 { best } else { can[can.len() - 1 - self.rng.below(can.len().min(3))] };
                // Early on, saving for a rifle can be the better plan.
                if pick > old && (pick >= 4 || self.rng.unit() < 0.5) {
                    self.buy(i, Item::Arm(pick));
                }
            }
        }
        self.buy(i, Item::Armor);
        if self.units[i].money > 1000 {
            self.buy(i, Item::Kit);
        }
    }

    fn pay(&mut self, i: usize, sum: u32) {
        let u = &mut self.units[i];
        u.money = (u.money + sum).min(MOST);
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
            Stage::Over if self.score.contains(&GOAL) => {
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

    // ---- shooting ----

    /// First thing on a ray: distance, and the opponent with the damage factor of the part hit.
    /// Shots pass through friends.
    fn trace(&self, me: usize, o: Vec3, d: Vec3) -> (f32, Option<(usize, f32)>) {
        let mut best = (wall_dist(&self.solids, o, d), None);
        for (j, u) in self.units.iter().enumerate() {
            if team(j) == team(me) || !u.alive() {
                continue;
            }
            for (part, (y, r, k)) in PARTS.into_iter().enumerate() {
                if let Some(t) = ray_sphere(o, d, u.pos + Vec3::Y * y, r)
                    && t < best.0
                {
                    best = (t, Some((j, if part == 0 { HEAD } else { k })));
                }
            }
        }
        best
    }

    /// Would a shot from `i` land on an opponent right now?
    pub fn aimed(&self, i: usize) -> bool {
        let u = &self.units[i];
        if u.slot == Slot::Knife {
            return u.alive() && self.in_reach(i).is_some();
        }
        let (yaw, pitch) = u.aim();
        let (t, hit) = self.trace(i, u.eye(), dir(yaw, pitch));
        u.alive() && t < u.arm().gun.range && hit.is_some()
    }

    /// The opponent that a slash from `i` would hit now.
    fn in_reach(&self, i: usize) -> Option<usize> {
        let u = &self.units[i];
        let others = self.units.iter().enumerate().filter(|(j, u)| team(*j) != team(i) && u.alive());
        knife::target(&self.solids, u.pos, u.yaw, others.map(|(j, u)| (j, u.pos)))
    }

    fn slash(&mut self, i: usize) {
        let (pos, eye) = (self.units[i].pos, self.units[i].eye());
        self.tell(To::By(i), Event::Slash { at: eye, ghost: false });
        if let Some(j) = self.in_reach(i) {
            let u = &self.units[j];
            self.hurt(i, j, knife::damage(pos, u.pos, u.yaw) * 100.0, eye, knife::mark(pos, u.pos));
        }
    }

    fn shoot(&mut self, i: usize, o: Vec3, d: Vec3, gun: &Gun) {
        let (t, hit) = self.trace(i, o, d);
        let at = o + d * t.min(gun.range);
        self.tell(To::By(i), Event::Shot { from: o, to: at, gun: self.units[i].arm().model, ghost: false });
        if let Some((j, part)) = hit.filter(|_| t <= gun.range) {
            self.hurt(i, j, gun.dmg * part, o, at);
        }
    }

    /// `i` hits `j` from `o` at the point `at`. Nobody gets hurt once the round is decided.
    fn hurt(&mut self, i: usize, j: usize, dmg: f32, o: Vec3, at: Vec3) {
        if self.stage == Stage::Over {
            return;
        }
        let tick = self.tick;
        let mercy = if self.humans[j] && !self.humans[i] { MERCY } else { 1.0 };
        let with = self.units[i].held();
        let u = &mut self.units[j];
        let mut dmg = dmg * mercy;
        if u.armor > 0.0 {
            u.armor = (u.armor - dmg * 0.4).max(0.0);
            dmg *= ARMOR;
        }
        u.hp = (u.hp - dmg).max(0.0);
        (u.hit_at, u.last_hurt, u.hurt_by) = (tick, tick, Some(i));
        let down = !u.alive();
        self.tell(To::By(i), Event::Hit { at, ghost: false });
        self.tell(To::Only(j), Event::Hurt { from: o });
        if down {
            let u = &mut self.units[j];
            u.deaths += 1;
            u.work = 0;
            u.killer = Some((i, with));
            let body = u.pos + Vec3::Y;
            self.leave_gun(j);
            self.units[i].kills += 1;
            self.pay(i, KILL);
            self.tell(To::By(i), Event::Kill { at: body, kind: Kind::Drone, ghost: false });
            self.tell(To::All, Event::Frag { killer: i, victim: j, xp: KILL });
            self.tell(To::Only(j), Event::Died { by: i });
        }
    }

    // ---- bots ----

    pub fn sees(&self, i: usize, j: usize) -> bool {
        let (o, to) = (self.units[i].eye(), self.units[j].pos + Vec3::Y * 1.3);
        let d = to - o;
        wall_dist(&self.solids, o, d.normalize_or_zero()) > d.length() - 0.2
    }

    /// Whether anyone on team `side` has unit `j` in view.
    pub fn spotted(&self, side: usize, j: usize) -> bool {
        (side * TEAM..(side + 1) * TEAM).any(|i| {
            let u = &self.units[i];
            let away = wrap(yaw_of(self.units[j].pos - u.pos) - u.yaw).abs();
            u.alive() && away < 1.0 && self.sees(i, j)
        })
    }

    fn pick_target(&self, i: usize) -> Option<usize> {
        let me = &self.units[i];
        let mut best = (f32::MAX, None);
        for (j, u) in self.units.iter().enumerate() {
            if team(j) == team(i) || !u.alive() {
                continue;
            }
            let d = u.pos - me.pos;
            let away = wrap(yaw_of(d) - me.yaw).abs();
            let grudge = me.hurt_by == Some(j) && self.tick - me.last_hurt < HZ * 2;
            if d.length() > self.map().reach.sight || (away > 1.1 && !grudge && d.length() > 4.0) {
                continue;
            }
            let score = d.length() - if me.mind.target == Some(j) { 6.0 } else { 0.0 };
            if score < best.0 && self.sees(i, j) {
                best = (score, Some(j));
            }
        }
        best.1
    }

    /// The living bot on `i`'s team closest to `p`. People are left to decide alone.
    fn is_closest(&self, i: usize, p: Vec3) -> bool {
        let start = team(i) * TEAM;
        (start..start + TEAM)
            .filter(|&j| !self.humans[j] && self.units[j].alive())
            .min_by(|&a, &b| flat(self.units[a].pos, p).total_cmp(&flat(self.units[b].pos, p)))
            == Some(i)
    }

    /// Where bot `i` should be, and what to watch from there.
    fn orders(&self, i: usize) -> (Vec3, Vec3) {
        let (mind, map) = (&self.units[i].mind, self.map());
        let site = map.sites[self.site];
        let around = |p: Vec3, r: f32| {
            let a = i as f32 * 2.4 + mind.phase;
            p + Vec3::new(a.cos(), 0.0, a.sin()) * r
        };
        if self.attacking(i) {
            return match self.bomb {
                Bomb::Dropped(p) if self.is_closest(i, p) => (p, p),
                Bomb::Planted { at, .. } => (around(at, 6.0), map.starts[1]),
                Bomb::Carried(j) if j == i => (around(site, 1.5), site),
                _ => (around(site, 4.0), map.starts[1]),
            };
        }
        if let Bomb::Planted { at, .. } = self.bomb {
            return (if self.is_closest(i, at) { at } else { around(at, 4.0) }, at);
        }
        // Two at each site and one in the middle, who joins in where the attack comes.
        let home = [0, 1, 2, 0, 1][i % TEAM];
        let place = match self.alarm {
            Some(s) if home == 2 || i % TEAM >= 3 => s,
            _ => home,
        };
        (map.posts[place][(mind.post + i) % 3], map.watch[place])
    }

    fn think(&mut self, i: usize) -> Input {
        let t = self.tick as f32 * DT + self.units[i].mind.phase;
        let (mut goal, watch) = self.orders(i);
        if let Some(via) = self.units[i].mind.via {
            if matches!(self.bomb, Bomb::Carried(_)) && flat(self.units[i].pos, via) > 2.5 {
                goal = via;
            } else {
                self.units[i].mind.via = None;
            }
        }
        // With the bomb planted there is no time to lose.
        let detour = if matches!(self.bomb, Bomb::Planted { .. }) { REACH } else { DETOUR };
        if let Some(k) = self.upgrade(i, detour) {
            goal = self.drops[k].pos;
        }
        let goal = self.grid.spots[self.grid.near(goal)];
        if self.units[i].mind.think == 0 {
            let old = self.units[i].mind.target;
            let new = self.pick_target(i);
            let there = flat(self.units[i].pos, goal) < 1.0;
            let m = &mut self.units[i].mind;
            m.think = 12;
            if new != old {
                m.seen = 0;
            }
            m.target = new;
            if new.is_none() && !there && (m.path.is_empty() || m.goal != Some(goal)) {
                m.goal = Some(goal);
                self.units[i].mind.path = self.grid.path(self.units[i].pos, goal);
            }
            if let Some(j) = new.filter(|_| !self.attacking(i) && self.alarm.is_none()) {
                // Call for help when the attack shows at a site.
                let p = self.units[j].pos;
                let alarm = self.map().reach.alarm;
                self.alarm = self.map().sites.iter().position(|s| flat(*s, p) < alarm);
            }
        }
        let job = self.job(i).is_some();
        let better = !job && self.upgrade(i, REACH).is_some();
        let foe = self.units[i].mind.target.filter(|&j| self.units[j].alive());
        let foe_at = foe.map(|j| self.units[j].pos + Vec3::Y * 1.2);
        let live = self.stage == Stage::Live;
        let u = &mut self.units[i];
        u.mind.think -= 1;

        let mut out = Input { yaw: u.yaw, pitch: u.pitch, ..Input::default() };
        let mut go = Vec3::ZERO;
        while let Some(p) = u.mind.path.last() {
            let d = (*p - u.pos).with_y(0.0);
            if d.length() > 0.6 {
                go = d.normalize();
                break;
            }
            u.mind.path.pop();
        }
        if live && u.mind.wait > 0 {
            u.mind.wait -= 1;
            go = Vec3::ZERO;
        }
        let mut look;
        // Nearly done with the bomb: finish, whoever is coming.
        if let Some(at) = foe_at.filter(|_| !(job && u.work > HZ * 3 / 2)) {
            u.mind.seen += 1;
            let d = at - u.eye();
            let dist = d.length();
            let settle = 1.0 - (u.mind.seen as f32 / 90.0).min(1.0);
            let miss = 0.024 + 0.03 * (1.0 - u.mind.skill) + 0.11 * settle;
            let wave = Vec2::new((t * 2.7).sin() + (t * 6.1).sin() * 0.5, (t * 3.3).cos());
            look = Vec2::new(yaw_of(d) + wave.x * miss, (d.y / dist).asin() + wave.y * miss * 0.5);
            // Hold the recoil down, more or less.
            look -= u.recoil * (0.5 + 0.4 * u.mind.skill);
            let off = wrap(look.x - u.yaw).abs();
            // Short bursts from afar, long ones up close.
            let burst = dist < 9.0 || (t * 6.0).sin() > -0.2;
            out.fire = u.mind.seen > 24 && off < 0.10 && dist < u.arm().gun.range && burst;
            let rush = u.slot == Slot::Knife;
            if rush {
                out.fire = u.mind.seen > 24 && off < 0.5 && dist < knife::REACH;
                out.swap = (dist > knife::GIVE_UP).then_some(Swap::To(u.best()));
            } else if u.ammo() == Some(0) && (u.reload == 0 || u.reload > knife::SOON) && dist < knife::RUSH {
                out.swap = Some(Swap::To(Slot::Knife));
            }
            if u.vel.length() < 1.0 {
                u.mind.stuck += 1;
            }
            if u.mind.stuck > 30 || (t * 0.7).fract() < DT {
                u.mind.strafe = if u.mind.strafe > 0.0 { -1.0 } else { 1.0 };
                u.mind.stuck = 0;
            }
            // Side steps between bursts; close in only with a short-range gun.
            let forward = d.with_y(0.0).normalize_or_zero();
            let push = if dist > u.arm().gun.range * 0.6 { 0.8 } else { 0.0 };
            let side = if (t * 1.1).sin() > 0.0 { 0.55 } else { 0.0 };
            go = if rush { forward } else { forward.cross(Vec3::Y) * u.mind.strafe * side + forward * push };
            u.mind.path.clear();
        } else {
            u.mind.seen = 0;
            out.act = job && (go == Vec3::ZERO || self.grid.spot(u.pos).is_some()) || better && !u.acting;
            let ahead = if go == Vec3::ZERO { watch - u.pos } else { go };
            look = Vec2::new(yaw_of(ahead) + (t * 0.8).sin() * 0.45, if job && out.act { -0.9 } else { 0.0 });
            out.reload = u.ammo().is_some_and(|a| a * 2 < u.arm().gun.mag);
            out.swap = (u.slot == Slot::Knife).then_some(Swap::To(u.best()));
            u.mind.stuck = if go != Vec3::ZERO && u.vel.length() < 0.8 { u.mind.stuck + 1 } else { 0 };
            if u.mind.stuck > 40 {
                u.mind.stuck = 0;
                u.mind.path.clear();
            }
        }
        let turn = 0.05 + 0.03 * u.mind.skill;
        out.yaw = wrap(u.yaw + wrap(look.x - u.yaw).clamp(-turn, turn));
        out.pitch = u.pitch + (look.y - u.pitch).clamp(-turn, turn);
        let (s, c) = out.yaw.sin_cos();
        out.mv = Vec2::new(go.x * c - go.z * s, -go.x * s - go.z * c);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlaps;

    #[test]
    fn bots_can_reach_every_place_they_are_sent_to() {
        for (k, map) in MAPS.iter().enumerate() {
            let g = Raid::new(k, 1);
            let sent = map.posts.as_flattened().iter().chain(map.routes.into_iter().flatten()).chain(&map.sites);
            for &p in sent.chain(&map.watch) {
                assert!(g.grid.spot(p).is_some(), "{}: {p} is not a place to stand", map.name);
                for start in map.starts {
                    assert!(!g.grid.path(start, p).is_empty(), "{}: no way to {p}", map.name);
                }
            }
        }
    }

    fn quiet(seed: u32) -> Raid {
        // Only the player and one opponent, far apart.
        let mut g = Raid::new(0, seed);
        for i in (1..UNITS).filter(|&i| i != TEAM) {
            g.units[i].hp = 0.0;
        }
        g.units[TEAM].mind.think = u32::MAX;
        g.ready();
        g.step(&Input::default());
        g
    }

    /// Steps in two seconds of moving ahead, and the loudest of them.
    fn steps(slot: Slot, input: Input) -> (usize, f32) {
        let mut g = quiet(2);
        g.units[0].slot = slot;
        g.events.clear();
        for _ in 0..HZ * 2 {
            g.step(&Input { mv: Vec2::Y, ..input });
        }
        let loud = g.events.iter().filter_map(|(_, e)| match e {
            Event::Step { who: 0, loud, .. } => Some(*loud),
            _ => None,
        });
        (loud.clone().count(), loud.fold(0.0, f32::max))
    }

    #[test]
    fn walking_and_the_knife_are_quieter_than_running() {
        let walk = Input { slow: true, ..Input::default() };
        let (run, slow, knife) = (steps(Slot::Side, Input::default()), steps(Slot::Side, walk), steps(Slot::Knife, Input::default()));
        assert!((4..=6).contains(&run.0) && (2..=4).contains(&slow.0), "{run:?} {slow:?}");
        assert!(run.1 == 1.0 && knife.1 < 0.7 && slow.1 < 0.3, "{run:?} {knife:?} {slow:?}");
        // Landing gives a jump away, even out of a walk.
        assert!(steps(Slot::Side, Input { jump: true, ..walk }).1 > 1.0);
    }

    #[test]
    fn money_buys_only_what_it_covers_and_only_before_the_round() {
        let mut g = Raid::new(0, 1);
        assert!(!g.buy(0, Item::Arm(5)));
        assert!(g.buy(0, Item::Arm(1)));
        assert_eq!((g.units[0].held(), g.units[0].money), (1, 100));
        g.units[0].money = 5000;
        assert!(!g.buy(0, Item::Kit), "attackers do not need one");
        g.ready();
        g.step(&Input::default());
        assert_eq!(g.stage, Stage::Live);
        assert!(g.events.iter().any(|(_, e)| matches!(e, Event::Go)));
        assert!(!g.buy(0, Item::Arm(5)));
    }

    #[test]
    fn plant_then_defuse_or_explode() {
        for defuse in [true, false] {
            let mut g = quiet(2);
            g.bomb = Bomb::Carried(0);
            g.units[0].pos = DEPOT.sites[0];
            let act = Input { act: true, ..Input::default() };
            for _ in 0..PLANT {
                g.step(&act);
            }
            assert!(matches!(g.bomb, Bomb::Planted { .. }));
            if defuse {
                // Hand the same job to the other side.
                g.attackers = 1;
                for _ in 0..DEFUSE {
                    g.step(&act);
                }
                assert_eq!(g.last, Some((0, Why::Defused)));
            } else {
                g.units[0].pos = Vec3::new(0.0, 0.0, 30.0);
                for _ in 0..FUSE {
                    g.step(&Input::default());
                }
                assert_eq!(g.last, Some((0, Why::Exploded)));
            }
            assert_eq!(g.score, [1, 0]);
        }
    }

    #[test]
    fn letting_go_starts_the_work_over() {
        let mut g = quiet(3);
        g.bomb = Bomb::Carried(0);
        g.units[0].pos = DEPOT.sites[1];
        for k in 0..PLANT * 2 {
            g.step(&Input { act: k % (PLANT - 1) != 0, ..Input::default() });
        }
        assert_eq!(g.bomb, Bomb::Carried(0));
    }

    #[test]
    fn a_held_trigger_climbs_and_settles_again() {
        let mut g = quiet(4);
        g.units[0].take(5);
        for _ in 0..50 {
            g.step(&Input { fire: true, ..Input::default() });
        }
        let up = g.units[0].recoil.y;
        assert!(up > 0.06, "{up}");
        for _ in 0..40 {
            g.step(&Input::default());
        }
        assert!(g.units[0].recoil.length() < 0.01);
    }

    #[test]
    fn weapons_keep_their_rounds_and_take_a_moment_to_draw() {
        let mut g = quiet(5);
        g.units[0].take(5);
        let fire = Input { fire: true, ..Input::default() };
        let swap = |s| Input { swap: Some(s), ..fire };
        g.step(&fire);
        assert_eq!(g.units[0].ammo(), Some(29));
        let mut held = vec![];
        for s in [Swap::Next, Swap::Next, Swap::Next, Swap::Back, Swap::Last, Swap::To(Slot::Side), Swap::Last] {
            g.step(&swap(s));
            held.push(g.units[0].slot);
        }
        use Slot::*;
        assert_eq!(held, [Side, Knife, Main, Knife, Main, Side, Main]);
        assert_eq!(g.units[0].ammo(), Some(29), "not ready to shoot yet");
        for _ in 0..knife::DRAW {
            g.step(&fire);
        }
        assert_eq!(g.units[0].ammo(), Some(28));
        // Switching away leaves the magazine out.
        g.step(&Input { reload: true, ..Input::default() });
        for _ in 0..3 {
            g.step(&Input { reload: true, ..Input::default() });
        }
        g.step(&Input { swap: Some(Swap::To(Knife)), ..Input::default() });
        for _ in 0..HZ * 4 {
            g.step(&Input::default());
        }
        g.step(&Input { swap: Some(Swap::Last), ..Input::default() });
        assert!(g.units[0].ammo() < Some(30) && g.units[0].reload == 0);
    }

    #[test]
    fn a_knife_kills_from_behind_and_hurts_from_the_front() {
        for (facing, left) in [(0.0, 0.0), (std::f32::consts::PI, 55.0)] {
            let mut g = quiet(6);
            g.units[0].swap(Swap::To(Slot::Knife));
            g.units[0].draw = 0;
            let p = g.units[0].pos;
            (g.units[TEAM].pos, g.units[TEAM].yaw) = (p - Vec3::Z * 3.0, facing);
            g.slash(0);
            assert_eq!(g.units[TEAM].hp, 100.0, "too far away");
            (g.units[TEAM].pos, g.units[TEAM].armor) = (p - Vec3::Z * 1.5, 0.0);
            assert!(g.aimed(0));
            g.slash(0);
            assert_eq!(g.units[TEAM].hp, left);
            assert_eq!(g.units[TEAM].killer, (left == 0.0).then_some((0, KNIFE)));
        }
    }

    #[test]
    fn a_bot_without_rounds_goes_for_the_knife_up_close() {
        let mut g = quiet(8);
        let p = g.units[0].pos;
        let bot = &mut g.units[TEAM];
        (bot.pos, bot.yaw, bot.mind.think) = (p - Vec3::Z * 4.0, std::f32::consts::PI, 0);
        bot.load(0);
        for _ in 0..HZ * 4 {
            g.step(&Input::default());
        }
        assert!(g.units[0].killer.is_some_and(|k| k.1 == KNIFE));
        assert_eq!(g.units[TEAM].slot, Slot::Side, "back to the gun afterwards");
    }

    #[test]
    fn guns_of_the_fallen_can_be_picked_up_with_the_rounds_in_them() {
        let mut g = quiet(9);
        g.units[TEAM].take(5);
        g.units[TEAM].load(11);
        g.units[TEAM].pos = g.units[0].pos + Vec3::X;
        let act = Input { act: true, ..Input::default() };
        // Keep the round going.
        g.units[TEAM + 1].hp = 100.0;
        g.units[TEAM + 1].mind.think = u32::MAX;
        g.hurt(0, TEAM, 1000.0, Vec3::ZERO, Vec3::ZERO);
        assert_eq!(g.drops.len(), 1);
        g.step(&act);
        assert_eq!((g.units[0].held(), g.units[0].ammo(), g.drops.len()), (5, Some(11), 0));
        // A gun from the same slot is left in exchange, once for each press.
        let pos = g.units[0].pos;
        g.drops.push(Drop { pos, gun: Loaded { arm: 6, ammo: 3 } });
        g.step(&act);
        assert_eq!(g.units[0].held(), 5);
        g.step(&Input::default());
        g.step(&act);
        g.step(&act);
        assert_eq!((g.units[0].held(), g.units[0].ammo()), (6, Some(3)));
        assert_eq!(g.drops[0].gun, Loaded { arm: 5, ammo: 11 });
        // Work on the bomb comes first.
        (g.bomb, g.attackers) = (Bomb::Planted { at: pos, left: FUSE }, 1);
        g.step(&Input::default());
        assert!(g.offer(0).is_none() && g.job(0).is_some());
        g.begin_round();
        assert!(g.drops.is_empty());
        assert_eq!(g.units[0].held(), 6);
    }

    #[test]
    fn bots_go_and_get_a_better_gun() {
        let mut g = quiet(10);
        g.units[0].pos = Vec3::new(0.0, 0.0, 31.0);
        let bot = &mut g.units[TEAM];
        bot.mind.think = 0;
        let pos = g.grid.spots[g.grid.near(bot.pos + Vec3::new(5.0, 0.0, 2.0))];
        g.drops.push(Drop { pos, gun: Loaded { arm: 2, ammo: 9 } });
        for _ in 0..HZ * 5 {
            g.step(&Input::default());
        }
        assert_eq!((g.units[TEAM].held(), g.drops.len()), (2, 0));
    }

    #[test]
    fn only_the_dead_lose_their_guns() {
        for dies in [true, false] {
            let mut g = quiet(7);
            g.units[0].take(1);
            g.units[0].take(6);
            if dies {
                g.units[0].hp = 0.0;
            }
            g.begin_round();
            let arms = g.units[0].guns.map(|g| g.map(|g| g.arm));
            assert_eq!(arms, if dies { [None, Some(0)] } else { [Some(6), Some(1)] });
            assert!(g.units[0].swap(Swap::To(Slot::Knife)));
        }
    }

    /// The player is steered like a bot. Prints how rounds end on each map.
    #[test]
    fn matches_finish_and_rounds_end_in_every_way() {
        for (k, map) in MAPS.iter().enumerate() {
            let (mut ends, mut by_attackers, mut rounds, mut ticks) = ([0; 4], 0, 0, 0);
            let (mut sites, mut upstairs, mut slashes, mut stabbed, mut picked) = ([0; 2], 0, 0, 0, 0);
            for seed in 1..=12 {
                let mut g = Raid::new(k, seed);
                while g.stage != Stage::Done {
                    let arms = g.units.iter().map(|u| u.guns).collect::<Vec<_>>();
                    let i = match g.units[0].alive() {
                        true => {
                            let i = g.think(0);
                            Input { act: i.act || g.job(0).is_some(), ..i }
                        }
                        false => Input::default(),
                    };
                    if g.stage == Stage::Buy && g.left == BUY {
                        g.shop_for(0);
                    }
                    g.step(&i);
                    assert!(g.drops.len() <= UNITS);
                    if g.stage == Stage::Live {
                        let swapped = |(u, old): (&Unit, &[Option<Loaded>; 2])| u.guns.map(|g| g.map(|g| g.arm)) != old.map(|g| g.map(|g| g.arm));
                        picked += g.units.iter().zip(&arms).filter(|p| swapped(*p)).count();
                    }
                    for u in g.units.iter().filter(|u| u.alive()) {
                        assert!(!g.solids.iter().any(|s| overlaps(u.pos, s)), "{}", u.pos);
                        upstairs += (map.deck == Some(u.pos.y)) as u32;
                    }
                    for (_, e) in &g.events {
                        match e {
                            Event::RoundOver { .. } => {
                                let (winner, why) = g.last.unwrap();
                                ends[why as usize] += 1;
                                by_attackers += (winner == g.attackers) as u32;
                                rounds += 1;
                            }
                            Event::Slash { .. } => slashes += 1,
                            Event::Frag { victim, .. } => {
                                stabbed += g.units[*victim].killer.is_some_and(|k| k.1 == KNIFE) as u32;
                            }
                            Event::Planted { at } => sites[map.site_at(*at).unwrap()] += 1,
                            _ => {}
                        }
                    }
                    g.events.clear();
                    ticks += 1;
                    assert!(ticks < HZ * 60 * 60 * 6);
                }
            }
            println!(
                "{}: {rounds} rounds, {} s each, attackers win {by_attackers}; exploded/defused/time/all down {ends:?}; \
                 planted at A/B {sites:?}; {slashes} slashes, {stabbed} kills with them, {picked} guns picked up; {} s on the upper floor per round",
                map.name, ticks / HZ / rounds, upstairs / HZ / rounds
            );
            assert!(ends.iter().enumerate().all(|(i, &n)| n > 0 || i == Why::TimeUp as usize), "{ends:?}");
            assert!(sites.iter().all(|&n| n > 0), "{sites:?}");
        }
    }
}
