//! Builds the hand-made maps. Each map adds its parts to a few [`Shape`]s, one for each texture,
//! and [`spawn`] turns every shape into a single mesh, so that phones get few draw calls.

use std::f32::consts::TAU;

use bevy::{asset::RenderAssetUsages, math::Affine2, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology};

use crate::view::texture;

pub type Rgb = [f32; 3];

/// Brightness of a texture at a place from 0 to 255, by row and column.
pub type Paint = fn(usize, usize) -> u8;

/// Side of every map texture, in pixels.
pub const SIDE: usize = 64;

/// Triangles that share one texture, each corner with its own colour.
#[derive(Default)]
pub struct Shape {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colour: Vec<[f32; 4]>,
    index: Vec<u32>,
}

/// Places on the wall of a building: `along` walks along it, `out` points away from it.
pub struct Front {
    pub from: Vec3,
    pub along: Vec3,
    pub out: Vec3,
    pub len: f32,
    pub top: f32,
}

impl Shape {
    /// A flat polygon, its corners counter-clockwise as seen from the front. The texture lies on
    /// it in metres, upright.
    pub fn face(&mut self, corners: &[Vec3], colour: Rgb) {
        let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or_zero();
        let right = if n.y.abs() > 0.99 { Vec3::X } else { Vec3::Y.cross(n).normalize() };
        let down = right.cross(n);
        let first = self.pos.len() as u32;
        let c = Color::srgb_from_array(colour).to_linear();
        for p in corners {
            self.pos.push((*p).into());
            self.normal.push(n.into());
            self.uv.push([p.dot(right), p.dot(down)]);
            self.colour.push([c.red, c.green, c.blue, 1.0]);
        }
        for k in 2..corners.len() as u32 {
            self.index.extend([first, first + k - 1, first + k]);
        }
    }

    /// A thin sheet that shows from either side.
    pub fn both(&mut self, corners: &[Vec3], colour: Rgb) {
        self.face(corners, colour);
        let back: Vec<Vec3> = corners.iter().rev().copied().collect();
        self.face(&back, colour);
    }

    pub fn cuboid(&mut self, min: Vec3, max: Vec3, colour: Rgb) {
        let p = |x: u8, y: u8, z: u8| {
            let pick = |k: u8, a: f32, b: f32| if k == 1 { b } else { a };
            Vec3::new(pick(x, min.x, max.x), pick(y, min.y, max.y), pick(z, min.z, max.z))
        };
        self.face(&[p(0, 0, 1), p(1, 0, 1), p(1, 1, 1), p(0, 1, 1)], colour);
        self.face(&[p(1, 0, 0), p(0, 0, 0), p(0, 1, 0), p(1, 1, 0)], colour);
        self.face(&[p(1, 0, 1), p(1, 0, 0), p(1, 1, 0), p(1, 1, 1)], colour);
        self.face(&[p(0, 0, 0), p(0, 0, 1), p(0, 1, 1), p(0, 1, 0)], colour);
        self.face(&[p(0, 1, 1), p(1, 1, 1), p(1, 1, 0), p(0, 1, 0)], colour);
        self.face(&[p(0, 0, 0), p(1, 0, 0), p(1, 0, 1), p(0, 0, 1)], colour);
    }

    pub fn block(&mut self, c: Vec3, size: Vec3, colour: Rgb) {
        self.cuboid(c - size / 2.0, c + size / 2.0, colour);
    }

    /// A box on a wall, `u` metres along it with its middle `y` above the ground.
    pub fn on(&mut self, f: &Front, u: f32, y: f32, size: [f32; 3], colour: Rgb) {
        let c = f.from + f.along * u + Vec3::Y * y;
        let size = f.along.abs() * size[0] + Vec3::Y * size[1] + f.out.abs() * size[2];
        self.block(c, size, colour);
    }

    /// A round body around an upright axis, by radius and height from the bottom up.
    pub fn turned(&mut self, c: Vec3, sides: u32, profile: &[(f32, f32)], colour: Rgb) {
        let p = |k: u32, (r, y): (f32, f32)| {
            let a = k as f32 / sides as f32 * TAU;
            c + Vec3::new(a.cos() * r, y, -a.sin() * r)
        };
        for ring in profile.windows(2) {
            for k in 0..sides {
                let quad = [p(k, ring[0]), p(k + 1, ring[0]), p(k + 1, ring[1]), p(k, ring[1])];
                if ring[0].0 < 0.001 {
                    self.face(&quad[1..], colour);
                } else if ring[1].0 < 0.001 {
                    self.face(&quad[..3], colour);
                } else {
                    self.face(&quad, colour);
                }
            }
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normal)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colour)
            .with_inserted_indices(Indices::U32(self.index))
    }
}

/// How one texture of a map looks: its pattern, the metres one copy covers, and how it takes light.
pub struct Skin {
    pub paint: Paint,
    pub metres: f32,
    pub roughness: f32,
    pub reflectance: f32,
}

/// Spawns each shape as one mesh under `root`, with its skin.
pub fn spawn(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    root: Entity,
    parts: impl IntoIterator<Item = (Shape, Skin)>,
) {
    for (shape, skin) in parts {
        cmd.spawn((
            ChildOf(root),
            Mesh3d(meshes.add(shape.mesh())),
            MeshMaterial3d(mats.add(StandardMaterial {
                base_color_texture: Some(images.add(texture(SIDE, skin.paint))),
                uv_transform: Affine2::from_scale(Vec2::splat(1.0 / skin.metres)),
                perceptual_roughness: skin.roughness,
                reflectance: skin.reflectance,
                ..default()
            })),
        ));
    }
}
