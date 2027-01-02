//! Shots, knife slashes and the damage they do.

use super::*;

impl Raid {

    /// First thing on a ray: distance, and the opponent with the damage factor of the part hit.
    /// Shots pass through friends.
    fn trace(&self, me: usize, o: Vec3, d: Vec3) -> (f32, Option<(usize, f32)>) {
        let mut best = (wall_dist(&self.solids, o, d), None);
        for (j, u) in self.units.iter().enumerate() {
            if team(j) == team(me) || !u.alive() {
                continue;
            }
            for (part, (y, r, k)) in PARTS.into_iter().enumerate() {
                if let Some(t) = ray_sphere(o, d, u.pos + Vec3::Y * y, r)
                    && t < best.0
                {
                    best = (t, Some((j, if part == 0 { HEAD } else { k })));
                }
            }
        }
        best
    }

    /// Would a shot from `i` land on an opponent right now?
    pub fn aimed(&self, i: usize) -> bool {
        let u = &self.units[i];
        if u.slot == Slot::Knife {
            return u.alive() && self.in_reach(i).is_some();
        }
        let (yaw, pitch) = u.aim();
        let (t, hit) = self.trace(i, u.eye(), dir(yaw, pitch));
        u.alive() && t < u.arm().gun.range && hit.is_some()
    }

    /// The opponent that a slash from `i` would hit now.
    fn in_reach(&self, i: usize) -> Option<usize> {
        let u = &self.units[i];
        let others = self.units.iter().enumerate().filter(|(j, u)| team(*j) != team(i) && u.alive());
        knife::target(&self.solids, u.pos, u.yaw, others.map(|(j, u)| (j, u.pos)))
    }

    pub(super) fn slash(&mut self, i: usize) {
        let (pos, eye) = (self.units[i].pos, self.units[i].eye());
        self.tell(To::By(i), Event::Slash { at: eye, ghost: false });
        if let Some(j) = self.in_reach(i) {
            let u = &self.units[j];
            self.hurt(i, j, knife::damage(pos, u.pos, u.yaw) * 100.0, eye, knife::mark(pos, u.pos));
        }
    }

    pub(super) fn shoot(&mut self, i: usize, o: Vec3, d: Vec3, gun: &Gun) {
        let (t, hit) = self.trace(i, o, d);
        let at = o + d * t.min(gun.range);
        self.tell(To::By(i), Event::Shot { from: o, to: at, gun: self.units[i].arm().model, ghost: false });
        if let Some((j, part)) = hit.filter(|_| t <= gun.range) {
            self.hurt(i, j, gun.dmg * part, o, at);
        }
    }

    /// `i` hits `j` from `o` at the point `at`. Nobody gets hurt once the round is decided.
    pub(super) fn hurt(&mut self, i: usize, j: usize, dmg: f32, o: Vec3, at: Vec3) {
        if self.stage == Stage::Over {
            return;
        }
        let tick = self.tick;
        let mercy = if self.humans[j] && !self.humans[i] { MERCY } else { 1.0 };
        let with = self.units[i].held();
        let u = &mut self.units[j];
        let mut dmg = dmg * mercy;
        if u.armor > 0.0 {
            u.armor = (u.armor - dmg * 0.4).max(0.0);
            dmg *= ARMOR;
        }
        u.hp = (u.hp - dmg).max(0.0);
        (u.hit_at, u.last_hurt, u.hurt_by) = (tick, tick, Some(i));
        let down = !u.alive();
        self.tell(To::By(i), Event::Hit { at, ghost: false });
        self.tell(To::Only(j), Event::Hurt { from: o });
        if down {
            let u = &mut self.units[j];
            u.deaths += 1;
            u.work = 0;
            u.killer = Some((i, with));
            let body = u.pos + Vec3::Y;
            self.leave_gun(j);
            self.units[i].kills += 1;
            self.pay(i, KILL);
            self.tell(To::By(i), Event::Kill { at: body, kind: Kind::Drone, ghost: false });
            self.tell(To::All, Event::Frag { killer: i, victim: j, xp: KILL });
            self.tell(To::Only(j), Event::Died { by: i });
        }
    }
}
