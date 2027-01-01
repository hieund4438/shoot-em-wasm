//! Numbers about the running game for browser tests, built only with the `probe` feature.

use sim::{Phase, Sim, io};
use wasm_bindgen::prelude::*;

use crate::{Mode, with};

/// The player in the arena. The tail is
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

/// The time loop.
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

/// Who is where, as `[kind, x, z, yaw]`: 0 player, 1 recording, 2 drone, 3 crawler,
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
