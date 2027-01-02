//! What things sound like, the same in the page and the desktop app. Both only have to play it.

use sim::{Event, Vec3, io::GUNS, raid::TEAM};

use crate::{Heard, Mode, with};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wave {
    Sine,
    Triangle,
    Saw,
    Square,
}

/// Which notes of a noise stay.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    Low,
    High,
    Band,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    /// Slides from one pitch to another.
    Tone { from: f32, to: f32, wave: Wave },
    Noise { freq: f32, filter: Filter },
}

/// Fades away from `vol` within `len` seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sound {
    pub source: Source,
    pub len: f32,
    pub vol: f32,
}

pub fn tone(from: f32, to: f32, len: f32, vol: f32, wave: Wave) -> Sound {
    Sound { source: Source::Tone { from, to, wave }, len, vol }
}

pub fn noise(freq: f32, len: f32, vol: f32, filter: Filter) -> Sound {
    Sound { source: Source::Noise { freq, filter }, len, vol }
}

/// Where a sound comes from, as the player's head perceives it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    /// Right, up and ahead. At most 1 long, and zero for sounds without a place.
    pub toward: Vec3,
    /// How much is in the way, from 0 to 1.
    pub wall: f32,
}

/// For everything the player does and what the HUD says.
pub const HEAD: Place = Place { toward: Vec3::ZERO, wall: 0.0 };

impl Place {
    /// What walls leave of a sound: its loudness, and the highest notes that get through, if any are lost.
    pub fn muffle(&self) -> (f32, Option<f32>) {
        (1.0 - 0.45 * self.wall, (self.wall > 0.0).then(|| 9000.0 * (700.0f32 / 9000.0).powf(self.wall)))
    }
}

/// What a gun sounds like.
struct Voice {
    /// The sharp beginning: pitch and loudness.
    snap: (f32, f32),
    hiss: f32,
    thump: f32,
    len: f32,
    /// How long it echoes.
    echo: f32,
    vol: f32,
}

const fn voice(snap: (f32, f32), hiss: f32, thump: f32, len: f32, echo: f32, vol: f32) -> Voice {
    Voice { snap, hiss, thump, len, echo, vol }
}

/// In the order of [`GUNS`].
const VOICES: [Voice; GUNS.len()] = [
    voice((4200.0, 0.5), 2600.0, 230.0, 0.10, 0.14, 0.40),
    voice((3000.0, 0.6), 1500.0, 160.0, 0.18, 0.38, 0.60),
    voice((5200.0, 0.3), 3400.0, 290.0, 0.05, 0.07, 0.32),
    voice((3500.0, 0.2), 1850.0, 205.0, 0.07, 0.10, 0.34),
    voice((2200.0, 0.5), 1000.0, 120.0, 0.26, 0.45, 0.70),
    voice((2600.0, 0.6), 1700.0, 160.0, 0.11, 0.30, 0.48),
    voice((4800.0, 0.6), 2500.0, 215.0, 0.08, 0.20, 0.42),
    voice((6000.0, 0.4), 4000.0, 340.0, 0.045, 0.06, 0.33),
    voice((2500.0, 0.5), 1100.0, 125.0, 0.17, 0.28, 0.60),
    voice((2300.0, 0.7), 1400.0, 135.0, 0.14, 0.40, 0.56),
    voice((4000.0, 0.6), 2100.0, 185.0, 0.09, 0.24, 0.45),
    voice((3500.0, 0.4), 1700.0, 140.0, 0.095, 0.16, 0.50),
    voice((6000.0, 0.3), 2800.0, 180.0, 0.05, 0.05, 0.36),
];

/// How far away things still sound near. From there on the floor keeps the far ones audible.
pub fn near(dist: f32) -> f32 {
    (1.2 - dist / 40.0).clamp(0.15, 1.0)
}

/// A shot from one of [`GUNS`], by the player if `dist` is `None`.
pub fn shot(gun: usize, dist: Option<f32>) -> [Sound; 4] {
    let v = &VOICES[gun.min(VOICES.len() - 1)];
    let near = dist.map_or(1.0, near);
    let vol = if dist.is_some() { 0.8 * v.vol * near * near } else { v.vol };
    [
        // Sharp notes get lost on the way, and the echo is what is left of a shot far away.
        noise(v.snap.0, 0.03, vol * v.snap.1 * near, Filter::High),
        noise(v.hiss, v.len + 0.03, vol, Filter::Low),
        tone(v.thump, 50.0, v.len, vol * 0.8, Wave::Saw),
        noise(v.hiss * 0.35, v.echo + 0.05, vol * 0.5, Filter::Low),
    ]
}

/// How far a run can be heard, in metres.
const RUN: f32 = 26.0;

/// A footstep by fighter `who`, if the player can hear it.
pub fn step(who: usize, at: Vec3, loud: f32, dist: f32) -> Option<[Sound; 3]> {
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
    (vol > 0.004).then(|| {
        [
            noise(900.0 * pitch, 0.08, vol, Filter::Low),
            noise(3600.0 * pitch, 0.04, vol * 0.4, Filter::High),
            tone(120.0 * pitch, 60.0, 0.06, vol * 0.6, Wave::Sine),
        ]
    })
}

/// What the announcer of the bomb mode says. The recordings are in `game/voice`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line {
    Go,
    Planted,
    Defused,
    AttackersWin,
    DefendersWin,
}

impl Line {
    /// Samples a second in a recording.
    pub const RATE: u32 = 12_000;

    pub fn samples(self) -> Vec<f32> {
        let coded: &[u8] = match self {
            Line::Go => include_bytes!("../voice/go.ulaw"),
            Line::Planted => include_bytes!("../voice/planted.ulaw"),
            Line::Defused => include_bytes!("../voice/defused.ulaw"),
            Line::AttackersWin => include_bytes!("../voice/attackers.ulaw"),
            Line::DefendersWin => include_bytes!("../voice/defenders.ulaw"),
        };
        coded.iter().map(|&b| 0.5 * mu_law(b)).collect()
    }
}

/// The sample from -1 to 1 that a byte stands for in G.711.
fn mu_law(byte: u8) -> f32 {
    let b = !byte;
    let size = ((((b & 15) as i32) << 3) + 132 << (b >> 4 & 7)) - 132;
    (if b & 128 == 0 { size } else { -size }) as f32 / 32768.0
}

/// What the announcer says about an event, and how many seconds later at the earliest. Lines never overlap.
pub fn announce(e: &Event) -> Option<(Line, f32)> {
    Some(match e {
        Event::Go => (Line::Go, 0.0),
        // After the sound that goes with it.
        Event::Planted { .. } => (Line::Planted, 0.45),
        Event::Defused { .. } => (Line::Defused, 0.3),
        Event::RoundOver { won } => {
            let attackers = with(|g| g.raid.attacking(0)) == *won;
            (if attackers { Line::AttackersWin } else { Line::DefendersWin }, 0.6)
        }
        _ => return None,
    })
}

/// Plays sounds. The page and the desktop app each have one; what to play is decided here.
pub trait Synth {
    fn play(&self, sounds: &[Sound], place: Place);
    fn play_later(&self, delay: f32, sounds: &[Sound], place: Place);
    fn say(&self, line: Line, wait: f32);

    /// A tone sliding between two pitches.
    fn tone(&self, from: f32, to: f32, len: f32, vol: f32, wave: Wave, place: Place) {
        self.play(&[tone(from, to, len, vol, wave)], place);
    }

    fn noise(&self, freq: f32, len: f32, vol: f32, place: Place, filter: Filter) {
        self.play(&[noise(freq, len, vol, filter)], place);
    }

    /// Notes one after another, `gap` seconds apart.
    fn chime(&self, notes: &[f32], gap: f32, len: f32, vol: f32) {
        for (i, &f) in notes.iter().enumerate() {
            self.play_later(i as f32 * gap, &[tone(f, f, len, vol, Wave::Triangle)], HEAD);
        }
    }
}

/// Gunshots heard in this frame. Twelve fighters are loud: a few shots per frame are plenty.
#[derive(Default)]
pub struct Shots {
    own: u32,
    others: u32,
}

/// Plays what the player hears of one event, and what the announcer says about it. `looping`
/// is true in the time loop, whose shots sound like blasters.
pub fn sound(synth: &impl Synth, heard: &Heard, looping: bool, shots: &mut Shots) {
    let Heard { ref event, place, dist, .. } = *heard;
    let vol = near(dist);
    if let Some((line, wait)) = announce(event) {
        synth.say(line, wait);
    }
    match *event {
        Event::Shot { gun, ghost: true, .. } if !looping => {
            shots.others += 1;
            if shots.others <= 3 {
                synth.play(&shot(gun, Some(dist)), place);
            }
        }
        Event::Shot { gun, ghost: false, .. } if !looping => {
            shots.own += 1;
            if shots.own == 1 {
                synth.play(&shot(gun, None), HEAD);
            }
        }
        Event::Shot { ghost: true, .. } => {
            synth.noise(1500.0, 0.09, 0.16 * vol, place, Filter::Low);
            synth.tone(300.0, 90.0, 0.08, 0.08 * vol, Wave::Triangle, place);
        }
        Event::Shot { ghost: false, .. } => {
            synth.noise(2600.0, 0.12, 0.5, HEAD, Filter::Low);
            synth.tone(210.0, 55.0, 0.11, 0.4, Wave::Saw, HEAD);
        }
        Event::Slash { ghost, .. } => {
            let (vol, place) = if ghost { (0.5 * vol * vol, place) } else { (0.3, HEAD) };
            synth.noise(2400.0, 0.13, vol, place, Filter::High);
        }
        Event::Swap => synth.noise(3000.0, 0.05, 0.2, HEAD, Filter::High),
        Event::Hit { ghost: false, .. } => synth.tone(1250.0, 900.0, 0.05, 0.14, Wave::Square, HEAD),
        Event::Blocked { ghost: false, .. } => synth.tone(2300.0, 1500.0, 0.12, 0.13, Wave::Triangle, HEAD),
        Event::Kill { .. } => {
            synth.noise(700.0, 0.4, 0.55 * vol, place, Filter::Low);
            synth.tone(520.0, 60.0, 0.32, 0.25 * vol, Wave::Saw, place);
        }
        Event::EnemyShot { .. } => synth.tone(620.0, 260.0, 0.16, 0.11 * vol, Wave::Saw, place),
        Event::Hurt { .. } => {
            synth.noise(420.0, 0.2, 0.6, HEAD, Filter::Low);
            synth.tone(150.0, 60.0, 0.2, 0.4, Wave::Sine, HEAD);
        }
        Event::Latched { .. } => synth.tone(90.0, 700.0, 0.5, 0.3, Wave::Saw, place),
        Event::Reload => {
            synth.play_later(0.12, &[noise(3500.0, 0.05, 0.25, Filter::High)], HEAD);
            synth.play_later(0.78, &[noise(2500.0, 0.07, 0.35, Filter::High)], HEAD);
        }
        Event::Jump => synth.tone(180.0, 320.0, 0.1, 0.07, Wave::Sine, HEAD),
        Event::Step { who, at, loud } => {
            if let Some(sounds) = step(who, at, loud, dist) {
                synth.play(&sounds, place);
            }
        }
        Event::LoopEnd(_) => {
            synth.tone(70.0, 1300.0, 1.3, 0.22, Wave::Saw, HEAD);
            synth.noise(1800.0, 1.3, 0.16, HEAD, Filter::Band);
        }
        Event::LoopStart | Event::Spawned | Event::RoundStart => {
            synth.tone(440.0, 880.0, 0.18, 0.16, Wave::Triangle, HEAD);
        }
        Event::WaveClear => synth.chime(&[523.0, 659.0, 784.0, 1046.0], 0.11, 0.3, 0.2),
        Event::Failed => synth.tone(300.0, 60.0, 0.9, 0.3, Wave::Saw, HEAD),
        Event::Won => synth.chime(&[523.0, 659.0, 784.0, 1046.0, 1318.0], 0.14, 0.5, 0.22),
        Event::LevelUp { .. } => synth.chime(&[392.0, 523.0, 659.0, 784.0], 0.07, 0.22, 0.2),
        Event::Died { .. } => synth.tone(300.0, 50.0, 0.8, 0.35, Wave::Saw, HEAD),
        Event::Orb => synth.tone(900.0, 1500.0, 0.07, 0.1, Wave::Triangle, HEAD),
        Event::Beep { .. } => synth.tone(1900.0, 1900.0, 0.07, 0.16 * vol, Wave::Square, place),
        Event::Planted { .. } => synth.chime(&[988.0, 988.0, 1318.0], 0.13, 0.12, 0.2),
        Event::Defused { .. } => synth.tone(1318.0, 660.0, 0.3, 0.2, Wave::Triangle, HEAD),
        Event::Exploded { .. } => {
            let vol = vol.max(0.4);
            synth.noise(260.0, 1.0, 0.9 * vol, place, Filter::Low);
            synth.tone(110.0, 28.0, 0.9, 0.7 * vol, Wave::Sine, place);
        }
        Event::RoundOver { won: true } => synth.chime(&[523.0, 659.0, 784.0], 0.11, 0.3, 0.2),
        Event::RoundOver { won: false } => synth.chime(&[392.0, 330.0, 262.0], 0.14, 0.3, 0.2),
        Event::Hit { .. } | Event::Blocked { .. } | Event::Frag { .. } | Event::Go | Event::MatchOver => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recordings_are_speech_and_not_noise() {
        assert_eq!((mu_law(0xff), mu_law(0x7f)), (0.0, 0.0));
        assert!((mu_law(0x80) - 0.98).abs() < 0.01 && (mu_law(0x00) + 0.98).abs() < 0.01);
        for line in [Line::Go, Line::Planted, Line::Defused, Line::AttackersWin, Line::DefendersWin] {
            let s = line.samples();
            let seconds = s.len() as f32 / Line::RATE as f32;
            assert!((0.6..2.0).contains(&seconds), "{line:?} takes {seconds} s");
            // Wrongly decoded samples would jump around.
            let (size, jumps) = (s.iter().map(|x| x * x).sum::<f32>(), s.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>());
            assert!(size > 10.0 && jumps < size, "{line:?}: {size} {jumps}");
        }
    }

    #[test]
    fn guns_can_be_told_apart() {
        for a in 0..GUNS.len() {
            for b in 0..a {
                let (v, w) = (&VOICES[a], &VOICES[b]);
                let pairs = [(v.snap.0, w.snap.0), (v.hiss, w.hiss), (v.thump, w.thump), (v.len, w.len), (v.echo, w.echo)];
                let apart = pairs.iter().filter(|(x, y)| x.max(*y) / x.min(*y) > 1.12).count();
                assert!(apart >= 3, "{} and {}", GUNS[a].name, GUNS[b].name);
            }
        }
    }

    #[test]
    fn walls_take_the_high_notes_first() {
        let through = |wall| Place { wall, ..HEAD }.muffle();
        assert_eq!(through(0.0), (1.0, None));
        let (half, all) = (through(0.5), through(1.0));
        assert!(half.0 > all.0 && half.1 > all.1 && all.1 == Some(700.0));
    }

    /// Counts what would be played.
    #[derive(Default)]
    struct Count(std::cell::Cell<usize>);

    impl Synth for Count {
        fn play(&self, _: &[Sound], _: Place) {
            self.0.set(self.0.get() + 1);
        }
        fn play_later(&self, _: f32, sounds: &[Sound], place: Place) {
            self.play(sounds, place);
        }
        fn say(&self, _: Line, _: f32) {}
    }

    #[test]
    fn a_frame_plays_only_a_few_gunshots() {
        let shot = |ghost| Heard {
            event: Event::Shot { from: Vec3::ZERO, to: Vec3::X, gun: 2, ghost },
            place: HEAD,
            bearing: 0.0,
            dist: 5.0,
        };
        for (looping, heard) in [(false, 1 + 3), (true, 2 * (2 + 5))] {
            let (synth, mut shots) = (Count::default(), Shots::default());
            for ghost in [false, false, true, true, true, true, true] {
                sound(&synth, &shot(ghost), looping, &mut shots);
            }
            assert_eq!(synth.0.get(), heard, "looping: {looping}");
        }
    }
}
