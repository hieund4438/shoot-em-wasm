//! The maps to play on, and the Depot, the one map without a file of its own.

use super::*;

/// A place to play, with what bots need to know about it. Attackers start at +z, defenders at -z.
pub struct Map {
    pub name: &'static str,
    pub about: &'static str,
    /// Half the side of the square map, in metres.
    pub half: f32,
    /// How far bots and the camera see on it.
    pub reach: Reach,
    pub solids: fn() -> Vec<Solid>,
    /// Height of its upper floor, if it has one.
    pub deck: Option<f32>,
    /// Where the middle of each team starts: attackers, then defenders.
    pub starts: [Vec3; 2],
    /// Centres of the two bomb sites, A and B.
    pub sites: [Vec3; 2],
    /// Ways towards each site, for the attacking bots.
    pub(crate) routes: [&'static [Vec3]; 2],
    /// Where defending bots wait, by site, then in the middle.
    pub(crate) posts: [[Vec3; 3]; 3],
    /// What they watch from there.
    pub(crate) watch: [Vec3; 3],
}

/// How far one sees on a map. Larger maps need more, so that they do not play as a fog of close fights.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reach {
    /// Bots notice somebody up to this far.
    pub sight: f32,
    /// Defenders are called to a site when an attacker shows up this close to it.
    pub alarm: f32,
    /// Where fog starts to hide things, and where it hides everything.
    pub fog: [f32; 2],
    /// How far away shadows are still drawn.
    pub shadow: f32,
}

impl Reach {
    /// For maps as large as the arena.
    pub const SMALL: Reach = Reach { sight: 48.0, alarm: 17.0, fog: [35.0, 190.0], shadow: 55.0 };
}

/// What a minimap shows where a solid stands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Patch {
    Wall,
    /// Low enough to see over.
    Cover,
    /// Floor of the upper storey.
    Upstairs,
}

impl Patch {
    /// For a map with an upper floor at `deck`. `None` where the floor below matters more.
    pub fn of(s: &Solid, deck: Option<f32>) -> Option<Self> {
        if deck == Some(s.max.y) {
            return Some(Patch::Upstairs);
        }
        let on_deck = deck == Some(s.min.y);
        if s.min.y > 1.9 && !on_deck {
            // A roof or an arch.
            return None;
        }
        // Cover upstairs is as tall as it looks from there.
        let tall = s.max.y - if on_deck { s.min.y } else { 0.0 };
        Some(if tall > 2.5 { Patch::Wall } else { Patch::Cover })
    }
}

pub static MAPS: [&Map; 5] = [&DEPOT, &town::MAP, &dust::MAP, &crate::medina::MAP, &crate::serra::MAP];

pub(super) static DEPOT: Map = Map {
    name: "Depot",
    about: "an open yard with containers, all on one level",
    half: HALF,
    reach: Reach::SMALL,
    solids: depot,
    deck: None,
    starts: [Vec3::new(0.0, 0.0, 31.5), Vec3::new(0.0, 0.0, -31.5)],
    sites: [Vec3::new(22.0, 0.0, -16.0), Vec3::new(-22.0, 0.0, -16.0)],
    routes: [
        &[Vec3::new(32.0, 0.0, 1.0), Vec3::new(11.0, 0.0, -7.0)],
        &[Vec3::new(-25.5, 0.0, 1.0), Vec3::new(-11.0, 0.0, -7.0)],
    ],
    posts: [
        [Vec3::new(30.0, 0.0, -21.0), Vec3::new(16.0, 0.0, -19.0), Vec3::new(24.0, 0.0, -9.0)],
        [Vec3::new(-32.0, 0.0, -21.0), Vec3::new(-15.0, 0.0, -17.0), Vec3::new(-23.0, 0.0, -9.0)],
        [Vec3::new(0.0, 0.0, -17.0), Vec3::new(5.0, 0.0, -14.0), Vec3::new(-5.0, 0.0, -14.0)],
    ],
    watch: [Vec3::new(31.0, 0.0, 2.0), Vec3::new(-25.0, 0.0, 2.0), Vec3::new(0.0, 0.0, 4.0)],
};

impl Map {
    /// The site around `p`, if any.
    pub fn site_at(&self, p: Vec3) -> Option<usize> {
        self.sites.iter().position(|s| {
            let d = (p - *s).abs();
            d.x < SITE && d.z < SITE && d.y < FLOOR
        })
    }
}

/// Boxes as (centre x, centre z, half x, half z, height).
fn depot() -> Vec<Solid> {
    [
        // the two blocks between the lanes and the middle
        (-16.0, 14.0, 7.0, 8.0, 5.0),
        (16.0, 14.0, 7.0, 8.0, 5.0),
        // gates
        (-5.5, 3.0, 3.5, 0.5, 4.0),
        (5.5, 3.0, 3.5, 0.5, 4.0),
        (-32.0, 0.0, 4.0, 0.75, 4.0),
        (26.0, 0.0, 3.0, 0.75, 4.0),
        (-18.0, -3.0, 5.0, 0.75, 4.0),
        (18.0, -3.0, 5.0, 0.75, 4.0),
        // between the middle and the sites
        (-11.0, -18.0, 2.0, 7.0, 5.0),
        (11.0, -18.0, 2.0, 7.0, 5.0),
        // middle
        (0.0, -12.0, 2.5, 2.0, 2.7),
        // in front of the gates, so that nobody looks through them from spawn to spawn
        (0.0, 8.0, 3.5, 0.75, 2.7),
        (4.0, 13.0, 1.5, 1.5, 1.1),
        (-5.0, 20.0, 1.5, 1.5, 2.7),
        (-3.5, -4.0, 1.0, 1.0, 1.1),
        (0.0, -25.0, 3.0, 0.5, 1.2),
        // site A
        (18.0, -12.5, 1.5, 1.0, 1.1),
        (27.0, -19.5, 1.5, 1.5, 2.7),
        (29.0, -11.0, 2.0, 0.5, 1.2),
        (21.0, -23.5, 3.0, 1.0, 2.7),
        // site B
        (-26.5, -11.5, 1.5, 1.5, 2.7),
        (-17.0, -20.5, 1.0, 1.5, 1.1),
        (-30.0, -18.0, 0.5, 3.0, 1.2),
        (-23.0, -24.0, 3.0, 1.0, 2.7),
        // lanes
        (30.0, 13.0, 1.2, 1.2, 1.1),
        (26.0, 20.0, 1.5, 2.5, 2.7),
        (33.0, 5.0, 1.0, 1.0, 1.1),
        (-31.0, 11.0, 1.5, 1.5, 1.1),
        (-26.0, 19.0, 1.5, 2.5, 2.7),
        (-25.0, 5.0, 1.0, 1.0, 1.1),
    ]
    .into_iter()
    .map(|(x, z, hx, hz, h): (f32, f32, f32, f32, f32)| Solid {
        min: Vec3::new(x - hx, 0.0, z - hz),
        max: Vec3::new(x + hx, h, z + hz),
    })
    .collect()
}
