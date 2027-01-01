//! Draws the town. Everything is merged into one mesh per texture, so that phones get few draw calls.

use std::f32::consts::{PI, TAU};

use bevy::{asset::RenderAssetUsages, math::Affine2, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology};
use sim::town::{self, CEILING, DECK, HOME, HOME_WALLS, Stuff};

type Rgb = [f32; 3];

const WALLS: [Rgb; 6] =
    [[0.93, 0.74, 0.46], [0.88, 0.56, 0.42], [0.95, 0.85, 0.66], [0.83, 0.47, 0.36], [0.90, 0.68, 0.54], [0.86, 0.79, 0.69]];
const SHUTTERS: [Rgb; 3] = [[0.22, 0.38, 0.28], [0.30, 0.42, 0.50], [0.42, 0.24, 0.15]];
const AWNINGS: [Rgb; 3] = [[0.78, 0.17, 0.16], [0.16, 0.44, 0.33], [0.88, 0.58, 0.14]];
const FRUIT: [Rgb; 5] = [[0.90, 0.45, 0.08], [0.80, 0.12, 0.10], [0.45, 0.58, 0.16], [0.93, 0.76, 0.18], [0.42, 0.16, 0.32]];
const STONE: Rgb = [0.77, 0.69, 0.58];
const TRIM: Rgb = [0.94, 0.89, 0.79];
const WOOD: Rgb = [0.50, 0.31, 0.18];
const DARK: Rgb = [0.16, 0.12, 0.12];
const TILE: Rgb = [0.80, 0.40, 0.24];
const LEAF: Rgb = [0.42, 0.48, 0.28];
const POT: Rgb = [0.74, 0.40, 0.26];
const WATER: Rgb = [0.30, 0.56, 0.62];

#[derive(Default)]
struct Shape {
    pos: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    colour: Vec<[f32; 4]>,
    index: Vec<u32>,
}

impl Shape {
    /// A flat polygon, its corners counter-clockwise as seen from the front. The texture lies on
    /// it in metres, upright.
    fn face(&mut self, corners: &[Vec3], colour: Rgb) {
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

    fn cuboid(&mut self, min: Vec3, max: Vec3, colour: Rgb) {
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

    fn block(&mut self, c: Vec3, size: Vec3, colour: Rgb) {
        self.cuboid(c - size / 2.0, c + size / 2.0, colour);
    }

    /// A round body around an upright axis, by radius and height from the bottom up.
    fn turned(&mut self, c: Vec3, sides: u32, profile: &[(f32, f32)], colour: Rgb) {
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

/// One shape for each texture.
#[derive(Default)]
struct Town {
    /// Plaster, wood, leaves and whatever else is nearly plain.
    plain: Shape,
    /// Rough blocks.
    stone: Shape,
    /// Roof tiles.
    tiles: Shape,
}

/// Places on the wall of a house: `at` walks along it, `out` points away from it.
struct Front {
    from: Vec3,
    along: Vec3,
    out: Vec3,
    len: f32,
    top: f32,
}

impl Town {
    /// A box on a wall, `u` metres along it with its middle `y` above the ground.
    fn on(&mut self, f: &Front, u: f32, y: f32, size: [f32; 3], colour: Rgb) {
        let c = f.from + f.along * u + Vec3::Y * y;
        let size = f.along.abs() * size[0] + Vec3::Y * size[1] + f.out.abs() * size[2];
        self.plain.block(c, size, colour);
    }

    fn window(&mut self, f: &Front, u: f32, y: f32, shutter: Rgb) {
        self.on(f, u, y, [1.0, 1.5, 0.10], TRIM);
        self.on(f, u, y, [0.8, 1.3, 0.14], DARK);
        for side in [-1.0, 1.0] {
            self.on(f, u + side * 0.72, y, [0.46, 1.4, 0.16], shutter);
        }
        self.on(f, u, y - 0.82, [1.2, 0.12, 0.36], STONE);
    }

    fn house_front(&mut self, f: &Front, seed: usize) {
        let shutter = SHUTTERS[seed % SHUTTERS.len()];
        // A stone foot and a ledge under the roof.
        self.on(f, f.len / 2.0, 0.3, [f.len, 0.6, 0.12], STONE);
        self.on(f, f.len / 2.0, f.top - 0.15, [f.len, 0.3, 0.16], TRIM);
        let columns = (f.len / 3.2) as usize;
        for k in 0..columns {
            let u = f.len * (k as f32 + 0.5) / columns as f32;
            let door = columns > 1 && k == seed % columns;
            if door {
                self.on(f, u, 1.2, [1.5, 2.4, 0.14], STONE);
                self.on(f, u, 1.1, [1.15, 2.2, 0.20], shutter);
            } else {
                self.window(f, u, 1.9, shutter);
            }
            if f.top > 5.4 {
                self.window(f, u, 4.3, shutter);
                // Flowers on some of the sills.
                if (k * 7 + seed * 3).is_multiple_of(4) {
                    self.on(f, u, 3.62, [1.0, 0.2, 0.46], POT);
                    self.on(f, u, 3.80, [1.05, 0.24, 0.40], FRUIT[(k + seed) % 2]);
                }
            }
        }
    }

    fn house(&mut self, min: Vec3, max: Vec3, colour: usize, seed: usize) {
        self.plain.cuboid(min, max, WALLS[colour]);
        let (w, d) = (max.x - min.x, max.z - min.z);
        let tower = max.y - min.y > 12.0;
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
            // Nobody gets behind the outermost houses.
            if (from * out.abs()).abs().max_element() > 35.0 {
                continue;
            }
            let f = Front { from: from.with_y(min.y), along, out, len, top: max.y - min.y };
            if tower {
                for y in [4.0, 7.0] {
                    self.on(&f, len / 2.0, y, [0.5, 1.2, 0.1], DARK);
                }
                for y in [2.8, 8.6, f.top - 0.1] {
                    self.on(&f, len / 2.0, y, [len + 0.3, 0.25, 0.3], TRIM);
                }
                self.on(&f, len / 2.0, 10.6, [1.9, 2.7, 0.1], DARK);
                self.on(&f, len / 2.0, 9.4, [2.3, 0.3, 0.3], TRIM);
            } else if colour == 5 {
                // The chapel stands on the deck: a door with a window above.
                for (y, size, colour) in [
                    (1.4, [2.0, 2.8, 0.14], TRIM),
                    (1.25, [1.5, 2.5, 0.2], SHUTTERS[2]),
                    (3.9, [1.1, 1.1, 0.14], TRIM),
                    (3.9, [0.8, 0.8, 0.2], [0.25, 0.35, 0.50]),
                ] {
                    self.on(&f, len / 2.0, DECK + y, size, colour);
                }
            } else {
                self.house_front(&f, seed + k);
            }
        }
    }

    /// A roof that slopes to all four sides, with its ridge along the longer one.
    fn roof(&mut self, r: &town::Roof) {
        let over = 0.45;
        let (x0, x1, z0, z1) = (r.x[0] - over, r.x[1] + over, r.z[0] - over, r.z[1] + over);
        let (w, d, y) = (x1 - x0, z1 - z0, r.y);
        let pointed = w == d && w < 6.0;
        let rise = w.min(d) * if pointed { 0.6 } else { 0.24 };
        let mid = Vec3::new((x0 + x1) / 2.0, y + rise, (z0 + z1) / 2.0);
        let ridge = Vec3::new((w - d).max(0.0), 0.0, (d - w).max(0.0)) / 2.0;
        let (a, b) = (mid - ridge, mid + ridge);
        let c = [Vec3::new(x0, y, z1), Vec3::new(x1, y, z1), Vec3::new(x1, y, z0), Vec3::new(x0, y, z0)];
        if w > d {
            self.tiles.face(&[c[0], c[1], b, a], TILE);
            self.tiles.face(&[c[1], c[2], b], TILE);
            self.tiles.face(&[c[2], c[3], a, b], TILE);
            self.tiles.face(&[c[3], c[0], a], TILE);
        } else {
            self.tiles.face(&[c[0], c[1], b], TILE);
            self.tiles.face(&[c[1], c[2], a, b], TILE);
            self.tiles.face(&[c[2], c[3], a], TILE);
            self.tiles.face(&[c[3], c[0], b, a], TILE);
        }
        // the edge, closed from below
        self.plain.cuboid(Vec3::new(x0, y - 0.14, z0), Vec3::new(x1, y, z1), WOOD);
    }

    /// Fills the top corners of an opening, so that it ends in an arch.
    fn arch(&mut self, x: [f32; 2], z: [f32; 2], top: f32, along_x: bool) {
        let (run, deep) = if along_x { (z, x) } else { (x, z) };
        let point = |u: f32, y: f32, v: f32| if along_x { Vec3::new(v, y, u) } else { Vec3::new(u, y, v) };
        let (mid, half) = ((run[0] + run[1]) / 2.0, (run[1] - run[0]) / 2.0);
        const STEPS: usize = 12;
        let at = |k: usize| {
            let a = PI * k as f32 / STEPS as f32;
            (mid - a.cos() * half, top - 0.8 * (1.0 - a.sin()))
        };
        for k in 0..STEPS {
            let ((u0, y0), (u1, y1)) = (at(k), at(k + 1));
            let under = [point(u0, y0, deep[0]), point(u1, y1, deep[0]), point(u1, y1, deep[1]), point(u0, y0, deep[1])];
            self.both(&under, STONE);
            for v in deep {
                self.both(&[point(u0, y0, v), point(u1, y1, v), point(u1, top, v), point(u0, top, v)], STONE);
            }
        }
    }

    /// Pale frames around the openings of a wall.
    fn frames(&mut self, x: [f32; 2], z: [f32; 2], openings: &[[f32; 4]]) {
        let along_x = x[1] - x[0] > z[1] - z[0];
        let (from, along, deep) = if along_x { (z, Vec3::X, Vec3::Z) } else { (x, Vec3::Z, Vec3::X) };
        let (mid, thick) = ((from[0] + from[1]) / 2.0, from[1] - from[0] + 0.1);
        for &[a, b, sill, head] in openings {
            let mut bar = |u: f32, y: f32, w: f32, h: f32| {
                self.plain.block(along * u + deep * mid + Vec3::Y * y, along * w + deep * thick + Vec3::Y * h, TRIM);
            };
            let (u, y, w, h) = ((a + b) / 2.0, (sill + head) / 2.0, b - a, head - sill);
            bar(a - 0.06, y, 0.16, h);
            bar(b + 0.06, y, 0.16, h);
            bar(u, head + 0.07, w + 0.28, 0.18);
            if sill > 0.0 {
                bar(u, sill - 0.05, w + 0.28, 0.14);
            }
        }
    }

    /// A thin sheet that shows from either side.
    fn both(&mut self, corners: &[Vec3], colour: Rgb) {
        self.plain.face(corners, colour);
        let back: Vec<Vec3> = corners.iter().rev().copied().collect();
        self.plain.face(&back, colour);
    }

    fn stall(&mut self, min: Vec3, max: Vec3, colour: Rgb, seed: usize) {
        let (c, size) = ((min + max) / 2.0, max - min);
        self.plain.cuboid(min, max.with_y(max.y - 0.12), WOOD);
        self.plain.block(c.with_y(max.y - 0.06), Vec3::new(size.x + 0.16, 0.12, size.z + 0.16), TRIM);
        let long_x = size.x > size.z;
        let (long, across) = if long_x { (Vec3::X, Vec3::Z) } else { (Vec3::Z, Vec3::X) };
        let (l, w) = (size.dot(long) / 2.0, size.dot(across) / 2.0);
        // heaps of fruit
        for k in 0..4 {
            let heap = c.with_y(max.y) + long * (l * (k as f32 - 1.5) * 0.48);
            self.plain.block(heap + Vec3::Y * 0.05, Vec3::new(0.62, 0.10, 0.62), WOOD);
            self.plain.turned(heap, 7, &[(0.30, 0.08), (0.22, 0.22), (0.0, 0.30)], FRUIT[(k + seed) % FRUIT.len()]);
        }
        // posts and a striped awning
        let low = c.with_y(2.25);
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let foot = c + long * (a * (l + 0.1)) + across * (b * (w + 0.35));
            self.plain.cuboid(Vec3::new(foot.x - 0.04, 0.0, foot.z - 0.04), Vec3::new(foot.x + 0.04, 2.3, foot.z + 0.04), WOOD);
        }
        let (reach, n) = (l + 0.3, 8);
        for k in 0..n {
            let colour = if k % 2 == 0 { colour } else { TRIM };
            let u = |k: usize| long * (reach * (2.0 * k as f32 / n as f32 - 1.0));
            for side in [-1.0, 1.0] {
                let edge = across * (side * (w + 0.55));
                let ridge = Vec3::Y * 0.55;
                self.both(&[low + u(k) + edge, low + u(k + 1) + edge, low + u(k + 1) + ridge, low + u(k) + ridge], colour);
                let hem = Vec3::Y * 0.22;
                self.both(&[low + u(k) + edge - hem, low + u(k + 1) + edge - hem, low + u(k + 1) + edge, low + u(k) + edge], colour);
            }
        }
    }

    fn part(&mut self, stuff: Stuff, min: Vec3, max: Vec3, seed: usize) {
        let (c, size) = ((min + max) / 2.0, max - min);
        let foot = c.with_y(min.y);
        let half = size.x / 2.0;
        match stuff {
            Stuff::Plaster(colour) if size.y > 5.0 && min.y == 0.0 => self.house(min, max, colour, seed),
            Stuff::Plaster(colour) => self.plain.cuboid(min, max, WALLS[colour]),
            Stuff::Stone => {
                self.stone.cuboid(min, max, STONE);
                // A pale edge makes ledges, steps and parapets read from a distance.
                let edge = Vec3::new(size.x + 0.06, 0.08, size.z + 0.06);
                self.stone.block(c.with_y(max.y - 0.035), edge, TRIM);
            }
            Stuff::Wood if size.y > 0.5 && size.x < 4.0 => {
                self.plain.cuboid(min, max, WOOD);
                let light = WOOD.map(|v| v * 1.35);
                for y in [min.y + 0.08, max.y - 0.08] {
                    self.plain.block(c.with_y(y), Vec3::new(size.x + 0.08, 0.14, size.z + 0.08), light);
                }
                for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let post = c + Vec3::new(x * (size.x / 2.0 - 0.05), 0.0, z * (size.z / 2.0 - 0.05));
                    self.plain.block(post, Vec3::new(0.16, size.y, 0.16), light);
                }
            }
            Stuff::Wood => self.plain.cuboid(min, max, WOOD),
            Stuff::Barrel => {
                let belly = [(half * 0.85, 0.0), (half * 1.1, 0.3), (half * 1.1, 0.7), (half * 0.85, 1.0), (0.0, 1.0)];
                self.plain.turned(foot, 12, &belly, WOOD);
                for y in [0.22, 0.70] {
                    self.plain.turned(foot, 12, &[(half * 1.13, y), (half * 1.13, y + 0.08)], DARK);
                }
            }
            Stuff::Stall(colour) => self.stall(min, max, AWNINGS[colour], seed),
            Stuff::Tree => {
                self.stone.cuboid(min, max, STONE);
                let trunk = [(0.16, size.y), (0.10, size.y + 1.5)];
                self.plain.turned(foot, 7, &trunk, WOOD);
                for (k, (x, y, z, r)) in
                    [(0.0, 2.5, 0.0, 1.0), (0.6, 2.2, 0.3, 0.7), (-0.5, 2.3, 0.4, 0.75), (0.1, 2.2, -0.6, 0.7)].into_iter().enumerate()
                {
                    let crown = [(0.0, -r), (r * 0.75, -r * 0.6), (r, 0.1), (r * 0.7, r * 0.7), (0.0, r)];
                    let shade = LEAF.map(|v| v * (0.9 + 0.08 * k as f32));
                    self.plain.turned(foot + Vec3::new(x, size.y + y - 0.4, z), 8, &crown, shade);
                }
            }
            Stuff::Cypress => {
                self.plain.turned(foot, 10, &[(half * 0.7, 0.0), (half, size.y), (0.0, size.y)], POT);
                let crown = [(0.10, 0.5), (0.55, 1.2), (0.50, 2.6), (0.25, 4.2), (0.0, 5.0)];
                self.plain.turned(foot, 9, &crown, [0.20, 0.32, 0.20]);
            }
            Stuff::Basin => {
                let r = half / (PI / 8.0).cos();
                self.stone.turned(foot, 8, &[(r, 0.0), (r, size.y), (r * 0.84, size.y), (r * 0.84, 0.45)], STONE);
                self.plain.turned(foot, 8, &[(r * 0.85, 0.52), (0.0, 0.52)], WATER);
                self.stone.turned(foot, 8, &[(0.3, 1.55), (0.95, 1.75), (0.95, 1.85), (0.0, 1.80)], TRIM);
                self.stone.turned(foot, 8, &[(0.3, 2.3), (0.42, 2.45), (0.25, 2.75), (0.0, 2.85)], TRIM);
            }
            Stuff::Well => {
                let (r, h) = (half * 1.08, size.y);
                self.stone.turned(foot, 10, &[(r, 0.0), (r, h), (r * 0.72, h), (r * 0.72, 0.2), (0.0, 0.2)], STONE);
                for side in [-1.0, 1.0] {
                    self.plain.block(foot + Vec3::new(side * 0.72, h + 0.7, 0.0), Vec3::new(0.1, 1.4, 0.1), WOOD);
                }
                self.plain.block(foot + Vec3::Y * (h + 1.1), Vec3::new(1.5, 0.12, 0.12), WOOD);
                self.tiles.turned(foot, 4, &[(1.25, h + 1.35), (0.0, h + 2.0)], TILE);
            }
        }
    }

    /// Washing on a line between two houses.
    fn washing(&mut self, from: Vec3, to: Vec3, seed: usize) {
        let (d, mid) = (to - from, (from + to) / 2.0);
        self.plain.block(mid, d.abs() + Vec3::splat(0.03), DARK);
        let n = (d.length() / 0.9) as usize;
        for k in 0..n {
            let at = from + d * ((k as f32 + 0.5) / n as f32);
            let drop = 0.6 + 0.35 * ((k * 5 + seed * 3) % 4) as f32 / 3.0;
            let colour = [TRIM, AWNINGS[0], [0.55, 0.68, 0.78], TRIM, FRUIT[3]][(k + seed) % 5];
            let size = d.normalize().abs() * 0.6 + Vec3::new(0.0, drop, 0.0);
            self.plain.block(at - Vec3::Y * drop / 2.0, size + d.normalize().cross(Vec3::Y).abs() * 0.03, colour);
        }
    }
}

/// Brightness of a texture at a place from 0 to 1, by row and column.
type Paint = fn(usize, usize) -> u8;

const SIDE: usize = 64;

fn grain(x: usize, y: usize) -> usize {
    (x * 7 + y * 13 + x * y * 3) % 11
}

fn plaster(x: usize, y: usize) -> u8 {
    (243 + grain(x, y)) as u8
}

fn blocks(x: usize, y: usize) -> u8 {
    let (row, shift) = (y / 16, y / 16 % 2 * 16);
    let x = (x + shift) % SIDE;
    if y.is_multiple_of(16) || x.is_multiple_of(32) { 176 } else { (222 + (row * 5 + x / 32 * 9) % 4 * 6 + grain(x, y)) as u8 }
}

fn roof_tiles(x: usize, y: usize) -> u8 {
    // Half-round tiles in columns, each row casting a shadow on the next.
    let bulge = 1.0 - ((x % 16) as f32 / 7.5 - 1.0).powi(2);
    let lip = if y % 21 < 3 { 0.72 } else { 1.0 };
    ((150.0 + 95.0 * bulge.max(0.0)) * lip) as u8
}

pub fn cobbles(x: usize, y: usize) -> u8 {
    let (row, shift) = (y / 8, y / 8 % 2 * 5);
    let x = (x + shift) % SIDE;
    if y.is_multiple_of(8) || x % 11 == 0 { 180 } else { (216 + (row * 7 + x / 11 * 5) % 5 * 5 + grain(x, y)) as u8 }
}

pub fn setup(
    cmd: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    root: Entity,
) {
    let mut t = Town::default();
    for (seed, p) in town::parts().into_iter().enumerate() {
        t.part(p.stuff, p.solid.min, p.solid.max, seed);
    }
    for r in town::roofs() {
        t.roof(&r);
    }
    for (x, z, top, along_x) in town::ARCHES {
        t.arch(x, z, top, along_x);
    }
    // the house that can be entered: a stone floor and a chimney
    let ([x0, x1], [z0, z1]) = HOME;
    t.plain.cuboid(Vec3::new(x0, 0.0, z0), Vec3::new(x1, 0.02, z1), POT);
    for (x, z, openings) in HOME_WALLS {
        t.frames(x, z, openings);
    }
    t.stone.block(Vec3::new(x1 - 2.0, CEILING + 2.0, z0 + 2.0), Vec3::new(0.7, 2.6, 0.7), STONE);
    for (k, (from, to)) in [
        ([-15.0, 5.2, 13.0], [-15.0, 5.2, 16.0]),
        ([-22.0, 5.0, 17.0], [-16.0, 5.0, 17.0]),
        ([8.5, 5.3, 12.0], [8.5, 5.3, 15.0]),
        ([14.5, 5.0, 12.0], [14.5, 5.0, 15.0]),
        ([17.0, 5.4, 18.5], [23.0, 5.4, 18.5]),
        ([16.5, 4.9, 1.0], [16.5, 4.9, 4.0]),
    ]
    .into_iter()
    .enumerate()
    {
        t.washing(from.into(), to.into(), k);
    }

    // Each texture with the metres it covers.
    let parts: [(Shape, Paint, f32); 3] = [(t.plain, plaster, 2.0), (t.stone, blocks, 1.6), (t.tiles, roof_tiles, 1.1)];
    for (shape, paint, size) in parts {
        cmd.spawn((
            ChildOf(root),
            Mesh3d(meshes.add(shape.mesh())),
            MeshMaterial3d(mats.add(StandardMaterial {
                base_color_texture: Some(images.add(crate::view::texture(SIDE, paint))),
                uv_transform: Affine2::from_scale(Vec2::splat(1.0 / size)),
                perceptual_roughness: 0.93,
                reflectance: 0.18,
                ..default()
            })),
        ));
    }
}
