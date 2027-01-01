//! Numbers about the running game, and a shortcut, for browser tests, built only with the `probe` feature.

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

/// The player's spread and upward recoil in the arena.
#[wasm_bindgen]
pub fn arena_aim() -> Vec<f32> {
    with(|g| vec![g.io.who[0].spread(), g.io.who[0].recoil.y])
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

/// The bomb mode: stage, round, both scores, both teams left, bomb state (0 carried to 4 exploded),
/// whether the player attacks, its health, money and weapon in hand, the watched fighter and recoil upwards.
#[wasm_bindgen]
pub fn raid_state() -> Vec<f32> {
    use sim::raid::Bomb;
    with(|g| {
        let (r, u) = (&g.raid, &g.raid.units[0]);
        let bomb = match r.bomb {
            Bomb::Carried(_) => 0,
            Bomb::Dropped(_) => 1,
            Bomb::Planted { .. } => 2,
            Bomb::Defused(_) => 3,
            Bomb::Exploded(_) => 4,
        };
        [r.stage as u32, r.round, r.score[0], r.score[1], r.alive(0) as u32, r.alive(1) as u32, bomb,
            r.attacking(0) as u32, u.hp as u32, u.money, u.held() as u32, r.watched() as u32]
        .into_iter()
        .map(|n| n as f32)
        .chain([u.recoil.y])
        .collect()
    })
}

/// Puts the player on site A with the bomb, or next to it once it is planted.
#[wasm_bindgen]
pub fn raid_cheat() {
    use sim::raid::Bomb;
    with(|g| {
        let at = match g.raid.bomb {
            Bomb::Planted { at, .. } => at,
            _ => g.raid.map().sites[0],
        };
        if g.raid.attacking(0) && !matches!(g.raid.bomb, Bomb::Planted { .. }) {
            g.raid.bomb = Bomb::Carried(0);
        }
        g.raid.units[0].pos = at;
    });
}

/// Takes down a whole team at once: 0 for the player's, 1 for the other.
#[wasm_bindgen]
pub fn raid_wipe(side: usize) {
    use sim::raid::TEAM;
    with(|g| {
        for u in &mut g.raid.units[side * TEAM..][..TEAM] {
            u.hp = 0.0;
        }
    });
}

/// Freezes the bomb mode and looks around from the player's eyes at a place.
#[wasm_bindgen]
pub fn raid_visit(x: f32, y: f32, z: f32, yaw: f32, pitch: f32) {
    with(|g| {
        g.paused = true;
        let u = &mut g.raid.units[0];
        u.pos = sim::Vec3::new(x, y, z);
        (u.prev, u.yaw, u.pitch) = (u.pos, yaw, pitch);
    });
}

/// Place and facing of everybody in the bomb mode as `[x, z, yaw]`, then the tick.
#[wasm_bindgen]
pub fn raid_places() -> Vec<f32> {
    with(|g| {
        let places = g.raid.units.iter().flat_map(|u| [u.pos.x, u.pos.z, u.yaw]);
        places.chain([g.raid.tick as f32]).collect()
    })
}

/// Leaves a gun in front of the player, by index in the bomb mode's list of weapons.
#[wasm_bindgen]
pub fn raid_drop(arm: usize, ahead: f32) {
    use sim::raid::{Drop, Loaded};
    with(|g| {
        let pos = g.raid.units[0].pos + sim::dir(g.input.yaw, 0.0) * ahead;
        g.raid.drops.push(Drop { pos, gun: Loaded { arm, ammo: 5 } });
    });
}

/// Puts an opponent in front of the player, this many metres away and with its back turned.
#[wasm_bindgen]
pub fn raid_foe(ahead: f32) {
    use sim::raid::TEAM;
    with(|g| {
        let yaw = g.input.yaw;
        let pos = g.raid.units[0].pos + sim::dir(yaw, 0.0) * ahead;
        let u = &mut g.raid.units[TEAM];
        (u.pos, u.prev, u.yaw) = (pos, pos, yaw);
    });
}
