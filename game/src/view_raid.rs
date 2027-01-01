//! The bomb, the two sites and the guns on the ground in the bomb mode.

use bevy::{light::NotShadowCaster, prelude::*};
use sim::raid::{self, ARMS, Bomb, SITE, UNITS};

use crate::{
    guns,
    view::Kit,
    with,
};

#[derive(Component)]
pub struct BombView;
/// The bomb's light, which blinks once it is planted.
#[derive(Component)]
pub struct Lamp;

/// A gun on the ground by number, with the model it shows now.
#[derive(Component)]
pub struct DropView(usize, Option<usize>);

/// The names of the sites, as pixels.
pub const LETTERS: [[&str; 5]; 2] = [[" # ", "# #", "###", "# #", "# #"], ["## ", "# #", "## ", "# #", "## "]];

/// Marks the two sites of a map on its floor.
pub fn paint_sites(cmd: &mut Commands, kit: &Kit, root: Entity, sites: &[Vec3; 2]) {
    let mut block = |m: &Handle<StandardMaterial>, at: Vec3, size: Vec3| {
        cmd.spawn((
            ChildOf(root),
            Mesh3d(kit.cube.clone()),
            MeshMaterial3d(m.clone()),
            NotShadowCaster,
            Transform::from_translation(at).with_scale(size),
        ));
    };
    for (site, letter) in sites.iter().copied().zip(LETTERS) {
        for side in [-1.0, 1.0] {
            block(&kit.red, site + Vec3::new(0.0, 0.01, side * SITE), Vec3::new(SITE * 2.0 + 0.2, 0.03, 0.2));
            block(&kit.red, site + Vec3::new(side * SITE, 0.01, 0.0), Vec3::new(0.2, 0.03, SITE * 2.0));
        }
        for (z, row) in letter.iter().enumerate() {
            for (x, _) in row.chars().enumerate().filter(|(_, c)| *c == '#') {
                let at = Vec3::new(x as f32 - 1.0, 0.01, z as f32 - 2.0) * Vec3::new(0.8, 1.0, 0.8);
                block(&kit.red, site + at, Vec3::new(0.8, 0.02, 0.8));
            }
        }
    }
}

pub fn setup(cmd: &mut Commands, kit: &Kit, root: Entity) {
    // Everybody leaves at most one.
    for i in 0..UNITS {
        cmd.spawn((ChildOf(root), DropView(i, None), Transform::default(), Visibility::Hidden));
    }
    cmd.spawn((ChildOf(root), BombView, Transform::default(), Visibility::Hidden)).with_children(|b| {
        let mut part = |m: &Handle<StandardMaterial>, at: [f32; 3], size: [f32; 3]| {
            b.spawn((
                Mesh3d(kit.cube.clone()),
                MeshMaterial3d(m.clone()),
                Transform::from_translation(at.into()).with_scale(size.into()),
            ));
        };
        part(&kit.olive, [0.0, 0.10, 0.0], [0.46, 0.18, 0.30]);
        part(&kit.dark, [0.0, 0.20, 0.0], [0.30, 0.03, 0.22]);
        for x in [-0.14, 0.0, 0.14] {
            part(&kit.red, [x, 0.10, 0.17], [0.10, 0.12, 0.08]);
        }
        b.spawn((
            Lamp,
            Mesh3d(kit.ball.clone()),
            MeshMaterial3d(kit.weak.clone()),
            NotShadowCaster,
            Transform::from_xyz(0.0, 0.26, 0.0),
        ));
    });
}

pub fn drops(
    mut cmd: Commands,
    kit: Res<Kit>,
    mut q: Query<(Entity, &mut DropView, &mut Transform, &mut Visibility)>,
) {
    with(|g| {
        for (id, mut view, mut t, mut v) in &mut q {
            let Some(d) = g.raid.drops.get(view.0) else {
                v.set_if_neq(Visibility::Hidden);
                continue;
            };
            v.set_if_neq(Visibility::Inherited);
            let model = ARMS[d.gun.arm].model;
            if view.1 != Some(model) {
                view.1 = Some(model);
                cmd.entity(id).despawn_related::<Children>();
                guns::build(&mut cmd, &kit, id, model, true);
            }
            // On its side, turned some way that depends on the place.
            *t = Transform::from_translation(d.pos + Vec3::Y * 0.06)
                .with_rotation(Quat::from_euler(EulerRot::YXZ, (d.pos.x + d.pos.z) * 7.0, 0.0, std::f32::consts::FRAC_PI_2))
                .with_scale(Vec3::splat(1.35));
        }
    });
}

pub fn bomb(
    mut bomb: Single<(&mut Transform, &mut Visibility), (With<BombView>, Without<Lamp>)>,
    mut lamp: Single<&mut Transform, With<Lamp>>,
) {
    let (at, left) = with(|g| match g.raid.bomb {
        Bomb::Dropped(at) => (Some(at), None),
        Bomb::Planted { at, left } => (Some(at), Some(left)),
        Bomb::Defused(at) => (Some(at), Some(0)),
        Bomb::Carried(_) | Bomb::Exploded(_) => (None, None),
    });
    bomb.1.set_if_neq(if at.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    if let Some(at) = at {
        bomb.0.translation = at;
    }
    let size = match left {
        Some(left) => {
            // Lights up with each beep.
            let pace = raid::beep_gap(left);
            if left % pace > pace * 2 / 3 { 0.16 } else { 0.0 }
        }
        None => 0.05,
    };
    lamp.scale = Vec3::splat(size);
}
