//! Arena mode: everyone against everyone, .io style. Kills and orbs give EXP; levels raise health
//! and hand out better guns, from a pistol at level 1 to a minigun at level 25.

use crate::{
    Body, DT, EYE, Event, HZ, Input, Kind, Slot, Solid, Swap, Vec2, Vec3, dir, footstep, knife, ray_sphere, wall_dist,
    nav::Grid, wrap, yaw_of,
};

pub const HALF: f32 = 36.0;
pub const MAX_LEVEL: u32 = 25;
pub const FIGHTERS: usize = 12;
pub const MAX_ORBS: usize = 110;
const ORBS: usize = 60;
const SPEED: f32 = 7.2;
const RESPAWN: u32 = HZ * 5 / 2;
const SAFE: u32 = HZ * 2;
/// Bots hurt the player less than each other: this is meant to be a relaxed game.
const MERCY: f32 = 0.5;

pub struct Gun {
    pub name: &'static str,
    pub dmg: f32,
    pub pellets: u32,
    /// Ticks between shots.
    pub gap: u32,
    pub mag: u32,
    pub reload: u32,
    pub spread: f32,
    pub range: f32,
}

pub(crate) const fn gun(
    name: &'static str,
    dmg: f32,
    pellets: u32,
    gap: u32,
    mag: u32,
    reload: u32,
    spread: f32,
    range: f32,
) -> Gun {
    Gun { name, dmg, pellets, gap, mag, reload, spread, range }
}

/// A new one every second level.
pub const GUNS: [Gun; 13] = [
    gun("Glock 17", 20.0, 1, 15, 17, 60, 0.010, 45.0),
    gun("Desert Eagle", 42.0, 1, 24, 8, 70, 0.008, 55.0),
    gun("Uzi", 14.0, 1, 6, 32, 75, 0.034, 32.0),
    gun("MP5", 17.0, 1, 6, 30, 75, 0.020, 42.0),
    gun("Remington 870", 14.0, 9, 46, 6, 95, 0.060, 24.0),
    gun("AK-47", 27.0, 1, 7, 30, 85, 0.020, 60.0),
    gun("M4A1", 25.0, 1, 6, 30, 78, 0.013, 65.0),
    gun("P90", 22.0, 1, 5, 50, 85, 0.020, 50.0),
    gun("AA-12", 12.0, 8, 17, 20, 105, 0.062, 26.0),
    gun("SCAR-H", 42.0, 1, 8, 20, 85, 0.011, 75.0),
    gun("HK416", 33.0, 1, 5, 30, 75, 0.012, 70.0),
    gun("M249", 34.0, 1, 5, 100, 150, 0.020, 70.0),
    gun("M134 Minigun", 27.0, 1, 3, 200, 170, 0.026, 65.0),
];

pub const NAMES: [&str; FIGHTERS] = [
    "You", "Tough Ted", "Granny", "Chicken", "Night Owl", "Scrap", "Big Boss", "Noodles", "Black Cat",
    "Spud", "Boogeyman", "Dry Fish",
];

pub fn gun_at(level: u32) -> usize {
    ((level - 1) / 2) as usize
}

pub fn max_hp(level: u32) -> f32 {
    100.0 + 8.0 * (level - 1) as f32
}

/// EXP to get from `level` to the next one.
pub fn need(level: u32) -> u32 {
    (80.0 * 1.17f32.powi(level as i32 - 1) / 5.0).round() as u32 * 5
}

pub fn kill_xp(victim: u32) -> u32 {
    40 + 12 * victim
}

/// Boxes as (centre x, centre z, half x, half z, height), repeated by quarter turns.
pub fn solids() -> Vec<Solid> {
    let quarter = [
        (14.0, 10.0, 3.0, 2.5, 4.5),
        (22.5, 3.5, 0.5, 4.0, 3.0),
        (9.0, 15.0, 1.0, 1.0, 1.1),
        (10.9, 16.6, 0.8, 0.8, 1.1),
        (24.0, 20.0, 4.0, 1.4, 2.8),
        (16.0, 27.0, 1.4, 3.5, 2.8),
        (29.5, 11.5, 2.5, 0.5, 1.1),
        (29.0, 29.0, 1.6, 1.6, 4.0),
        (11.0, 22.5, 0.5, 2.5, 1.1),
        (6.0, 31.0, 0.5, 2.8, 3.0),
        (20.0, 14.8, 0.9, 0.9, 1.1),
        (0.0, 4.4, 1.8, 0.4, 1.6),
        (0.0, 5.2, 1.8, 0.4, 1.2),
        (0.0, 6.0, 1.8, 0.4, 0.8),
        (0.0, 6.8, 1.8, 0.4, 0.4),
    ];
    let mut out = vec![(0.0, 0.0, 4.0, 4.0, 2.0)];
    for (x, z, hx, hz, h) in quarter {
        out.extend([(x, z, hx, hz, h), (-z, x, hz, hx, h), (-x, -z, hx, hz, h), (z, -x, hz, hx, h)]);
    }
    out.into_iter()
        .map(|(x, z, hx, hz, h): (f32, f32, f32, f32, f32)| Solid {
            min: Vec3::new(x - hx, 0.0, z - hz),
            max: Vec3::new(x + hx, h, z + hz),
        })
        .collect()
}

pub(crate) struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1 << 24) as f32
    }
    pub fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
}

#[derive(Clone, Default)]
struct Mind {
    path: Vec<Vec3>,
    target: Option<usize>,
    /// Ticks the target has been in sight.
    seen: u32,
    think: u32,
    strafe: f32,
    skill: f32,
    phase: f32,
    stuck: u32,
}

#[derive(Clone)]
pub struct Fighter {
    pub pos: Vec3,
    pub prev: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub hp: f32,
    pub level: u32,
    pub xp: u32,
    pub ammo: u32,
    pub reload: u32,
    /// Whether the knife is in hand instead of the gun.
    pub knife: bool,
    /// Ticks until the weapon in hand is ready.
    pub draw: u32,
    pub kills: u32,
    pub deaths: u32,
    pub streak: u32,
    /// Ticks until it comes back; 0 while alive.
    pub dead: u32,
    /// Ticks of protection left after coming back.
    pub safe: u32,
    pub hit_at: u32,
    pub shot_at: u32,
    /// How far recoil has pushed the aim: right-to-left and up, in radians.
    pub recoil: Vec2,
    grounded: bool,
    /// Metres since the last footstep.
    stride: f32,
    cool: u32,
    last_hurt: u32,
    hurt_by: Option<usize>,
    mind: Mind,
}

impl Fighter {
    fn new(level: u32) -> Self {
        Fighter {
            pos: Vec3::ZERO,
            prev: Vec3::ZERO,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            hp: max_hp(level),
            level,
            xp: 0,
            ammo: GUNS[gun_at(level)].mag,
            reload: 0,
            knife: false,
            draw: 0,
            kills: 0,
            deaths: 0,
            streak: 0,
            dead: 0,
            safe: SAFE,
            hit_at: 0,
            shot_at: 0,
            recoil: Vec2::ZERO,
            grounded: true,
            stride: 0.0,
            cool: 0,
            last_hurt: 0,
            hurt_by: None,
            mind: Mind::default(),
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * EYE
    }

    pub fn gun(&self) -> &'static Gun {
        &GUNS[gun_at(self.level)]
    }

    pub fn alive(&self) -> bool {
        self.dead == 0
    }

    /// What the weapon in hand is called.
    pub fn weapon(&self) -> &'static str {
        if self.knife { "Knife" } else { self.gun().name }
    }

    /// 1 when a slash with the knife begins, 0 once it is over.
    pub fn swing(&self) -> f32 {
        if self.knife && self.draw == 0 { self.cool as f32 / knife::GAP as f32 } else { 0.0 }.min(1.0)
    }

    /// True if that changes the weapon in hand.
    fn swap(&mut self, swap: Swap) -> bool {
        let knife = match swap {
            Swap::To(slot) => slot == Slot::Knife,
            _ => !self.knife,
        };
        let new = knife != self.knife;
        if new {
            (self.knife, self.draw, self.reload) = (knife, knife::DRAW, 0);
        }
        new
    }

    /// Where a shot goes now, recoil included, as yaw and pitch.
    pub fn aim(&self) -> (f32, f32) {
        (self.yaw + self.recoil.x, (self.pitch + self.recoil.y).min(1.5))
    }

    /// 0 standing still, 1 at a full run, more in the air.
    fn unsteady(&self) -> f32 {
        if self.grounded { (self.vel.with_y(0.0).length() / SPEED).min(1.0) } else { 2.5 }
    }

    /// Largest angle by which a shot can miss the aim now. Standing still is the most accurate.
    pub fn spread(&self) -> f32 {
        if self.knife {
            return 0.0;
        }
        let gun = self.gun();
        // Pellets keep most of their pattern whatever the shooter does.
        let (still, run) = if gun.pellets > 1 { (0.8, 0.008) } else { (0.45, 0.026) };
        gun.spread * still + run * self.unsteady()
    }

    /// Order on the leaderboard.
    pub fn score(&self) -> f32 {
        self.level as f32 + self.xp as f32 / (need(self.level) + 1) as f32
    }
}

/// Hit volumes: height, radius, damage factor.
pub(crate) const PARTS: [(f32, f32, f32); 3] = [(1.63, 0.23, 1.5), (1.15, 0.42, 1.0), (0.5, 0.38, 0.8)];

#[derive(Clone, Copy)]
pub struct Orb {
    pub pos: Vec3,
    pub xp: u32,
}

pub struct Io {
    pub tick: u32,
    pub who: Vec<Fighter>,
    pub orbs: Vec<Orb>,
    pub solids: Vec<Solid>,
    pub events: Vec<Event>,
    /// Who last killed the player, and with what.
    pub killer: usize,
    pub killed_with: &'static str,
    grid: Grid,
    rng: Rng,
}

impl Io {
    pub fn new(level: u32, xp: u32, seed: u32) -> Self {
        let solids = solids();
        let mut g = Io {
            tick: 0,
            who: vec![],
            orbs: vec![],
            grid: Grid::new(&solids, HALF, false),
            solids,
            events: vec![],
            killer: 0,
            killed_with: "",
            rng: Rng(seed.wrapping_mul(2654435761) | 1),
        };
        let level = level.clamp(1, MAX_LEVEL);
        for i in 0..FIGHTERS {
            let l = if i == 0 { level } else { g.bot_level(level) };
            let mut f = Fighter::new(l);
            f.mind.skill = g.rng.unit();
            f.mind.phase = g.rng.unit() * 50.0;
            g.who.push(f);
            g.place(i);
        }
        g.who[0].xp = if level < MAX_LEVEL { xp.min(need(level) - 1) } else { 0 };
        while g.orbs.len() < ORBS {
            g.scatter();
        }
        g
    }

    /// Bots come back around the player's level, so there is always someone to beat and to fear.
    fn bot_level(&mut self, player: u32) -> u32 {
        (player as i32 + self.rng.below(8) as i32 - 4).clamp(1, MAX_LEVEL as i32) as u32
    }

    fn free_spot(&mut self) -> Vec3 {
        loop {
            if let Some(p) = self.grid.ground(self.rng.below(self.grid.len())) {
                return p;
            }
        }
    }

    fn scatter(&mut self) {
        let pos = self.free_spot();
        self.orbs.push(Orb { pos, xp: 10 });
    }

    /// Put a fighter on the emptiest of a few random spots.
    fn place(&mut self, i: usize) {
        let mut best = (-1.0, Vec3::ZERO);
        for _ in 0..14 {
            let p = self.free_spot();
            let gap = self
                .who
                .iter()
                .enumerate()
                .filter(|(j, f)| *j != i && f.alive())
                .map(|(_, f)| f.pos.distance(p))
                .fold(99.0, f32::min);
            if gap > best.0 {
                best = (gap, p);
            }
        }
        let f = &mut self.who[i];
        (f.pos, f.prev, f.vel) = (best.1, best.1, Vec3::ZERO);
        f.yaw = yaw_of(-best.1);
        f.pitch = 0.0;
    }

    pub fn rank(&self, i: usize) -> usize {
        1 + self.who.iter().filter(|f| f.score() > self.who[i].score()).count()
    }

    pub fn step(&mut self, input: &Input) {
        self.tick += 1;
        for i in 0..self.who.len() {
            self.who[i].prev = self.who[i].pos;
            if self.who[i].dead > 0 {
                self.who[i].dead -= 1;
                if self.who[i].dead == 0 {
                    self.revive(i);
                }
                continue;
            }
            let cmd = if i == 0 { *input } else { self.think(i) };
            self.act(i, &cmd);
        }
        self.collect();
    }

    fn revive(&mut self, i: usize) {
        // Dying costs half of the progress towards the next level, never a level.
        let (mut level, xp) = (self.who[i].level, self.who[i].xp / 2);
        if i > 0 {
            // Stay within reach of the player.
            let p = self.who[0].level;
            if level + 5 < p || level > p + 5 {
                level = self.bot_level(p);
            }
        }
        let xp = xp.min(need(level) - 1);
        let old = &self.who[i];
        let mind = Mind { skill: old.mind.skill, phase: old.mind.phase, ..Mind::default() };
        self.who[i] = Fighter { xp, kills: old.kills, deaths: old.deaths, mind, ..Fighter::new(level) };
        self.place(i);
        if i == 0 {
            self.events.push(Event::Spawned);
        }
    }

    fn act(&mut self, i: usize, input: &Input) {
        let tick = self.tick;
        let aimed = input.auto_fire && self.aimed(i);
        let f = &mut self.who[i];
        f.draw = f.draw.saturating_sub(1);
        let swapped = input.swap.is_some_and(|s| f.swap(s));
        f.yaw = input.yaw;
        f.pitch = input.pitch.clamp(-1.5, 1.5);
        let old = Body { pos: f.pos, vel: f.vel, grounded: f.grounded };
        let mut body = old;
        let (speed, hush) = if f.knife { (SPEED * knife::PACE, knife::HUSH) } else { (SPEED, 1.0) };
        let jumped = body.walk(input, speed, &self.solids, HALF);
        if let Some(loud) = footstep(&mut f.stride, &old, &body, speed) {
            self.events.push(Event::Step { who: i, at: body.pos, loud: loud * hush });
        }
        (f.pos, f.vel, f.grounded) = (body.pos, body.vel, body.grounded);

        f.safe = f.safe.saturating_sub(1);
        if tick - f.last_hurt > HZ * 4 {
            f.hp = (f.hp + max_hp(f.level) * 0.14 * DT).min(max_hp(f.level));
        }

        let gun = f.gun();
        f.cool = f.cool.saturating_sub(1);
        // The aim creeps back once the trigger is let go.
        f.recoil *= if f.cool == 0 { 0.88 } else { 0.985 };
        let (mut fire, mut slash, mut reloading) = (false, false, false);
        if f.draw > 0 {
        } else if f.knife {
            if (input.fire || aimed) && f.cool == 0 {
                f.cool = knife::GAP;
                f.safe = 0;
                slash = true;
            }
        } else if f.reload > 0 {
            f.reload -= 1;
            if f.reload == 0 {
                f.ammo = gun.mag;
            }
        } else if f.ammo == 0 || (input.reload && f.ammo < gun.mag) {
            f.reload = gun.reload;
            reloading = true;
        } else if (input.fire || aimed) && f.cool == 0 {
            f.cool = gun.gap;
            f.ammo -= 1;
            f.shot_at = tick;
            f.safe = 0;
            fire = true;
        }
        if i == 0 {
            if jumped {
                self.events.push(Event::Jump);
            }
            if reloading {
                self.events.push(Event::Reload);
            }
            if swapped {
                self.events.push(Event::Swap);
            }
        }
        if slash {
            self.slash(i);
        }
        if fire {
            let f = &self.who[i];
            let (o, (yaw, pitch), spread) = (f.eye(), f.aim(), f.spread());
            for _ in 0..gun.pellets {
                let (a, r) = (self.rng.unit() * std::f32::consts::TAU, self.rng.unit() * spread);
                let d = dir(yaw + a.cos() * r / pitch.cos().max(0.3), pitch + a.sin() * r);
                self.shoot(i, o, d, gun);
            }
            // Guns only kick while running or in the air; slow ones kick harder.
            let side = self.rng.unit() - 0.5;
            let f = &mut self.who[i];
            let kick = (gun.gap as f32 * 0.0022).min(0.035) * f.unsteady().min(1.6);
            f.recoil = (f.recoil + Vec2::new(side, 1.0) * kick).clamp(Vec2::splat(-0.12), Vec2::splat(0.12));
        }
    }

    /// First thing on a ray: distance, and the fighter with the damage factor of the part hit.
    fn trace(&self, me: usize, o: Vec3, d: Vec3) -> (f32, Option<(usize, f32)>) {
        let mut best = (wall_dist(&self.solids, o, d), None);
        for (j, f) in self.who.iter().enumerate() {
            if j == me || !f.alive() {
                continue;
            }
            for (y, r, k) in PARTS {
                if let Some(t) = ray_sphere(o, d, f.pos + Vec3::Y * y, r)
                    && t < best.0
                {
                    best = (t, Some((j, k)));
                }
            }
        }
        best
    }

    /// Would a shot from `i` land on somebody right now?
    pub fn aimed(&self, i: usize) -> bool {
        let f = &self.who[i];
        if f.knife {
            return f.alive() && self.in_reach(i).is_some_and(|j| self.who[j].safe == 0);
        }
        let (t, hit) = self.trace(i, f.eye(), dir(f.aim().0, f.aim().1));
        f.alive() && t < f.gun().range && hit.is_some_and(|(j, _)| self.who[j].safe == 0)
    }

    /// Whom a slash from `i` would hit now.
    fn in_reach(&self, i: usize) -> Option<usize> {
        let f = &self.who[i];
        let others = self.who.iter().enumerate().filter(|(j, f)| *j != i && f.alive());
        knife::target(&self.solids, f.pos, f.yaw, others.map(|(j, f)| (j, f.pos)))
    }

    fn slash(&mut self, i: usize) {
        let (pos, eye) = (self.who[i].pos, self.who[i].eye());
        self.events.push(Event::Slash { at: eye, ghost: i != 0 });
        let Some(j) = self.in_reach(i) else { return };
        let f = &self.who[j];
        // In shares of the health bar, so that it stays useful at every level.
        let dmg = knife::damage(pos, f.pos, f.yaw) * max_hp(f.level);
        self.hurt(i, j, dmg, eye, knife::mark(pos, f.pos));
    }

    fn shoot(&mut self, i: usize, o: Vec3, d: Vec3, gun: &Gun) {
        let (t, hit) = self.trace(i, o, d);
        let t_end = t.min(gun.range);
        let at = o + d * t_end;
        self.events.push(Event::Shot { from: o, to: at, gun: gun_at(self.who[i].level), ghost: i != 0 });
        if let Some((j, part)) = hit.filter(|_| t <= gun.range) {
            self.hurt(i, j, gun.dmg * part, o, at);
        }
    }

    /// `i` hits `j` from `o` at the point `at`.
    fn hurt(&mut self, i: usize, j: usize, dmg: f32, o: Vec3, at: Vec3) {
        if self.who[j].safe > 0 {
            self.events.push(Event::Blocked { at, ghost: i != 0 });
            return;
        }
        let tick = self.tick;
        let f = &mut self.who[j];
        f.hp -= dmg * if j == 0 { MERCY } else { 1.0 };
        f.hit_at = tick;
        f.last_hurt = tick;
        f.hurt_by = Some(i);
        let down = f.hp <= 0.0;
        self.events.push(Event::Hit { at, ghost: i != 0 });
        if j == 0 {
            self.events.push(Event::Hurt { from: o });
        }
        if down {
            self.kill(i, j);
        }
    }

    fn kill(&mut self, i: usize, j: usize) {
        let f = &mut self.who[j];
        (f.dead, f.hp, f.streak) = (RESPAWN, 0.0, 0);
        f.deaths += 1;
        let (at, xp) = (f.pos, kill_xp(f.level));
        self.events.push(Event::Kill { at: at + Vec3::Y, kind: Kind::Drone, ghost: i != 0 });
        self.events.push(Event::Frag { killer: i, victim: j, xp });
        if j == 0 {
            (self.killer, self.killed_with) = (i, self.who[i].weapon());
            self.events.push(Event::Died { by: i });
        }
        // Part of the loot lies around for whoever is quick.
        for k in 0..4 {
            let a = k as f32 * 1.6 + self.rng.unit();
            let pos = self.grid.spots[self.grid.near(at + Vec3::new(a.cos(), 0.0, a.sin()) * 1.6)];
            if self.orbs.len() < MAX_ORBS {
                self.orbs.push(Orb { pos, xp: 5 + xp / 12 });
            }
        }
        let k = &mut self.who[i];
        k.kills += 1;
        k.streak += 1;
        if k.alive() {
            k.hp = (k.hp + max_hp(k.level) * 0.2).min(max_hp(k.level));
        }
        self.gain(i, xp);
    }

    fn gain(&mut self, i: usize, xp: u32) {
        let f = &mut self.who[i];
        f.xp += xp;
        while f.level < MAX_LEVEL && f.xp >= need(f.level) {
            f.xp -= need(f.level);
            let old = gun_at(f.level);
            f.level += 1;
            if f.alive() {
                f.hp = max_hp(f.level);
            }
            if gun_at(f.level) != old {
                (f.ammo, f.reload) = (f.gun().mag, 0);
            }
            if i == 0 {
                self.events.push(Event::LevelUp { level: f.level });
            }
        }
        if f.level == MAX_LEVEL {
            f.xp = 0;
        }
    }

    fn collect(&mut self) {
        for i in 0..self.who.len() {
            if !self.who[i].alive() {
                continue;
            }
            let reach = if i == 0 { 2.2 } else { 1.3 };
            let p = self.who[i].pos;
            let mut k = 0;
            while k < self.orbs.len() {
                if self.orbs[k].pos.distance(p) < reach {
                    let xp = self.orbs.swap_remove(k).xp;
                    self.gain(i, xp);
                    if i == 0 {
                        self.events.push(Event::Orb);
                    }
                } else {
                    k += 1;
                }
            }
        }
        while self.orbs.len() < ORBS {
            self.scatter();
        }
    }

    // ---- bots ----

    pub fn sees(&self, i: usize, j: usize) -> bool {
        let (o, to) = (self.who[i].eye(), self.who[j].pos + Vec3::Y * 1.3);
        let d = to - o;
        wall_dist(&self.solids, o, d.normalize_or_zero()) > d.length() - 0.2
    }

    fn pick_target(&self, i: usize) -> Option<usize> {
        let me = &self.who[i];
        let mut best = (f32::MAX, None);
        for (j, f) in self.who.iter().enumerate() {
            if j == i || !f.alive() || f.safe > 0 {
                continue;
            }
            let d = f.pos - me.pos;
            let away = wrap(yaw_of(d) - me.yaw).abs();
            let grudge = me.hurt_by == Some(j) && self.tick - me.last_hurt < HZ * 2;
            if d.length() > 34.0 || (away > 1.3 && !grudge && d.length() > 5.0) {
                continue;
            }
            let score = d.length() - if me.mind.target == Some(j) { 6.0 } else { 0.0 }
                - if grudge { 10.0 } else { 0.0 };
            if score < best.0 && self.sees(i, j) {
                best = (score, Some(j));
            }
        }
        best.1
    }

    fn think(&mut self, i: usize) -> Input {
        let t = self.tick as f32 * DT + self.who[i].mind.phase;
        if self.who[i].mind.think == 0 {
            let old = self.who[i].mind.target;
            let new = self.pick_target(i);
            let m = &mut self.who[i].mind;
            m.think = 12;
            if new != old {
                m.seen = 0;
            }
            m.target = new;
            if let (Some(o), None) = (old, new) {
                // Lost sight: go and look where it was.
                let path = self.grid.path(self.who[i].pos, self.who[o].pos);
                self.who[i].mind.path = path;
            } else if new.is_none() && self.who[i].mind.path.is_empty() {
                let to = self.errand(i);
                self.who[i].mind.path = self.grid.path(self.who[i].pos, to);
            }
        }
        let foe = self.who[i].mind.target.filter(|&j| self.who[j].alive());
        let foe_eye = foe.map(|j| (self.who[j].pos + Vec3::Y * 1.2, self.who[j].vel));
        let f = &mut self.who[i];
        f.mind.think -= 1;

        let mut out = Input { yaw: f.yaw, pitch: f.pitch, ..Input::default() };
        // Follow the path in world space, whatever way the bot faces.
        let mut go = Vec3::ZERO;
        while let Some(p) = f.mind.path.last() {
            let d = Vec3::new(p.x - f.pos.x, 0.0, p.z - f.pos.z);
            if d.length() > 0.6 {
                go = d.normalize();
                break;
            }
            f.mind.path.pop();
        }
        let mut look;
        if let Some((at, _)) = foe_eye {
            f.mind.seen += 1;
            let d = at - f.eye();
            let dist = d.length();
            // Aim settles while the target stays in sight.
            let settle = 1.0 - (f.mind.seen as f32 / 100.0).min(1.0);
            let miss = 0.035 + 0.03 * (1.0 - f.mind.skill) + 0.11 * settle;
            let wave = Vec2::new((t * 2.7).sin() + (t * 6.1).sin() * 0.5, (t * 3.3).cos());
            look = Vec2::new(yaw_of(d) + wave.x * miss, (d.y / dist).asin() + wave.y * miss * 0.5);
            // Hold the recoil down, more or less.
            look -= f.recoil * (0.5 + 0.4 * f.mind.skill);
            let off = wrap(look.x - f.yaw).abs();
            let burst = (t * 1.3).sin() > -0.55;
            out.fire = f.mind.seen > 24 && off < 0.12 && dist < f.gun().range && burst;
            if f.knife {
                out.fire = f.mind.seen > 24 && off < 0.5 && dist < knife::REACH;
                out.swap = (dist > knife::GIVE_UP).then_some(Swap::To(Slot::Main));
            } else if f.ammo == 0 && (f.reload == 0 || f.reload > knife::SOON) && dist < knife::RUSH {
                out.swap = Some(Swap::To(Slot::Knife));
            }
            if f.vel.length() < 1.0 {
                f.mind.stuck += 1;
            }
            if f.mind.stuck > 15 || (t * 0.9).fract() < DT {
                f.mind.strafe = if f.mind.strafe > 0.0 { -1.0 } else { 1.0 };
                f.mind.stuck = 0;
            }
            let best = (f.gun().range * 0.35).min(14.0);
            let fwd = d.with_y(0.0).normalize_or_zero();
            let hurt = f.hp < max_hp(f.level) * 0.3;
            let push = if hurt { -0.9 } else { ((dist - best) / 4.0).clamp(-0.7, 0.9) };
            go = if f.knife { fwd } else { fwd.cross(Vec3::Y) * f.mind.strafe * 0.75 + fwd * push };
            f.mind.path.clear();
        } else {
            f.mind.seen = 0;
            let ahead = if go == Vec3::ZERO { dir(f.yaw, 0.0) } else { go };
            look = Vec2::new(yaw_of(ahead) + (t * 0.8).sin() * 0.5, 0.0);
            out.reload = f.ammo * 2 < f.gun().mag;
            out.swap = f.knife.then_some(Swap::To(Slot::Main));
            // Wedged against something: plan again.
            f.mind.stuck = if f.vel.length() < 0.8 { f.mind.stuck + 1 } else { 0 };
            if f.mind.stuck > 40 {
                f.mind.stuck = 0;
                f.mind.path.clear();
            }
        }
        let turn = 0.05 + 0.03 * f.mind.skill;
        out.yaw = wrap(f.yaw + wrap(look.x - f.yaw).clamp(-turn, turn));
        out.pitch = f.pitch + (look.y - f.pitch).clamp(-turn, turn);
        let (s, c) = out.yaw.sin_cos();
        out.mv = Vec2::new(go.x * c - go.z * s, -go.x * s - go.z * c);
        out
    }

    /// Somewhere to go when nobody is in sight: mostly a nearby orb, sometimes across the map.
    fn errand(&mut self, i: usize) -> Vec3 {
        let p = self.who[i].pos;
        if self.rng.unit() < 0.35 {
            return self.free_spot();
        }
        let near = |a: &&Orb, b: &&Orb| a.pos.distance(p).total_cmp(&b.pos.distance(p));
        self.orbs.iter().min_by(near).map_or(Vec3::ZERO, |o| o.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlaps;

    #[test]
    fn levels_guns_and_health_only_go_up() {
        assert_eq!((gun_at(1), gun_at(MAX_LEVEL)), (0, GUNS.len() - 1));
        for l in 1..MAX_LEVEL {
            assert!(need(l + 1) > need(l) && max_hp(l + 1) > max_hp(l) && gun_at(l + 1) >= gun_at(l));
        }
    }

    #[test]
    fn exp_levels_up_and_stops_at_the_top() {
        let mut g = Io::new(1, 0, 7);
        g.gain(0, need(1) + 3);
        assert_eq!((g.who[0].level, g.who[0].xp), (2, 3));
        g.gain(0, 1_000_000);
        assert_eq!((g.who[0].level, g.who[0].xp), (MAX_LEVEL, 0));
        assert_eq!(g.who[0].gun().name, "M134 Minigun");
    }

    /// Fires for two seconds and returns the spread and the highest recoil on the way.
    fn burst(input: Input) -> (f32, f32) {
        let mut g = Io::new(11, 0, 5);
        for f in &mut g.who[1..] {
            f.dead = u32::MAX;
        }
        g.solids.clear();
        g.who[0].pos = Vec3::new(0.0, 0.0, 30.0);
        let (mut spread, mut up) = (0.0f32, 0.0f32);
        for k in 0..HZ * 2 {
            g.step(&Input { fire: k > 20, ..input });
            spread = spread.max(g.who[0].spread());
            up = up.max(g.who[0].recoil.y);
        }
        (spread, up)
    }

    #[test]
    fn standing_still_shoots_straightest() {
        let still = burst(Input::default());
        let run = burst(Input { mv: Vec2::Y, ..Input::default() });
        let hop = burst(Input { jump: true, ..Input::default() });
        assert!(still.0 < GUNS[gun_at(11)].spread && still.1 < 0.001, "{still:?}");
        assert!(run.0 > still.0 * 2.0 && hop.0 > run.0, "{run:?} {hop:?}");
        assert!(run.1 > 0.03 && hop.1 > run.1, "{run:?} {hop:?}");
    }

    #[test]
    fn a_knife_kills_from_behind_and_hurts_from_the_front() {
        for (facing, dies) in [(0.0, true), (std::f32::consts::PI, false)] {
            let mut g = Io::new(20, 0, 5);
            for f in &mut g.who[2..] {
                f.dead = u32::MAX;
            }
            g.solids.clear();
            g.who[0].pos = Vec3::new(0.0, 0.0, 30.0);
            let knife = Input { swap: Some(Swap::To(Slot::Knife)), ..Input::default() };
            for _ in 0..=knife::DRAW {
                g.step(&knife);
            }
            let max = max_hp(g.who[1].level);
            let f = &mut g.who[1];
            (f.pos, f.yaw, f.safe, f.hp, f.mind.think) = (Vec3::new(0.0, 0.0, 28.4), facing, 0, max, 99);
            assert!(g.aimed(0));
            g.act(0, &Input { fire: true, ..Input::default() });
            assert_eq!(!g.who[1].alive(), dies);
            assert!(dies || (g.who[1].hp - max * (1.0 - knife::CUT)).abs() < 0.1);
            // Back to the gun, with the rounds it had.
            g.act(0, &Input { swap: Some(Swap::Last), ..Input::default() });
            assert!(!g.who[0].knife && g.who[0].ammo == g.who[0].gun().mag);
        }
    }

    #[test]
    fn nobody_ends_up_inside_a_wall() {
        let mut g = Io::new(10, 0, 3);
        for _ in 0..HZ * 60 {
            let i = g.think(0);
            g.step(&i);
            for f in g.who.iter().filter(|f| f.alive()) {
                assert!(!g.solids.iter().any(|s| overlaps(f.pos, s)), "{}", f.pos);
            }
        }
    }

    /// The player is steered like a middling bot. Prints how long each level takes.
    #[test]
    fn a_session_is_lively_and_reaches_the_top() {
        let mut reached = 0;
        for seed in 1..=4 {
            let mut g = Io::new(1, 0, seed);
            g.who[0].mind.skill = 0.5;
            let mut first = [0u32; 26];
            let (mut mins, mut orbs, mut slashes) = (0, 0, 0);
            while mins < 60 * HZ * 60 && g.who[0].level < MAX_LEVEL {
                let i = if g.who[0].alive() { g.think(0) } else { Input::default() };
                g.step(&i);
                mins += 1;
                let l = g.who[0].level as usize;
                if first[l] == 0 {
                    first[l] = mins / HZ;
                }
                slashes += g.events.iter().filter(|e| matches!(e, Event::Slash { .. })).count();
                orbs += g.events.iter().filter(|e| matches!(e, Event::Orb)).count();
                g.events.clear();
            }
            let me = &g.who[0];
            reached += (me.level == MAX_LEVEL) as u32;
            let bots: u32 = g.who[1..].iter().map(|f| f.kills).sum();
            println!(
                "seed {seed}: level {} after {} s, {} kills, {} deaths, {orbs} orbs, {slashes} slashes, bot kills {bots}, \
                 seconds to 5/10/15/20/25: {:?}",
                me.level, mins / HZ, me.kills, me.deaths, [5, 10, 15, 20, 25].map(|l| first[l])
            );
            assert!(me.kills > 5 && bots > 30);
        }
        assert!(reached >= 2, "too hard to reach the top");
    }
}
