//! The arena, the enemy types and the waves.

use crate::{ARENA, HZ, Solid, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    /// Flying gunner.
    Drone,
    /// Runs to the core and drains the clock until it is shot off.
    Crawler,
    /// Walks with a shield turned to whoever is closest. Shoot it in the back.
    Shield,
}

impl Kind {
    pub fn hp(self) -> f32 {
        match self {
            Kind::Drone => 100.0,
            Kind::Crawler => 75.0,
            Kind::Shield => 250.0,
        }
    }

    /// Hit volume, as offsets from the enemy position. The first one is its centre.
    pub fn spheres(self) -> &'static [(Vec3, f32)] {
        const DRONE: [(Vec3, f32); 1] = [(Vec3::ZERO, 0.75)];
        const CRAWLER: [(Vec3, f32); 1] = [(Vec3::new(0.0, 0.5, 0.0), 0.65)];
        const SHIELD: [(Vec3, f32); 2] =
            [(Vec3::new(0.0, 1.5, 0.0), 0.85), (Vec3::new(0.0, 0.7, 0.0), 0.8)];
        match self {
            Kind::Drone => &DRONE,
            Kind::Crawler => &CRAWLER,
            Kind::Shield => &SHIELD,
        }
    }

    pub fn fires(self, age: u32, seed: u32) -> bool {
        let t = age + seed * 17;
        match self {
            Kind::Drone => age > 50 && t % 100 == 0,
            Kind::Shield => age > 60 && matches!(t % 150, 0 | 9 | 18),
            Kind::Crawler => false,
        }
    }

    pub fn bullet_speed(self) -> f32 {
        if self == Kind::Shield { 13.0 } else { 15.0 }
    }

    pub fn speed(self) -> f32 {
        match self {
            Kind::Drone => 3.2,
            Kind::Crawler => 4.2,
            Kind::Shield => 1.8,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Spec {
    pub kind: Kind,
    pub path: Vec<Vec3>,
    pub delay: u32,
    /// Closed paths go round for ever; open ones stop at the end.
    pub closed: bool,
}

impl Spec {
    fn legs(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        let n = self.path.len();
        let count = if self.closed { n } else { n - 1 };
        (0..count).map(move |i| (self.path[i], self.path[(i + 1) % n]))
    }

    pub fn length(&self) -> f32 {
        self.legs().map(|(a, b)| a.distance(b)).sum()
    }

    fn travelled(&self, tick: u32) -> f32 {
        tick.saturating_sub(self.delay) as f32 / HZ as f32 * self.kind.speed()
    }

    pub fn arrived(&self, tick: u32) -> bool {
        !self.closed && self.travelled(tick) >= self.length()
    }

    pub fn pos(&self, tick: u32) -> Vec3 {
        let mut d = self.travelled(tick);
        if self.closed {
            d %= self.length();
        }
        for (a, b) in self.legs() {
            let l = a.distance(b);
            if d <= l {
                return a.lerp(b, d / l);
            }
            d -= l;
        }
        *self.path.last().unwrap()
    }
}

/// Each loop starts from the next corner, so recordings spread out.
pub fn spawn(i: usize) -> Vec3 {
    let (x, z) = [(1.0, 1.0), (-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0)][i % 4];
    Vec3::new(19.0 * x, 0.0, 13.5 * z)
}

/// Boxes as (centre x, centre z, half x, half z, height).
pub fn solids() -> Vec<Solid> {
    let mut b: Vec<(f32, f32, f32, f32, f32)> = vec![(0.0, 0.0, 1.1, 1.1, 0.8)];
    for x in [-1.0, 1.0] {
        b.push((14.5 * x, 0.0, 0.9, 2.6, 1.1));
        b.push((0.0, 11.0 * x, 2.4, 0.7, 1.1));
        // platform with a stair on both sides
        b.push((0.0, 18.8 * x, 5.0, 3.2, 2.0));
        for z in [-1.0, 1.0] {
            b.push((8.4 * x, 8.4 * z, 1.3, 1.3, 4.0));
            b.push((15.5 * x, 7.8 * z, 0.4, 1.8, 3.0));
            b.push((3.6 * x, 5.2 * z, 0.6, 0.6, 1.1));
            for (i, h) in [1.6, 1.2, 0.8, 0.4].into_iter().enumerate() {
                b.push(((5.4 + 0.8 * i as f32) * x, 19.8 * z, 0.4, 2.2, h));
            }
        }
    }
    b.into_iter()
        .map(|(x, z, hx, hz, h)| Solid {
            min: Vec3::new(x - hx, 0.0, z - hz),
            max: Vec3::new((x + hx).min(ARENA), h, z + hz),
        })
        .collect()
}

/// Path templates, mirrored by the sign of x and z.
#[derive(Clone, Copy)]
enum P {
    /// Drone sliding along the side, over the low wall.
    Side,
    /// Drone above the platform.
    Deck,
    /// Drone circling a corner.
    Corner,
    /// Drone high around the core.
    High,
    /// Crawler from the side.
    RunSide,
    /// Crawler from the platform end.
    RunEnd,
    /// Shield bearer around the middle.
    Ring,
}

fn at(p: P, x: f32, z: f32, seconds: f32) -> Spec {
    let v = |a: f32, h: f32, b: f32| Vec3::new(a * x, h, b * z);
    let (kind, path) = match p {
        P::Side => (Kind::Drone, vec![v(12.0, 2.4, 4.0), v(12.0, 2.4, -4.0)]),
        P::Deck => (Kind::Drone, vec![v(-4.0, 3.9, 18.0), v(4.0, 3.9, 18.0)]),
        P::Corner => {
            (Kind::Drone, vec![v(18.0, 2.6, 9.0), v(18.0, 3.4, 17.0), v(11.0, 2.6, 17.0)])
        }
        P::High => (
            Kind::Drone,
            vec![v(6.0, 5.6, 6.0), v(6.0, 5.6, -6.0), v(-6.0, 5.6, -6.0), v(-6.0, 5.6, 6.0)],
        ),
        P::RunSide => (Kind::Crawler, vec![v(21.0, 0.0, 4.4), v(10.0, 0.0, 4.4), v(1.9, 0.0, 0.0)]),
        P::RunEnd => {
            (Kind::Crawler, vec![v(9.8, 0.0, 14.5), v(5.4, 0.0, 9.0), v(5.4, 0.0, 3.0), v(1.9, 0.0, 0.6)])
        }
        P::Ring => (
            Kind::Shield,
            vec![v(11.0, 0.0, 5.0), v(11.0, 0.0, -5.0), v(5.6, 0.0, -5.0), v(5.6, 0.0, 5.0)],
        ),
    };
    Spec { closed: kind != Kind::Crawler, kind, path, delay: (seconds * HZ as f32) as u32 }
}

pub fn waves() -> Vec<Vec<Spec>> {
    use P::*;
    // (path, sign of x, sign of z, second it appears). Late pairs on opposite sides are what
    // one body alone cannot reach in time.
    let w: [&[(P, f32, f32, f32)]; 6] = [
        &[
            (Side, 1., 1., 0.),
            (Side, -1., 1., 0.),
            (Deck, 1., -1., 0.),
            (High, 1., 1., 3.),
            (Side, -1., -1., 7.),
        ],
        &[
            (Side, 1., 1., 0.),
            (Deck, 1., 1., 0.),
            (Corner, -1., -1., 0.),
            (RunSide, -1., 1., 1.),
            (RunSide, 1., -1., 5.),
            (High, -1., 1., 7.),
            (Corner, 1., 1., 13.),
            (Corner, -1., -1., 13.),
        ],
        &[
            (RunSide, 1., 1., 0.),
            (RunSide, -1., -1., 0.),
            (RunEnd, -1., 1., 3.),
            (RunEnd, 1., -1., 6.),
            (Deck, 1., 1., 0.),
            (Deck, 1., -1., 0.),
            (High, 1., 1., 2.),
            (High, -1., -1., 2.),
            (Corner, 1., 1., 7.),
            (Corner, -1., -1., 7.),
            (RunSide, -1., 1., 10.),
            (RunSide, 1., -1., 12.),
            (Side, 1., 1., 15.),
            (Side, -1., 1., 15.),
        ],
        &[
            (Ring, 1., 1., 0.),
            (Side, -1., 1., 0.),
            (Corner, -1., 1., 0.),
            (Corner, 1., -1., 2.),
            (RunEnd, -1., -1., 3.),
            (Deck, 1., 1., 6.),
            (Deck, 1., -1., 13.),
            (Corner, 1., 1., 15.),
            (Corner, -1., -1., 15.),
        ],
        &[
            (Ring, 1., 1., 0.),
            (Ring, -1., -1., 0.),
            (Corner, 1., 1., 0.),
            (Corner, -1., 1., 0.),
            (Side, 1., -1., 5.),
            (RunEnd, 1., 1., 6.),
            (RunEnd, -1., -1., 6.),
            (High, 1., 1., 8.),
            (Deck, 1., 1., 10.),
            (Deck, 1., -1., 10.),
            (RunSide, 1., -1., 11.),
            (Corner, 1., -1., 14.),
            (Corner, -1., 1., 14.),
        ],
        &[
            (Ring, 1., 1., 0.),
            (Ring, -1., -1., 0.),
            (Corner, 1., 1., 0.),
            (Corner, 1., -1., 0.),
            (Corner, -1., 1., 3.),
            (Corner, -1., -1., 3.),
            (Deck, 1., 1., 1.),
            (Deck, 1., -1., 5.),
            (RunSide, 1., 1., 2.),
            (RunSide, -1., -1., 5.),
            (RunSide, -1., 1., 8.),
            (RunSide, 1., -1., 8.),
            (High, 1., 1., 7.),
            (High, -1., -1., 7.),
            (RunEnd, 1., 1., 11.),
            (RunEnd, -1., -1., 11.),
            (Side, 1., 1., 13.),
            (Side, -1., 1., 13.),
            (Deck, 1., 1., 16.),
            (Deck, 1., -1., 16.),
        ],
    ];
    w.iter().map(|specs| specs.iter().map(|&(p, x, z, s)| at(p, x, z, s)).collect()).collect()
}
