//! Bevy front end. The page (web/index.html) owns input, HUD and sound and talks to this module
//! through the exported functions below; the rules live in the `sim` crate.

mod guns;
mod view;
mod view_io;

use std::cell::RefCell;

use sim::{Event, Input, Phase, Sim, Vec2, Vec3, io, io::Io};
use wasm_bindgen::prelude::*;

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
    pub out: Vec<f32>,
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
        out: vec![],
    });
}

pub fn with<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    SHARED.with_borrow_mut(f)
}

/// Start rendering into `#game`. `low` drops shadows, bloom and antialiasing.
#[wasm_bindgen]
pub fn start(low: bool) {
    view::run(low);
}

/// `keys`: 1 fire, 2 jump, 4 reload, 8 auto fire.
#[wasm_bindgen]
pub fn set_input(right: f32, forward: f32, yaw: f32, pitch: f32, keys: u32) {
    with(|g| {
        g.input = Input {
            mv: Vec2::new(right, forward),
            yaw,
            pitch,
            fire: keys & 1 != 0,
            auto_fire: keys & 8 != 0,
            ..Input::default()
        };
        g.jump |= keys & 2 != 0;
        g.reload |= keys & 4 != 0;
    });
}

#[wasm_bindgen]
pub fn set_paused(paused: bool) {
    with(|g| g.paused = paused);
}

/// Jump to a wave (0-based) with a clean slate.
#[wasm_bindgen]
pub fn start_wave(wave: usize) {
    with(|g| {
        g.mode = Mode::Loop;
        g.sim = Sim::new(wave.min(Sim::wave_count() - 1));
        g.face_forward();
    });
}

/// Enter the arena at a level (from 1) with some EXP already earned.
#[wasm_bindgen]
pub fn start_arena(level: u32, xp: u32, seed: u32) {
    with(|g| {
        g.mode = Mode::Arena;
        g.io = Io::new(level, xp, seed);
        g.face_forward();
    });
}

/// Numbers for the arena HUD, unpacked by `readArena` in index.html. The tail is
/// `[level, score, kills]` for every fighter, the player first.
#[wasm_bindgen]
pub fn arena_state() -> Vec<f32> {
    with(|g| {
        let me = &g.io.who[0];
        let mut v = vec![
            me.level as f32,
            me.xp as f32,
            io::need(me.level) as f32,
            me.hp.max(0.0),
            io::max_hp(me.level),
            me.ammo as f32,
            me.reload as f32 / me.gun().reload as f32,
            io::gun_at(me.level) as f32,
            me.kills as f32,
            me.deaths as f32,
            me.streak as f32,
            me.dead as f32 * sim::DT,
            g.io.killer as f32,
            g.io.rank(0) as f32,
            g.io.aimed(0) as u32 as f32,
            me.yaw,
            me.pitch,
            me.safe as f32 * sim::DT,
        ];
        for f in &g.io.who {
            v.extend([f.level as f32, f.score(), f.kills as f32]);
        }
        v
    })
}

/// Name tags of the bots in view: `[fighter, x, y, health 0-1, level, distance]`, x and y from 0
/// to 1 across the screen.
#[wasm_bindgen]
pub fn arena_tags() -> Vec<f32> {
    with(|g| {
        let l = g.lens;
        let (sy, cy) = l.yaw.sin_cos();
        let (sp, cp) = l.pitch.sin_cos();
        let mut v = vec![];
        for (i, f) in g.io.who.iter().enumerate().skip(1) {
            let d = f.pos + Vec3::Y * 2.15 - l.pos;
            let right = d.x * cy - d.z * sy;
            let flat = -d.x * sy - d.z * cy;
            let ahead = flat * cp + d.y * sp;
            let up = d.y * cp - flat * sp;
            let dist = d.length();
            if !f.alive() || ahead < 0.5 || dist > 45.0 || !g.io.sees(0, i) {
                continue;
            }
            let x = 0.5 + right / (ahead * l.tan_y * l.aspect) * 0.5;
            let y = 0.5 - up / (ahead * l.tan_y) * 0.5;
            if (-0.1..1.1).contains(&x) && (-0.1..1.1).contains(&y) {
                v.extend([i as f32, x, y, f.hp / io::max_hp(f.level), f.level as f32, dist]);
            }
        }
        v
    })
}

#[wasm_bindgen]
pub fn arena_names() -> Vec<String> {
    io::NAMES.iter().map(|s| s.to_string()).collect()
}

#[wasm_bindgen]
pub fn arena_guns() -> Vec<String> {
    io::GUNS.iter().map(|g| g.name.to_string()).collect()
}

#[wasm_bindgen]
pub fn retry_wave() {
    with(|g| {
        g.sim.retry_wave();
        g.face_forward();
    });
}

#[wasm_bindgen]
pub fn end_loop_now() {
    with(|g| g.sim.end_loop_now());
}

/// Numbers for the HUD, in the order `readState` in index.html unpacks them.
#[wasm_bindgen]
pub fn state() -> Vec<f32> {
    with(|g| {
        let s = &g.sim;
        let aim = matches!(s.phase, Phase::Ready | Phase::Playing) && s.aimed().is_some();
        vec![
            s.phase as u32 as f32,
            s.wave as f32,
            Sim::wave_count() as f32,
            s.view_tick() as f32 * sim::DT,
            s.limit as f32 * sim::DT,
            s.player.hp.max(0.0),
            s.player.ammo as f32,
            s.player.reload as f32 / sim::RELOAD as f32,
            s.alive() as f32,
            s.enemies.len() as f32,
            s.ghosts.len() as f32,
            sim::MAX_LOOPS as f32,
            s.player.yaw,
            s.player.pitch,
            aim as u32 as f32,
            s.last_end as u32 as f32,
            s.loops_used.iter().sum::<usize>() as f32,
        ]
    })
}

/// Everything on the minimap as `[kind, x, z, yaw]`: 0 player, 1 recording, 2 drone, 3 crawler,
/// 4 shield bearer, 5 bot, 6 EXP orb.
#[wasm_bindgen]
pub fn blips() -> Vec<f32> {
    with(|g| {
        if g.mode == Mode::Arena {
            let mut v = vec![];
            for o in &g.io.orbs {
                v.extend([6.0, o.pos.x, o.pos.z, 0.0]);
            }
            for f in g.io.who.iter().skip(1).filter(|f| f.alive()) {
                v.extend([5.0, f.pos.x, f.pos.z, f.yaw]);
            }
            let p = &g.io.who[0];
            v.extend([0.0, p.pos.x, p.pos.z, p.yaw]);
            return v;
        }
        let s = &g.sim;
        let t = s.view_tick();
        let mut v = vec![];
        for e in s.enemies.iter().filter(|e| e.visible_at(t)) {
            let p = e.spec.pos(t);
            v.extend([2.0 + e.spec.kind as u32 as f32, p.x, p.z, e.yaw]);
        }
        for f in s.ghosts.iter().filter_map(|g| g.get(t as usize)) {
            v.extend([1.0, f.pos.x, f.pos.z, f.yaw]);
        }
        let p = &s.player;
        v.extend([0.0, p.pos.x, p.pos.z, p.yaw]);
        v
    })
}

/// Walls for the minimap as `[min x, min z, max x, max z, height]`.
#[wasm_bindgen]
pub fn walls() -> Vec<f32> {
    let all = with(|g| match g.mode {
        Mode::Loop => sim::solids(),
        Mode::Arena => io::solids(),
    });
    all.iter().flat_map(|s| [s.min.x, s.min.z, s.max.x, s.max.z, s.max.y]).collect()
}

/// What happened since the last call, as `[code, flag, pan, distance]` each. `pan` is -1 left to
/// 1 right of the player; the codes are listed next to `onEvent` in index.html.
#[wasm_bindgen]
pub fn events() -> Vec<f32> {
    with(|g| std::mem::take(&mut g.out))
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

    pub fn tell_page(&mut self, e: &Event) {
        let (eye, yaw) = match self.mode {
            Mode::Loop => (self.sim.player.eye(), self.sim.player.yaw),
            Mode::Arena => (self.io.who[0].eye(), self.io.who[0].yaw),
        };
        let right = sim::dir(yaw - std::f32::consts::FRAC_PI_2, 0.0);
        let place = |at: &Vec3| {
            let d = *at - eye;
            (d.normalize_or_zero().dot(right), d.length())
        };
        let (code, flag, (pan, dist)) = match e {
            Event::Shot { from, ghost, .. } => (0, *ghost as u32, place(from)),
            Event::Hit { at, ghost } => (1, *ghost as u32, place(at)),
            Event::Blocked { at, ghost } => (2, *ghost as u32, place(at)),
            Event::Kill { at, ghost, .. } => (3, *ghost as u32, place(at)),
            Event::EnemyShot { at } => (4, 0, place(at)),
            Event::Hurt { from } => {
                let d = *from - eye;
                let front = d.normalize_or_zero().dot(sim::dir(yaw, 0.0));
                (5, 0, (place(from).0, front))
            }
            Event::Latched { at } => (6, 0, place(at)),
            Event::Reload => (7, 0, (0.0, 0.0)),
            Event::Jump => (8, 0, (0.0, 0.0)),
            Event::LoopEnd(why) => (9, *why as u32, (0.0, 0.0)),
            Event::LoopStart => (10, 0, (0.0, 0.0)),
            Event::WaveClear => (11, 0, (0.0, 0.0)),
            Event::Failed => (12, 0, (0.0, 0.0)),
            Event::Won => (13, 0, (0.0, 0.0)),
            Event::LevelUp { level } => (20, *level, (0.0, 0.0)),
            Event::Died { by } => (21, *by as u32, (0.0, 0.0)),
            Event::Spawned => (22, 0, (0.0, 0.0)),
            Event::Frag { killer, victim, xp } => (23, *killer as u32, (*victim as f32, *xp as f32)),
            Event::Orb => (24, 0, (0.0, 0.0)),
        };
        self.out.extend([code as f32, flag as f32, pan, dist]);
    }
}
