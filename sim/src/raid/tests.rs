use super::*;
use super::map::DEPOT;
use crate::overlaps;

#[test]
fn bots_can_reach_every_place_they_are_sent_to() {
    for (k, map) in MAPS.iter().enumerate() {
        let g = Raid::new(k, 1);
        let sent = map.posts.as_flattened().iter().chain(map.routes.into_iter().flatten()).chain(&map.sites);
        for &p in sent.chain(&map.watch) {
            assert!(g.grid.spot(p).is_some(), "{}: {p} is not a place to stand", map.name);
            for start in map.starts {
                assert!(!g.grid.path(start, p).is_empty(), "{}: no way to {p}", map.name);
            }
        }
    }
}

fn quiet(seed: u32) -> Raid {
    // Only the player and one opponent, far apart.
    let mut g = Raid::new(0, seed);
    for i in (1..UNITS).filter(|&i| i != TEAM) {
        g.units[i].hp = 0.0;
    }
    g.units[TEAM].mind.think = u32::MAX;
    g.ready();
    g.step(&Input::default());
    g
}

/// Steps in two seconds of moving ahead, and the loudest of them.
fn steps(slot: Slot, input: Input) -> (usize, f32) {
    let mut g = quiet(2);
    g.units[0].slot = slot;
    g.events.clear();
    for _ in 0..HZ * 2 {
        g.step(&Input { mv: Vec2::Y, ..input });
    }
    let loud = g.events.iter().filter_map(|(_, e)| match e {
        Event::Step { who: 0, loud, .. } => Some(*loud),
        _ => None,
    });
    (loud.clone().count(), loud.fold(0.0, f32::max))
}

#[test]
fn walking_and_the_knife_are_quieter_than_running() {
    let walk = Input { slow: true, ..Input::default() };
    let (run, slow, knife) = (steps(Slot::Side, Input::default()), steps(Slot::Side, walk), steps(Slot::Knife, Input::default()));
    assert!((4..=6).contains(&run.0) && (2..=4).contains(&slow.0), "{run:?} {slow:?}");
    assert!(run.1 == 1.0 && knife.1 < 0.7 && slow.1 < 0.3, "{run:?} {knife:?} {slow:?}");
    // Landing gives a jump away, even out of a walk.
    assert!(steps(Slot::Side, Input { jump: true, ..walk }).1 > 1.0);
}

#[test]
fn money_buys_only_what_it_covers_and_only_before_the_round() {
    let mut g = Raid::new(0, 1);
    assert!(!g.buy(0, Item::Arm(5)));
    assert!(g.buy(0, Item::Arm(1)));
    assert_eq!((g.units[0].held(), g.units[0].money), (1, 100));
    g.units[0].money = 5000;
    assert!(!g.buy(0, Item::Kit), "attackers do not need one");
    g.ready();
    g.step(&Input::default());
    assert_eq!(g.stage, Stage::Live);
    assert!(g.events.iter().any(|(_, e)| matches!(e, Event::Go)));
    assert!(!g.buy(0, Item::Arm(5)));
}

#[test]
fn plant_then_defuse_or_explode() {
    for defuse in [true, false] {
        let mut g = quiet(2);
        g.bomb = Bomb::Carried(0);
        g.units[0].pos = DEPOT.sites[0];
        let act = Input { act: true, ..Input::default() };
        for _ in 0..PLANT {
            g.step(&act);
        }
        assert!(matches!(g.bomb, Bomb::Planted { .. }));
        if defuse {
            // Hand the same job to the other side.
            g.attackers = 1;
            for _ in 0..DEFUSE {
                g.step(&act);
            }
            assert_eq!(g.last, Some((0, Why::Defused)));
        } else {
            g.units[0].pos = Vec3::new(0.0, 0.0, 30.0);
            for _ in 0..FUSE {
                g.step(&Input::default());
            }
            assert_eq!(g.last, Some((0, Why::Exploded)));
        }
        assert_eq!(g.score, [1, 0]);
    }
}

#[test]
fn letting_go_starts_the_work_over() {
    let mut g = quiet(3);
    g.bomb = Bomb::Carried(0);
    g.units[0].pos = DEPOT.sites[1];
    for k in 0..PLANT * 2 {
        g.step(&Input { act: k % (PLANT - 1) != 0, ..Input::default() });
    }
    assert_eq!(g.bomb, Bomb::Carried(0));
}

#[test]
fn a_held_trigger_climbs_and_settles_again() {
    let mut g = quiet(4);
    g.units[0].take(5);
    for _ in 0..50 {
        g.step(&Input { fire: true, ..Input::default() });
    }
    let up = g.units[0].recoil.y;
    assert!(up > 0.06, "{up}");
    for _ in 0..40 {
        g.step(&Input::default());
    }
    assert!(g.units[0].recoil.length() < 0.01);
}

#[test]
fn weapons_keep_their_rounds_and_take_a_moment_to_draw() {
    let mut g = quiet(5);
    g.units[0].take(5);
    let fire = Input { fire: true, ..Input::default() };
    let swap = |s| Input { swap: Some(s), ..fire };
    g.step(&fire);
    assert_eq!(g.units[0].ammo(), Some(29));
    let mut held = vec![];
    for s in [Swap::Next, Swap::Next, Swap::Next, Swap::Back, Swap::Last, Swap::To(Slot::Side), Swap::Last] {
        g.step(&swap(s));
        held.push(g.units[0].slot);
    }
    use Slot::*;
    assert_eq!(held, [Side, Knife, Main, Knife, Main, Side, Main]);
    assert_eq!(g.units[0].ammo(), Some(29), "not ready to shoot yet");
    for _ in 0..knife::DRAW {
        g.step(&fire);
    }
    assert_eq!(g.units[0].ammo(), Some(28));
    // Switching away leaves the magazine out.
    g.step(&Input { reload: true, ..Input::default() });
    for _ in 0..3 {
        g.step(&Input { reload: true, ..Input::default() });
    }
    g.step(&Input { swap: Some(Swap::To(Knife)), ..Input::default() });
    for _ in 0..HZ * 4 {
        g.step(&Input::default());
    }
    g.step(&Input { swap: Some(Swap::Last), ..Input::default() });
    assert!(g.units[0].ammo() < Some(30) && g.units[0].reload == 0);
}

#[test]
fn a_knife_kills_from_behind_and_hurts_from_the_front() {
    for (facing, left) in [(0.0, 0.0), (std::f32::consts::PI, 55.0)] {
        let mut g = quiet(6);
        g.units[0].swap(Swap::To(Slot::Knife));
        g.units[0].draw = 0;
        let p = g.units[0].pos;
        (g.units[TEAM].pos, g.units[TEAM].yaw) = (p - Vec3::Z * 3.0, facing);
        g.slash(0);
        assert_eq!(g.units[TEAM].hp, 100.0, "too far away");
        (g.units[TEAM].pos, g.units[TEAM].armor) = (p - Vec3::Z * 1.5, 0.0);
        assert!(g.aimed(0));
        g.slash(0);
        assert_eq!(g.units[TEAM].hp, left);
        assert_eq!(g.units[TEAM].killer, (left == 0.0).then_some((0, KNIFE)));
    }
}

#[test]
fn a_bot_without_rounds_goes_for_the_knife_up_close() {
    let mut g = quiet(8);
    let p = g.units[0].pos;
    let bot = &mut g.units[TEAM];
    (bot.pos, bot.yaw, bot.mind.think) = (p - Vec3::Z * 4.0, std::f32::consts::PI, 0);
    bot.load(0);
    for _ in 0..HZ * 4 {
        g.step(&Input::default());
    }
    assert!(g.units[0].killer.is_some_and(|k| k.1 == KNIFE));
    assert_eq!(g.units[TEAM].slot, Slot::Side, "back to the gun afterwards");
}

#[test]
fn guns_of_the_fallen_can_be_picked_up_with_the_rounds_in_them() {
    let mut g = quiet(9);
    g.units[TEAM].take(5);
    g.units[TEAM].load(11);
    g.units[TEAM].pos = g.units[0].pos + Vec3::X;
    let act = Input { act: true, ..Input::default() };
    // Keep the round going.
    g.units[TEAM + 1].hp = 100.0;
    g.units[TEAM + 1].mind.think = u32::MAX;
    g.hurt(0, TEAM, 1000.0, Vec3::ZERO, Vec3::ZERO);
    assert_eq!(g.drops.len(), 1);
    g.step(&act);
    assert_eq!((g.units[0].held(), g.units[0].ammo(), g.drops.len()), (5, Some(11), 0));
    // A gun from the same slot is left in exchange, once for each press.
    let pos = g.units[0].pos;
    g.drops.push(Drop { pos, gun: Loaded { arm: 6, ammo: 3 } });
    g.step(&act);
    assert_eq!(g.units[0].held(), 5);
    g.step(&Input::default());
    g.step(&act);
    g.step(&act);
    assert_eq!((g.units[0].held(), g.units[0].ammo()), (6, Some(3)));
    assert_eq!(g.drops[0].gun, Loaded { arm: 5, ammo: 11 });
    // Work on the bomb comes first.
    (g.bomb, g.attackers) = (Bomb::Planted { at: pos, left: FUSE }, 1);
    g.step(&Input::default());
    assert!(g.offer(0).is_none() && g.job(0).is_some());
    g.begin_round();
    assert!(g.drops.is_empty());
    assert_eq!(g.units[0].held(), 6);
}

#[test]
fn bots_go_and_get_a_better_gun() {
    let mut g = quiet(10);
    g.units[0].pos = Vec3::new(0.0, 0.0, 31.0);
    let bot = &mut g.units[TEAM];
    bot.mind.think = 0;
    let pos = g.grid.spots[g.grid.near(bot.pos + Vec3::new(5.0, 0.0, 2.0))];
    g.drops.push(Drop { pos, gun: Loaded { arm: 2, ammo: 9 } });
    for _ in 0..HZ * 5 {
        g.step(&Input::default());
    }
    assert_eq!((g.units[TEAM].held(), g.drops.len()), (2, 0));
}

#[test]
fn only_the_dead_lose_their_guns() {
    for dies in [true, false] {
        let mut g = quiet(7);
        g.units[0].take(1);
        g.units[0].take(6);
        if dies {
            g.units[0].hp = 0.0;
        }
        g.begin_round();
        let arms = g.units[0].guns.map(|g| g.map(|g| g.arm));
        assert_eq!(arms, if dies { [None, Some(0)] } else { [Some(6), Some(1)] });
        assert!(g.units[0].swap(Swap::To(Slot::Knife)));
    }
}

/// The player is steered like a bot. Prints how rounds end on each map.
#[test]
fn matches_finish_and_rounds_end_in_every_way() {
    let mut total_exploded = 0;
    for (k, map) in MAPS.iter().enumerate() {
        let (mut ends, mut by_attackers, mut rounds, mut ticks) = ([0; 4], 0, 0, 0);
        let (mut sites, mut upstairs, mut slashes, mut stabbed, mut picked) = ([0; 2], 0, 0, 0, 0);
        for seed in 1..=12 {
            let mut g = Raid::new(k, seed);
            while g.stage != Stage::Done {
                let arms = g.units.iter().map(|u| u.guns).collect::<Vec<_>>();
                let i = match g.units[0].alive() {
                    true => {
                        let i = g.think(0);
                        Input { act: i.act || g.job(0).is_some(), ..i }
                    }
                    false => Input::default(),
                };
                if g.stage == Stage::Buy && g.left == BUY {
                    g.shop_for(0);
                }
                g.step(&i);
                assert!(g.drops.len() <= UNITS);
                if g.stage == Stage::Live {
                    let swapped = |(u, old): (&Unit, &[Option<Loaded>; 2])| u.guns.map(|g| g.map(|g| g.arm)) != old.map(|g| g.map(|g| g.arm));
                    picked += g.units.iter().zip(&arms).filter(|p| swapped(*p)).count();
                }
                for u in g.units.iter().filter(|u| u.alive()) {
                    assert!(!g.solids.iter().any(|s| overlaps(u.pos, s)), "{}", u.pos);
                    upstairs += (map.deck == Some(u.pos.y)) as u32;
                }
                for (_, e) in &g.events {
                    match e {
                        Event::RoundOver { .. } => {
                            let (winner, why) = g.last.unwrap();
                            ends[why as usize] += 1;
                            by_attackers += (winner == g.attackers) as u32;
                            rounds += 1;
                        }
                        Event::Slash { .. } => slashes += 1,
                        Event::Frag { victim, .. } => {
                            stabbed += g.units[*victim].killer.is_some_and(|k| k.1 == KNIFE) as u32;
                        }
                        Event::Planted { at } => sites[map.site_at(*at).unwrap()] += 1,
                        _ => {}
                    }
                }
                g.events.clear();
                ticks += 1;
                assert!(ticks < HZ * 60 * 60 * 6);
            }
        }
        println!(
            "{}: {rounds} rounds, {} s each, attackers win {by_attackers}; exploded/defused/time/all down {ends:?}; \
             planted at A/B {sites:?}; {slashes} slashes, {stabbed} kills with them, {picked} guns picked up; {} s on the upper floor per round",
            map.name, ticks / HZ / rounds, upstairs / HZ / rounds
        );
        total_exploded += ends[Why::Exploded as usize];
        assert!(ends[Why::Defused as usize] > 0 && ends[Why::AllDown as usize] > 0, "{ends:?}");
        assert!(sites.iter().all(|&n| n > 0), "{sites:?}");
    }
    // Explosions are rare on compact maps over 12 seeds, so verify them across the whole map pool.
    assert!(total_exploded > 0);
}

/// The soonest, in seconds after the round starts, that somebody on each side could see the other
/// when both run straight there, and the soonest that they could touch.
fn first_contact(map: &Map) -> (f32, f32) {
    let solids = (map.solids)();
    let grid = Grid::new(&solids, map.half, true);
    let time = |from: Vec3| {
        let slots = (0..TEAM).map(|slot| grid.distances(from + Vec3::X * (slot as f32 * 2.4 - 4.8)));
        let best = slots.reduce(|a, b| a.iter().zip(&b).map(|(a, b)| *a.min(b)).collect()).unwrap();
        best.into_iter().map(|c| if c == u32::MAX { f32::MAX } else { c as f32 / 10.0 / SPEED }).collect::<Vec<_>>()
    };
    let (att, def) = (time(map.starts[0]), time(map.starts[1]));
    // Only spots that either side reaches soon enough to matter, every other one.
    let soon = |t: &[f32]| (0..t.len()).filter(|&i| t[i] < 25.0 && i % 2 == 0).collect::<Vec<_>>();
    let (a, d) = (soon(&att), soon(&def));
    let mut seen = (f32::MAX, String::new());
    for &i in &a {
        for &j in &d {
            let t = att[i].max(def[j]);
            if t >= seen.0 {
                continue;
            }
            let (p, q) = (grid.spots[i], grid.spots[j]);
            let (o, to) = (p + Vec3::Y * EYE, q + Vec3::Y * 1.3);
            let way = to - o;
            if way.length() < map.reach.sight && wall_dist(&solids, o, way.normalize_or_zero()) > way.length() - 0.2 {
                seen = (t, format!("{p} ({:.1} s) sees {q} ({:.1} s)", att[i], def[j]));
            }
        }
    }
    println!("{}: {}", map.name, seen.1);
    let met = att.iter().zip(&def).map(|(a, d)| a.max(*d)).fold(f32::MAX, f32::min);
    (seen.0, met)
}

/// Nobody should see an enemy the moment the round starts, or run into one before they have had
/// time to spread out.
#[test]
fn teams_do_not_meet_right_after_the_round_starts() {
    for map in MAPS {
        let (seen, met) = first_contact(map);
        println!("{}: first sight after {seen:.1} s, first touch after {met:.1} s", map.name);
        assert!(seen >= 2.0, "{}: the teams see each other after {seen:.1} s", map.name);
        assert!(met >= 5.0, "{}: the teams can run into each other after {met:.1} s", map.name);
    }
}

#[test]
fn teams_vary_splits_and_never_stack_five_in_mid() {
    let mut def_splits = std::collections::BTreeSet::new();
    let mut att_splits = std::collections::BTreeSet::new();
    let mut g = Raid::with_humans(2, 1, [false; UNITS]);
    for _ in 0..400 {
        let mut def = [0usize; 3];
        let mut att = vec![0usize; g.map().routes[g.site].len()];
        for i in 0..UNITS {
            if g.attacking(i) {
                let via = g.units[i].mind.via.unwrap();
                let lane = g.map().routes[g.site].iter().position(|&v| v == via).unwrap();
                att[lane] += 1;
            } else {
                def[g.units[i].mind.home] += 1;
            }
        }
        assert_ne!(def, [0, 0, TEAM], "must never stack all 5 defenders in Mid");
        def_splits.insert(def);
        att_splits.insert(att);
        g.begin_round();
    }
    // All 20 valid (A, B, Mid) splits appear, including full 5-man site stacks.
    assert!(def_splits.contains(&[TEAM, 0, 0]) && def_splits.contains(&[0, TEAM, 0]));
    assert_eq!(def_splits.len(), 20, "{def_splits:?}");
    // Attackers hit both 5-man single-lane rushes and multi-lane splits.
    assert!(att_splits.iter().any(|c| c.contains(&TEAM)));
    assert!(att_splits.iter().any(|c| c.iter().filter(|&&n| n > 0).count() >= 2));
}

#[test]
fn a_bot_stays_at_the_quiet_site_even_with_a_person_there() {
    let mut g = Raid::new(0, 1);
    g.attackers = 1;
    for (i, home) in [1, 1, 1, 0, 2].into_iter().enumerate() {
        g.units[i].mind.home = home;
    }
    g.alarm = Some(0);
    let stay: Vec<_> = (1..TEAM).filter(|&i| g.map().posts[1].contains(&g.orders(i).0)).collect();
    assert_eq!(stay, [1]);
}

#[test]
fn people_and_bots_take_the_same_damage() {
    let mut g = Raid::new(0, 1);
    g.stage = Stage::Live;
    for j in [0, 1] {
        g.hurt(TEAM, j, 30.0, Vec3::ZERO, Vec3::ZERO);
    }
    assert!(g.humans[0] && !g.humans[1]);
    assert_eq!(g.units[0].hp, 70.0);
    assert_eq!(g.units[1].hp, 70.0);
}

#[test]
fn bots_go_shopping_before_every_round() {
    let mut g = Raid::new(0, 1);
    for u in &mut g.units {
        u.money = 10_000;
    }
    g.stage = Stage::Over;
    g.begin_round();
    for u in &g.units[1..] {
        assert!(u.gun(Slot::Main).is_some() && u.armor == 100.0, "{:?} {}", u.guns, u.money);
    }
    assert!(g.units[0].gun(Slot::Main).is_none(), "people shop for themselves");
}

/// Plays a match in which every opponent of the winner drops at once, and returns which team attacked in
/// each round.
fn sides(rounds: u32, winner: impl Fn(u32) -> usize) -> (Raid, Vec<usize>) {
    let mut g = Raid::new(0, 1);
    g.rounds = rounds;
    let mut attackers = vec![];
    while g.stage != Stage::Done {
        if g.stage == Stage::Buy {
            attackers.push(g.attackers);
            if g.round > 1 && g.round == half_time(rounds) + 1 {
                assert!(g.units.iter().all(|u| u.money <= PURSE), "everybody starts over");
            }
            g.ready();
            g.step(&Input::default());
            let loser = 1 - winner(g.round);
            g.units[loser * TEAM..][..TEAM].iter_mut().for_each(|u| u.hp = 0.0);
        }
        g.step(&Input::default());
    }
    (g, attackers)
}

#[test]
fn a_match_has_as_many_rounds_as_chosen_and_swaps_sides_halfway() {
    for rounds in ROUNDS {
        // One team wins everything, and still has to defend for the whole second half.
        let (g, attackers) = sides(rounds, |_| 0);
        let half = half_time(rounds) as usize;
        assert_eq!((g.round, g.score), (rounds, [rounds, 0]));
        assert_eq!(attackers, [vec![0; half], vec![1; rounds as usize - half]].concat());
    }
}

#[test]
fn a_match_can_end_in_a_draw() {
    let (g, _) = sides(6, |round| round as usize % 2);
    assert_eq!((g.round, g.score), (6, [3, 3]));
}
