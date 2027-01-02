//! Borgo, a small Italian hill town for the bomb mode: a market square, a raised churchyard with
//! stairs and a footbridge, a loggia, alleys and a house with one storey.
//!
//! Attackers come from the south (+z), defenders from the north (-z). Site A is the market in the
//! north-east, site B the churchyard in the north-west.

use crate::{Solid, Vec3, raid::{Map, Reach}};

/// Height of the churchyard, the loggia and the bridge between them.
pub const DECK: f32 = 2.8;
/// Steps of every flight of stairs, the landing included.
const STEPS: u32 = 8;
const TREAD: f32 = 0.5;
/// Ceiling height of the house that can be entered.
pub const CEILING: f32 = 3.2;

/// What a solid is made of, so that it can be drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stuff {
    /// Painted house wall, in one of several colours.
    Plaster(usize),
    Stone,
    Wood,
    Barrel,
    /// Market stall with an awning in one of several colours.
    Stall(usize),
    /// Planter with an olive tree.
    Tree,
    /// Cypress in a pot.
    Cypress,
    Basin,
    Well,
}

pub struct Part {
    pub stuff: Stuff,
    pub solid: Solid,
}

/// A tiled roof over a rectangle, resting on walls of the given height.
pub struct Roof {
    pub x: [f32; 2],
    pub z: [f32; 2],
    pub y: f32,
}

/// Houses that cannot be entered, as x and z range, height and colour. Each gets its own roof.
const HOUSES: [([f32; 2], [f32; 2], f32, usize); 24] = [
    // around the town
    ([-36.0, -28.0], [-36.0, -22.0], 8.0, 1),
    ([-36.0, -28.0], [-22.0, -7.0], 6.5, 3),
    ([-36.0, -28.0], [-7.0, 6.0], 7.0, 0),
    ([-36.0, -22.0], [6.0, 20.0], 7.5, 2),
    ([-36.0, -22.0], [20.0, 36.0], 6.3, 4),
    ([28.0, 36.0], [-36.0, -20.0], 7.0, 2),
    ([28.0, 36.0], [-20.0, -6.0], 8.0, 0),
    ([28.0, 36.0], [-6.0, 8.0], 6.5, 4),
    ([23.0, 36.0], [8.0, 22.0], 7.5, 1),
    ([23.0, 36.0], [22.0, 36.0], 6.3, 3),
    ([-28.0, -14.0], [-36.0, -32.0], 7.5, 4),
    ([-14.0, 0.0], [-36.0, -32.0], 6.5, 0),
    ([0.0, 12.0], [-36.0, -32.0], 7.8, 3),
    ([12.0, 28.0], [-36.0, -32.0], 6.4, 1),
    ([-22.0, -6.0], [32.0, 36.0], 7.0, 1),
    ([-6.0, 8.0], [32.0, 36.0], 8.0, 2),
    ([8.0, 23.0], [32.0, 36.0], 6.6, 0),
    // between the lanes
    ([-16.0, -6.0], [16.0, 24.0], 7.0, 3),
    ([8.0, 17.0], [15.0, 24.0], 7.4, 4),
    ([8.0, 17.0], [4.0, 12.0], 6.6, 2),
    ([10.0, 17.0], [-5.0, 1.0], 5.8, 1),
    ([22.0, 28.0], [-28.0, -24.0], 5.6, 3),
    // the chapel in the churchyard and the bell tower
    ([-28.0, -24.0], [-19.0, -11.0], 8.4, 5),
    ([0.0, 6.0], [-22.0, -18.0], 13.0, 5),
];
/// The house over the covered passage into the market, and how high the passage is.
const PASSAGE: ([f32; 2], [f32; 2], f32) = ([6.0, 11.0], [-20.0, -8.0], 7.0);
/// The house that can be entered.
pub const HOME: ([f32; 2], [f32; 2]) = ([-16.0, -6.0], [3.0, 13.0]);
const DOOR: f32 = 2.3;
/// Its walls: x and z range, and openings by where they start and end, their sill and their top.
pub const HOME_WALLS: [([f32; 2], [f32; 2], &[[f32; 4]]); 5] = [
    ([-16.0, -6.0], [3.0, 3.35], &[[-14.2, -12.8, 1.0, 2.2], [-9.3, -7.7, 0.0, DOOR]]),
    ([-16.0, -6.0], [12.65, 13.0], &[[-14.2, -12.8, 1.0, 2.2], [-9.2, -7.8, 1.0, 2.2]]),
    ([-16.0, -15.65], [3.35, 12.65], &[[5.3, 6.7, 1.0, 2.2], [9.7, 11.3, 0.0, DOOR]]),
    ([-6.35, -6.0], [3.35, 12.65], &[[5.7, 7.3, 0.0, DOOR], [9.8, 11.2, 1.0, 2.2]]),
    // between the two rooms
    ([-11.2, -10.9], [3.35, 12.65], &[[7.7, 9.3, 0.0, DOOR]]),
];
/// The roof of the loggia rests at this height.
const LOGGIA: f32 = 5.9;

/// Openings that are arched: x and z range, height at the top, and whether one walks along x.
pub const ARCHES: [([f32; 2], [f32; 2], f32, bool); 2] =
    [([17.0, 23.0], [8.0, 10.0], 3.6, false), (PASSAGE.0, [-15.0, -12.0], 3.0, true)];

pub fn roofs() -> Vec<Roof> {
    let more = [
        (PASSAGE.0, PASSAGE.1, PASSAGE.2),
        (ARCHES[0].0, ARCHES[0].1, 5.6),
        (HOME.0, HOME.1, CEILING + 0.2),
        ([-6.0, 0.0], [-16.0, -8.0], LOGGIA),
    ];
    HOUSES.iter().map(|h| (h.0, h.1, h.2)).chain(more).map(|(x, z, y)| Roof { x, z, y }).collect()
}

#[derive(Default)]
pub(crate) struct Builder(pub(crate) Vec<Part>);

impl Builder {
    pub(crate) fn block(&mut self, stuff: Stuff, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
        let solid = Solid { min: Vec3::new(x[0], y[0], z[0]), max: Vec3::new(x[1], y[1], z[1]) };
        self.0.push(Part { stuff, solid });
    }

    /// Something that stands on the floor at height `c.y`, by half its size and its height.
    pub(crate) fn prop(&mut self, stuff: Stuff, c: [f32; 3], half: [f32; 2], h: f32) {
        self.block(stuff, [c[0] - half[0], c[0] + half[0]], [c[1], c[1] + h], [c[2] - half[1], c[2] + half[1]]);
    }

    /// Stairs up to the deck. They end at `top` and lead there against `away`, a unit step in x or z.
    pub(crate) fn stairs(&mut self, across: [f32; 2], top: f32, away: [f32; 2]) {
        for k in 1..STEPS {
            let h = DECK * k as f32 / STEPS as f32;
            let reach = top + (away[0] + away[1]) * TREAD * (STEPS - k) as f32;
            let along = [top.min(reach), top.max(reach)];
            let (x, z) = if away[0] != 0.0 { (along, across) } else { (across, along) };
            self.block(Stuff::Stone, x, [0.0, h], z);
        }
    }

    /// A wall of the house that can be entered, as in [`HOME_WALLS`].
    fn wall(&mut self, x: [f32; 2], z: [f32; 2], openings: &[[f32; 4]]) {
        let along_x = x[1] - x[0] > z[1] - z[0];
        let run = if along_x { x } else { z };
        let mut piece = |run: [f32; 2], y: [f32; 2]| {
            if run[1] > run[0] && y[1] > y[0] {
                let (x, z) = if along_x { (run, z) } else { (x, run) };
                self.block(Stuff::Plaster(0), x, y, z);
            }
        };
        let mut at = run[0];
        for &[from, to, sill, head] in openings {
            piece([at, from], [0.0, CEILING]);
            piece([from, to], [0.0, sill]);
            piece([from, to], [head, CEILING]);
            at = to;
        }
        piece([at, run[1]], [0.0, CEILING]);
    }
}

/// Everything that stops bodies and bullets, with what it is made of.
pub fn parts() -> Vec<Part> {
    use Stuff::*;
    let mut b = Builder::default();

    // The churchyard comes first, so that maps drawn from above show what stands on it.
    b.block(Stone, [-28.0, -10.0], [0.0, DECK], [-24.0, -6.0]);
    b.block(Stone, [-6.0, 0.0], [0.0, DECK], [-16.0, -8.0]);
    b.block(Stone, [-10.0, -6.0], [DECK - 0.35, DECK], [-13.5, -10.5]);
    b.stairs([-22.0, -17.0], -6.0, [0.0, 1.0]);
    b.stairs([-24.0, -20.0], -24.0, [0.0, -1.0]);
    b.stairs([-23.0, -20.0], -10.0, [1.0, 0.0]);
    b.stairs([-4.0, -1.0], -8.0, [0.0, 1.0]);
    // parapets
    let rail = [DECK, DECK + 0.9];
    for (x, z) in [
        ([-28.0, -22.0], [-6.3, -6.0]),
        ([-17.0, -10.0], [-6.3, -6.0]),
        ([-28.0, -24.0], [-24.0, -23.7]),
        ([-20.0, -10.0], [-24.0, -23.7]),
        ([-10.3, -10.0], [-23.7, -23.0]),
        ([-10.3, -10.0], [-20.0, -13.5]),
        ([-10.3, -10.0], [-10.5, -6.3]),
        // bridge
        ([-10.3, -5.7], [-13.5, -13.25]),
        ([-10.3, -5.7], [-10.75, -10.5]),
        // loggia
        ([-6.0, 0.0], [-16.0, -15.7]),
        ([-0.3, 0.0], [-15.7, -8.0]),
        ([-6.0, -4.0], [-8.3, -8.0]),
        ([-1.0, -0.3], [-8.3, -8.0]),
        ([-6.0, -5.7], [-15.7, -13.5]),
        ([-6.0, -5.7], [-10.5, -8.3]),
    ] {
        b.block(Stone, x, rail, z);
    }
    for (x, z) in [(-5.7, -15.7), (-0.3, -15.7), (-5.7, -8.3), (-0.3, -8.3)] {
        b.prop(Stone, [x, DECK, z], [0.3, 0.3], LOGGIA - 0.3 - DECK);
    }
    b.block(Wood, [-6.0, 0.0], [LOGGIA - 0.3, LOGGIA], [-16.0, -8.0]);

    for (x, z, h, colour) in HOUSES {
        b.block(Plaster(colour), x, [0.0, h], z);
    }
    let (x, z, h) = PASSAGE;
    b.block(Plaster(0), x, [0.0, h], [z[0], ARCHES[1].1[0]]);
    b.block(Plaster(0), x, [0.0, h], [ARCHES[1].1[1], z[1]]);
    b.block(Plaster(0), x, [ARCHES[1].2, h], ARCHES[1].1);
    b.block(Plaster(2), ARCHES[0].0, [ARCHES[0].2, 5.6], ARCHES[0].1);

    // the house with one storey: two rooms, three doors to the outside
    for (x, z, openings) in HOME_WALLS {
        b.wall(x, z, openings);
    }
    b.block(Wood, HOME.0, [CEILING, CEILING + 0.2], HOME.1);
    b.prop(Wood, [-8.4, 0.0, 10.8], [0.9, 0.5], 0.8);
    b.prop(Wood, [-14.9, 0.0, 4.2], [0.6, 0.8], 1.0);

    // market
    b.prop(Stall(0), [14.0, 0.0, -10.5], [1.6, 0.6], 1.0);
    b.prop(Stall(1), [25.6, 0.0, -10.0], [0.6, 1.6], 1.0);
    b.prop(Stall(2), [14.5, 0.0, -21.0], [1.6, 0.6], 1.0);
    b.prop(Stall(0), [25.6, 0.0, -20.0], [0.6, 1.6], 1.0);
    b.prop(Wood, [18.0, 0.0, -18.3], [0.8, 0.8], 1.1);
    b.prop(Wood, [22.6, 0.0, -12.2], [0.7, 0.7], 1.1);
    b.prop(Barrel, [23.8, 0.0, -12.5], [0.4, 0.4], 1.0);
    b.prop(Barrel, [12.0, 0.0, -18.4], [0.4, 0.4], 1.0);
    // churchyard
    b.prop(Well, [-14.5, DECK, -20.0], [0.9, 0.9], 0.9);
    b.prop(Stone, [-13.8, DECK, -9.8], [1.5, 0.4], 0.9);
    b.prop(Wood, [-21.6, DECK, -19.4], [0.8, 0.8], 1.1);
    b.prop(Tree, [-12.8, DECK, -15.8], [0.7, 0.7], 0.6);
    // squares and lanes
    // crates stacked in the two lanes down to where defenders start, so that nobody looks along
    // them from where attackers start
    b.prop(Wood, [-7.2, 0.0, -20.5], [1.3, 1.3], 2.6);
    b.prop(Wood, [1.2, 0.0, -12.0], [1.2, 0.8], 2.6);
    b.prop(Basin, [1.5, 0.0, 3.0], [1.7, 1.7], 0.7);
    b.prop(Stone, [1.5, 0.0, 3.0], [0.3, 0.3], 2.3);
    b.prop(Wood, [4.6, 0.0, 14.5], [1.7, 0.9], 1.3);
    b.prop(Tree, [-4.0, 0.0, 19.0], [0.8, 0.8], 0.7);
    b.prop(Tree, [3.0, 0.0, -9.0], [0.9, 0.9], 0.7);
    b.prop(Barrel, [7.4, 0.0, 17.0], [0.4, 0.4], 1.0);
    b.prop(Barrel, [7.4, 0.0, 18.0], [0.4, 0.4], 1.0);
    b.prop(Wood, [20.5, 0.0, -2.5], [1.1, 0.8], 1.3);
    b.prop(Tree, [25.5, 0.0, 2.5], [0.9, 0.9], 0.7);
    b.prop(Wood, [22.2, 0.0, 15.0], [0.8, 0.8], 1.1);
    b.prop(Barrel, [17.6, 0.0, 20.0], [0.4, 0.4], 1.0);
    b.prop(Tree, [-25.4, 0.0, 1.5], [0.9, 0.9], 0.7);
    b.prop(Stone, [-12.5, 0.0, -2.0], [2.2, 0.35], 1.1);
    b.prop(Wood, [-16.9, 0.0, 19.0], [0.8, 0.8], 1.1);
    b.prop(Barrel, [-21.4, 0.0, 13.0], [0.4, 0.4], 1.0);
    for (x, z) in [(-27.3, -5.3), (-27.3, 5.3), (27.3, -5.3), (27.3, 7.3), (-27.3, -31.3), (27.3, -31.3)] {
        b.prop(Cypress, [x, 0.0, z], [0.4, 0.4], 0.6);
    }
    b.0
}

fn solids() -> Vec<Solid> {
    parts().into_iter().map(|p| p.solid).collect()
}

pub static MAP: Map = Map {
    name: "Borgo",
    about: "a small Italian town with alleys, a market and a raised churchyard",
    half: crate::io::HALF,
    reach: Reach::SMALL,
    solids,
    deck: Some(DECK),
    starts: [Vec3::new(1.0, 0.0, 29.5), Vec3::new(-4.0, 0.0, -30.0)],
    sites: [Vec3::new(20.0, 0.0, -15.0), Vec3::new(-19.0, DECK, -15.0)],
    routes: [
        &[Vec3::new(20.0, 0.0, 5.0), Vec3::new(8.5, 0.0, -6.5), Vec3::new(8.5, 0.0, -13.5)],
        &[Vec3::new(-19.5, 0.0, 0.5), Vec3::new(-8.0, DECK, -12.0), Vec3::new(-8.0, 0.0, -18.0)],
    ],
    posts: [
        [Vec3::new(26.5, 0.0, -22.5), Vec3::new(13.5, 0.0, -18.5), Vec3::new(21.5, 0.0, -9.5)],
        [Vec3::new(-22.5, DECK, -21.5), Vec3::new(-12.5, DECK, -18.5), Vec3::new(-15.5, DECK, -7.5)],
        [Vec3::new(-2.5, DECK, -11.5), Vec3::new(3.5, 0.0, -15.5), Vec3::new(-2.5, 0.0, -18.5)],
    ],
    watch: [Vec3::new(20.0, 0.0, 4.0), Vec3::new(-19.5, 0.0, 1.0), Vec3::new(1.5, 0.0, 6.0)],
};
