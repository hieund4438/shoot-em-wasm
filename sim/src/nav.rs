//! Where bots can stand and how they get from one place to another, on several floors if need be.

use std::{cmp::Reverse, collections::BinaryHeap};

use crate::{HEIGHT, RADIUS, STEP, Solid, Vec2, Vec3, overlaps};

/// Room that bots keep between their middle and a wall.
const ROOM: f32 = 0.55;

/// Places to stand, at most one per square and floor, and the steps between them.
pub(crate) struct Grid {
    half: f32,
    n: usize,
    pub spots: Vec<Vec3>,
    /// The spots in each square.
    cells: Vec<Vec<usize>>,
    /// Neighbours of each spot with what it costs to get there.
    links: Vec<Vec<(usize, u32)>>,
}

/// Height of the feet after moving to `p` from a place nearby, or nothing if the way is blocked.
fn footing(near: &[Solid], mut p: Vec3) -> Option<f32> {
    while let Some(top) = near.iter().filter(|s| overlaps(p, s)).map(|s| s.max.y).reduce(f32::max) {
        if top - p.y > STEP {
            return None;
        }
        p.y = top;
    }
    let under = |s: &&Solid| overlaps(Vec3::new(p.x, s.max.y - 0.01, p.z), s) && s.max.y <= p.y + 0.001;
    let ground = near.iter().filter(under).map(|s| s.max.y).fold(0.0, f32::max);
    (p.y - ground <= STEP).then_some(ground)
}

impl Grid {
    fn centre(half: f32, x: usize, z: usize) -> Vec3 {
        Vec3::new(x as f32 + 0.5 - half, 0.0, z as f32 + 0.5 - half)
    }

    /// The square around `p`.
    fn square(&self, p: Vec3) -> usize {
        let k = |v: f32| ((v + self.half).max(0.0) as usize).min(self.n - 1);
        k(p.z) * self.n + k(p.x)
    }

    /// Total number of ground squares in the grid.
    pub fn len(&self) -> usize {
        self.n * self.n
    }

    /// With `climb` bots also use stairs and whatever those lead to. Places that are cut off from
    /// the rest of the map are left out.
    pub fn new(solids: &[Solid], half: f32, climb: bool) -> Self {
        let n = (half * 2.0) as usize;
        let (mut spots, mut cells) = (vec![], vec![vec![]; n * n]);
        let mut around = Vec::with_capacity(n * n);
        for i in 0..n * n {
            let c = Self::centre(half, i % n, i / n);
            let near: Vec<Solid> = solids
                .iter()
                .filter(|s| c.x + 2.0 > s.min.x && c.x - 2.0 < s.max.x && c.z + 2.0 > s.min.z && c.z - 2.0 < s.max.z)
                .copied()
                .collect();
            let mut floors = vec![0.0];
            if climb {
                floors.extend(near.iter().filter(|s| overlaps(c.with_y(s.max.y - 0.01), s)).map(|s| s.max.y));
                floors.sort_by(f32::total_cmp);
                floors.dedup();
            }
            let step = if climb { STEP } else { 0.0 };
            for y in floors {
                let p = c.with_y(y);
                let edge = p.x.abs().max(p.z.abs()) < half - 0.6;
                let tight = near.iter().any(|s| {
                    let q = p.clamp(s.min, s.max) - p;
                    let beside = Vec2::new(q.x, q.z).length() < ROOM;
                    overlaps(p, s) || (beside && s.max.y > y + step + 0.001 && s.min.y < y + HEIGHT)
                });
                if edge && !tight {
                    cells[i].push(spots.len());
                    spots.push(p);
                }
            }
            around.push(near);
        }
        let mut g = Grid { half, n, links: vec![vec![]; spots.len()], spots, cells };
        for a in 0..g.spots.len() {
            let from = g.spots[a];
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let d = Vec3::new(dx as f32, 0.0, dz as f32);
                let y = (1..=8).try_fold(from.y, |y, k| {
                    footing(&around[g.square(from)], (from + d * (k as f32 / 8.0)).with_y(y))
                });
                let b = y.and_then(|y| g.spot((from + d).with_y(y)));
                g.links[a].extend(b.map(|b| (b, 10)));
            }
        }
        // Corners are only cut where both ways around them are open.
        for a in 0..g.spots.len() {
            let sides: Vec<usize> = g.links[a].iter().filter(|l| l.1 == 10).map(|l| l.0).collect();
            for (dx, dz) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let corner = g.square(g.spots[a] + Vec3::new(dx, 0.0, dz));
                for &b in &g.cells[corner] {
                    let ways = sides.iter().filter(|&&s| g.links[s].contains(&(b, 10))).count();
                    if ways == 2 {
                        g.links[a].push((b, 14));
                    }
                }
            }
        }
        g.keep_largest();
        g
    }

    /// Forget every spot outside the largest connected area.
    fn keep_largest(&mut self) {
        let mut area = vec![usize::MAX; self.spots.len()];
        let mut sizes = vec![];
        for start in 0..self.spots.len() {
            if area[start] != usize::MAX {
                continue;
            }
            area[start] = sizes.len();
            let (mut todo, mut size) = (vec![start], 0);
            while let Some(i) = todo.pop() {
                size += 1;
                for &(j, _) in &self.links[i] {
                    if area[j] == usize::MAX {
                        area[j] = sizes.len();
                        todo.push(j);
                    }
                }
            }
            sizes.push(size);
        }
        let largest = (0..sizes.len()).max_by_key(|&a| sizes[a]);
        for cell in &mut self.cells {
            cell.retain(|&i| Some(area[i]) == largest);
        }
    }

    /// The spot in square `i` on the lowest floor.
    pub fn ground(&self, i: usize) -> Option<Vec3> {
        self.cells[i].first().map(|&s| self.spots[s])
    }

    /// The spot for somebody standing at `p`, unless bots keep off that place.
    pub fn spot(&self, p: Vec3) -> Option<usize> {
        self.cells[self.square(p)].iter().copied().find(|&s| (self.spots[s].y - p.y).abs() < 0.6)
    }

    /// The spot closest to `p`; bots can be pushed off the grid.
    pub fn near(&self, p: Vec3) -> usize {
        // Another floor is further away than it looks.
        let d = |s: &usize| ((self.spots[*s] - p) * Vec3::new(1.0, 3.0, 1.0)).length_squared();
        self.spot(p).unwrap_or_else(|| {
            self.cells.iter().flatten().copied().min_by_key(|s| (d(s) * 100.0) as u32).unwrap_or(0)
        })
    }

    /// How far every spot is from `from`, walking, in tenths of a metre. Spots that cannot be
    /// reached are `u32::MAX`.
    #[cfg(test)]
    pub fn distances(&self, from: Vec3) -> Vec<u32> {
        let start = self.near(from);
        let mut cost = vec![u32::MAX; self.spots.len()];
        let mut open = BinaryHeap::from([Reverse((0, start))]);
        cost[start] = 0;
        while let Some(Reverse((c, i))) = open.pop() {
            if c > cost[i] {
                continue;
            }
            for &(j, step) in &self.links[i] {
                if c + step < cost[j] {
                    cost[j] = c + step;
                    open.push(Reverse((c + step, j)));
                }
            }
        }
        cost
    }

    /// A* with diagonal steps. The result runs backwards, so the next spot is popped off its end.
    pub fn path(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let (start, goal) = (self.near(from), self.near(to));
        let guess = |i: usize| {
            let d = (self.spots[i] - self.spots[goal]).abs();
            (10.0 * d.x.max(d.z) + 4.0 * d.x.min(d.z)) as u32
        };
        let mut cost = vec![u32::MAX; self.spots.len()];
        let mut prev = vec![usize::MAX; self.spots.len()];
        let mut open = BinaryHeap::from([Reverse((guess(start), start))]);
        cost[start] = 0;
        while let Some(Reverse((_, i))) = open.pop() {
            if i == goal {
                let mut out = vec![self.spots[goal]];
                let mut j = i;
                while prev[j] != usize::MAX {
                    j = prev[j];
                    out.push(self.spots[j]);
                }
                out.pop();
                return out;
            }
            for &(j, step) in &self.links[i] {
                let c = cost[i] + step;
                if c < cost[j] {
                    cost[j] = c;
                    prev[j] = i;
                    open.push(Reverse((c + guess(j), j)));
                }
            }
        }
        vec![]
    }
}

const _: () = assert!(RADIUS < ROOM);

#[cfg(test)]
mod tests {
    use super::*;

    fn slab(x: [f32; 2], y: [f32; 2], z: [f32; 2]) -> Solid {
        Solid { min: Vec3::new(x[0], y[0], z[0]), max: Vec3::new(x[1], y[1], z[1]) }
    }

    /// A platform with stairs along x, and a bridge from it that can be walked under.
    fn stairs_and_bridge() -> Vec<Solid> {
        let mut s = vec![
            slab([0.0, 6.0], [0.0, 2.8], [0.0, 6.0]),
            slab([6.0, 12.0], [2.5, 2.8], [1.0, 4.0]),
            slab([12.0, 16.0], [0.0, 2.8], [0.0, 6.0]),
        ];
        s.extend((1..8).map(|k| slab([-4.0 + 0.5 * k as f32, 0.0], [0.0, 0.35 * k as f32], [0.0, 6.0])));
        s
    }

    #[test]
    fn paths_climb_stairs_and_cross_bridges_or_pass_below() {
        let g = Grid::new(&stairs_and_bridge(), 36.0, true);
        let over = g.path(Vec3::new(-8.0, 0.0, 2.5), Vec3::new(14.0, 2.8, 2.5));
        assert!(over.iter().any(|p| p.x > 7.0 && p.x < 11.0 && p.y == 2.8), "{over:?}");
        let under = g.path(Vec3::new(9.0, 0.0, -5.0), Vec3::new(9.0, 0.0, 9.0));
        assert!(under.len() < 16 && under.iter().all(|p| p.y == 0.0), "{under:?}");
    }

    #[test]
    fn without_climbing_everything_stays_on_the_ground() {
        let g = Grid::new(&stairs_and_bridge(), 36.0, false);
        assert!(g.cells.iter().flatten().all(|&s| g.spots[s].y == 0.0));
    }
}
