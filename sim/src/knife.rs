//! The knife, which everybody always has in the arena and the bomb mode.

use crate::{Solid, Vec3, dir, io::GUNS, wall_dist};

/// What it looks like: models are numbered like [`GUNS`], and this one follows them.
pub const MODEL: usize = GUNS.len();
/// How far away somebody can be, in metres from middle to middle.
pub const REACH: f32 = 2.0;
/// Ticks between two slashes.
pub const GAP: u32 = 28;
/// Running speed with it, compared to a pistol.
pub const PACE: f32 = 1.12;
/// How loud steps are with it, compared to any gun.
pub(crate) const HUSH: f32 = 0.6;
/// Share of a full health bar that a slash takes.
pub(crate) const CUT: f32 = 0.45;
/// How much worse it is from behind.
const STAB: f32 = 3.0;
/// Ticks until a weapon is ready after switching to it.
pub const DRAW: u32 = 20;
/// Bots without a loaded gun draw it when somebody is this close, and put it away beyond the second.
pub(crate) const RUSH: f32 = 5.0;
pub(crate) const GIVE_UP: f32 = 8.0;
/// Bots rather finish reloading when it takes no longer than this, in ticks.
pub(crate) const SOON: u32 = 30;

/// The closest of `others` that a slash from `pos` would hit. It needs no exact aim.
pub(crate) fn target(solids: &[Solid], pos: Vec3, yaw: f32, others: impl Iterator<Item = (usize, Vec3)>) -> Option<usize> {
    let reachable = |p: Vec3| {
        let (away, flat) = (p - pos, (p - pos).with_y(0.0));
        let far = away.length();
        if flat.length() > REACH || away.y.abs() > 1.2 {
            return false;
        }
        // Fighters can stand inside each other.
        far < 0.4
            || dir(yaw, 0.0).dot(flat.normalize_or_zero()) > 0.75
                && wall_dist(solids, pos + Vec3::Y * 1.3, away / far) > far - 0.1
    };
    others
        .filter(|(_, p)| reachable(*p))
        .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
        .map(|(i, _)| i)
}

/// Share of a full health bar that a slash from `pos` takes off somebody at `p` who looks along `yaw`.
pub(crate) fn damage(pos: Vec3, p: Vec3, yaw: f32) -> f32 {
    let behind = dir(yaw, 0.0).dot((p - pos).with_y(0.0).normalize_or_zero()) > 0.5;
    if behind { CUT * STAB } else { CUT }
}

/// Where the blade lands on somebody at `p`.
pub(crate) fn mark(pos: Vec3, p: Vec3) -> Vec3 {
    p + Vec3::Y * 1.2 - (p - pos).with_y(0.0).normalize_or_zero() * 0.35
}
