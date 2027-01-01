//! What a HUD has to show, worked out from the match.

use sim::{
    DT, Slot, io,
    io::Io,
    raid::{self, ARMS, Bomb, HALF_TIME, Raid, SHOP, Stage, Why},
};

/// The player, in any mode.
#[derive(Clone, PartialEq, Default)]
pub struct Me {
    pub hp: u32,
    /// Only the arena shows it.
    pub max_hp: Option<u32>,
    pub low: bool,
    pub armor: u32,
    /// `None` while reloading.
    pub ammo: Option<u32>,
    /// What is carried in each [`Slot`]. Nothing in the time loop, which has only one gun.
    pub arms: [Option<&'static str>; 3],
    pub slot: Slot,
    pub aimed: bool,
    /// How far shots can stray, in tenths of a percent of the screen height.
    pub spread: u32,
}

const KNIFE: &str = ARMS[raid::KNIFE].gun.name;

impl Me {
    pub fn in_arena(io: &Io, tan_y: f32) -> Self {
        let me = &io.who[0];
        let max = io::max_hp(me.level);
        Self {
            hp: me.hp.max(0.0).ceil() as u32,
            max_hp: Some(max as u32),
            low: me.hp / max <= 0.3,
            armor: 0,
            ammo: (me.reload == 0).then_some(me.ammo),
            arms: [Some(me.gun().name), None, Some(KNIFE)],
            slot: if me.knife { Slot::Knife } else { Slot::Main },
            aimed: io.aimed(0),
            spread: on_screen(me.spread(), tan_y),
        }
    }

    /// The large and the small text about the weapon in hand.
    pub fn rounds(&self) -> (String, &'static str) {
        match self.ammo {
            _ if self.slot == Slot::Knife => (String::new(), KNIFE),
            Some(n) => (n.to_string(), "rounds"),
            None => ("–".into(), "reloading"),
        }
    }

    /// Whoever the player watches in the bomb mode.
    pub fn in_raid(r: &Raid, tan_y: f32) -> Self {
        let u = &r.units[r.watched()];
        Self {
            hp: u.hp.ceil() as u32,
            max_hp: None,
            low: u.hp <= 30.0,
            armor: u.armor.ceil() as u32,
            ammo: u.ammo().filter(|_| u.reload == 0),
            arms: Slot::ALL.map(|s| match s {
                Slot::Knife => Some(KNIFE),
                _ => u.gun(s).map(|g| ARMS[g.arm].gun.name),
            }),
            slot: u.slot,
            aimed: r.stage != Stage::Buy && r.aimed(r.watched()),
            spread: on_screen(u.spread(), tan_y),
        }
    }
}

/// An angle around the crosshair in the unit of [`Me::spread`].
pub fn on_screen(angle: f32, tan_y: f32) -> u32 {
    if tan_y > 0.0 { (angle / tan_y * 500.0) as u32 } else { 0 }
}

#[derive(Clone, PartialEq, Default)]
pub struct ArenaView {
    pub level: u32,
    /// Percent of the way to the next level.
    pub xp: f32,
    pub gun: usize,
    pub rank: usize,
    pub kills: u32,
    /// Fighter and level, best first: the best five, or the best four and the player.
    pub board: Vec<(usize, u32)>,
}

/// Lines on the arena's leaderboard.
pub const BOARD: usize = 5;

impl ArenaView {
    pub fn new(io: &Io) -> Self {
        let me = &io.who[0];
        let mut board: Vec<_> = (0..io.who.len()).collect();
        board.sort_by(|&a, &b| io.who[b].score().total_cmp(&io.who[a].score()));
        if !board[..BOARD].contains(&0) {
            board[BOARD - 1] = 0;
        }
        board.truncate(BOARD);
        Self {
            level: me.level,
            xp: if me.level == io::MAX_LEVEL { 100.0 } else { me.xp as f32 / io::need(me.level) as f32 * 100.0 },
            gun: io::gun_at(me.level),
            rank: io.rank(0),
            kills: me.kills,
            board: board.into_iter().map(|i| (i, io.who[i].level)).collect(),
        }
    }
}

/// What the player gets for reaching a level of the arena.
pub fn level_up(level: u32) -> String {
    let gun = |level| io::GUNS[io::gun_at(level)].name;
    if level == io::MAX_LEVEL {
        format!("{}. You reached the top level!", gun(level))
    } else if io::gun_at(level) != io::gun_at(level - 1) {
        format!("New gun: {}", gun(level))
    } else {
        format!("+8 health. {} at level {}", gun(level + 1), level + 1)
    }
}

#[derive(Clone, PartialEq, Default)]
pub struct RaidView {
    /// The player's team first, as in all pairs here.
    pub score: [u32; 2],
    pub alive: [usize; 2],
    pub round: u32,
    pub attacking: bool,
    pub clock: String,
    /// The bomb is ticking or time is running out.
    pub urgent: bool,
    pub bomb: &'static str,
    pub money: u32,
    /// What the player can do here with the bomb, and the share already done.
    pub job: Option<(bool, f32)>,
    /// The gun that the player can pick up here.
    pub offer: Option<&'static str>,
    /// While the shop is open: what can be bought.
    pub shop: Option<[bool; SHOP.len()]>,
    /// On a LAN server: how many people are done shopping, and how many there are.
    pub ready: Option<(u32, u32)>,
}

impl RaidView {
    pub fn new(r: &Raid, ready: Option<(u32, u32)>) -> Self {
        let fuse = match r.bomb {
            Bomb::Planted { left, .. } => Some(left),
            _ => None,
        };
        let secs = (fuse.unwrap_or(r.left) as f32 * DT).ceil() as u32;
        let attacking = r.attacking(0);
        Self {
            score: r.score,
            alive: [r.alive(0), r.alive(1)],
            round: r.round,
            attacking,
            clock: if r.stage == Stage::Over { "–".into() } else { format!("{}:{:02}", secs / 60, secs % 60) },
            urgent: fuse.is_some() || r.stage == Stage::Live && secs <= 10,
            bomb: match r.bomb {
                Bomb::Planted { .. } => "Bomb planted",
                Bomb::Defused(_) => "Bomb defused",
                Bomb::Exploded(_) => "Bomb exploded",
                Bomb::Carried(0) => "You have the bomb",
                Bomb::Dropped(_) if attacking => "Bomb dropped",
                _ if attacking => "Attack",
                _ => "Defend",
            },
            money: r.units[0].money,
            job: r.job(0).map(|all| (attacking, r.units[0].work as f32 / all as f32)),
            offer: r.offer(0).map(|k| ARMS[r.drops[k].gun.arm].gun.name),
            shop: (r.stage == Stage::Buy).then(|| SHOP.map(|item| r.can_buy(0, item))),
            ready,
        }
    }

    pub fn task(&self) -> &'static str {
        if self.attacking {
            "Attack: plant the bomb at A or B, or take everyone down."
        } else {
            "Defend: keep the bomb from going off at A or B."
        }
    }
}

/// How the last round ended.
pub fn round_end(r: &Raid, won: bool) -> String {
    let why = match r.last {
        Some((_, Why::Exploded)) => "The bomb went off.",
        Some((_, Why::Defused)) => "The bomb was defused.",
        Some((_, Why::TimeUp)) => "Time ran out before the bomb was planted.",
        _ if won => "All opponents are down.",
        _ => "Your team is down.",
    };
    if r.round == HALF_TIME { format!("{why} The teams swap sides.") } else { why.into() }
}

/// Shown after somebody got the player: what they used, by index in [`ARMS`].
pub fn weapon(arm: usize) -> &'static str {
    ARMS[arm].gun.name
}

/// What the player's gun sounds like, by index in `sim::io::GUNS`: noise pitch, thump pitch, thump
/// length, loudness.
pub const VOICE: [(f32, f32, f64, f32); io::GUNS.len()] = [
    (2600.0, 230.0, 0.1, 0.4),
    (1500.0, 160.0, 0.18, 0.6),
    (3200.0, 260.0, 0.06, 0.32),
    (3000.0, 240.0, 0.07, 0.34),
    (1100.0, 130.0, 0.26, 0.7),
    (1900.0, 170.0, 0.1, 0.46),
    (2300.0, 200.0, 0.09, 0.42),
    (3100.0, 250.0, 0.06, 0.34),
    (1200.0, 140.0, 0.18, 0.62),
    (1500.0, 150.0, 0.13, 0.55),
    (2200.0, 190.0, 0.08, 0.45),
    (1700.0, 150.0, 0.09, 0.5),
    (2800.0, 180.0, 0.05, 0.36),
];
