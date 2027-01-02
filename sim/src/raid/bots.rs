//! How bots see, choose a target, pick where to go and turn that into input.

use super::*;

#[derive(Clone, Default)]
pub(super) struct Mind {
    pub(super) path: Vec<Vec3>,
    pub(super) goal: Option<Vec3>,
    pub(super) target: Option<usize>,
    pub(super) seen: u32,
    pub(super) think: u32,
    pub(super) strafe: f32,
    pub(super) skill: f32,
    pub(super) phase: f32,
    pub(super) stuck: u32,
    /// Point to pass before going for the site.
    pub(super) via: Option<Vec3>,
    /// Ticks to hang back at the start of a round.
    pub(super) wait: u32,
    /// Assigned defending zone for this round: 0 = site A, 1 = site B, 2 = middle.
    pub(super) home: usize,
    pub(super) post: usize,
}

/// Randomly splits `TEAM` players across `buckets` choices (0..buckets) uniformly over all
/// non-negative compositions summing to `TEAM`, then shuffles slot assignments.
/// If `forbid_all` is `Some(b)`, excludes putting all `TEAM` players into bucket `b`.
pub(super) fn split_team(rng: &mut Rng, buckets: usize, forbid_all: Option<usize>) -> [usize; TEAM] {
    debug_assert!(buckets >= 1);
    let mut out = [0; TEAM];
    if buckets == 1 {
        return out;
    }
    let total = TEAM + buckets - 1;
    let mut bars = Vec::with_capacity(buckets - 1);
    loop {
        bars.clear();
        while bars.len() < buckets - 1 {
            let pick = rng.below(total);
            if !bars.contains(&pick) {
                bars.push(pick);
            }
        }
        bars.sort_unstable();
        let mut at = 0;
        let mut prev = 0;
        let mut counts = vec![0usize; buckets];
        for (b, &bar) in bars.iter().enumerate() {
            counts[b] = bar - prev;
            prev = bar + 1;
        }
        counts[buckets - 1] = total - prev;
        if forbid_all.is_some_and(|b| b < buckets && counts[b] == TEAM) {
            continue;
        }
        for (b, &n) in counts.iter().enumerate() {
            for _ in 0..n {
                out[at] = b;
                at += 1;
            }
        }
        break;
    }
    for i in (1..TEAM).rev() {
        let j = rng.below(i + 1);
        out.swap(i, j);
    }
    out
}

/// Orders each site's attack routes from shortest to longest walking distance (`start -> via -> site`).
pub(super) fn rank_routes(grid: &Grid, map: &Map) -> [Vec<Vec3>; 2] {
    let from_start = grid.distances(map.starts[0]);
    std::array::from_fn(|s| {
        let to_site = grid.distances(map.sites[s]);
        let mut ranked: Vec<(u32, Vec3)> = map.routes[s]
            .iter()
            .copied()
            .map(|via| {
                let spot = grid.near(via);
                (from_start[spot].saturating_add(to_site[spot]), via)
            })
            .collect();
        ranked.sort_by_key(|(cost, _)| *cost);
        ranked.into_iter().map(|(_, via)| via).collect()
    })
}

impl Raid {

    pub fn sees(&self, i: usize, j: usize) -> bool {
        let (o, to) = (self.units[i].eye(), self.units[j].pos + Vec3::Y * 1.3);
        let d = to - o;
        wall_dist(&self.solids, o, d.normalize_or_zero()) > d.length() - 0.2
    }

    /// Whether anyone on team `side` has unit `j` in view.
    pub fn spotted(&self, side: usize, j: usize) -> bool {
        (side * TEAM..(side + 1) * TEAM).any(|i| {
            let u = &self.units[i];
            let away = wrap(yaw_of(self.units[j].pos - u.pos) - u.yaw).abs();
            u.alive() && away < 1.0 && self.sees(i, j)
        })
    }

    fn pick_target(&self, i: usize) -> Option<usize> {
        let me = &self.units[i];
        let mut best = (f32::MAX, None);
        for (j, u) in self.units.iter().enumerate() {
            if team(j) == team(i) || !u.alive() {
                continue;
            }
            let d = u.pos - me.pos;
            let away = wrap(yaw_of(d) - me.yaw).abs();
            let grudge = me.hurt_by == Some(j) && self.tick - me.last_hurt < HZ * 2;
            if d.length() > self.map().reach.sight || (away > 1.1 && !grudge && d.length() > 4.0) {
                continue;
            }
            let score = d.length() - if me.mind.target == Some(j) { 6.0 } else { 0.0 };
            if score < best.0 && self.sees(i, j) {
                best = (score, Some(j));
            }
        }
        best.1
    }

    /// The living bot on `i`'s team closest to `p`. People are left to decide alone.
    fn is_closest(&self, i: usize, p: Vec3) -> bool {
        let start = team(i) * TEAM;
        (start..start + TEAM)
            .filter(|&j| !self.humans[j] && self.units[j].alive())
            .min_by(|&a, &b| flat(self.units[a].pos, p).total_cmp(&flat(self.units[b].pos, p)))
            == Some(i)
    }

    /// First living defender assigned to `home`, who anchors it until the bomb is planted.
    fn is_anchor(&self, i: usize, home: usize) -> bool {
        let start = team(i) * TEAM;
        (start..start + TEAM).find(|&j| self.units[j].alive() && self.units[j].mind.home == home) == Some(i)
    }

    /// Where bot `i` should be, and what to watch from there.
    fn orders(&self, i: usize) -> (Vec3, Vec3) {
        let (mind, map) = (&self.units[i].mind, self.map());
        let site = map.sites[self.site];
        let around = |p: Vec3, r: f32| {
            let a = i as f32 * 2.4 + mind.phase;
            p + Vec3::new(a.cos(), 0.0, a.sin()) * r
        };
        if self.attacking(i) {
            return match self.bomb {
                Bomb::Dropped(p) if self.is_closest(i, p) => (p, p),
                Bomb::Planted { at, .. } => (around(at, 6.0), map.starts[1]),
                Bomb::Carried(j) if j == i => (around(site, 1.5), site),
                _ => (around(site, 4.0), map.starts[1]),
            };
        }
        if let Bomb::Planted { at, .. } = self.bomb {
            return (if self.is_closest(i, at) { at } else { around(at, 4.0) }, at);
        }
        // Each round defenders split randomly across A, B and Mid. On alarm, Mid and any extra
        // off-site defenders rotate immediately while at most one anchor stays unless low on players.
        let home = mind.home;
        let place = match self.alarm {
            Some(s) if home == 2 => s,
            Some(s) if home != s && (!self.is_anchor(i, home) || self.alive(team(i)) <= 2) => s,
            _ => home,
        };
        let post = if place == home { mind.post } else { (mind.post + i) % 3 };
        (map.posts[place][post], map.watch[place])
    }

    pub(super) fn think(&mut self, i: usize) -> Input {
        let t = self.tick as f32 * DT + self.units[i].mind.phase;
        let (mut goal, watch) = self.orders(i);
        if let Some(via) = self.units[i].mind.via {
            if matches!(self.bomb, Bomb::Carried(_)) && flat(self.units[i].pos, via) > 2.5 {
                goal = via;
            } else {
                self.units[i].mind.via = None;
            }
        }
        // With the bomb planted there is no time to lose.
        let detour = if matches!(self.bomb, Bomb::Planted { .. }) { REACH } else { DETOUR };
        if let Some(k) = self.upgrade(i, detour) {
            goal = self.drops[k].pos;
        }
        let goal = self.grid.spots[self.grid.near(goal)];
        if self.units[i].mind.think == 0 {
            let old = self.units[i].mind.target;
            let new = self.pick_target(i);
            let there = flat(self.units[i].pos, goal) < 1.0;
            let m = &mut self.units[i].mind;
            m.think = 12;
            if new != old {
                m.seen = 0;
            }
            m.target = new;
            if new.is_none() && !there && (m.path.is_empty() || m.goal != Some(goal)) {
                m.goal = Some(goal);
                self.units[i].mind.path = self.grid.path(self.units[i].pos, goal);
            }
            if let Some(j) = new.filter(|_| !self.attacking(i) && self.alarm.is_none()) {
                // Call for help when the attack shows at a site.
                let p = self.units[j].pos;
                let alarm = self.map().reach.alarm;
                self.alarm = self.map().sites.iter().position(|s| flat(*s, p) < alarm);
            }
        }
        let job = self.job(i).is_some();
        let better = !job && self.upgrade(i, REACH).is_some();
        let foe = self.units[i].mind.target.filter(|&j| self.units[j].alive());
        let foe_at = foe.map(|j| self.units[j].pos + Vec3::Y * 1.2);
        let live = self.stage == Stage::Live;
        let u = &mut self.units[i];
        u.mind.think -= 1;

        let mut out = Input { yaw: u.yaw, pitch: u.pitch, ..Input::default() };
        let mut go = Vec3::ZERO;
        while let Some(p) = u.mind.path.last() {
            let d = (*p - u.pos).with_y(0.0);
            if d.length() > 0.6 {
                go = d.normalize();
                break;
            }
            u.mind.path.pop();
        }
        if live && u.mind.wait > 0 {
            u.mind.wait -= 1;
            go = Vec3::ZERO;
        }
        let mut look;
        // Nearly done with the bomb: finish, whoever is coming.
        if let Some(at) = foe_at.filter(|_| !(job && u.work > HZ * 3 / 2)) {
            u.mind.seen += 1;
            let d = at - u.eye();
            let dist = d.length();
            let settle = 1.0 - (u.mind.seen as f32 / 90.0).min(1.0);
            let miss = 0.024 + 0.03 * (1.0 - u.mind.skill) + 0.11 * settle;
            let wave = Vec2::new((t * 2.7).sin() + (t * 6.1).sin() * 0.5, (t * 3.3).cos());
            look = Vec2::new(yaw_of(d) + wave.x * miss, (d.y / dist).asin() + wave.y * miss * 0.5);
            // Hold the recoil down, more or less.
            look -= u.recoil * (0.5 + 0.4 * u.mind.skill);
            let off = wrap(look.x - u.yaw).abs();
            // Short bursts from afar, long ones up close.
            let burst = dist < 9.0 || (t * 6.0).sin() > -0.2;
            out.fire = u.mind.seen > 24 && off < 0.10 && dist < u.arm().gun.range && burst;
            let rush = u.slot == Slot::Knife;
            if rush {
                out.fire = u.mind.seen > 24 && off < 0.5 && dist < knife::REACH;
                out.swap = (dist > knife::GIVE_UP).then_some(Swap::To(u.best()));
            } else if u.ammo() == Some(0) && (u.reload == 0 || u.reload > knife::SOON) && dist < knife::RUSH {
                out.swap = Some(Swap::To(Slot::Knife));
            }
            if u.vel.length() < 1.0 {
                u.mind.stuck += 1;
            }
            if u.mind.stuck > 30 || (t * 0.7).fract() < DT {
                u.mind.strafe = if u.mind.strafe > 0.0 { -1.0 } else { 1.0 };
                u.mind.stuck = 0;
            }
            // Side steps between bursts; close in only with a short-range gun.
            let forward = d.with_y(0.0).normalize_or_zero();
            let push = if dist > u.arm().gun.range * 0.6 { 0.8 } else { 0.0 };
            let side = if (t * 1.1).sin() > 0.0 { 0.55 } else { 0.0 };
            go = if rush { forward } else { forward.cross(Vec3::Y) * u.mind.strafe * side + forward * push };
            u.mind.path.clear();
        } else {
            u.mind.seen = 0;
            out.act = job && (go == Vec3::ZERO || self.grid.spot(u.pos).is_some()) || better && !u.acting;
            let ahead = if go == Vec3::ZERO { watch - u.pos } else { go };
            look = Vec2::new(yaw_of(ahead) + (t * 0.8).sin() * 0.45, if job && out.act { -0.9 } else { 0.0 });
            out.reload = u.ammo().is_some_and(|a| a * 2 < u.arm().gun.mag);
            out.swap = (u.slot == Slot::Knife).then_some(Swap::To(u.best()));
            u.mind.stuck = if go != Vec3::ZERO && u.vel.length() < 0.8 { u.mind.stuck + 1 } else { 0 };
            if u.mind.stuck > 40 {
                u.mind.stuck = 0;
                u.mind.path.clear();
            }
        }
        let turn = 0.05 + 0.03 * u.mind.skill;
        out.yaw = wrap(u.yaw + wrap(look.x - u.yaw).clamp(-turn, turn));
        out.pitch = u.pitch + (look.y - u.pitch).clamp(-turn, turn);
        let (s, c) = out.yaw.sin_cos();
        out.mv = Vec2::new(go.x * c - go.z * s, -go.x * s - go.z * c);
        out
    }
}
