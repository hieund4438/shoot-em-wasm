//! The minimap, painted pixel by pixel. It is centred on the player and turned with them: up is ahead.

use game::view_raid::LETTERS;
use sim::{
    Solid, Vec3,
    io::{HALF, Io},
    raid::{self, Bomb, Patch, Raid, SITE},
};

/// Pixels along each side.
pub const SIDE: usize = 240;
/// Metres from the middle to the edge.
const RANGE: f32 = 24.0;
/// Metres per pixel.
const METRE: f32 = RANGE * 2.0 / SIDE as f32;
/// Pixels per metre of the plan, which is drawn once and then only turned.
const FINE: f32 = 6.0;

type Rgb = [u8; 3];
const FLOOR: Rgb = [255, 233, 207];
const WALL: Rgb = [153, 69, 61];
const COVER: Rgb = [217, 154, 120];
const UPSTAIRS: Rgb = [242, 207, 159];
const INK: Rgb = [43, 13, 28];
const TEAL: Rgb = [11, 154, 154];
const RED: Rgb = [211, 22, 58];
const ORANGE: Rgb = [224, 138, 0];

#[derive(Clone, Copy)]
enum Shape {
    /// Points up where its owner looks.
    Arrow,
    Dot,
    Letter(usize),
}

#[derive(Default)]
pub struct Map {
    half: f32,
    side: usize,
    solids: Vec<[Vec3; 2]>,
    plan: Vec<Rgb>,
}

impl Map {
    fn draw_plan(&mut self, half: f32, solids: &[Solid], deck: Option<f32>, sites: &[Vec3]) {
        let now = || solids.iter().map(|s| [s.min, s.max]);
        if !self.plan.is_empty() && self.half == half && now().eq(self.solids.iter().copied()) {
            return;
        }
        let side = (half * 2.0 * FINE) as usize;
        self.half = half;
        self.side = side;
        self.solids = now().collect();
        self.plan = vec![FLOOR; side * side];
        let px = |metres: f32| (((metres + half) * FINE).round().max(0.0) as usize).min(side);
        for s in solids {
            let colour = match Patch::of(s, deck) {
                Some(Patch::Wall) => WALL,
                Some(Patch::Cover) => COVER,
                Some(Patch::Upstairs) => UPSTAIRS,
                None => continue,
            };
            for z in px(s.min.z)..px(s.max.z) {
                self.plan[z * side + px(s.min.x)..z * side + px(s.max.x)].fill(colour);
            }
        }
        for site in sites {
            for z in px(site.z - SITE)..px(site.z + SITE) {
                for p in &mut self.plan[z * side + px(site.x - SITE)..z * side + px(site.x + SITE)] {
                    *p = std::array::from_fn(|k| ((p[k] as u32 * 3 + RED[k] as u32) / 4) as u8);
                }
            }
        }
    }

    /// The plan as an RGBA picture around `centre`, looking along `yaw`.
    fn lay<'a>(&self, centre: Vec3, yaw: f32, out: &'a mut [u8]) -> Picture<'a> {
        let (sin, cos) = yaw.sin_cos();
        let (half, side) = (self.half, self.side);
        for (i, pixel) in out.chunks_exact_mut(4).enumerate() {
            let x = ((i % SIDE) as f32 + 0.5) * METRE - RANGE;
            let y = ((i / SIDE) as f32 + 0.5) * METRE - RANGE;
            let (wx, wz) = (centre.x + x * cos + y * sin, centre.z - x * sin + y * cos);
            let inside = wx.abs() < half && wz.abs() < half;
            let c = if inside {
                let at = |v: f32| ((v + half) * FINE) as usize;
                self.plan[at(wz).min(side - 1) * side + at(wx).min(side - 1)]
            } else {
                WALL
            };
            pixel.copy_from_slice(&[c[0], c[1], c[2], 225]);
        }

        Picture { centre, yaw, out }
    }

    /// Paint the arena: everybody in it, and the EXP lying around.
    pub fn paint_arena(&mut self, io: &Io, yaw: f32, out: &mut [u8]) {
        self.draw_plan(HALF, &io.solids, None, &[]);
        let centre = io.who[0].pos;
        let mut to = self.lay(centre, yaw, out);
        for orb in &io.orbs {
            to.mark(orb.pos, 0.0, Shape::Dot, TEAL, 0.6);
        }
        for f in io.who[1..].iter().filter(|f| f.alive()) {
            to.mark(f.pos, 0.0, Shape::Dot, RED, 1.4);
        }
        to.mark(centre, yaw, Shape::Arrow, INK, 2.0);
    }

    /// Paint what the player may know in the bomb mode.
    pub fn paint_raid(&mut self, r: &Raid, yaw: f32, out: &mut [u8]) {
        self.draw_plan(r.map().half, &r.solids, r.map().deck, &r.map().sites);
        let me = r.watched();
        let centre = r.units[me].pos;
        let mut to = self.lay(centre, yaw, out);
        for (k, site) in r.map().sites.into_iter().enumerate() {
            // Letters stay upright.
            to.mark(site, yaw, Shape::Letter(k), RED, 2.6);
        }
        for (i, u) in r.units.iter().enumerate().filter(|(i, u)| u.alive() && *i != me) {
            if raid::team(i) == 0 {
                to.mark(u.pos, u.yaw, Shape::Arrow, TEAL, 1.6);
            } else if r.spotted(0, i) {
                to.mark(u.pos, 0.0, Shape::Dot, RED, 1.4);
            }
        }
        to.mark(centre, yaw, Shape::Arrow, INK, 2.0);
        // Everybody hears a planted bomb; before that only its own team knows where it is.
        let bomb = match r.bomb {
            Bomb::Carried(i) if r.attacking(0) => Some(r.units[i].pos),
            Bomb::Dropped(p) if r.attacking(0) => Some(p),
            Bomb::Planted { at, .. } => Some(at),
            _ => None,
        };
        if let Some(at) = bomb {
            to.mark(at, 0.0, Shape::Dot, ORANGE, 1.0);
        }
    }
}

/// A map with things to be marked on it.
struct Picture<'a> {
    centre: Vec3,
    yaw: f32,
    out: &'a mut [u8],
}

impl Picture<'_> {
    /// `size` in metres; `turn` counts like yaw.
    fn mark(&mut self, at: Vec3, turn: f32, shape: Shape, colour: Rgb, size: f32) {
        let (dx, dz) = (at.x - self.centre.x, at.z - self.centre.z);
        let (sin, cos) = self.yaw.sin_cos();
        let (sx, sy) = (dx * cos - dz * sin, dx * sin + dz * cos);
        let (ts, tc) = (self.yaw - turn).sin_cos();
        let reach = size * 1.5;
        let px = |v: f32| ((v + RANGE) / METRE).clamp(0.0, SIDE as f32) as usize;
        for py in px(sy - reach)..px(sy + reach) {
            for qx in px(sx - reach)..px(sx + reach) {
                let x = (qx as f32 + 0.5) * METRE - RANGE - sx;
                let y = (py as f32 + 0.5) * METRE - RANGE - sy;
                let (x, y) = (x * tc + y * ts, -x * ts + y * tc);
                if shape.covers(x / size, y / size) {
                    self.out[(py * SIDE + qx) * 4..][..4].copy_from_slice(&[colour[0], colour[1], colour[2], 255]);
                }
            }
        }
    }
}

impl Shape {
    /// `x` to the right and `y` down, about 1 at the edge.
    fn covers(self, x: f32, y: f32) -> bool {
        match self {
            Shape::Arrow => y < 1.0 && x.abs() < 0.8 * (y + 1.2) / 2.2,
            Shape::Dot => x * x + y * y < 1.0,
            Shape::Letter(k) => {
                let (column, row) = ((x * 2.5 + 1.5).floor(), (y * 2.5 + 2.5).floor());
                let fits = (0.0..3.0).contains(&column) && (0.0..5.0).contains(&row);
                fits && LETTERS[k][row as usize].as_bytes()[column as usize] == b'#'
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colour(r: &Raid, yaw: f32, right: f32, down: f32) -> Rgb {
        let mut out = vec![0; SIDE * SIDE * 4];
        Map::default().paint_raid(r, yaw, &mut out);
        let px = |v: f32| ((v + RANGE) / (RANGE * 2.0) * SIDE as f32) as usize;
        let at = (px(down) * SIDE + px(right)) * 4;
        [out[at], out[at + 1], out[at + 2]]
    }

    #[test]
    fn up_is_ahead() {
        let mut r = Raid::new(0, 1);
        let units = r.units.len();
        // Everybody else far out of the picture.
        for i in 1..units {
            r.units[i].pos = Vec3::new(30.0, 0.0, 30.0);
        }
        r.units[0].pos = Vec3::new(0.0, 0.0, 0.0);
        r.bomb = Bomb::Exploded(Vec3::ZERO);
        // North, which is yaw 0, lies a box of cover at x -3.5, z -4.
        assert_eq!(colour(&r, 0.0, -3.5, -4.0), COVER);
        // A turn to the left brings what was left to the top.
        assert_eq!(colour(&r, std::f32::consts::FRAC_PI_2, 4.0, -3.5), COVER);
        assert_eq!(colour(&r, 0.0, 0.0, 0.0), INK);
        // A teammate to the east is on the right.
        r.units[1].pos = Vec3::new(8.0, 0.0, 0.0);
        assert_eq!(colour(&r, 0.0, 8.0, 0.0), TEAL);
    }

    #[test]
    fn shows_the_arena() {
        let mut io = Io::new(1, 0, 1);
        io.who[0].pos = Vec3::new(0.0, 2.0, 0.0);
        io.who[1].pos = Vec3::new(8.0, 0.0, 0.0);
        let mut out = vec![0; SIDE * SIDE * 4];
        Map::default().paint_arena(&io, 0.0, &mut out);
        let at = |right: f32| (SIDE / 2 * SIDE + ((right + RANGE) / METRE) as usize) * 4;
        assert_eq!(out[at(0.0)..][..3], INK);
        assert_eq!(out[at(8.0)..][..3], RED);
    }

    #[test]
    fn the_upper_floor_is_not_a_wall() {
        for map_id in (0..raid::MAPS.len()).filter(|&k| raid::MAPS[k].deck.is_some()) {
            let r = Raid::new(map_id, 1);
            let mut map = Map::default();
            map.draw_plan(r.map().half, &r.solids, r.map().deck, &r.map().sites);
            assert!(map.plan.contains(&UPSTAIRS) && map.plan.contains(&WALL));
        }
    }
}
