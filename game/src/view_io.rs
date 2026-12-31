//! Bots and EXP orbs of the arena mode.

use bevy::{light::NotShadowCaster, prelude::*};
use sim::{
    DT,
    io::{FIGHTERS, MAX_ORBS, gun_at},
};

use crate::{
    guns,
    view::{Clock, Kit},
    with,
};

#[derive(Component)]
pub struct Bot(usize);
#[derive(Component)]
pub struct BotLeg(usize, f32);
/// Holds the gun model a bot carries now.
#[derive(Component)]
pub struct BotGun(usize, Option<usize>);
/// Floats over the leader.
#[derive(Component)]
pub struct Crown(usize);
#[derive(Component)]
pub struct OrbView(usize);

pub fn setup(cmd: &mut Commands, kit: &Kit, root: Entity) {
    for i in 1..FIGHTERS {
        let shirt = &kit.shirts[(i - 1) % kit.shirts.len()];
        cmd.spawn((ChildOf(root), Bot(i), Transform::default(), Visibility::Hidden)).with_children(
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
            ChildOf(root),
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
            let f = &g.io.who[b.0];
            // Blink while protected after coming back.
            let shown = f.alive() && (f.safe == 0 || f.safe / 6 % 2 == 0);
            v.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
            t.translation = f.prev.lerp(f.pos, part);
            t.rotation = Quat::from_rotation_y(f.yaw);
            let since = g.io.tick.saturating_sub(f.hit_at) as f32;
            t.scale = Vec3::splat(1.0 + 0.10 * (1.0 - since / 6.0).max(0.0));
        }
        for (l, mut t) in &mut legs {
            let pace = g.io.who[l.0].vel.with_y(0.0).length() / 7.0;
            let swing = (clock.time * 13.0 + l.0 as f32).sin() * 0.8 * pace.min(1.0);
            t.rotation = Quat::from_rotation_x(swing * l.1);
        }
        for (c, mut v) in &mut crowns {
            let top = g.io.rank(c.0) == 1;
            v.set_if_neq(if top { Visibility::Inherited } else { Visibility::Hidden });
        }
    });
}

pub fn guns(mut cmd: Commands, kit: Res<Kit>, mut q: Query<(Entity, &mut BotGun, &mut Transform)>) {
    with(|g| {
        for (id, mut held, mut t) in &mut q {
            let f = &g.io.who[held.0];
            let model = gun_at(f.level);
            if held.1 != Some(model) {
                held.1 = Some(model);
                cmd.entity(id).despawn_related::<Children>();
                guns::build(&mut cmd, &kit, id, model, true);
            }
            t.rotation = Quat::from_rotation_x(f.pitch);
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
