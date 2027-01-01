//! The bomb and the two sites of the bomb mode.

use bevy::{light::NotShadowCaster, prelude::*};
use sim::raid::{self, Bomb, SITE};

use crate::{
    view::Kit,
    with,
};

#[derive(Component)]
pub struct BombView;
/// The bomb's light, which blinks once it is planted.
#[derive(Component)]
pub struct Lamp;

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
