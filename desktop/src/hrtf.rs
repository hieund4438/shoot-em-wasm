//! What a head does to sound on its way to each ear, which is how people tell where it comes from: the
//! ear on the far side hears it later and duller, and the outer ears colour it differently from in
//! front, behind, above and below. Browsers have this built in.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};

use sim::Vec3;

/// The measurements in `kemar.bin` need this many samples a second.
pub const RATE: f32 = 44100.0;
/// Samples per response.
const TAPS: usize = 64;
/// Elevations from [`LOWEST`] up and azimuths from ahead to behind, this many degrees apart.
const RISE: (usize, f32) = (14, 10.0);
const TURN: (usize, f32) = (13, 15.0);
const LOWEST: f32 = -40.0;
/// Seconds that sound takes for the radius of a head.
const RADIUS: f32 = 0.0875 / 343.0;
/// Room for the longest delay and a response. A power of two.
const PAST: usize = 128;

/// See `make.py` next to it for what is in there.
static KEMAR: &[u8; RISE.0 * TURN.0 * 2 * TAPS * 2] = include_bytes!("../hrtf/kemar.bin");

/// Both ears' view of one sound from a fixed direction.
pub struct Ears {
    /// For the left and the right ear, the latest sample last.
    taps: [[f32; TAPS]; 2],
    /// In samples.
    delay: [usize; 2],
    /// The last samples, twice in a row so that any stretch of them is in one piece.
    past: [f32; PAST * 2],
    now: usize,
}

impl Ears {
    /// `at` points towards the sound: right, up and ahead.
    pub fn new(at: Vec3) -> Self {
        let at = at.normalize_or(Vec3::Z);
        let rise = ((at.y.clamp(-1.0, 1.0).asin().to_degrees() - LOWEST) / RISE.1).clamp(0.0, (RISE.0 - 1) as f32);
        let turn = at.x.abs().atan2(at.z).to_degrees() / TURN.1;
        // In between the measured directions, blend the closest four.
        let (r, t) = ((rise as usize).min(RISE.0 - 2), (turn as usize).min(TURN.0 - 2));
        let (up, back) = (rise - r as f32, turn - t as f32);
        let corners = [
            (r, t, (1.0 - up) * (1.0 - back)),
            (r, t + 1, (1.0 - up) * back),
            (r + 1, t, up * (1.0 - back)),
            (r + 1, t + 1, up * back),
        ];
        let mut ears = Ears { taps: [[0.0; TAPS]; 2], delay: [0; 2], past: [0.0; PAST * 2], now: 0 };
        let near = (at.x > 0.0) as usize;
        for far in 0..2 {
            let taps = &mut ears.taps[near ^ far];
            for (r, t, share) in corners {
                let start = ((r * TURN.0 + t) * 2 + far) * TAPS * 2;
                for (tap, b) in taps.iter_mut().rev().zip(KEMAR[start..][..TAPS * 2].as_chunks().0) {
                    *tap += i16::from_le_bytes(*b) as f32 / 8192.0 * share * FRAC_1_SQRT_2;
                }
            }
        }
        // The way around a ball.
        let side = at.x.abs().min(1.0);
        ears.delay[1 - near] = (RADIUS * (side.asin() + side) * RATE).round() as usize;
        ears
    }

    /// What the left and the right ear hear when the sound goes on with `x`.
    pub fn hear(&mut self, x: f32) -> [f32; 2] {
        (self.past[self.now], self.past[self.now + PAST]) = (x, x);
        let heard = std::array::from_fn(|ear| {
            let end = self.now + PAST - self.delay[ear];
            let (past, taps) = (self.past[end + 1 - TAPS..=end].as_chunks::<8>().0, self.taps[ear].as_chunks::<8>().0);
            // In eights, which the processor does at once.
            let mut sum = [0.0; 8];
            for (past, taps) in past.iter().zip(taps) {
                for ((sum, x), t) in sum.iter_mut().zip(past).zip(taps) {
                    *sum += x * t;
                }
            }
            sum.iter().sum()
        });
        self.now = (self.now + 1) % PAST;
        heard
    }
}

// The longest delay, for a sound right beside the head.
const _: () = assert!((RADIUS * (FRAC_PI_2 + 1.0) * RATE) as usize + 1 + TAPS <= PAST);

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use sim::Vec2;

    use super::*;

    /// What both ears hear of a click from `at`.
    fn click(at: Vec3) -> [Vec<f32>; 2] {
        let mut ears = Ears::new(at);
        let heard: Vec<_> = (0..PAST).map(|i| ears.hear((i == 0) as u32 as f32)).collect();
        std::array::from_fn(|ear| heard.iter().map(|h| h[ear]).collect())
    }

    fn all(ear: &[f32]) -> f32 {
        ear.iter().map(|x| x * x).sum()
    }

    /// The share of one frequency in it.
    fn tone(ear: &[f32], freq: f32) -> f32 {
        let turn = |(i, x): (usize, &f32)| Vec2::from_angle(i as f32 * freq / RATE * TAU) * *x;
        ear.iter().enumerate().map(turn).sum::<Vec2>().length_squared()
    }

    #[test]
    fn sides_are_told_apart_and_mirror_each_other() {
        let ([a, b], [c, d]) = (click(-Vec3::X), click(Vec3::X));
        assert!(all(&d) > 10.0 * all(&c));
        assert_eq!((a, b), (d, c));
        let [left, right] = click(Vec3::Z);
        assert_eq!(left, right);
        // The far ear hears it about 0.65 ms later.
        assert_eq!(Ears::new(Vec3::X).delay, [29, 0]);
        assert_eq!(Ears::new(Vec3::Z).delay, [0, 0]);
    }

    #[test]
    fn behind_is_duller_than_ahead_and_heights_differ() {
        let (ahead, behind) = (click(Vec3::Z), click(-Vec3::Z));
        let bright = |ear: &[f32]| tone(ear, 14000.0) / tone(ear, 1000.0);
        assert!(bright(&ahead[0]) > 4.0 * bright(&behind[0]));
        let (up, down) = (click(Vec3::new(0.0, 0.6, 0.8)), click(Vec3::new(0.0, -0.5, 0.87)));
        assert!(tone(&up[0], 6000.0) > 4.0 * tone(&down[0], 6000.0));
    }

    #[test]
    fn any_direction_is_fine() {
        for i in 0..2000 {
            let (a, y) = (i as f32 * 2.4, i as f32 / 1000.0 - 1.0);
            let flat = (1.0 - y * y).max(0.0).sqrt();
            let sum: f32 = click(Vec3::new(a.sin() * flat, y, a.cos() * flat)).iter().map(|e| all(e)).sum();
            assert!((0.1..8.0).contains(&sum), "{sum}");
        }
        assert!(all(&click(Vec3::ZERO)[0]).is_finite());
    }
}
