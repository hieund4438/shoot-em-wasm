//! Serra, a Mediterranean hill village for the bomb mode: tight stone lanes, a church square on a
//! terrace, a footbridge over the middle lane and a vaulted passage through a house.
//!
//! Attackers come from the south (+z), defenders from the north (-z). Site A is the olive press
//! yard in the north-east, site B the church square in the north-west. It is drawn with the same
//! plaster, tiles and stone as Borgo.

use crate::{
    Solid, Vec3,
    raid::{Map, Reach},
    town::{Builder, DECK, Part, Roof, Stuff},
};

/// Half the side of the square map, in metres.
pub const HALF: f32 = 40.0;

/// Houses that cannot be entered: x and z range, height and colour. Each gets its own roof.
/// Colour 5 is the church and its bell tower.
const HOUSES: [([f32; 2], [f32; 2], f32, usize); 36] = [
    // around the village
    ([-40.0, -35.0], [-40.0, -22.0], 8.0, 1),
    ([-40.0, -35.0], [-22.0, -6.0], 6.5, 3),
    ([-40.0, -35.0], [-6.0, 10.0], 7.0, 0),
    ([-40.0, -35.0], [10.0, 24.0], 7.5, 2),
    ([-40.0, -35.0], [24.0, 40.0], 6.3, 4),
    ([35.0, 40.0], [-40.0, -24.0], 7.0, 2),
    ([35.0, 40.0], [-24.0, -8.0], 8.0, 0),
    ([35.0, 40.0], [-8.0, 8.0], 6.5, 4),
    ([35.0, 40.0], [8.0, 24.0], 7.5, 1),
    ([35.0, 40.0], [24.0, 40.0], 6.3, 3),
    ([-35.0, -14.0], [-40.0, -35.0], 7.5, 4),
    ([-14.0, 6.0], [-40.0, -35.0], 6.5, 0),
    ([6.0, 22.0], [-40.0, -35.0], 7.8, 3),
    ([22.0, 35.0], [-40.0, -35.0], 6.4, 1),
    ([-35.0, -12.0], [35.0, 40.0], 7.0, 1),
    ([-12.0, 10.0], [35.0, 40.0], 8.0, 2),
    ([10.0, 35.0], [35.0, 40.0], 6.6, 0),
    // between the defenders' street and the yard
    ([10.0, 14.0], [-35.0, -24.0], 7.0, 2),
    ([18.0, 27.0], [-20.0, -16.0], 6.2, 4),
    // west of the middle lane
    ([-24.0, -14.0], [-16.0, 2.0], 7.0, 0),
    ([-14.0, -4.0], [-8.0, 2.0], 6.6, 1),
    ([-24.0, -12.0], [6.0, 14.0], 6.5, 3),
    ([-12.0, -4.0], [6.0, 14.0], 7.2, 2),
    // east of the middle lane, on both sides of the vaulted passage
    ([4.0, 15.0], [-8.0, 3.0], 6.8, 2),
    ([19.0, 27.0], [-8.0, 3.0], 7.4, 3),
    ([4.0, 27.0], [7.0, 14.0], 6.6, 1),
    // narrows the east lane
    ([31.0, 35.0], [-2.0, 6.0], 6.4, 0),
    // around the attackers' end
    ([-35.0, -24.0], [24.0, 35.0], 6.8, 2),
    ([27.0, 35.0], [24.0, 35.0], 7.0, 4),
    ([-16.0, -8.0], [26.0, 35.0], 6.4, 0),
    ([8.0, 16.0], [26.0, 35.0], 6.0, 3),
    ([-24.0, -20.0], [16.0, 20.0], 5.4, 4),
    ([20.0, 24.0], [17.0, 21.0], 5.6, 1),
    // a shrine in front of the middle lane, so that nobody looks down it from where attackers start
    ([-5.0, 5.0], [16.0, 19.0], 5.2, 2),
    // the church and its bell tower on the square
    ([-31.0, -23.0], [-35.0, -27.0], 9.0, 5),
    ([-14.0, -10.0], [-35.0, -31.0], 14.0, 5),
];

/// The house over the vaulted passage: x and z range of the passage, where the vault ends and the
/// roof starts.
const PASSAGE: ([f32; 2], [f32; 2], f32, f32) = ([15.0, 19.0], [-4.0, 0.0], 3.0, 6.8);

/// Openings that are arched: x and z range, height at the top, and whether one walks along x.
pub const ARCHES: [([f32; 2], [f32; 2], f32, bool); 1] = [(PASSAGE.0, PASSAGE.1, PASSAGE.2, false)];

pub fn roofs() -> Vec<Roof> {
    let more = [(PASSAGE.0, PASSAGE.1, PASSAGE.3)];
    HOUSES.iter().map(|h| (h.0, h.1, h.2)).chain(more).map(|(x, z, y)| Roof { x, z, y }).collect()
}

/// Everything that stops bodies and bullets, with what it is made of.
pub fn parts() -> Vec<Part> {
    use Stuff::*;
    let mut b = Builder::default();

    // The terraces come first, so that maps drawn from above show what stands on them: the church
    // square, the footbridge over the middle lane and its two ends.
    b.block(Stone, [-35.0, -10.0], [0.0, DECK], [-35.0, -16.0]);
    b.block(Stone, [-14.0, -4.0], [0.0, DECK], [-16.0, -8.0]);
    b.block(Stone, [-4.0, 4.0], [DECK - 0.35, DECK], [-16.0, -8.0]);
    b.block(Stone, [4.0, 12.0], [0.0, DECK], [-16.0, -8.0]);
    b.stairs([-26.0, -21.0], -10.0, [1.0, 0.0]);
    b.stairs([-33.0, -28.0], -16.0, [0.0, 1.0]);
    b.stairs([-14.0, -10.0], 12.0, [1.0, 0.0]);
    b.stairs([5.0, 10.0], -16.0, [0.0, -1.0]);
    let rail = [DECK, DECK + 0.9];
    for (x, z) in [
        // church square
        ([-35.0, -33.0], [-16.35, -16.0]),
        ([-28.0, -14.0], [-16.35, -16.0]),
        ([-10.35, -10.0], [-31.0, -26.0]),
        ([-10.35, -10.0], [-21.0, -16.0]),
        // the west end of the bridge
        ([-14.0, -13.65], [-16.0, -8.0]),
        ([-14.0, -4.0], [-8.35, -8.0]),
        ([-10.0, -4.0], [-16.0, -15.65]),
        // the bridge
        ([-4.0, 4.0], [-16.0, -15.65]),
        ([-4.0, 4.0], [-8.35, -8.0]),
        // the east end
        ([4.0, 5.0], [-16.0, -15.65]),
        ([10.0, 12.0], [-16.0, -15.65]),
        ([4.0, 12.0], [-8.35, -8.0]),
        ([11.65, 12.0], [-16.0, -14.0]),
        ([11.65, 12.0], [-10.0, -8.35]),
    ] {
        b.block(Stone, x, rail, z);
    }

    for (x, z, h, colour) in HOUSES {
        b.block(Plaster(colour), x, [0.0, h], z);
    }
    let (x, z, vault, roof) = PASSAGE;
    b.block(Plaster(0), x, [vault, roof], z);

    // Site B, the church square.
    b.prop(Basin, [-18.0, DECK, -24.0], [1.3, 1.3], 0.7);
    b.prop(Wood, [-27.0, DECK, -20.0], [0.9, 0.9], 1.1);
    b.prop(Stone, [-17.0, DECK, -29.5], [1.5, 0.4], 0.9);
    b.prop(Tree, [-33.0, DECK, -24.0], [0.7, 0.7], 0.6);
    for (x, z) in [(-33.6, -17.4), (-21.6, -26.4)] {
        b.prop(Cypress, [x, DECK, z], [0.4, 0.4], 0.6);
    }

    // Site A, the olive press yard.
    b.prop(Stall(0), [20.0, 0.0, -30.0], [1.6, 0.6], 1.0);
    b.prop(Stall(1), [31.0, 0.0, -22.0], [0.6, 1.6], 1.0);
    b.prop(Well, [28.0, 0.0, -31.0], [0.9, 0.9], 0.9);
    b.prop(Wood, [21.0, 0.0, -23.0], [0.8, 0.8], 1.1);
    b.prop(Wood, [30.0, 0.0, -27.0], [0.7, 0.7], 1.1);
    b.prop(Barrel, [33.0, 0.0, -33.0], [0.4, 0.4], 1.0);
    b.prop(Barrel, [32.1, 0.0, -33.0], [0.4, 0.4], 1.0);
    b.prop(Tree, [17.0, 0.0, -32.0], [0.9, 0.9], 0.7);

    // The defenders' street.
    b.prop(Tree, [-3.0, 0.0, -21.0], [0.8, 0.8], 0.7);
    for x in [-7.5, 7.5] {
        b.prop(Cypress, [x, 0.0, -33.8], [0.4, 0.4], 0.6);
    }
    b.prop(Wood, [16.0, 0.0, -24.5], [0.7, 0.7], 1.1);

    // Lanes.
    b.prop(Wood, [2.5, 0.0, 4.0], [0.8, 0.8], 1.1);
    b.prop(Barrel, [-3.0, 0.0, -2.0], [0.4, 0.4], 1.0);
    b.prop(Wood, [22.0, 0.0, -12.0], [0.9, 0.9], 1.1);
    b.prop(Barrel, [26.0, 0.0, -14.5], [0.4, 0.4], 1.0);
    b.prop(Wood, [29.0, 0.0, -6.0], [0.8, 0.8], 1.1);
    b.prop(Barrel, [33.5, 0.0, 10.0], [0.4, 0.4], 1.0);
    b.prop(Wood, [-27.0, 0.0, 0.0], [0.8, 0.8], 1.1);
    b.prop(Barrel, [-34.0, 0.0, 8.0], [0.4, 0.4], 1.0);
    b.prop(Barrel, [-9.0, 0.0, 4.0], [0.4, 0.4], 1.0);

    // Where attackers start.
    b.prop(Basin, [10.0, 0.0, 22.0], [1.5, 1.5], 0.7);
    b.prop(Stone, [10.0, 0.0, 22.0], [0.3, 0.3], 2.3);
    b.prop(Tree, [-14.0, 0.0, 19.0], [0.9, 0.9], 0.7);
    b.prop(Tree, [14.0, 0.0, 20.0], [0.9, 0.9], 0.7);
    b.prop(Stall(2), [-29.0, 0.0, 20.0], [0.6, 1.6], 1.0);
    b.prop(Wood, [29.5, 0.0, 18.0], [0.8, 0.8], 1.1);
    for (x, z) in [(-7.6, 25.6), (7.6, 25.6), (-23.6, 23.6), (26.6, 23.6)] {
        b.prop(Cypress, [x, 0.0, z], [0.4, 0.4], 0.6);
    }
    b.0
}

fn solids() -> Vec<Solid> {
    parts().into_iter().map(|p| p.solid).collect()
}

pub static MAP: Map = Map {
    name: "Serra",
    about: "a Mediterranean hill village with stone lanes, a church square and a footbridge over the middle lane",
    half: HALF,
    reach: Reach { sight: 53.0, alarm: 23.0, fog: [38.0, 200.0], shadow: 61.0 },
    solids,
    deck: Some(DECK),
    starts: [Vec3::new(0.0, 0.0, 30.0), Vec3::new(0.0, 0.0, -30.0)],
    sites: [Vec3::new(25.0, 0.0, -27.0), Vec3::new(-24.0, DECK, -21.0)],
    routes: [
        &[Vec3::new(31.0, 0.0, -6.0), Vec3::new(17.0, 0.0, -2.0), Vec3::new(0.0, 0.0, -12.0)],
        &[Vec3::new(-30.0, 0.0, 0.0), Vec3::new(-14.0, 0.0, 4.0), Vec3::new(0.0, DECK, -12.0)],
    ],
    posts: [
        [Vec3::new(33.0, 0.0, -30.0), Vec3::new(17.0, 0.0, -28.0), Vec3::new(32.0, 0.0, -19.0)],
        [Vec3::new(-33.0, DECK, -31.0), Vec3::new(-16.0, DECK, -33.0), Vec3::new(-30.0, DECK, -18.0)],
        [Vec3::new(-6.0, 0.0, -19.0), Vec3::new(2.0, 0.0, -19.0), Vec3::new(12.0, 0.0, -19.0)],
    ],
    watch: [Vec3::new(24.0, 0.0, -12.0), Vec3::new(-30.0, 0.0, -10.0), Vec3::new(0.0, 0.0, 2.0)],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{nav::Grid, overlaps, raid::TEAM};

    #[test]
    fn spawns_are_clear_and_the_bridge_and_passage_are_open() {
        let solids = solids();
        let grid = Grid::new(&solids, HALF, true);
        for start in MAP.starts {
            for slot in 0..TEAM {
                let p = start + Vec3::X * (slot as f32 * 2.4 - 4.8);
                assert!(!solids.iter().any(|s| overlaps(p, s)), "spawn slot {slot} blocked at {p}");
                assert!(grid.spot(p).is_some(), "spawn slot {slot} off the grid at {p}");
            }
        }
        // Under the bridge and over it are both places to stand, and both are reached.
        for y in [0.0, DECK] {
            let p = Vec3::new(0.0, y, -12.0);
            let way = grid.path(MAP.starts[0], p);
            assert!(way.first().is_some_and(|q| (q.y - y).abs() < 0.01), "no way to {p}: {way:?}");
        }
        // The bridge leads from the yard side to the church square.
        let over = grid.path(Vec3::new(14.0, 0.0, -12.0), MAP.sites[1]);
        assert!(over.iter().any(|p| p.x.abs() < 3.0 && (p.y - DECK).abs() < 0.01), "{over:?}");
        // The vaulted passage goes through.
        let through = grid.path(Vec3::new(17.0, 0.0, 5.0), Vec3::new(17.0, 0.0, -10.0));
        assert!(!through.is_empty() && through.len() < 25, "{through:?}");
    }
}
