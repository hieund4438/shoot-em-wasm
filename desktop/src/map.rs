//! The minimap, painted pixel by pixel. It is centred on the player and turned with them: up is ahead.

use game::view_raid::LETTERS;
use sim::{
    Solid, Vec3,
    io::HALF,
    raid::{self, Bomb, Patch, Raid, SITE},
};

/// Pixels along each side.
pub const SIDE: usize = 240;
/// Metres from the middle to the edge.
const RANGE: f32 = 24.0;
/// Pixels per metre of the plan, which is drawn once and then only turned.
const FINE: f32 = 6.0;
const PLAN: usize = (HALF * 2.0 * FINE) as usize;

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
    solids: Vec<[Vec3; 2]>,
    plan: Vec<Rgb>,
}

impl Map {
    fn draw_plan(&mut self, solids: &[Solid], deck: Option<f32>, sites: &[Vec3; 2]) {
        let now = || solids.iter().map(|s| [s.min, s.max]);
        if !self.plan.is_empty() && now().eq(self.solids.iter().copied()) {
            return;
        }
        self.solids = now().collect();
        self.plan = vec![FLOOR; PLAN * PLAN];
        let px = |metres: f32| (((metres + HALF) * FINE).round() as usize).min(PLAN);
        for s in solids {
            let colour = match Patch::of(s, deck) {
                Some(Patch::Wall) => WALL,
                Some(Patch::Cover) => COVER,
                Some(Patch::Upstairs) => UPSTAIRS,
                None => continue,
            };
            for z in px(s.min.z)..px(s.max.z) {
                self.plan[z * PLAN + px(s.min.x)..z * PLAN + px(s.max.x)].fill(colour);
            }
        }
        for site in sites {
            for z in px(site.z - SITE)..px(site.z + SITE) {
                for p in &mut self.plan[z * PLAN + px(site.x - SITE)..z * PLAN + px(site.x + SITE)] {
                    *p = std::array::from_fn(|k| ((p[k] as u32 * 3 + RED[k] as u32) / 4) as u8);
                }
            }
        }
    }

    /// Paint what the player may know into an RGBA picture, looking along `yaw`.
    pub fn paint(&mut self, r: &Raid, yaw: f32, out: &mut [u8]) {
        self.draw_plan(&r.solids, r.map().deck, &r.map().sites);
        let me = r.watched();
        let centre = r.units[me].pos;
        let (sin, cos) = yaw.sin_cos();
        let metre = RANGE * 2.0 / SIDE as f32;
        for (i, pixel) in out.chunks_exact_mut(4).enumerate() {
            let x = ((i % SIDE) as f32 + 0.5) * metre - RANGE;
            let y = ((i / SIDE) as f32 + 0.5) * metre - RANGE;
            let (wx, wz) = (centre.x + x * cos + y * sin, centre.z - x * sin + y * cos);
            let inside = wx.abs() < HALF && wz.abs() < HALF;
            let c = if inside {
                let at = |v: f32| ((v + HALF) * FINE) as usize;
                self.plan[at(wz).min(PLAN - 1) * PLAN + at(wx).min(PLAN - 1)]
            } else {
                WALL
            };
            pixel.copy_from_slice(&[c[0], c[1], c[2], 225]);
        }

        // `size` in metres; `turn` counts like yaw.
        let mut mark = |at: Vec3, turn: f32, shape: Shape, colour: Rgb, size: f32| {
            let (dx, dz) = (at.x - centre.x, at.z - centre.z);
            let (sx, sy) = (dx * cos - dz * sin, dx * sin + dz * cos);
            let (ts, tc) = (yaw - turn).sin_cos();
            let reach = size * 1.5;
            let px = |v: f32| ((v + RANGE) / metre).clamp(0.0, SIDE as f32) as usize;
            for py in px(sy - reach)..px(sy + reach) {
                for qx in px(sx - reach)..px(sx + reach) {
                    let x = (qx as f32 + 0.5) * metre - RANGE - sx;
                    let y = (py as f32 + 0.5) * metre - RANGE - sy;
                    let (x, y) = (x * tc + y * ts, -x * ts + y * tc);
                    if shape.covers(x / size, y / size) {
                        out[(py * SIDE + qx) * 4..][..4].copy_from_slice(&[colour[0], colour[1], colour[2], 255]);
                    }
                }
            }
        };
        for (k, site) in r.map().sites.into_iter().enumerate() {
            // Letters stay upright.
            mark(site, yaw, Shape::Letter(k), RED, 2.6);
        }
        for (i, u) in r.units.iter().enumerate().filter(|(i, u)| u.alive() && *i != me) {
            if raid::team(i) == 0 {
                mark(u.pos, u.yaw, Shape::Arrow, TEAL, 1.6);
            } else if r.spotted(0, i) {
                mark(u.pos, 0.0, Shape::Dot, RED, 1.4);
            }
        }
        mark(centre, yaw, Shape::Arrow, INK, 2.0);
        // Everybody hears a planted bomb; before that only its own team knows where it is.
        let bomb = match r.bomb {
            Bomb::Carried(i) if r.attacking(0) => Some(r.units[i].pos),
            Bomb::Dropped(p) if r.attacking(0) => Some(p),
            Bomb::Planted { at, .. } => Some(at),
            _ => None,
        };
        if let Some(at) = bomb {
            mark(at, 0.0, Shape::Dot, ORANGE, 1.0);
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
        Map::default().paint(r, yaw, &mut out);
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
    fn the_upper_floor_is_not_a_wall() {
        let r = Raid::new(raid::TOWN, 1);
        let mut map = Map::default();
        map.draw_plan(&r.solids, r.map().deck, &r.map().sites);
        assert!(map.plan.contains(&UPSTAIRS) && map.plan.contains(&WALL));
    }
}
