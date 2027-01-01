//! Bevy front end. The page owns input, HUD and sound and reaches the running game through [`with`]
//! and the functions below; the rules live in the `sim` crate.

mod guns;
#[cfg(feature = "probe")]
mod probe;
mod view;
mod view_io;

use std::cell::RefCell;

use sim::{Event, Input, Phase, Sim, Vec3, io, io::Io};

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Loop,
    Arena,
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
    /// -1 left to 1 right.
    pub pan: f32,
    /// Metres away; for `Hurt`, 1 straight ahead to -1 behind instead.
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
    pub level: u32,
    pub dist: f32,
}

pub struct Shared {
    pub mode: Mode,
    pub sim: Sim,
    pub io: Io,
    pub lens: Lens,
    pub input: Input,
    pub paused: bool,
    /// Jump and reload stay pressed until a tick has seen them.
    pub jump: bool,
    pub reload: bool,
    /// What happened since the page last asked.
    pub heard: Vec<Heard>,
}

thread_local! {
    pub static SHARED: RefCell<Shared> = RefCell::new(Shared {
        mode: Mode::Arena,
        sim: Sim::new(0),
        io: Io::new(1, 0, 1),
        lens: Lens::default(),
        input: Input::default(),
        paused: true,
        jump: false,
        reload: false,
        heard: vec![],
    });
}

pub fn with<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    SHARED.with_borrow_mut(f)
}

/// Start rendering into `#game`. `low` drops shadows, bloom and antialiasing.
pub fn start(low: bool) {
    view::run(low);
}

/// Jump to a wave (0-based) with a clean slate.
pub fn start_wave(wave: usize) {
    with(|g| {
        g.mode = Mode::Loop;
        g.sim = Sim::new(wave.min(Sim::wave_count() - 1));
        g.face_forward();
    });
}

/// Enter the arena at a level (from 1) with some EXP already earned.
pub fn start_arena(level: u32, xp: u32, seed: u32) {
    with(|g| {
        g.mode = Mode::Arena;
        g.io = Io::new(level, xp, seed);
        g.face_forward();
    });
}

pub fn retry_wave() {
    with(|g| {
        g.sim.retry_wave();
        g.face_forward();
    });
}

/// Name tags of the bots the player can see.
pub fn tags() -> Vec<Tag> {
    with(|g| {
        let l = g.lens;
        let (sy, cy) = l.yaw.sin_cos();
        let (sp, cp) = l.pitch.sin_cos();
        let mut tags = vec![];
        for (fighter, f) in g.io.who.iter().enumerate().skip(1) {
            let d = f.pos + Vec3::Y * 2.15 - l.pos;
            let right = d.x * cy - d.z * sy;
            let flat = -d.x * sy - d.z * cy;
            let ahead = flat * cp + d.y * sp;
            let up = d.y * cp - flat * sp;
            let dist = d.length();
            if !f.alive() || ahead < 0.5 || dist > 45.0 || !g.io.sees(0, fighter) {
                continue;
            }
            let x = 0.5 + right / (ahead * l.tan_y * l.aspect) * 0.5;
            let y = 0.5 - up / (ahead * l.tan_y) * 0.5;
            if (-0.1..1.1).contains(&x) && (-0.1..1.1).contains(&y) {
                let health = f.hp / io::max_hp(f.level);
                tags.push(Tag { fighter, x, y, health, level: f.level, dist });
            }
        }
        tags
    })
}

impl Shared {
    pub fn tick(&mut self) {
        let input = Input { jump: self.jump, reload: self.reload, ..self.input };
        (self.jump, self.reload) = (false, false);
        if self.mode == Mode::Arena {
            let was_dead = !self.io.who[0].alive();
            self.io.step(&input);
            if was_dead && self.io.who[0].alive() {
                self.face_forward();
            }
            return;
        }
        let before = self.sim.phase;
        self.sim.step(&input);
        if self.sim.phase == Phase::Ready && before != Phase::Ready {
            self.face_forward();
        }
    }

    /// A new body looks at the core until the page has picked up the new angles.
    fn face_forward(&mut self) {
        let yaw = match self.mode {
            Mode::Loop => self.sim.player.yaw,
            Mode::Arena => self.io.who[0].yaw,
        };
        (self.input.yaw, self.input.pitch) = (yaw, 0.0);
    }

    pub fn hear(&mut self, e: &Event) {
        let (eye, yaw) = match self.mode {
            Mode::Loop => (self.sim.player.eye(), self.sim.player.yaw),
            Mode::Arena => (self.io.who[0].eye(), self.io.who[0].yaw),
        };
        let at = match e {
            Event::Shot { from, .. } | Event::Hurt { from } => *from,
            Event::Hit { at, .. }
            | Event::Blocked { at, .. }
            | Event::Kill { at, .. }
            | Event::EnemyShot { at }
            | Event::Latched { at } => *at,
            _ => eye,
        };
        let d = at - eye;
        let toward = d.normalize_or_zero();
        let pan = toward.dot(sim::dir(yaw - std::f32::consts::FRAC_PI_2, 0.0));
        let dist = match e {
            Event::Hurt { .. } => toward.dot(sim::dir(yaw, 0.0)),
            _ => d.length(),
        };
        self.heard.push(Heard { event: e.clone(), pan, dist });
    }
}
