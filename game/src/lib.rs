//! Bevy front end. The page (web/index.html) owns input, HUD and sound and talks to this module
//! through the exported functions below; the rules live in the `sim` crate.

mod view;

use std::cell::RefCell;

use sim::{Event, Input, Phase, Sim, Vec2, Vec3};
use wasm_bindgen::prelude::*;

pub struct Shared {
    pub sim: Sim,
    pub input: Input,
    pub paused: bool,
    /// Jump and reload stay pressed until a tick has seen them.
    pub jump: bool,
    pub reload: bool,
    pub out: Vec<f32>,
}

thread_local! {
    pub static SHARED: RefCell<Shared> = RefCell::new(Shared {
        sim: Sim::new(0),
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
        g.sim = Sim::new(wave.min(Sim::wave_count() - 1));
        g.face_forward();
    });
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
/// 4 shield bearer.
#[wasm_bindgen]
pub fn blips() -> Vec<f32> {
    with(|g| {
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
    sim::solids().iter().flat_map(|s| [s.min.x, s.min.z, s.max.x, s.max.z, s.max.y]).collect()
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
        let before = self.sim.phase;
        self.sim.step(&input);
        if self.sim.phase == Phase::Ready && before != Phase::Ready {
            self.face_forward();
        }
    }

    /// A new body looks at the core until the page has picked up the new angles.
    fn face_forward(&mut self) {
        (self.input.yaw, self.input.pitch) = (self.sim.player.yaw, 0.0);
    }

    pub fn tell_page(&mut self, e: &Event) {
        let eye = self.sim.player.eye();
        let right = sim::dir(self.sim.player.yaw - std::f32::consts::FRAC_PI_2, 0.0);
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
                let front = d.normalize_or_zero().dot(sim::dir(self.sim.player.yaw, 0.0));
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
        };
        self.out.extend([code as f32, flag as f32, pan, dist]);
    }
}
