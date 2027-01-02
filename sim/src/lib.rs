//! Time-loop arena: the whole rule set, with no engine in it.
//!
//! Everything advances in fixed 60 Hz ticks and is deterministic. Enemy movement depends only on
//! the tick, so a recorded run that killed an enemy at second 5 kills it again at second 5.

pub use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub mod dust;
pub mod io;
pub mod knife;
pub mod lan;
pub mod level;
pub mod medina;
mod nav;
pub mod raid;
pub mod serra;
pub mod town;
pub use level::{Kind, Spec, solids, waves};

pub const HZ: u32 = 60;
pub const DT: f32 = 1.0 / HZ as f32;
pub const LOOP_TICKS: u32 = 20 * HZ;
pub const MAX_LOOPS: usize = 6;
pub const ARENA: f32 = 22.0;
pub const EYE: f32 = 1.62;
pub const MAG: u32 = 18;
pub const RELOAD: u32 = 60;
const SHOT_GAP: u32 = 8;
const DAMAGE: f32 = 25.0;
const SPEED: f32 = 7.8;
const RADIUS: f32 = 0.35;
const HEIGHT: f32 = 1.8;
const STEP: f32 = 0.45;
/// Share of the speed that is left when walking on purpose.
const SLOW: f32 = 0.5;
const REWIND_TICKS: f32 = 80.0;
const CLEAR_TICKS: u32 = 150;

#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize)]
pub struct Input {
    /// x = right, y = forward, length <= 1
    pub mv: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    pub fire: bool,
    pub jump: bool,
    /// Walk instead of run, which is hard to hear.
    pub slow: bool,
    pub reload: bool,
    /// Fire by itself while the crosshair is on something that can be hurt (touch default).
    pub auto_fire: bool,
    /// Held to plant or defuse the bomb.
    pub act: bool,
    /// Change weapons, in the arena and the bomb mode.
    pub swap: Option<Swap>,
}

/// Where weapons are carried.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub enum Slot {
    /// The big gun. In the arena the only one.
    Main,
    #[default]
    Side,
    Knife,
}

impl Slot {
    pub const ALL: [Slot; 3] = [Slot::Main, Slot::Side, Slot::Knife];
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Swap {
    To(Slot),
    /// The next one in the order of [`Slot`], and the one before.
    Next,
    Back,
    /// The weapon held before this one.
    Last,
}

/// One recorded tick of a run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fired: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// The clock waits for the first move or shot.
    Ready,
    Playing,
    Rewind,
    Cleared,
    Failed,
    Won,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum LoopEnd {
    Time,
    Death,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Event {
    /// `gun` is its index in [`io::GUNS`], and 0 in the time loop.
    Shot { from: Vec3, to: Vec3, gun: usize, ghost: bool },
    /// A swing with the knife, whether it hits or not.
    Slash { at: Vec3, ghost: bool },
    Hit { at: Vec3, ghost: bool },
    Blocked { at: Vec3, ghost: bool },
    Kill { at: Vec3, kind: Kind, ghost: bool },
    EnemyShot { at: Vec3 },
    Hurt { from: Vec3 },
    Latched { at: Vec3 },
    Reload,
    /// Another weapon is in hand.
    Swap,
    Jump,
    /// A foot comes down, in the arena and the bomb mode. `loud` is 1 at a run.
    Step { who: usize, at: Vec3, loud: f32 },
    LoopEnd(LoopEnd),
    LoopStart,
    WaveClear,
    Failed,
    Won,
    // Only in the arena mode; fighters are numbered, 0 is the player.
    LevelUp { level: u32 },
    Died { by: usize },
    Spawned,
    Frag { killer: usize, victim: usize, xp: u32 },
    Orb,
    // Only in the bomb mode; fighters are numbered as above.
    /// Everybody is back at the start, and the shop is open.
    RoundStart,
    /// The shop is closed, and everybody can move.
    Go,
    /// The bomb, ticking.
    Beep { at: Vec3 },
    Planted { at: Vec3 },
    Defused { at: Vec3 },
    Exploded { at: Vec3 },
    RoundOver { won: bool },
    MatchOver,
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub spec: Spec,
    pub hp: f32,
    pub died: Option<u32>,
    pub hit_at: Option<u32>,
    /// Only used by the shield bearer, which turns slowly towards whoever is closest.
    pub yaw: f32,
    latched: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Bullet {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub hp: f32,
    pub ammo: u32,
    pub reload: u32,
    pub grounded: bool,
    cool: u32,
}

pub struct Sim {
    pub phase: Phase,
    pub wave: usize,
    pub tick: u32,
    /// The loop ends here. Latched crawlers pull it closer.
    pub limit: u32,
    pub player: Player,
    pub enemies: Vec<Enemy>,
    pub bullets: Vec<Bullet>,
    pub ghosts: Vec<Vec<Frame>>,
    pub rec: Vec<Frame>,
    pub events: Vec<Event>,
    pub solids: Vec<Solid>,
    /// Loops spent on each finished wave.
    pub loops_used: Vec<usize>,
    pub last_end: LoopEnd,
    phase_t: u32,
}

pub fn dir(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos())
}

/// Yaw that looks along `d`.
pub fn yaw_of(d: Vec3) -> f32 {
    (-d.x).atan2(-d.z)
}

pub fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

fn ray_box(o: Vec3, d: Vec3, s: &Solid) -> Option<f32> {
    let inv = d.recip();
    let (a, b) = ((s.min - o) * inv, (s.max - o) * inv);
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (far >= near.max(0.0)).then_some(near.max(0.0))
}

fn ray_sphere(o: Vec3, d: Vec3, c: Vec3, r: f32) -> Option<f32> {
    let m = c - o;
    let along = m.dot(d);
    if along < 0.0 {
        return None;
    }
    let miss = m.length_squared() - along * along;
    (miss <= r * r).then(|| along - (r * r - miss).sqrt())
}

impl Player {
    fn spawn(i: usize) -> Self {
        let pos = level::spawn(i);
        Player {
            pos,
            vel: Vec3::ZERO,
            yaw: yaw_of(-pos),
            pitch: 0.0,
            hp: 100.0,
            ammo: MAG,
            reload: 0,
            grounded: true,
            cool: 0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * EYE
    }
}

impl Enemy {
    fn new(spec: Spec) -> Self {
        let yaw = yaw_of(-spec.pos(0));
        Enemy { hp: spec.kind.hp(), spec, died: None, hit_at: None, yaw, latched: false }
    }

    pub fn visible_at(&self, tick: u32) -> bool {
        tick >= self.spec.delay && self.died.is_none_or(|d| tick < d)
    }
}

impl Sim {
    pub fn new(wave: usize) -> Self {
        let mut s = Sim {
            phase: Phase::Ready,
            wave,
            tick: 0,
            limit: LOOP_TICKS,
            player: Player::spawn(0),
            enemies: vec![],
            bullets: vec![],
            ghosts: vec![],
            rec: vec![],
            events: vec![],
            solids: solids(),
            loops_used: vec![],
            last_end: LoopEnd::Time,
            phase_t: 0,
        };
        s.begin_loop();
        s
    }

    fn begin_loop(&mut self) {
        self.phase = Phase::Ready;
        self.tick = 0;
        self.phase_t = 0;
        self.limit = LOOP_TICKS;
        self.player = Player::spawn(self.ghosts.len());
        self.enemies = waves()[self.wave].iter().cloned().map(Enemy::new).collect();
        self.bullets.clear();
        self.rec.clear();
        self.events.push(Event::LoopStart);
    }

    /// Start the current wave over with no recordings.
    pub fn retry_wave(&mut self) {
        self.ghosts.clear();
        self.begin_loop();
    }

    pub fn wave_count() -> usize {
        waves().len()
    }

    pub fn alive(&self) -> usize {
        self.enemies.iter().filter(|e| e.died.is_none()).count()
    }

    /// Give up on the rest of this loop and keep the recording.
    pub fn end_loop_now(&mut self) {
        if self.phase == Phase::Playing && self.tick > HZ / 2 {
            self.end_loop(LoopEnd::Time);
        }
    }

    /// The tick to draw: runs backwards during a rewind.
    pub fn view_tick(&self) -> u32 {
        if self.phase != Phase::Rewind {
            return self.tick;
        }
        let t = self.phase_t as f32 / REWIND_TICKS;
        let eased = t * t * (3.0 - 2.0 * t);
        (self.tick as f32 * (1.0 - eased)) as u32
    }

    pub fn step(&mut self, input: &Input) {
        match self.phase {
            Phase::Ready => {
                self.player.yaw = input.yaw;
                self.player.pitch = input.pitch;
                if input.fire || input.jump || input.mv.length_squared() > 0.01 {
                    self.phase = Phase::Playing;
                    self.play(input);
                }
            }
            Phase::Playing => self.play(input),
            Phase::Rewind => {
                self.phase_t += 1;
                if self.phase_t as f32 >= REWIND_TICKS {
                    self.ghosts.push(std::mem::take(&mut self.rec));
                    if self.ghosts.len() >= MAX_LOOPS {
                        self.phase = Phase::Failed;
                        self.events.push(Event::Failed);
                    } else {
                        self.begin_loop();
                    }
                }
            }
            Phase::Cleared => {
                self.phase_t += 1;
                if self.phase_t >= CLEAR_TICKS {
                    self.wave += 1;
                    self.ghosts.clear();
                    self.begin_loop();
                }
            }
            Phase::Failed | Phase::Won => {}
        }
    }

    fn play(&mut self, input: &Input) {
        self.move_player(input);
        let fired = self.trigger(input);
        self.rec.push(Frame {
            pos: self.player.pos,
            yaw: self.player.yaw,
            pitch: self.player.pitch,
            fired,
        });

        for g in 0..self.ghosts.len() {
            if let Some(f) = self.ghosts[g].get(self.tick as usize).copied()
                && f.fired
            {
                self.shoot(f.pos + Vec3::Y * EYE, dir(f.yaw, f.pitch), true);
            }
        }
        if fired {
            self.shoot(self.player.eye(), dir(self.player.yaw, self.player.pitch), false);
        }

        self.enemies_act();
        self.bullets_fly();
        self.tick += 1;

        if self.alive() == 0 {
            self.loops_used.push(self.ghosts.len() + 1);
            self.phase_t = 0;
            self.bullets.clear();
            if self.wave + 1 == Self::wave_count() {
                self.phase = Phase::Won;
                self.events.push(Event::Won);
            } else {
                self.phase = Phase::Cleared;
                self.events.push(Event::WaveClear);
            }
        } else if self.player.hp <= 0.0 {
            self.end_loop(LoopEnd::Death);
        } else if self.tick >= self.limit {
            self.end_loop(LoopEnd::Time);
        }
    }

    fn end_loop(&mut self, why: LoopEnd) {
        self.phase = Phase::Rewind;
        self.phase_t = 0;
        self.last_end = why;
        self.bullets.clear();
        self.events.push(Event::LoopEnd(why));
    }

    // ---- player ----

    fn move_player(&mut self, input: &Input) {
        let p = &mut self.player;
        p.yaw = input.yaw;
        p.pitch = input.pitch.clamp(-1.5, 1.5);
        let mut body = Body { pos: p.pos, vel: p.vel, grounded: p.grounded };
        if body.walk(input, SPEED, &self.solids, ARENA) {
            self.events.push(Event::Jump);
        }
        (p.pos, p.vel, p.grounded) = (body.pos, body.vel, body.grounded);
    }

    fn trigger(&mut self, input: &Input) -> bool {
        let want = input.fire || (input.auto_fire && self.aimed().is_some());
        let p = &mut self.player;
        p.cool = p.cool.saturating_sub(1);
        if p.reload > 0 {
            p.reload -= 1;
            if p.reload == 0 {
                p.ammo = MAG;
            }
            return false;
        }
        if p.ammo == 0 || (input.reload && p.ammo < MAG) {
            p.reload = RELOAD;
            self.events.push(Event::Reload);
            return false;
        }
        if want && p.cool == 0 {
            p.cool = SHOT_GAP;
            p.ammo -= 1;
            return true;
        }
        false
    }

    /// Enemy under the crosshair that a shot would hurt right now.
    pub fn aimed(&self) -> Option<usize> {
        let d = dir(self.player.yaw, self.player.pitch);
        let (_, hit) = self.trace(self.player.eye(), d);
        hit.filter(|&i| !self.shielded(i, d))
    }

    // ---- shooting ----

    fn wall_dist(&self, o: Vec3, d: Vec3) -> f32 {
        wall_dist(&self.solids, o, d)
    }

    fn trace(&self, o: Vec3, d: Vec3) -> (f32, Option<usize>) {
        let mut best = (self.wall_dist(o, d), None);
        for (i, e) in self.enemies.iter().enumerate() {
            if !e.visible_at(self.tick) {
                continue;
            }
            for (off, r) in e.spec.kind.spheres() {
                if let Some(t) = ray_sphere(o, d, e.spec.pos(self.tick) + *off, *r)
                    && t < best.0
                {
                    best = (t, Some(i));
                }
            }
        }
        best
    }

    fn shielded(&self, i: usize, d: Vec3) -> bool {
        let e = &self.enemies[i];
        let flat = Vec3::new(d.x, 0.0, d.z).normalize_or_zero();
        e.spec.kind == Kind::Shield && dir(e.yaw, 0.0).dot(-flat) > 0.2
    }

    fn shoot(&mut self, o: Vec3, d: Vec3, ghost: bool) {
        let (t, hit) = self.trace(o, d);
        let at = o + d * t;
        self.events.push(Event::Shot { from: o, to: at, gun: 0, ghost });
        let Some(i) = hit else { return };
        if self.shielded(i, d) {
            self.events.push(Event::Blocked { at, ghost });
            return;
        }
        let tick = self.tick;
        let e = &mut self.enemies[i];
        e.hp -= DAMAGE;
        e.hit_at = Some(tick);
        if e.hp <= 0.0 {
            e.died = Some(tick);
            let (at, kind) = (e.spec.pos(tick) + e.spec.kind.spheres()[0].0, e.spec.kind);
            self.events.push(Event::Kill { at, kind, ghost });
        } else {
            self.events.push(Event::Hit { at, ghost });
        }
    }

    // ---- enemies ----

    /// Chest positions of the player and every recording still running.
    fn targets(&self) -> impl Iterator<Item = Vec3> + '_ {
        let ghosts = self.ghosts.iter().filter_map(|g| g.get(self.tick as usize)).map(|f| f.pos);
        std::iter::once(self.player.pos).chain(ghosts).map(|p| p + Vec3::Y * 1.2)
    }

    fn enemies_act(&mut self) {
        let t = self.tick;
        for i in 0..self.enemies.len() {
            let e = &self.enemies[i];
            if !e.visible_at(t) {
                continue;
            }
            let age = t - e.spec.delay;
            let muzzle = e.spec.pos(t) + e.spec.kind.spheres()[0].0;
            if e.spec.kind == Kind::Crawler {
                if e.spec.arrived(t) {
                    self.limit = self.limit.saturating_sub(1).max(t + 1);
                    if !e.latched {
                        self.enemies[i].latched = true;
                        self.events.push(Event::Latched { at: muzzle });
                    }
                }
                continue;
            }
            let near = |a: &Vec3, b: &Vec3| a.distance(muzzle).total_cmp(&b.distance(muzzle));
            let kind = e.spec.kind;
            if kind == Kind::Shield {
                let yaw = e.yaw;
                if let Some(n) = self.targets().min_by(near) {
                    let turn = wrap(yaw_of(n - muzzle) - yaw).clamp(-0.022, 0.022);
                    self.enemies[i].yaw = wrap(yaw + turn);
                }
            }
            if !kind.fires(age, i as u32) {
                continue;
            }
            let seen = self
                .targets()
                .filter(|p| {
                    let d = *p - muzzle;
                    self.wall_dist(muzzle, d.normalize()) >= d.length() - 0.3
                })
                .min_by(near);
            if let Some(p) = seen {
                let d = (p - muzzle).normalize();
                self.bullets.push(Bullet {
                    pos: muzzle + d * 0.9,
                    vel: d * kind.bullet_speed(),
                    life: 240,
                });
                self.events.push(Event::EnemyShot { at: muzzle });
            }
        }
    }

    fn bullets_fly(&mut self) {
        let bodies: Vec<Vec3> = self.targets().map(|p| p - Vec3::Y * 0.3).collect();
        let mut bullets = std::mem::take(&mut self.bullets);
        bullets.retain_mut(|b| {
            b.pos += b.vel * DT;
            b.life -= 1;
            for (i, c) in bodies.iter().enumerate() {
                let d = b.pos - *c;
                if Vec2::new(d.x, d.z).length() < 0.5 && d.y.abs() < 0.95 {
                    if i == 0 {
                        self.player.hp -= 10.0;
                        self.events.push(Event::Hurt { from: b.pos - b.vel });
                    }
                    return false;
                }
            }
            let inside = self
                .solids
                .iter()
                .any(|s| b.pos.cmpge(s.min).all() && b.pos.cmple(s.max).all());
            b.life > 0 && b.pos.y > 0.0 && !inside && b.pos.x.abs().max(b.pos.z.abs()) < ARENA
        });
        self.bullets = bullets;
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub pos: Vec3,
    pub vel: Vec3,
    pub grounded: bool,
}

impl Body {
    /// One tick of running, stepping up stairs, jumping and falling. True if it jumped.
    pub fn walk(&mut self, input: &Input, speed: f32, solids: &[Solid], half: f32) -> bool {
        let blocked = |p: Vec3| solids.iter().find(|s| overlaps(p, s)).copied();
        let mv = input.mv.clamp_length_max(1.0);
        let (s, c) = input.yaw.sin_cos();
        let want = Vec3::new(c * mv.x - s * mv.y, 0.0, -s * mv.x - c * mv.y) * speed * if input.slow { SLOW } else { 1.0 };
        let grip = if self.grounded { 0.22 } else { 0.06 };
        self.vel.x += (want.x - self.vel.x) * grip;
        self.vel.z += (want.z - self.vel.z) * grip;
        let jumped = input.jump && self.grounded;
        if jumped {
            self.vel.y = 7.2;
            self.grounded = false;
        }
        self.vel.y -= 20.0 * DT;

        for axis in [0, 2] {
            let mut next = self.pos;
            next[axis] = (next[axis] + self.vel[axis] * DT).clamp(-half + RADIUS, half - RADIUS);
            // Touching several steps at once: the tallest one decides.
            let top = solids
                .iter()
                .filter(|s| overlaps(next, s))
                .map(|s| s.max.y)
                .fold(f32::MIN, f32::max);
            if top > f32::MIN {
                let raised = Vec3::new(next.x, top, next.z);
                if self.grounded && top - self.pos.y <= STEP && blocked(raised).is_none() {
                    self.pos = raised;
                } else {
                    self.vel[axis] = 0.0;
                }
            } else {
                self.pos = next;
            }
        }

        let next = self.pos + Vec3::Y * self.vel.y * DT;
        self.grounded = false;
        if let Some(hit) = blocked(next) {
            if self.vel.y <= 0.0 {
                self.pos.y = hit.max.y;
                self.grounded = true;
            }
            self.vel.y = 0.0;
        } else if next.y <= 0.0 {
            self.pos.y = 0.0;
            self.vel.y = 0.0;
            self.grounded = true;
        } else {
            self.pos = next;
        }
        jumped
    }
}

/// How loud the footstep is that ends this tick of moving from `old` to `new`, if one does. `since` counts the
/// metres from one step to the next, and `full` is the speed of a run.
fn footstep(since: &mut f32, old: &Body, new: &Body, full: f32) -> Option<f32> {
    if !new.grounded {
        return None;
    }
    if !old.grounded && old.vel.y < -5.0 {
        *since = 0.0;
        return Some(1.3);
    }
    let moved = (new.pos - old.pos).with_y(0.0).length();
    let share = moved / DT / full;
    *since += moved;
    if *since < 0.9 + 1.5 * share {
        return None;
    }
    *since = 0.0;
    Some(0.2 + 0.8 * ((share - 0.55) / 0.35).clamp(0.0, 1.0))
}

/// Distance to the first wall or the floor.
fn wall_dist(solids: &[Solid], o: Vec3, d: Vec3) -> f32 {
    let floor = if d.y < 0.0 { -o.y / d.y } else { 140.0 };
    solids.iter().filter_map(|s| ray_box(o, d, s)).fold(floor.min(140.0), f32::min)
}

/// How much stands in the way of a sound from `p` to an ear at `ear`, from 0 for nothing to 1 for walls
/// all around. Sound also gets past the edges of things.
pub fn muffled(solids: &[Solid], ear: Vec3, p: Vec3) -> f32 {
    // Feet are on the floor, which is not in the way.
    let p = p + Vec3::Y * 0.4;
    let side = (p - ear).cross(Vec3::Y).normalize_or_zero();
    let ways = [Vec3::ZERO, side, -side, Vec3::Y * 1.5];
    let blocked = ways.into_iter().filter(|way| {
        let d = p + *way - ear;
        wall_dist(solids, ear, d.normalize_or(Vec3::Y)) < d.length() - 0.05
    });
    blocked.count() as f32 / ways.len() as f32
}

fn overlaps(p: Vec3, s: &Solid) -> bool {
    p.x + RADIUS > s.min.x
        && p.x - RADIUS < s.max.x
        && p.z + RADIUS > s.min.z
        && p.z - RADIUS < s.max.z
        && p.y + HEIGHT > s.min.y
        && p.y < s.max.y - 0.001
}

#[cfg(test)]
mod tests;
