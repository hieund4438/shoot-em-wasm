//! Bots, in the arena and the bomb mode, and the arena's EXP orbs.

use std::f32::consts::PI;

use bevy::{light::NotShadowCaster, prelude::*};
use sim::{
    DT, Vec3 as Point,
    io::{FIGHTERS, MAX_ORBS, gun_at},
    knife,
    raid::{Bomb, TEAM, UNITS},
};

use crate::{
    Mode, Shared, guns,
    view::{Clock, Kit},
    with,
};

/// A bot by number. There is one set for each mode, and only the current mode's is moved.
#[derive(Component)]
pub struct Bot(Mode, usize);
#[derive(Component)]
pub struct BotLeg(usize, f32);
/// Holds the gun model a bot carries now.
#[derive(Component)]
pub struct BotGun(usize, Option<usize>);
/// Floats over the leader, or over a teammate with the bomb.
#[derive(Component)]
pub struct Crown(usize);
#[derive(Component)]
pub struct OrbView(usize);

/// What there is to draw about a bot.
struct Look {
    prev: Point,
    pos: Point,
    vel: Point,
    yaw: f32,
    pitch: f32,
    shown: bool,
    /// Ticks since it was last hit.
    hit: u32,
    gun: usize,
    /// How far into a slash, from 1 to 0.
    swing: f32,
    crown: bool,
}

fn look(g: &Shared, i: usize) -> Option<Look> {
    if g.mode == Mode::Raid {
        let r = &g.raid;
        let u = r.units.get(i)?;
        return Some(Look {
            prev: u.prev,
            pos: u.pos,
            vel: u.vel,
            yaw: u.yaw,
            pitch: u.pitch,
            shown: u.alive() && i != r.watched(),
            hit: r.tick.saturating_sub(u.hit_at),
            gun: u.arm().model,
            swing: u.swing(),
            crown: r.bomb == Bomb::Carried(i) && i < TEAM,
        });
    }
    let f = g.io.who.get(i)?;
    Some(Look {
        prev: f.prev,
        pos: f.pos,
        vel: f.vel,
        yaw: f.yaw,
        pitch: f.pitch,
        // Blink while protected after coming back.
        shown: f.alive() && (f.safe == 0 || f.safe / 6 % 2 == 0),
        hit: g.io.tick.saturating_sub(f.hit_at),
        gun: if f.knife { knife::MODEL } else { gun_at(f.level) },
        swing: f.swing(),
        crown: g.io.rank(i) == 1,
    })
}

pub fn setup(cmd: &mut Commands, kit: &Kit, arena: Entity, raid: Entity) {
    let arena_bots = (1..FIGHTERS).map(|i| (Mode::Arena, arena, i, (i - 1) % kit.shirts.len()));
    // Blue for the player's team and red for the other one.
    let raid_bots = (1..UNITS).map(|i| (Mode::Raid, raid, i, if i < TEAM { 1 } else { 0 }));
    for (mode, root, i, shirt) in arena_bots.chain(raid_bots) {
        let shirt = &kit.shirts[shirt];
        cmd.spawn((ChildOf(root), Bot(mode, i), Transform::default(), Visibility::Hidden)).with_children(
            |b| {
                let mut part = |mesh: &Handle<Mesh>, m: &Handle<StandardMaterial>, p: [f32; 3], s: [f32; 3]| {
                    b.spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(m.clone()),
                        Transform::from_translation(p.into()).with_scale(s.into()),
                    ));
                };
                part(&kit.pill, shirt, [0.0, 1.14, 0.0], [0.54, 0.36, 0.38]);
                part(&kit.cube, &kit.dark, [0.0, 1.16, 0.20], [0.34, 0.40, 0.16]);
                part(&kit.ball, &kit.cream, [0.0, 1.64, 0.0], [0.19, 0.21, 0.20]);
                part(&kit.ball, shirt, [0.0, 1.71, 0.02], [0.215, 0.17, 0.22]);
                part(&kit.cube, &kit.dark, [0.0, 1.63, -0.15], [0.27, 0.075, 0.11]);
                // arms reaching for the gun
                for x in [-1.0, 1.0] {
                    b.spawn((
                        Mesh3d(kit.pill.clone()),
                        MeshMaterial3d(shirt.clone()),
                        Transform::from_xyz(0.22 * x + 0.05, 1.22, -0.2)
                            .with_rotation(Quat::from_euler(EulerRot::YXZ, 0.45 * x, 1.45, 0.0))
                            .with_scale(Vec3::new(0.13, 0.24, 0.13)),
                    ));
                }
                b.spawn((
                    BotGun(i, None),
                    Transform::from_xyz(0.12, 1.24, -0.42).with_scale(Vec3::splat(1.35)),
                    Visibility::default(),
                ));
                for side in [-1.0, 1.0] {
                    b.spawn((
                        BotLeg(i, side),
                        Transform::from_xyz(0.12 * side, 0.85, 0.0),
                        Visibility::default(),
                    ))
                    .with_child((
                        Mesh3d(kit.pill.clone()),
                        MeshMaterial3d(kit.dark.clone()),
                        Transform::from_xyz(0.0, -0.42, 0.0).with_scale(Vec3::new(0.19, 0.42, 0.20)),
                    ));
                }
                b.spawn((
                    Crown(i),
                    Mesh3d(kit.ring.clone()),
                    MeshMaterial3d(kit.weak.clone()),
                    NotShadowCaster,
                    Transform::from_xyz(0.0, 2.02, 0.0).with_scale(Vec3::splat(0.24)),
                    Visibility::Hidden,
                ));
            },
        );
    }
    for i in 0..MAX_ORBS {
        cmd.spawn((
            ChildOf(arena),
            OrbView(i),
            Mesh3d(kit.orb.clone()),
            MeshMaterial3d(kit.teal.clone()),
            NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

pub fn bots(
    clock: Res<Clock>,
    mut bots: Query<(&Bot, &mut Transform, &mut Visibility), (Without<BotLeg>, Without<Crown>)>,
    mut legs: Query<(&BotLeg, &mut Transform), Without<Crown>>,
    mut crowns: Query<(&Crown, &mut Visibility)>,
) {
    with(|g| {
        let part = clock.acc / DT;
        for (b, mut t, mut v) in &mut bots {
            let Some(f) = look(g, b.1).filter(|_| b.0 == g.mode) else { continue };
            v.set_if_neq(if f.shown { Visibility::Inherited } else { Visibility::Hidden });
            t.translation = f.prev.lerp(f.pos, part);
            t.rotation = Quat::from_rotation_y(f.yaw);
            t.scale = Vec3::splat(1.0 + 0.10 * (1.0 - f.hit as f32 / 6.0).max(0.0));
        }
        for (l, mut t) in &mut legs {
            let Some(f) = look(g, l.0) else { continue };
            let pace = f.vel.with_y(0.0).length() / 7.0;
            let swing = (clock.time * 13.0 + l.0 as f32).sin() * 0.8 * pace.min(1.0);
            t.rotation = Quat::from_rotation_x(swing * l.1);
        }
        for (c, mut v) in &mut crowns {
            let on = look(g, c.0).is_some_and(|f| f.crown);
            v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        }
    });
}

pub fn guns(mut cmd: Commands, kit: Res<Kit>, mut q: Query<(Entity, &mut BotGun, &mut Transform)>) {
    with(|g| {
        for (id, mut held, mut t) in &mut q {
            let Some(f) = look(g, held.0) else { continue };
            if held.1 != Some(f.gun) {
                held.1 = Some(f.gun);
                cmd.entity(id).despawn_related::<Children>();
                guns::build(&mut cmd, &kit, id, f.gun, true);
            }
            t.rotation = Quat::from_euler(EulerRot::YXZ, (f.swing * PI).sin() * 1.2, f.pitch, 0.0);
        }
    });
}

pub fn orbs(clock: Res<Clock>, mut q: Query<(&OrbView, &mut Transform, &mut Visibility)>) {
    with(|g| {
        for (o, mut t, mut v) in &mut q {
            let Some(orb) = g.io.orbs.get(o.0) else {
                v.set_if_neq(Visibility::Hidden);
                continue;
            };
            v.set_if_neq(Visibility::Inherited);
            let a = clock.time * 2.0 + orb.pos.x + orb.pos.z;
            t.translation = orb.pos + Vec3::Y * (0.55 + a.sin() * 0.12);
            t.rotation = Quat::from_rotation_y(a);
            t.scale = Vec3::splat(if orb.xp > 10 { 0.26 } else { 0.18 });
        }
    });
}
