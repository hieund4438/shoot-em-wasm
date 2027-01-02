//! Medina, a walled desert market town for the bomb mode: narrow alleys, a covered bazaar down the
//! middle, a rampart walk on the west and a palace courtyard with a raised gallery.
//!
//! Attackers come from the south (+z), defenders from the north (-z). Site A is the palace
//! courtyard in the north-east, site B the market square in the north-west. It is drawn with the
//! same sandstone, crates and palms as Dust.

use crate::{
    Solid, Vec3,
    dust::{Builder, DECK, Part, Stuff},
    raid::{Map, Reach},
};

/// Half the side of the square map, in metres.
pub const HALF: f32 = 44.0;
/// Where lintels over doorways end, and the top of the walls they sit in.
const WALL: f32 = 6.4;

/// Openings with arched lintels: x range, z range, top height, and whether one walks along x.
pub const ARCHES: [([f32; 2], [f32; 2], f32, bool); 4] = [
    // from the east alley into the courtyard
    ([32.0, 38.0], [-18.0, -16.0], 3.8, false),
    // from the square into the courtyard and into the market
    ([14.0, 16.0], [-29.0, -24.0], 3.6, true),
    ([-16.0, -14.0], [-29.0, -24.0], 3.6, true),
    // from the west lane into the market
    ([-38.0, -33.0], [-18.0, -16.0], 3.8, false),
];

/// Houses that cannot be entered: x range, z range, height and tone.
const HOUSES: [([f32; 2], [f32; 2], f32, usize); 28] = [
    // the town wall, in segments of different height
    ([-44.0, -40.0], [-44.0, -20.0], 8.0, 0),
    ([-44.0, -40.0], [-20.0, 4.0], 7.2, 2),
    ([-44.0, -40.0], [4.0, 28.0], 7.8, 1),
    ([-44.0, -40.0], [28.0, 44.0], 7.0, 3),
    ([40.0, 44.0], [-44.0, -20.0], 8.4, 1),
    ([40.0, 44.0], [-20.0, 4.0], 7.0, 3),
    ([40.0, 44.0], [4.0, 28.0], 7.6, 0),
    ([40.0, 44.0], [28.0, 44.0], 7.2, 2),
    ([-40.0, -14.0], [-44.0, -40.0], 7.4, 3),
    ([-14.0, 14.0], [-44.0, -40.0], 8.2, 0),
    ([14.0, 40.0], [-44.0, -40.0], 8.0, 2),
    ([-40.0, -12.0], [40.0, 44.0], 7.0, 1),
    ([-12.0, 12.0], [40.0, 44.0], 8.0, 3),
    ([12.0, 40.0], [40.0, 44.0], 7.4, 0),
    // the mosque in the square, with a dome; wide enough that nobody looks past it from the gate
    // to where defenders start
    ([-9.0, 9.0], [-24.0, -16.0], 7.0, 2),
    // at the north end of the bazaar
    ([-14.0, -6.0], [-12.0, -8.0], 6.0, 1),
    ([6.0, 14.0], [-12.0, -8.0], 6.0, 3),
    // west of the bazaar, with an alley between
    ([-30.0, -6.0], [-8.0, 6.0], 6.8, 1),
    ([-30.0, -6.0], [10.0, 24.0], 7.2, 3),
    // east of the bazaar, with an alley between
    ([6.0, 32.0], [-8.0, 2.0], 7.0, 2),
    ([6.0, 32.0], [6.0, 24.0], 6.6, 0),
    // narrows the east alley
    ([36.0, 40.0], [2.0, 10.0], 6.4, 1),
    // around the gate where attackers come in
    ([-40.0, -26.0], [30.0, 40.0], 6.6, 2),
    ([26.0, 40.0], [30.0, 40.0], 6.8, 3),
    ([-22.0, -14.0], [32.0, 40.0], 6.2, 0),
    ([14.0, 22.0], [32.0, 40.0], 6.2, 1),
    // a lodge on each side of the north wall
    ([-40.0, -34.0], [-40.0, -38.0], 5.6, 2),
    ([34.0, 40.0], [-40.0, -38.0], 5.6, 3),
];

/// Domes on the roofs: centre at the top of the wall under them, and radius.
pub const DOMES: [([f32; 3], f32); 4] = [
    ([0.0, 7.0, -20.0], 3.8),
    ([-19.0, 6.8, -1.0], 2.4),
    ([19.0, 6.6, 15.0], 2.2),
    ([27.0, 8.0, -42.0], 2.0),
];

/// Everything that stops bodies and bullets, with what it is made of.
pub fn parts() -> Vec<Part> {
    use Stuff::*;
    let mut b = Builder::default();

    // Raised parts first, so that maps drawn from above show what stands on them.
    // The gallery along the north of the courtyard.
    b.block(Stone, [16.0, 40.0], [0.0, DECK], [-40.0, -34.0]);
    b.stairs([16.5, 19.5], -34.0, [0.0, 1.0]);
    b.stairs([26.0, 30.0], -34.0, [0.0, 1.0]);
    // The rampart walk along the west lane.
    b.block(Stone, [-40.0, -36.0], [0.0, DECK], [-12.0, 16.0]);
    b.stairs([-40.0, -36.0], 16.0, [0.0, 1.0]);
    b.stairs([-40.0, -36.0], -12.0, [0.0, -1.0]);
    let rail = [DECK, DECK + 0.9];
    for (x, z) in [([19.5, 26.0], [-34.35, -34.0]), ([30.0, 40.0], [-34.35, -34.0]), ([-36.35, -36.0], [-12.0, 16.0])] {
        b.block(Stone, x, rail, z);
    }

    for (x, z, h, tone) in HOUSES {
        b.block(Sand(tone), x, [0.0, h], z);
    }

    // The courtyard walls: a door and an arch in the south, a gate in the west.
    for x in [[16.0, 18.0], [21.0, 32.0], [38.0, 40.0]] {
        b.block(Sand(1), x, [0.0, WALL], [-18.0, -16.0]);
    }
    b.block(Sand(1), [18.0, 21.0], [3.2, WALL], [-18.0, -16.0]);
    b.block(Sand(1), ARCHES[0].0, [ARCHES[0].2, WALL], ARCHES[0].1);
    for z in [[-40.0, -29.0], [-24.0, -18.0]] {
        b.block(Sand(1), [14.0, 16.0], [0.0, WALL], z);
    }
    b.block(Sand(1), ARCHES[1].0, [ARCHES[1].2, WALL], ARCHES[1].1);
    // The market walls, the same way round.
    for x in [[-40.0, -38.0], [-33.0, -22.0], [-19.0, -16.0]] {
        b.block(Sand(0), x, [0.0, WALL], [-18.0, -16.0]);
    }
    b.block(Sand(0), [-22.0, -19.0], [3.2, WALL], [-18.0, -16.0]);
    b.block(Sand(0), ARCHES[3].0, [ARCHES[3].2, WALL], ARCHES[3].1);
    for z in [[-40.0, -29.0], [-24.0, -18.0]] {
        b.block(Sand(0), [-16.0, -14.0], [0.0, WALL], z);
    }
    b.block(Sand(0), ARCHES[2].0, [ARCHES[2].2, WALL], ARCHES[2].1);

    // The roof of the bazaar, with stalls along its walls.
    b.block(Sand(2), [-6.0, 6.0], [4.2, 5.6], [-2.0, 18.0]);
    for z in [1.0, 8.5, 14.5] {
        b.prop(Crate, [-5.2, 0.0, z], [0.6, 1.2], 1.0);
    }
    for z in [4.5, 11.5] {
        b.prop(Crate, [5.2, 0.0, z], [0.6, 1.4], 1.0);
    }
    b.prop(Barrel, [4.9, 0.0, 16.5], [0.4, 0.4], 1.0);

    // Site A: a fountain, columns and crates in the courtyard, cover on the gallery.
    b.prop(Stone, [31.0, 0.0, -24.0], [1.3, 1.3], 0.8);
    for z in [-30.0, -26.0, -22.0] {
        b.prop(Stone, [38.0, 0.0, z], [0.35, 0.35], 4.0);
    }
    b.prop(Crate, [21.0, 0.0, -21.0], [1.0, 1.0], 1.2);
    b.prop(Crate, [34.5, 0.0, -29.5], [1.1, 1.1], 1.2);
    b.prop(Barrel, [23.0, 0.0, -31.0], [0.45, 0.45], 1.0);
    b.prop(Palm, [18.5, 0.0, -27.0], [0.9, 0.9], 0.7);
    b.prop(Crate, [33.0, DECK, -38.2], [1.0, 1.0], 1.1);
    b.prop(Crate, [24.0, DECK, -38.5], [1.2, 0.8], 1.1);

    // Site B: stalls, a cart and palms in the market.
    b.prop(Crate, [-31.0, 0.0, -24.0], [1.2, 1.2], 1.2);
    b.prop(Crate, [-22.0, 0.0, -33.0], [1.4, 1.0], 1.2);
    b.prop(Metal(1), [-36.0, 0.0, -30.0], [1.6, 2.6], 1.4);
    b.prop(Crate, [-27.0, 0.0, -36.0], [1.5, 1.0], 2.2);
    b.prop(Palm, [-24.0, 0.0, -21.0], [0.9, 0.9], 0.7);
    b.prop(Barrel, [-38.0, 0.0, -37.0], [0.45, 0.45], 1.0);
    b.prop(Barrel, [-19.0, 0.0, -27.5], [0.45, 0.45], 1.0);

    // The square and the alleys to the sites.
    b.prop(Crate, [-10.5, 0.0, -27.5], [1.2, 1.2], 1.2);
    b.prop(Palm, [10.5, 0.0, -27.5], [0.9, 0.9], 0.7);
    b.prop(Barrel, [11.5, 0.0, -31.0], [0.45, 0.45], 1.0);
    b.prop(Crate, [-11.0, 0.0, -30.0], [1.0, 1.0], 1.1);
    b.prop(Crate, [-25.0, 0.0, -10.5], [1.1, 1.1], 1.2);
    b.prop(Crate, [27.0, 0.0, -10.5], [1.1, 1.1], 1.2);

    // The lanes to either side.
    b.prop(Metal(0), [34.5, 0.0, 16.0], [1.2, 2.0], 1.6);
    b.prop(Crate, [37.5, 0.0, -6.0], [1.0, 1.0], 1.2);
    b.prop(Barrel, [33.0, 0.0, -12.0], [0.45, 0.45], 1.0);
    b.prop(Crate, [-31.0, 0.0, -2.0], [0.9, 0.9], 1.2);
    b.prop(Barrel, [-33.0, 0.0, 21.0], [0.45, 0.45], 1.0);

    // Around the attackers' gate.
    b.prop(Palm, [-10.0, 0.0, 28.0], [1.0, 1.0], 0.7);
    b.prop(Palm, [10.0, 0.0, 28.0], [1.0, 1.0], 0.7);
    b.prop(Crate, [-20.0, 0.0, 27.0], [1.2, 1.2], 1.2);
    b.prop(Crate, [22.0, 0.0, 27.5], [1.4, 1.0], 1.2);
    b.prop(Barrel, [-2.0, 0.0, 39.2], [0.45, 0.45], 1.0);

    b.0
}

fn solids() -> Vec<Solid> {
    parts().into_iter().map(|p| p.solid).collect()
}

pub static MAP: Map = Map {
    name: "Medina",
    about: "a walled desert market town with a covered bazaar, a rampart walk and a palace courtyard",
    half: HALF,
    reach: Reach { sight: 59.0, alarm: 25.0, fog: [40.0, 205.0], shadow: 66.0 },
    solids,
    deck: Some(DECK),
    starts: [Vec3::new(0.0, 0.0, 35.0), Vec3::new(0.0, 0.0, -35.0)],
    sites: [Vec3::new(25.0, 0.0, -25.0), Vec3::new(-27.0, 0.0, -28.0)],
    routes: [
        &[Vec3::new(34.0, 0.0, 4.0), Vec3::new(22.0, 0.0, -12.0), Vec3::new(10.0, 0.0, -26.0)],
        &[Vec3::new(-34.0, 0.0, 4.0), Vec3::new(-22.0, 0.0, -12.0), Vec3::new(-38.0, DECK, 0.0)],
    ],
    posts: [
        [Vec3::new(21.0, DECK, -37.0), Vec3::new(36.0, 0.0, -32.0), Vec3::new(36.5, 0.0, -20.0)],
        [Vec3::new(-37.0, 0.0, -35.0), Vec3::new(-19.0, 0.0, -37.0), Vec3::new(-35.0, 0.0, -21.0)],
        [Vec3::new(-9.0, 0.0, -14.0), Vec3::new(9.0, 0.0, -14.5), Vec3::new(0.0, 0.0, -6.0)],
    ],
    watch: [Vec3::new(30.0, 0.0, -13.0), Vec3::new(-30.0, 0.0, -13.0), Vec3::new(0.0, 0.0, -6.0)],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{nav::Grid, overlaps, raid::TEAM};

    #[test]
    fn spawns_are_clear_and_every_way_in_is_open() {
        let solids = solids();
        let grid = Grid::new(&solids, HALF, true);
        for start in MAP.starts {
            for slot in 0..TEAM {
                let p = start + Vec3::X * (slot as f32 * 2.4 - 4.8);
                assert!(!solids.iter().any(|s| overlaps(p, s)), "spawn slot {slot} blocked at {p}");
                assert!(grid.spot(p).is_some(), "spawn slot {slot} off the grid at {p}");
            }
        }
        // Each doorway and arch into a site can be walked through.
        for (from, to) in [
            (Vec3::new(36.0, 0.0, -12.0), Vec3::new(35.0, 0.0, -21.0)),
            (Vec3::new(19.5, 0.0, -12.0), Vec3::new(19.5, 0.0, -21.0)),
            (Vec3::new(10.0, 0.0, -26.5), Vec3::new(19.0, 0.0, -26.5)),
            (Vec3::new(-10.0, 0.0, -26.5), Vec3::new(-19.0, 0.0, -26.5)),
            (Vec3::new(-20.5, 0.0, -12.0), Vec3::new(-20.5, 0.0, -21.0)),
            (Vec3::new(-34.0, 0.0, -12.0), Vec3::new(-35.5, 0.0, -21.0)),
        ] {
            let way = grid.path(from, to);
            assert!(!way.is_empty() && way.len() < 20, "{from} to {to}: {way:?}");
        }
        // The rampart walk and the gallery can be reached from the ground.
        for p in [Vec3::new(-38.0, DECK, 8.0), Vec3::new(35.0, DECK, -37.0)] {
            let way = grid.path(MAP.starts[0], p);
            assert!(way.first().is_some_and(|q| (q.y - DECK).abs() < 0.01), "no way to {p}: {way:?}");
        }
    }
}
