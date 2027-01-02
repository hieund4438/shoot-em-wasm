//! Draws the desert towns, Dust and Medina. Everything is merged into one mesh per texture, so
//! phones and browsers get only a handful of draw calls.

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;
use sim::{
    dust::{self, Part, Stuff},
    medina,
};

use crate::mesh::{self, Front, Rgb, SIDE, Shape, Skin};

const SAND: [Rgb; 4] = [
    [0.91, 0.78, 0.58],
    [0.86, 0.70, 0.50],
    [0.94, 0.84, 0.66],
    [0.82, 0.63, 0.45],
];
const STONE: Rgb = [0.76, 0.66, 0.52];
const TRIM: Rgb = [0.95, 0.89, 0.77];
const WOOD: Rgb = [0.58, 0.40, 0.22];
const DOOR: Rgb = [0.40, 0.25, 0.14];
const DARK: Rgb = [0.16, 0.12, 0.10];
const SHUTTER: [Rgb; 2] = [[0.22, 0.40, 0.44], [0.44, 0.28, 0.17]];
const METAL: [Rgb; 2] = [[0.24, 0.40, 0.52], [0.56, 0.48, 0.36]];
const DRUM: [Rgb; 2] = [[0.62, 0.22, 0.18], [0.24, 0.42, 0.38]];
const LEAF: Rgb = [0.32, 0.50, 0.24];
const DOME: Rgb = [0.92, 0.85, 0.72];

#[derive(Default)]
struct Dust {
    /// Walls that face out beyond this are behind the edge of the map, where nobody sees them.
    edge: f32,
    stucco: Shape,
    stone: Shape,
    planks: Shape,
}

impl Dust {
    fn building(&mut self, min: Vec3, max: Vec3, tone: usize, seed: usize) {
        self.stucco.cuboid(min, max, SAND[tone]);
        let (w, d) = (max.x - min.x, max.z - min.z);
        // Low rooftop parapet rim for desert kasbah silhouette.
        let rim = 0.55;
        let t = 0.35;
        let y = [max.y, max.y + rim];
        self.stucco.cuboid(Vec3::new(min.x, y[0], min.z), Vec3::new(max.x, y[1], min.z + t), TRIM);
        self.stucco.cuboid(Vec3::new(min.x, y[0], max.z - t), Vec3::new(max.x, y[1], max.z), TRIM);
        self.stucco.cuboid(Vec3::new(min.x, y[0], min.z), Vec3::new(min.x + t, y[1], max.z), TRIM);
        self.stucco.cuboid(Vec3::new(max.x - t, y[0], min.z), Vec3::new(max.x, y[1], max.z), TRIM);

        for (k, (from, along, len)) in [
            (Vec3::new(min.x, 0.0, max.z), Vec3::X, w),
            (Vec3::new(min.x, 0.0, min.z), Vec3::X, w),
            (Vec3::new(max.x, 0.0, min.z), Vec3::Z, d),
            (Vec3::new(min.x, 0.0, min.z), Vec3::Z, d),
        ]
        .into_iter()
        .enumerate()
        {
            let out = [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X][k];
            if (from * out.abs()).abs().max_element() > self.edge {
                continue;
            }
            let f = Front { from: from.with_y(min.y), along, out, len, top: max.y - min.y };
            // Sandstone plinth and upper cornice trim.
            self.stucco.on(&f, len / 2.0, 0.45, [len, 0.9, 0.14], STONE);
            self.stucco.on(&f, len / 2.0, f.top - 0.15, [len, 0.28, 0.20], TRIM);
            // Protruding wooden roof beams below the parapet.
            let beams = (len / 2.2) as usize;
            for b in 0..beams {
                let u = len * (b as f32 + 0.5) / beams as f32;
                let c = f.from + f.along * u + Vec3::Y * (f.top - 0.45) + f.out * 0.22;
                let size = f.along.abs() * 0.16 + Vec3::Y * 0.16 + f.out.abs() * 0.48;
                self.planks.block(c, size, DOOR);
            }
            // High recessed desert windows.
            let cols = (len / 4.2) as usize;
            let shutter = SHUTTER[(seed + k) % SHUTTER.len()];
            for c_idx in 0..cols {
                let u = len * (c_idx as f32 + 0.5) / cols as f32;
                let wy = f.top - 2.1;
                if wy > 3.6 {
                    self.stucco.on(&f, u, wy, [1.1, 1.5, 0.12], TRIM);
                    self.stucco.on(&f, u, wy, [0.82, 1.25, 0.16], DARK);
                    self.stucco.on(&f, u, wy - 0.78, [1.25, 0.14, 0.34], STONE);
                    if (c_idx + seed).is_multiple_of(2) {
                        for side in [-1.0, 1.0] {
                            self.stucco.on(&f, u + side * 0.68, wy, [0.36, 1.3, 0.16], shutter);
                        }
                    }
                }
            }
        }
    }

    fn arch(&mut self, x: [f32; 2], z: [f32; 2], top: f32, along_x: bool) {
        let (run, deep) = if along_x { (z, x) } else { (x, z) };
        let point = |u: f32, y: f32, v: f32| if along_x { Vec3::new(v, y, u) } else { Vec3::new(u, y, v) };
        let (mid, half) = ((run[0] + run[1]) / 2.0, (run[1] - run[0]) / 2.0);
        const STEPS: usize = 12;
        let at = |k: usize| {
            let a = PI * k as f32 / STEPS as f32;
            (mid - a.cos() * half, top - 0.85 * (1.0 - a.sin()))
        };
        for k in 0..STEPS {
            let ((u0, y0), (u1, y1)) = (at(k), at(k + 1));
            let under = [point(u0, y0, deep[0]), point(u1, y1, deep[0]), point(u1, y1, deep[1]), point(u0, y0, deep[1])];
            self.stucco.both(&under, STONE);
            for v in deep {
                self.stucco.both(&[point(u0, y0, v), point(u1, y1, v), point(u1, top, v), point(u0, top, v)], TRIM);
            }
        }
    }

    fn crate_box(&mut self, min: Vec3, max: Vec3) {
        let (c, size) = ((min + max) / 2.0, max - min);
        self.planks.cuboid(min, max, WOOD);
        let frame = WOOD.map(|v| (v * 0.78).min(1.0));
        for y in [min.y + 0.08, max.y - 0.08] {
            self.planks.block(c.with_y(y), Vec3::new(size.x + 0.08, 0.14, size.z + 0.08), frame);
        }
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let post = c + Vec3::new(sx * (size.x / 2.0 - 0.05), 0.0, sz * (size.z / 2.0 - 0.05));
            self.planks.block(post, Vec3::new(0.16, size.y, 0.16), frame);
        }
    }

    fn door_leaf(&mut self, min: Vec3, max: Vec3) {
        let (c, size) = ((min + max) / 2.0, max - min);
        self.planks.cuboid(min, max, DOOR);
        // Iron crossbars across the wooden double doors.
        for frac in [0.22, 0.52, 0.82] {
            let y = min.y + size.y * frac;
            self.stucco.block(c.with_y(y), Vec3::new(size.x + 0.06, 0.12, size.z + 0.06), DARK);
        }
    }

    fn metal_cover(&mut self, min: Vec3, max: Vec3, kind: usize) {
        let (c, size) = ((min + max) / 2.0, max - min);
        let body = METAL[kind % METAL.len()];
        if kind == 0 {
            // Corrugated steel container / dumpster.
            self.stucco.cuboid(min, max, body);
            let trim = body.map(|v| v * 0.75);
            self.stucco.block(c.with_y(max.y - 0.07), Vec3::new(size.x + 0.08, 0.14, size.z + 0.08), trim);
            self.stucco.block(c.with_y(min.y + 0.08), Vec3::new(size.x + 0.08, 0.16, size.z + 0.08), DARK);
        } else {
            // Desert car cover: lower chassis + sloped hood/cabin + dark wheels.
            let chassis_top = min.y + size.y * 0.68;
            self.stucco.cuboid(min + Vec3::Y * 0.22, max.with_y(chassis_top), body);
            let cabin_min = Vec3::new(min.x + size.x * 0.12, chassis_top, min.z + size.z * 0.22);
            let cabin_max = Vec3::new(max.x - size.x * 0.12, max.y, max.z - size.z * 0.26);
            self.stucco.cuboid(cabin_min, cabin_max, body.map(|v| (v * 1.08).min(1.0)));
            // Windshield / side windows tint
            let glass_min = Vec3::new(cabin_min.x - 0.03, chassis_top + 0.08, cabin_min.z + 0.18);
            let glass_max = Vec3::new(cabin_max.x + 0.03, max.y - 0.10, cabin_max.z - 0.18);
            self.stucco.cuboid(glass_min, glass_max, DARK);
            // Four wheels
            for sx in [-1.0, 1.0] {
                for sz in [-1.0, 1.0] {
                    let w = Vec3::new(
                        c.x + sx * (size.x * 0.42),
                        min.y + 0.28,
                        c.z + sz * (size.z * 0.32),
                    );
                    self.stucco.block(w, Vec3::new(0.28, 0.56, 0.56), DARK);
                }
            }
        }
    }

    fn palm(&mut self, min: Vec3, max: Vec3, seed: usize) {
        let (c, size) = ((min + max) / 2.0, max - min);
        let foot = c.with_y(min.y);
        self.stone.cuboid(min, max, STONE);
        self.stone.block(c.with_y(max.y - 0.04), Vec3::new(size.x + 0.12, 0.10, size.z + 0.12), TRIM);
        // Slightly curved segmented palm trunk
        let lean = ((seed % 5) as f32 - 2.0) * 0.12;
        let trunk_top = foot + Vec3::new(lean, size.y + 4.4, -lean * 0.7);
        let segs = 7;
        for k in 0..segs {
            let t0 = k as f32 / segs as f32;
            let t1 = (k + 1) as f32 / segs as f32;
            let p0 = (foot + Vec3::Y * size.y).lerp(trunk_top, t0);
            let p1 = (foot + Vec3::Y * size.y).lerp(trunk_top, t1);
            let r = 0.24 - 0.09 * t0;
            self.planks.turned(p0, 7, &[(r, 0.0), (r * 0.92, p1.y - p0.y)], WOOD);
        }
        // Radiating palm fronds
        let fronds = 8;
        for k in 0..fronds {
            let a = k as f32 / fronds as f32 * TAU + (seed as f32 * 0.4);
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            let side = Vec3::new(-a.sin(), 0.0, a.cos());
            let shade = LEAF.map(|v| (v * (0.88 + 0.18 * (k % 3) as f32 / 2.0)).min(1.0));
            let base = trunk_top;
            let mid = trunk_top + dir * 1.45 + Vec3::Y * 0.55;
            let tip = trunk_top + dir * 2.85 - Vec3::Y * 0.35;
            self.stucco.both(&[base - side * 0.12, base + side * 0.12, mid + side * 0.42, mid - side * 0.42], shade);
            self.stucco.both(&[mid - side * 0.42, mid + side * 0.42, tip], shade);
        }
    }

    fn dome(&mut self, at: [f32; 3], r: f32) {
        let c = Vec3::from(at);
        let profile = [
            (r * 1.05, 0.0),
            (r * 1.05, 0.45),
            (r * 0.95, 0.55),
            (r * 0.86, r * 0.55),
            (r * 0.55, r * 0.95),
            (0.0, r * 1.15),
        ];
        self.stucco.turned(c, 12, &profile, DOME);
        self.stucco.block(c + Vec3::Y * (r * 1.25), Vec3::new(0.14, 0.6, 0.14), TRIM);
    }

    fn part(&mut self, stuff: Stuff, min: Vec3, max: Vec3, seed: usize) {
        let (c, size) = ((min + max) / 2.0, max - min);
        let foot = c.with_y(min.y);
        match stuff {
            Stuff::Sand(tone) if size.y > 5.0 && min.y == 0.0 && size.x.min(size.z) >= 2.0 => {
                self.building(min, max, tone, seed);
            }
            Stuff::Sand(tone) => self.stucco.cuboid(min, max, SAND[tone]),
            Stuff::Stone => {
                self.stone.cuboid(min, max, STONE);
                let edge = Vec3::new(size.x + 0.06, 0.08, size.z + 0.06);
                self.stone.block(c.with_y(max.y - 0.035), edge, TRIM);
            }
            Stuff::Crate => self.crate_box(min, max),
            Stuff::Door => self.door_leaf(min, max),
            Stuff::Metal(kind) => self.metal_cover(min, max, kind),
            Stuff::Barrel => {
                let r = size.x / 2.0;
                let h = size.y;
                let col = DRUM[seed % DRUM.len()];
                self.stucco.turned(foot, 12, &[(r, 0.0), (r, h), (0.0, h)], col);
                for frac in [0.28, 0.68] {
                    let y = h * frac;
                    self.stucco.turned(foot, 12, &[(r * 1.05, y), (r * 1.05, y + 0.07)], DARK);
                }
            }
            Stuff::Palm => self.palm(min, max, seed),
        }
    }
}

fn grain(x: usize, y: usize) -> usize {
    (x * 7 + y * 13 + x * y * 3) % 13
}

fn stucco(x: usize, y: usize) -> u8 {
    let blotch = ((x / 8 + y / 8 * 3) * 5) % 9;
    (234 + (grain(x, y) + blotch) % 18) as u8
}

fn masonry(x: usize, y: usize) -> u8 {
    let (row, shift) = (y / 16, y / 16 % 2 * 16);
    let x = (x + shift) % SIDE;
    if y.is_multiple_of(16) || x.is_multiple_of(32) {
        182
    } else {
        (224 + (row * 5 + x / 32 * 7) % 4 * 5 + grain(x, y) % 8) as u8
    }
}

fn planks(x: usize, y: usize) -> u8 {
    if x.is_multiple_of(16) {
        168
    } else {
        (216 + (x / 16 * 7 + y / 4) % 5 * 5 + grain(x, y) % 9) as u8
    }
}

/// Sun-baked desert sand with subtle sandstone flagstones for the ground plane.
pub fn sand(x: usize, y: usize) -> u8 {
    let (row, shift) = (y / 16, y / 16 % 2 * 11);
    let sx = (x + shift) % SIDE;
    let ripple = ((x + y / 2) % 16) as i32 - 8;
    let base = 232 + (ripple.abs() as usize) / 2 + grain(x, y) % 7;
    if y.is_multiple_of(16) || sx.is_multiple_of(22) {
        (base - 18) as u8
    } else {
        (base + (row * 3 + sx / 22) % 4) as u8
    }
}

/// The parts of a desert town, its arches and its domes, on a map of the given half side.
struct Plan {
    half: f32,
    parts: Vec<Part>,
    arches: &'static [([f32; 2], [f32; 2], f32, bool)],
    domes: &'static [([f32; 3], f32)],
}

fn draw(
    plan: Plan,
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    root: Entity,
) {
    let mut d = Dust { edge: plan.half - 1.0, ..default() };
    for (seed, p) in plan.parts.into_iter().enumerate() {
        d.part(p.stuff, p.solid.min, p.solid.max, seed);
    }
    for &(x, z, top, along_x) in plan.arches {
        d.arch(x, z, top, along_x);
    }
    for &(at, r) in plan.domes {
        d.dome(at, r);
    }

    let skin = |paint: mesh::Paint, metres| Skin { paint, metres, roughness: 0.94, reflectance: 0.16 };
    let parts = [(d.stucco, skin(stucco, 2.4)), (d.stone, skin(masonry, 1.8)), (d.planks, skin(planks, 1.4))];
    mesh::spawn(cmd, meshes, mats, images, root, parts);
}

pub fn setup(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    root: Entity,
) {
    let plan = Plan { half: dust::HALF, parts: dust::parts(), arches: &dust::ARCHES, domes: &dust::DOMES };
    draw(plan, cmd, meshes, mats, images, root);
}

pub fn setup_medina(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    root: Entity,
) {
    let plan = Plan { half: medina::HALF, parts: medina::parts(), arches: &medina::ARCHES, domes: &medina::DOMES };
    draw(plan, cmd, meshes, mats, images, root);
}
