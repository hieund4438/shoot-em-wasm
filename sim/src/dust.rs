//! Dust, a desert sandstone town inspired by classic 5v5 bomb maps: Long A and Pit on the east,
//! Mid with double doors and an elevated catwalk/overpass in the centre, and B Tunnels leading into
//! Site B on the west.
//!
//! Attackers come from the south (+z), defenders from the north (-z). Site A sits on the raised
//! plateau in the north-east, Site B in the walled courtyard in the north-west.

use crate::{Solid, Vec3, raid::{Map, Reach}};

/// Half the side of the square map, in metres (100 m × 100 m).
pub const HALF: f32 = 50.0;
/// Height of Site A, Catwalk and the Short A overpass above CT Spawn.
pub const DECK: f32 = 2.8;
/// Steps of every ramp/stair flight, the landing included.
const STEPS: u32 = 8;
const TREAD: f32 = 0.5;

/// What a solid is made of, so that the renderer can style it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stuff {
    /// Sun-baked sandstone plaster wall, in one of several warm tones.
    Sand(usize),
    /// Carved stone blocks for stairs, ramps, decks and parapets.
    Stone,
    /// Wooden crates and pallets.
    Crate,
    /// Tall wooden double doors (Mid Doors, Long Doors, B Doors).
    Door,
    /// Corrugated steel cargo container or car cover.
    Metal(usize),
    /// Oil drum / barrel.
    Barrel,
    /// Planter with a desert palm tree.
    Palm,
}

pub struct Part {
    pub stuff: Stuff,
    pub solid: Solid,
}

/// Openings with arched stone lintels: x range, z range, top height, and whether one walks along x.
pub const ARCHES: [([f32; 2], [f32; 2], f32, bool); 5] = [
    // Mid Doors
    ([-3.5, 1.5], [-14.0, -12.6], 3.6, false),
    // B Tunnel exit into Site B
    ([-38.0, -32.0], [-12.6, -12.0], 3.6, false),
    // Upper Tunnels south entrance
    ([-39.0, -31.0], [21.4, 22.0], 3.6, false),
    // B Doors
    ([-22.0, -20.5], [-25.5, -20.5], 3.6, true),
    // Long Doors exit onto Long A
    ([29.4, 30.0], [21.5, 25.5], 3.4, true),
];

/// Large solid buildings (perimeter and lane dividers): x range, z range, height, sand tone.
pub const BUILDINGS: [([f32; 2], [f32; 2], f32, usize); 28] = [
    // West perimeter
    ([-50.0, -46.0], [-50.0, -32.0], 8.2, 0),
    ([-50.0, -46.0], [-32.0, -12.0], 7.0, 2),
    ([-50.0, -46.0], [-12.0, 12.0], 7.6, 1),
    ([-50.0, -46.0], [12.0, 32.0], 6.8, 3),
    ([-50.0, -46.0], [32.0, 50.0], 8.0, 0),
    // East perimeter
    ([46.0, 50.0], [-50.0, -28.0], 8.6, 1),
    ([46.0, 50.0], [-28.0, -6.0], 7.2, 0),
    ([46.0, 50.0], [-6.0, 16.0], 8.0, 2),
    ([46.0, 50.0], [16.0, 34.0], 7.0, 3),
    ([46.0, 50.0], [34.0, 50.0], 7.8, 1),
    // North perimeter
    ([-46.0, -26.0], [-50.0, -46.0], 7.4, 2),
    ([-26.0, -8.0], [-50.0, -40.0], 7.8, 0),
    ([-8.0, 18.0], [-50.0, -38.0], 7.4, 3),
    ([18.0, 34.0], [-50.0, -46.0], 8.0, 1),
    ([34.0, 46.0], [-50.0, -46.0], 9.2, 0),
    // South perimeter
    ([-46.0, -24.0], [36.0, 50.0], 7.2, 1),
    ([-24.0, -6.0], [46.0, 50.0], 7.6, 0),
    ([-6.0, 10.0], [46.0, 50.0], 8.4, 2),
    ([10.0, 28.0], [46.0, 50.0], 7.0, 3),
    ([28.0, 46.0], [32.0, 50.0], 7.4, 1),
    // T Spawn houses flanking Suicide
    ([-18.0, -4.0], [28.0, 35.0], 6.4, 2),
    ([2.0, 18.0], [28.0, 35.0], 6.6, 0),
    // Mid / Long A divider
    ([12.0, 28.0], [-16.0, 2.0], 7.6, 1),
    ([12.0, 28.0], [2.0, 18.0], 6.8, 3),
    // Mid / B Tunnels dividers (north & south of Lower Tunnels)
    ([-20.5, -8.0], [-16.0, -6.0], 6.6, 0),
    ([-26.0, -20.5], [-12.0, -6.0], 6.6, 2),
    ([-26.0, -8.0], [1.0, 18.0], 6.8, 1),
    // Seal between Long House and Pit backdrop
    ([28.0, 30.0], [30.0, 32.0], 6.4, 2),
];

/// Decorative rooftop domes and a skyline minaret on perimeter buildings.
pub const DOMES: [([f32; 3], f32); 4] = [
    ([40.0, 9.2, -48.0], 2.2),
    ([-48.0, 8.2, -40.0], 2.0),
    ([2.0, 8.4, 48.0], 2.1),
    ([20.0, 7.6, -7.0], 2.4),
];

#[derive(Default)]
pub(crate) struct Builder(pub(crate) Vec<Part>);

impl Builder {
    pub(crate) fn block(&mut self, stuff: Stuff, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
        let solid = Solid { min: Vec3::new(x[0], y[0], z[0]), max: Vec3::new(x[1], y[1], z[1]) };
        self.0.push(Part { stuff, solid });
    }

    pub(crate) fn prop(&mut self, stuff: Stuff, c: [f32; 3], half: [f32; 2], h: f32) {
        self.block(stuff, [c[0] - half[0], c[0] + half[0]], [c[1], c[1] + h], [c[2] - half[1], c[2] + half[1]]);
    }

    /// Ramp/stairs up to `DECK`. Ends at `top` and descends along `away` (a unit step in x or z).
    pub(crate) fn stairs(&mut self, across: [f32; 2], top: f32, away: [f32; 2]) {
        for k in 1..STEPS {
            let h = DECK * k as f32 / STEPS as f32;
            let reach = top + (away[0] + away[1]) * TREAD * (STEPS - k) as f32;
            let along = [top.min(reach), top.max(reach)];
            let (x, z) = if away[0] != 0.0 { (along, across) } else { (across, along) };
            self.block(Stuff::Stone, x, [0.0, h], z);
        }
    }
}

/// Everything that stops bodies and bullets, with what it is made of.
pub fn parts() -> Vec<Part> {
    use Stuff::*;
    let mut b = Builder::default();

    // ---- Upper level (Site A plateau, Catwalk, Short A overpass) first for top-down minimap ----
    // Site A plateau
    b.block(Stone, [18.0, 46.0], [0.0, DECK], [-46.0, -26.0]);
    // Short A overpass bridge across CT Spawn (walkable underneath)
    b.block(Stone, [6.0, 18.0], [DECK - 0.35, DECK], [-30.0, -26.0]);
    // Catwalk north bridge (walkable underneath from CT Mid to Long A Cross)
    b.block(Stone, [6.0, 12.0], [DECK - 0.35, DECK], [-26.0, -16.0]);
    // Support column under inner corner of the overpass
    b.block(Stone, [11.3, 12.0], [0.0, DECK - 0.35], [-26.0, -25.3]);
    // Catwalk south deck (solid masonry forming Mid's east wall)
    b.block(Stone, [6.0, 12.0], [0.0, DECK], [-16.0, 12.0]);

    // Ramps / stairs up to DECK
    // A Ramp (Long A -> Site A)
    b.stairs([35.0, 45.0], -26.0, [0.0, 1.0]);
    // CT-to-A Stairs (CT Spawn -> Site A)
    b.stairs([-36.5, -31.5], 18.0, [-1.0, 0.0]);
    // Catwalk Stairs (Top Mid -> Catwalk)
    b.stairs([6.5, 11.5], 12.0, [0.0, 1.0]);

    // Parapets on Site A, Short A and Catwalk
    let rail = [DECK, DECK + 0.9];
    for (x, z) in [
        // Site A south edge overlooking CT Cross & Long
        ([18.0, 35.0], [-26.35, -26.0]),
        // Site A west edge overlooking CT Spawn
        ([18.0, 18.35], [-46.0, -36.5]),
        ([18.0, 18.35], [-31.5, -30.0]),
        // Short A overpass rails
        ([6.0, 18.0], [-30.0, -29.65]),
        ([12.0, 18.0], [-26.35, -26.0]),
        // Catwalk west rail (gap at z 1.0..3.4 for the Xbox jump)
        ([6.0, 6.35], [-29.65, 1.0]),
        ([6.0, 6.35], [3.4, 12.0]),
        // Catwalk east rail over CT Cross
        ([11.65, 12.0], [-26.0, -16.0]),
    ] {
        b.block(Stone, x, rail, z);
    }

    // ---- Perimeter & lane-dividing buildings ----
    for (x, z, h, tone) in BUILDINGS {
        b.block(Sand(tone), x, [0.0, h], z);
    }

    // ---- Mid Doors (double wooden doors in a sandstone archway) ----
    b.block(Sand(0), [-8.0, -3.5], [0.0, 6.4], [-14.0, -12.6]);
    b.block(Sand(0), [1.5, 6.0], [0.0, 6.4], [-14.0, -12.6]);
    b.block(Sand(0), [-3.5, 1.5], [3.6, 6.4], [-14.0, -12.6]);
    b.block(Door, [-3.5, -2.5], [0.0, 3.6], [-13.5, -13.1]);
    b.block(Door, [0.5, 1.5], [0.0, 3.6], [-13.5, -13.1]);
    // A wall a few steps before and after the doors, so that nobody looks through them from spawn
    // to spawn.
    b.block(Sand(0), [-4.5, 2.5], [0.0, 3.2], [-23.6, -22.4]);
    b.block(Sand(0), [-4.5, 2.5], [0.0, 3.2], [-8.0, -6.8]);

    // ---- Long House / Long Doors (Bedroom) ----
    // North wall (flush with Mid/Long divider)
    b.block(Sand(2), [18.0, 30.0], [0.0, 5.8], [18.0, 18.6]);
    // South wall with T-side entry (x 22..26)
    b.block(Sand(2), [18.0, 22.0], [0.0, 5.8], [29.4, 30.0]);
    b.block(Sand(2), [26.0, 30.0], [0.0, 5.8], [29.4, 30.0]);
    b.block(Sand(2), [22.0, 26.0], [3.4, 5.8], [29.4, 30.0]);
    // West wall with Top Mid entry (z 21.5..25.5)
    b.block(Sand(2), [18.0, 18.6], [0.0, 5.8], [18.6, 21.5]);
    b.block(Sand(2), [18.0, 18.6], [0.0, 5.8], [25.5, 29.4]);
    b.block(Sand(2), [18.0, 18.6], [3.4, 5.8], [21.5, 25.5]);
    // East wall with Long A Double Doors (z 21.5..25.5)
    b.block(Sand(2), [29.4, 30.0], [0.0, 5.8], [18.6, 21.5]);
    b.block(Sand(2), [29.4, 30.0], [0.0, 5.8], [25.5, 29.4]);
    b.block(Sand(2), [29.4, 30.0], [3.4, 5.8], [21.5, 25.5]);
    b.block(Door, [29.5, 29.9], [0.0, 3.4], [21.5, 22.0]);
    b.block(Door, [29.5, 29.9], [0.0, 3.4], [25.0, 25.5]);
    // Roof over Long House
    b.block(Sand(2), [18.0, 30.0], [4.0, 5.8], [18.0, 30.0]);

    // ---- Upper & Lower B Tunnels ----
    // Upper Tunnels south entrance wall (opening x -39..-31)
    b.block(Sand(3), [-46.0, -39.0], [0.0, 5.8], [21.4, 22.0]);
    b.block(Sand(3), [-31.0, -26.0], [0.0, 5.8], [21.4, 22.0]);
    b.block(Sand(3), [-39.0, -31.0], [3.6, 5.8], [21.4, 22.0]);
    // Upper Tunnels east wall (opening z -6..1 into Lower Tunnels)
    b.block(Sand(3), [-26.6, -26.0], [0.0, 5.8], [1.0, 21.4]);
    b.block(Sand(3), [-26.6, -26.0], [0.0, 5.8], [-12.0, -6.0]);
    // Upper Tunnels north exit into Site B (opening x -38..-32)
    b.block(Sand(1), [-46.0, -38.0], [0.0, 6.4], [-12.6, -12.0]);
    b.block(Sand(1), [-32.0, -20.5], [0.0, 6.4], [-12.6, -12.0]);
    b.block(Sand(1), [-38.0, -32.0], [3.6, 6.4], [-12.6, -12.0]);
    // Roofs over Upper and Lower Tunnels (hidden on minimap because min.y > 1.9)
    b.block(Sand(3), [-46.0, -26.0], [4.0, 5.8], [-12.0, 21.4]);
    b.block(Sand(3), [-26.0, -8.0], [3.8, 5.8], [-6.0, 1.0]);
    // Central pillar inside Upper Tunnels
    b.prop(Stone, [-35.0, 0.0, 6.0], [1.2, 1.2], 4.0);

    // ---- Site B / CT-B dividing wall (B Doors + B Window) ----
    b.block(Sand(0), [-22.0, -20.5], [0.0, 6.4], [-46.0, -37.0]);
    // B Window (z -37..-33): low sill + lintel
    b.block(Sand(0), [-22.0, -20.5], [0.0, 1.0], [-37.0, -33.0]);
    b.block(Sand(0), [-22.0, -20.5], [3.2, 6.4], [-37.0, -33.0]);
    // Stepping block on CT side to hop through B Window
    b.block(Stone, [-20.5, -19.2], [0.0, 0.45], [-36.0, -34.0]);
    b.block(Sand(0), [-22.0, -20.5], [0.0, 6.4], [-33.0, -25.5]);
    // B Doors (z -25.5..-20.5)
    b.block(Sand(0), [-22.0, -20.5], [3.6, 6.4], [-25.5, -20.5]);
    b.block(Door, [-21.4, -21.0], [0.0, 3.6], [-25.5, -24.6]);
    b.block(Door, [-21.4, -21.0], [0.0, 3.6], [-21.4, -20.5]);
    b.block(Sand(0), [-22.0, -20.5], [0.0, 6.4], [-20.5, -12.6]);

    // ---- Cover, crates, containers, barrels & desert palms ----
    // Site A (on DECK)
    b.prop(Crate, [27.7, DECK, -33.2], [1.2, 1.2], 1.2);
    b.prop(Crate, [27.5, DECK, -35.5], [1.0, 1.0], 2.2);
    b.prop(Crate, [35.2, DECK, -31.5], [1.2, 1.0], 1.1);
    b.prop(Crate, [40.5, DECK, -42.5], [1.0, 1.0], 1.1);
    b.prop(Barrel, [44.2, DECK, -36.5], [0.45, 0.45], 1.0);
    b.prop(Barrel, [44.2, DECK, -35.4], [0.45, 0.45], 1.0);
    b.prop(Crate, [21.5, DECK, -41.5], [1.4, 1.0], 1.2);

    // Catwalk cover
    b.prop(Crate, [9.2, DECK, -12.5], [0.9, 0.9], 1.05);

    // Xbox in Mid (two-step jump onto Catwalk at z 1.0..3.4)
    b.block(Crate, [4.2, 6.0], [0.0, 1.0], [3.4, 5.2]);
    b.block(Crate, [4.2, 6.0], [0.0, 1.9], [1.4, 3.4]);

    // Mid & CT Mid
    b.prop(Crate, [-5.2, 0.0, -18.5], [1.1, 1.1], 1.2);
    b.prop(Palm, [1.5, 0.0, 19.5], [1.0, 1.0], 0.7);
    b.prop(Crate, [-6.0, 0.0, 11.0], [1.2, 1.2], 1.15);
    b.prop(Crate, [22.0, 0.0, -21.0], [1.3, 1.3], 1.3);
    b.prop(Barrel, [15.5, 0.0, -21.0], [0.45, 0.45], 1.0);

    // Long A & Pit
    // Blue container outside Long Doors
    b.prop(Metal(0), [32.2, 0.0, 16.5], [1.5, 2.2], 1.6);
    // Long A Car cover on east wall
    b.prop(Metal(1), [43.2, 0.0, -2.5], [2.0, 3.4], 1.35);
    // Mid-Long cover crates & tall stack
    b.prop(Crate, [30.2, 0.0, -6.5], [1.5, 1.5], 2.5);
    b.prop(Crate, [35.5, 0.0, 1.5], [1.1, 1.1], 1.1);
    b.prop(Palm, [43.5, 0.0, 12.5], [1.0, 1.0], 0.7);
    // Pit cover
    b.prop(Stone, [38.5, 0.0, 27.5], [2.8, 0.5], 1.1);
    b.prop(Crate, [43.5, 0.0, 24.5], [1.2, 1.2], 1.2);
    b.prop(Barrel, [31.2, 0.0, 28.5], [0.45, 0.45], 1.0);

    // Site B
    // B Car near tunnel exit
    b.prop(Metal(1), [-43.6, 0.0, -18.5], [1.8, 2.8], 1.3);
    // Big Box (double stack)
    b.prop(Crate, [-31.0, 0.0, -27.0], [1.5, 1.5], 2.4);
    b.prop(Crate, [-31.5, 0.0, -24.4], [1.0, 1.0], 1.1);
    // Plant cover crate
    b.prop(Crate, [-37.6, 0.0, -33.6], [1.1, 1.1], 1.2);
    // Back Plat & B Closet cover
    b.prop(Crate, [-41.0, 0.0, -41.0], [2.0, 1.0], 1.15);
    b.prop(Crate, [-28.5, 0.0, -41.0], [1.4, 1.2], 1.2);
    b.prop(Stone, [-43.0, 0.0, -29.8], [1.3, 1.3], 2.5);
    b.prop(Barrel, [-24.0, 0.0, -15.5], [0.45, 0.45], 1.0);

    // Upper & Lower Tunnels cover
    b.prop(Crate, [-41.5, 0.0, -4.0], [1.2, 1.2], 1.2);
    b.prop(Crate, [-30.0, 0.0, 14.0], [1.1, 1.1], 1.1);
    b.prop(Crate, [-17.0, 0.0, -0.4], [1.0, 1.0], 1.1);

    // Outside Tunnels & T Spawn
    b.prop(Crate, [-33.0, 0.0, 29.0], [1.4, 1.4], 1.2);
    b.prop(Palm, [-21.5, 0.0, 28.5], [1.0, 1.0], 0.7);
    b.prop(Palm, [14.5, 0.0, 40.5], [1.0, 1.0], 0.7);
    b.prop(Crate, [-11.5, 0.0, 40.5], [1.5, 1.0], 1.2);
    b.prop(Barrel, [18.5, 0.0, 38.0], [0.45, 0.45], 1.0);

    // CT Spawn / CT-B cover
    b.prop(Crate, [-12.5, 0.0, -34.5], [1.2, 1.2], 1.2);
    b.prop(Palm, [-15.5, 0.0, -37.5], [0.9, 0.9], 0.7);

    b.0
}

fn solids() -> Vec<Solid> {
    parts().into_iter().map(|p| p.solid).collect()
}

pub static MAP: Map = Map {
    name: "Dust",
    about: "a large desert town with Long A, Mid doors, a catwalk overpass and B tunnels",
    half: HALF,
    reach: Reach { sight: 67.5, alarm: 24.0, fog: [45.0, 220.0], shadow: 75.0 },
    solids,
    deck: Some(DECK),
    starts: [Vec3::new(-1.0, 0.0, 41.0), Vec3::new(2.0, 0.0, -34.0)],
    sites: [Vec3::new(31.0, DECK, -35.0), Vec3::new(-35.0, 0.0, -31.0)],
    routes: [
        &[
            Vec3::new(36.0, 0.0, 6.0),
            Vec3::new(9.0, DECK, -6.0),
            Vec3::new(-1.0, 0.0, -18.0),
        ],
        &[
            Vec3::new(-35.0, 0.0, -2.0),
            Vec3::new(-14.0, 0.0, -23.0),
            Vec3::new(-17.0, 0.0, -3.5),
        ],
    ],
    // The map is large, so defenders who step forward get caught alone. They wait at the back of
    // each site instead, where attackers have to come to them.
    posts: [
        [Vec3::new(44.0, DECK, -44.0), Vec3::new(36.0, DECK, -44.0), Vec3::new(25.0, DECK, -44.0)],
        [Vec3::new(-44.0, 0.0, -44.0), Vec3::new(-36.0, 0.0, -44.0), Vec3::new(-28.0, 0.0, -44.0)],
        [Vec3::new(-3.0, 0.0, -20.0), Vec3::new(10.0, 0.0, -21.0), Vec3::new(-15.0, 0.0, -23.0)],
    ],
    watch: [Vec3::new(31.0, DECK, -30.0), Vec3::new(-35.0, 0.0, -25.0), Vec3::new(-1.0, 0.0, 0.0)],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{nav::Grid, overlaps, raid::TEAM};

    #[test]
    fn all_spawns_and_landmarks_are_clear_and_connected() {
        let solids = solids();
        let grid = Grid::new(&solids, HALF, true);
        // Every individual player slot in both teams spawns clear of walls.
        for start in MAP.starts {
            for slot in 0..TEAM {
                let p = start + Vec3::X * (slot as f32 * 2.4 - 4.8);
                assert!(!solids.iter().any(|s| overlaps(p, s)), "spawn slot {slot} blocked at {p}");
                assert!(grid.spot(p).is_some(), "spawn slot {slot} off nav grid at {p}");
            }
        }
        // Short A overpass: walkable on top (Catwalk -> Site A) and underneath (CT Spawn -> Long A).
        let over = grid.path(Vec3::new(9.0, DECK, -10.0), MAP.sites[0]);
        assert!(over.iter().any(|p| p.x > 12.0 && p.x < 18.0 && (p.y - DECK).abs() < 0.01), "{over:?}");
        // The same square under the overpass is a place to stand on both floors, and both are reached.
        for y in [0.0, DECK] {
            let p = Vec3::new(15.0, y, -28.0);
            assert!(grid.spot(p).is_some(), "{p} is not a place to stand");
            let way = grid.path(MAP.starts[1], p);
            assert!(way.first().is_some_and(|q| (q.y - y).abs() < 0.01), "no way to {p}: {way:?}");
        }
        // Upper and Lower B Tunnels connect Mid and T Spawn to Site B.
        let lower_to_b = grid.path(Vec3::new(-1.0, 0.0, -3.0), MAP.sites[1]);
        assert!(!lower_to_b.is_empty());
    }
}

