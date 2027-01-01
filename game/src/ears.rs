//! How loud things are, the same in the page and the desktop app.

use sim::{Vec3, raid::TEAM};

use crate::{Mode, with};

/// How far a run can be heard, in metres.
const RUN: f32 = 26.0;

/// Loudness and pitch of a footstep by fighter `who` at a place, if the player can hear it.
pub fn step(who: usize, at: Vec3, loud: f32, dist: f32) -> Option<(f32, f32)> {
    let (watched, friend) = with(|g| (g.watched(), g.mode == Mode::Raid && who < TEAM));
    let vol = if who == watched {
        0.1 * loud
    } else {
        // Quiet steps do not carry as far. Those of friends must not hide the others.
        let near = 1.0 - dist / (RUN * loud.sqrt());
        0.5 * loud.sqrt() * near.max(0.0).powi(2) * if friend { 0.4 } else { 1.0 }
    };
    // No two steps sound the same.
    let pitch = 0.85 + 0.3 * ((at.x + at.z) * 7.3).rem_euclid(1.0);
    (vol > 0.004).then_some((vol, pitch))
}
