//! Flat-number exports for the plain JavaScript page.

use sim::{Event, Input, Phase, Sim, Vec2, io};
use wasm_bindgen::prelude::*;

use crate::{Mode, with};

#[wasm_bindgen]
pub fn start(low: bool) {
    crate::start(low);
}

#[wasm_bindgen]
pub fn start_wave(wave: usize) {
    crate::start_wave(wave);
}

#[wasm_bindgen]
pub fn start_arena(level: u32, xp: u32, seed: u32) {
    crate::start_arena(level, xp, seed);
}

#[wasm_bindgen]
pub fn retry_wave() {
    crate::retry_wave();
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

#[wasm_bindgen]
pub fn arena_names() -> Vec<String> {
    io::NAMES.iter().map(|s| s.to_string()).collect()
}

#[wasm_bindgen]
pub fn arena_guns() -> Vec<String> {
    io::GUNS.iter().map(|g| g.name.to_string()).collect()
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

/// Name tags: `[fighter, x, y, health 0-1, level, distance]`, x and y from 0 to 1 across the screen.
#[wasm_bindgen]
pub fn arena_tags() -> Vec<f32> {
    crate::tags()
        .iter()
        .flat_map(|t| [t.fighter as f32, t.x, t.y, t.health, t.level as f32, t.dist])
        .collect()
}

/// What happened since the last call, as `[code, flag, pan, distance]` each. `pan` is -1 left to
/// 1 right of the player; the codes are listed next to `onEvent` in index.html.
#[wasm_bindgen]
pub fn events() -> Vec<f32> {
    let heard = with(|g| std::mem::take(&mut g.heard));
    let mut out = vec![];
    for h in heard {
        let (code, flag) = match h.event {
            Event::Shot { ghost, .. } => (0, ghost as u32),
            Event::Hit { ghost, .. } => (1, ghost as u32),
            Event::Blocked { ghost, .. } => (2, ghost as u32),
            Event::Kill { ghost, .. } => (3, ghost as u32),
            Event::EnemyShot { .. } => (4, 0),
            Event::Hurt { .. } => (5, 0),
            Event::Latched { .. } => (6, 0),
            Event::Reload => (7, 0),
            Event::Jump => (8, 0),
            Event::LoopEnd(why) => (9, why as u32),
            Event::LoopStart => (10, 0),
            Event::WaveClear => (11, 0),
            Event::Failed => (12, 0),
            Event::Won => (13, 0),
            Event::LevelUp { level } => (20, level),
            Event::Died { by } => (21, by as u32),
            Event::Spawned => (22, 0),
            Event::Frag { killer, victim, xp } => {
                out.extend([23.0, killer as f32, victim as f32, xp as f32]);
                continue;
            }
            Event::Orb => (24, 0),
        };
        out.extend([code as f32, flag as f32, h.pan, h.dist]);
    }
    out
}
