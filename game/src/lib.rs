//! Bevy front end. The page or the desktop app around it owns input, HUD and sound and reaches the
//! running game through [`with`] and the functions below; the rules live in the `sim` crate.

pub mod ears;
mod guns;
mod mesh;
#[cfg(feature = "probe")]
mod probe;
pub mod status;
mod view;
mod view_dust;
mod view_io;
pub mod view_raid;
mod view_town;

use std::sync::{LazyLock, Mutex, PoisonError};

use ears::Place;
use sim::{
    Event, Input, Phase, Sim, Slot, Swap, Vec3, io,
    io::Io,
    lan::{Mirror, Snapshot, ToServer},
    raid::{self, Raid, SHOP, Stage},
};

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Loop,
    Arena,
    /// Five against five with a bomb.
    Raid,
}

/// Where the camera was in the last frame, to place name tags.
#[derive(Clone, Copy, Default)]
pub struct Lens {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub tan_y: f32,
    pub aspect: f32,
}

/// An event with its place as the player perceives it.
#[derive(Clone, Debug)]
pub struct Heard {
    pub event: Event,
    pub place: Place,
    /// Where it comes from as an angle on a map, clockwise from ahead.
    pub bearing: f32,
    /// Metres away.
    pub dist: f32,
}

/// Name tag of a bot in view.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tag {
    pub fighter: usize,
    /// 0 to 1 across the screen.
    pub x: f32,
    pub y: f32,
    /// 0 to 1.
    pub health: f32,
    /// 0 where there are no levels.
    pub level: u32,
    pub dist: f32,
}

pub struct Shared {
    pub mode: Mode,
    pub sim: Sim,
    pub io: Io,
    pub raid: Raid,
    pub lens: Lens,
    pub input: Input,
    pub paused: bool,
    /// Jump, reload, a tap on `act` and a change of weapons stay pressed until a tick has seen them.
    pub jump: bool,
    pub reload: bool,
    pub act: bool,
    pub swap: Option<Swap>,
    /// What happened since the page last asked.
    pub heard: Vec<Heard>,
    /// Set while the match in `raid` runs on a LAN server.
    pub lan: Option<Lan>,
}

/// The connection's end inside the game.
#[derive(Default)]
pub struct Lan {
    pub mirror: Mirror,
    /// For the page to send.
    pub out: Vec<ToServer>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(|| {
    Mutex::new(Shared {
        mode: Mode::Arena,
        sim: Sim::new(0),
        io: Io::new(1, 0, 1),
        raid: Raid::new(0, 1),
        lens: Lens::default(),
        input: Input::default(),
        paused: true,
        jump: false,
        reload: false,
        act: false,
        swap: None,
        heard: vec![],
        lan: None,
    })
});

/// Calls must not be nested.
pub fn with<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    f(&mut SHARED.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The game in a window, ready to run. `low` drops shadows, bloom and antialiasing.
pub use view::app;

/// Start rendering into `#game`.
#[cfg(target_arch = "wasm32")]
pub fn start(low: bool) {
    use bevy::prelude::*;
    let window = Window {
        canvas: Some("#game".into()),
        fit_canvas_to_parent: true,
        prevent_default_event_handling: false,
        ..default()
    };
    app(window, low).run();
}

/// Jump to a wave (0-based) with a clean slate.
pub fn start_wave(wave: usize) {
    with(|g| {
        g.mode = Mode::Loop;
        g.lan = None;
        g.sim = Sim::new(wave.min(Sim::wave_count() - 1));
        g.face_forward();
    });
}

/// Enter the arena at a level (from 1) with some EXP already earned.
pub fn start_arena(level: u32, xp: u32, seed: u32) {
    with(|g| {
        g.mode = Mode::Arena;
        g.lan = None;
        g.io = Io::new(level, xp, seed);
        g.face_forward();
    });
}

/// Start a match of `rounds` rounds on one of [`raid::MAPS`].
pub fn start_raid(map: usize, rounds: u32, seed: u32) {
    with(|g| {
        g.mode = Mode::Raid;
        g.lan = None;
        g.raid = Raid::new(map, seed);
        g.raid.rounds = rounds;
        g.face_forward();
    });
}

/// Show the match that runs on a LAN server. True if that is new.
pub fn show_lan(s: Snapshot) -> bool {
    with(|g| {
        let new = g.lan.is_none();
        if new {
            g.mode = Mode::Raid;
            g.raid = Raid::new(0, 0);
            g.raid.events.clear();
        }
        g.lan.get_or_insert_default().mirror.push(s);
        new
    })
}

/// Buy an entry of the bomb mode's shop.
pub fn buy(entry: usize) {
    with(|g| match &mut g.lan {
        Some(lan) => lan.out.push(ToServer::Buy(entry)),
        None => {
            g.raid.buy(0, SHOP[entry]);
        }
    });
}

/// The number key `n`, from 1: buys while the shop is open, and takes a weapon in hand otherwise.
pub fn digit(n: usize) {
    if with(|g| g.mode == Mode::Raid && g.raid.stage == Stage::Buy) {
        if (1..=SHOP.len()).contains(&n) {
            buy(n - 1);
        }
    } else if let Some(&slot) = Slot::ALL.get(n.wrapping_sub(1)) {
        with(|g| g.swap = Some(Swap::To(slot)));
    }
}

/// Done shopping.
pub fn ready() {
    with(|g| match &mut g.lan {
        Some(lan) => lan.out.push(ToServer::Ready),
        None => g.raid.ready(),
    });
}

pub fn retry_wave() {
    with(|g| {
        g.sim.retry_wave();
        g.face_forward();
    });
}

/// Name tags: in the arena the bots the player can see, in the bomb mode all living teammates.
pub fn tags() -> Vec<Tag> {
    with(|g| match g.mode {
        Mode::Loop => vec![],
        Mode::Arena => (1..io::FIGHTERS)
            .filter(|&i| g.io.who[i].alive() && g.io.sees(0, i))
            .filter_map(|i| {
                let f = &g.io.who[i];
                g.lens.tag(i, f.pos, f.hp / io::max_hp(f.level), f.level).filter(|t| t.dist < 45.0)
            })
            .collect(),
        Mode::Raid => (1..raid::TEAM)
            .filter(|&i| g.raid.units[i].alive() && i != g.raid.watched())
            .filter_map(|i| g.lens.tag(i, g.raid.units[i].pos, g.raid.units[i].hp / 100.0, 0))
            .collect(),
    })
}

impl Lens {
    /// Where a sound from `p` comes from: the direction as in [`Place`], the angle on a map and the distance.
    fn place(&self, p: Vec3) -> (Vec3, f32, f32) {
        let d = p - self.pos;
        let (flat, ahead) = (sim::dir(self.yaw, 0.0), sim::dir(self.yaw, self.pitch));
        let right = flat.cross(Vec3::Y);
        let dist = d.length();
        // What is this close is done by the player, whose head may have moved on a little since.
        let at = if dist < 0.7 { Vec3::ZERO } else { Vec3::new(d.dot(right), d.dot(right.cross(ahead)), d.dot(ahead)) / dist };
        (at, d.dot(right).atan2(d.dot(flat)), dist)
    }

    /// The tag over somebody standing at `pos`, if it is on the screen.
    fn tag(&self, fighter: usize, pos: Vec3, health: f32, level: u32) -> Option<Tag> {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let d = pos + Vec3::Y * 2.15 - self.pos;
        let right = d.x * cy - d.z * sy;
        let flat = -d.x * sy - d.z * cy;
        let ahead = flat * cp + d.y * sp;
        let up = d.y * cp - flat * sp;
        let x = 0.5 + right / (ahead * self.tan_y * self.aspect) * 0.5;
        let y = 0.5 - up / (ahead * self.tan_y) * 0.5;
        let shown = ahead > 0.5 && (-0.1..1.1).contains(&x) && (-0.1..1.1).contains(&y);
        shown.then(|| Tag { fighter, x, y, health, level, dist: d.length() })
    }
}

impl Shared {
    /// What the player does now, and what they asked for since the last time.
    pub fn take_input(&mut self) -> Input {
        use std::mem::take;
        Input {
            jump: take(&mut self.jump),
            reload: take(&mut self.reload),
            act: take(&mut self.act) || self.input.act,
            swap: self.swap.take(),
            ..self.input
        }
    }

    pub fn tick(&mut self) {
        let input = self.take_input();
        if self.mode == Mode::Arena {
            let was_dead = !self.io.who[0].alive();
            self.io.step(&input);
            if was_dead && self.io.who[0].alive() {
                self.face_forward();
            }
            return;
        }
        if let Some(lan) = &mut self.lan {
            // The server applies the input, so keep the presses for the page to send.
            (self.jump, self.reload, self.act, self.swap) = (input.jump, input.reload, input.act, input.swap);
            if let Some(yaw) = lan.mirror.tick(&mut self.raid) {
                (self.input.yaw, self.input.pitch) = (yaw, 0.0);
            }
            return;
        }
        if self.mode == Mode::Raid {
            let round = self.raid.round;
            self.raid.step(&input);
            if self.raid.round != round {
                self.face_forward();
            }
            return;
        }
        let before = self.sim.phase;
        self.sim.step(&input);
        if self.sim.phase == Phase::Ready && before != Phase::Ready {
            // Keys still held from the last loop must not start this one before the page lets go of them.
            (self.input.mv, self.input.fire) = (sim::Vec2::ZERO, false);
            self.face_forward();
        }
    }

    /// A new body looks at the core until the page has picked up the new angles.
    fn face_forward(&mut self) {
        let yaw = match self.mode {
            Mode::Loop => self.sim.player.yaw,
            Mode::Arena => self.io.who[0].yaw,
            Mode::Raid => self.raid.units[0].yaw,
        };
        (self.input.yaw, self.input.pitch) = (yaw, 0.0);
    }

    /// The fighter through whose eyes the player sees.
    fn watched(&self) -> usize {
        if self.mode == Mode::Raid { self.raid.watched() } else { 0 }
    }

    pub fn hear(&mut self, e: &Event) {
        let at = match e {
            Event::Shot { from, .. } | Event::Hurt { from } => *from,
            Event::Slash { at, .. }
            | Event::Hit { at, .. }
            | Event::Blocked { at, .. }
            | Event::Kill { at, .. }
            | Event::EnemyShot { at }
            | Event::Latched { at }
            | Event::Beep { at }
            | Event::Exploded { at } => *at,
            Event::Step { who, at, .. } if *who != self.watched() => *at,
            _ => self.lens.pos,
        };
        // A shotgun sends one event per pellet, but makes one sound.
        let again = |h: &Heard| matches!((&h.event, e), (Event::Shot { from: a, .. }, Event::Shot { from: b, .. }) if a == b);
        if self.heard.iter().any(again) {
            return;
        }
        let (toward, bearing, dist) = self.lens.place(at);
        let solids = match self.mode {
            Mode::Loop => &self.sim.solids,
            Mode::Arena => &self.io.solids,
            Mode::Raid => &self.raid.solids,
        };
        let wall = if toward == Vec3::ZERO { 0.0 } else { sim::muffled(solids, self.lens.pos, at) };
        self.heard.push(Heard { event: e.clone(), place: Place { toward, wall }, bearing, dist });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_seen_from_the_head() {
        let close = |a: Vec3, b: Vec3| assert!(a.distance(b) < 1e-4, "{a} {b}");
        let pos = Vec3::new(3.0, 1.6, -2.0);
        // Looks along -x.
        let lens = Lens { pos, yaw: std::f32::consts::FRAC_PI_2, ..Lens::default() };
        for (to, at, bearing) in [(-Vec3::X, Vec3::Z, 0.0), (-Vec3::Z, Vec3::X, 90.0), (Vec3::Z, -Vec3::X, -90.0), (Vec3::Y, Vec3::Y, 0.0)] {
            let heard = lens.place(pos + to * 5.0);
            close(heard.0, at);
            assert!((heard.1.to_degrees() - bearing).abs() < 0.01 && (heard.2 - 5.0).abs() < 1e-4);
        }
        close(lens.place(pos + Vec3::X * 5.0).0, -Vec3::Z);
        // Looking down puts what is ahead above, but on a map it stays ahead.
        let heard = Lens { pitch: -1.0, ..lens }.place(pos - Vec3::X * 5.0);
        close(heard.0, Vec3::new(0.0, 1f32.sin(), 1f32.cos()));
        assert!(heard.1.abs() < 1e-4);
        assert_eq!(lens.place(pos + Vec3::X * 0.1).0, Vec3::ZERO);
    }
}
