//! Sound effects, all synthesised, like the page's but mixed here.

use std::{
    f32::consts::{FRAC_1_SQRT_2, TAU},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::channel,
    },
    time::{Duration, Instant},
};

use bevy::prelude::Resource;
use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use game::ears::{self, Filter, HEAD, Line, Place, Sound, Source, Wave};

use crate::hrtf::{Ears, RATE};

/// Seconds per sample. Everything is mixed at the same rate, and fitted to the device at the end.
const DT: f32 = 1.0 / RATE;
/// Loudness at which a sound has faded.
const SILENCE: f32 = 0.0008;
/// More voices at once would only be noise.
const MOST: usize = 48;

/// A second-order filter with the resonance that browsers use unless told otherwise.
struct Biquad {
    /// For this sample and the two before, and for the last two results.
    share: [f32; 5],
    past: [f32; 4],
}

impl Biquad {
    fn new(kind: Filter, freq: f32) -> Self {
        let (sin, cos) = (TAU * (freq * DT).min(0.45)).sin_cos();
        let alpha = sin / 2.0 / if kind == Filter::Band { 1.0 } else { 1.122 };
        let (now, one, two) = match kind {
            Filter::Low => ((1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0),
            Filter::High => ((1.0 + cos) / 2.0, -1.0 - cos, (1.0 + cos) / 2.0),
            Filter::Band => (alpha, 0.0, -alpha),
        };
        let share = [now, one, two, 2.0 * cos, alpha - 1.0].map(|x| x / (1.0 + alpha));
        Self { share, past: [0.0; 4] }
    }

    fn next(&mut self, x: f32) -> f32 {
        let ([now, one, two, back, further], [x1, x2, y1, y2]) = (self.share, self.past);
        let y = now * x + one * x1 + two * x2 + back * y1 + further * y2;
        self.past = [x, x1, y, y1];
        y
    }
}

/// One of the sounds in a voice.
struct Part {
    sound: Sound,
    /// How loud it is now, and what becomes of that with every sample.
    vol: (f32, f32),
    /// The same for the pitch of a tone.
    pitch: (f32, f32),
    /// How far into its wave a tone is.
    phase: f32,
    seed: u32,
    filter: Biquad,
}

impl Part {
    fn new(sound: Sound) -> Self {
        let slide = |from: f32, to: f32| (from, (to / from).powf(DT / sound.len));
        let (filter, pitch) = match sound.source {
            Source::Noise { freq, filter } => (Biquad::new(filter, freq), (0.0, 0.0)),
            Source::Tone { from, to, .. } => (Biquad::new(Filter::Low, 0.0), slide(from, to)),
        };
        Self { sound, vol: slide(sound.vol, SILENCE), pitch, phase: 0.0, seed: 0x9e3779b9, filter }
    }

    /// The next sample, `age` seconds after the beginning.
    fn next(&mut self, age: f32) -> f32 {
        if age >= self.sound.len {
            return 0.0;
        }
        self.vol.0 *= self.vol.1;
        self.vol.0 * match self.sound.source {
            Source::Tone { wave, .. } => {
                self.pitch.0 *= self.pitch.1;
                self.phase = (self.phase + self.pitch.0 * DT).fract();
                match wave {
                    Wave::Sine => (self.phase * TAU).sin(),
                    Wave::Triangle => 1.0 - 4.0 * (self.phase - 0.5).abs(),
                    Wave::Saw => 2.0 * self.phase - 1.0,
                    Wave::Square => if self.phase < 0.5 { 1.0 } else { -1.0 },
                }
            }
            Source::Noise { .. } => {
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 17;
                self.seed ^= self.seed << 5;
                self.filter.next(self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0)
            }
        }
    }
}

/// Sounds that belong together, from one place.
struct Voice {
    parts: Vec<Part>,
    /// A recording that goes with them, and what fits it to the mix.
    speech: std::vec::IntoIter<f32>,
    fit: Fit,
    /// Seconds since it began; negative while it waits.
    age: f32,
    len: f32,
    /// What walls leave of it.
    through: f32,
    wall: Option<Biquad>,
    /// `None` for sounds without a place.
    ears: Option<Box<Ears>>,
}

impl Voice {
    fn new(sounds: &[Sound], place: Place, delay: f32) -> Self {
        let (through, highest) = place.muffle();
        Self {
            parts: sounds.iter().copied().map(Part::new).collect(),
            speech: vec![].into_iter(),
            fit: Fit::default(),
            age: -delay,
            len: sounds.iter().map(|s| s.len).fold(0.0, f32::max),
            through,
            wall: highest.map(|freq| Biquad::new(Filter::Low, freq)),
            ears: (place.toward != HEAD.toward).then(|| Box::new(Ears::new(place.toward))),
        }
    }

    /// The next sample for the left and the right ear.
    fn next(&mut self) -> [f32; 2] {
        self.age += DT;
        if self.age < 0.0 {
            return [0.0; 2];
        }
        let mut x = self.parts.iter_mut().map(|p| p.next(self.age)).sum::<f32>();
        if self.speech.len() > 0 {
            x += self.fit.next(Line::RATE as f32 / RATE, || [self.speech.next().unwrap_or(0.0); 2])[0];
        }
        x *= self.through;
        if let Some(wall) = &mut self.wall {
            x = wall.next(x);
        }
        match &mut self.ears {
            Some(ears) => ears.hear(x),
            None => [x * FRAC_1_SQRT_2; 2],
        }
    }
}

type Voices = Arc<Mutex<Vec<Voice>>>;

#[derive(Resource)]
pub struct Synth {
    voices: Voices,
    on: AtomicBool,
    /// When the announcer is done with the last line.
    said: Mutex<Instant>,
}

impl Synth {
    /// Play on the default device from a thread of its own, and look for a new one if it goes away.
    pub fn start(on: bool) -> Self {
        let voices = Voices::default();
        let playing = voices.clone();
        std::thread::spawn(move || {
            loop {
                let (broken, wait) = channel();
                if let Some(_stream) = open(&playing, move || { let _ = broken.send(()); }) {
                    let _ = wait.recv();
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });
        Self { voices, on: AtomicBool::new(on), said: Mutex::new(Instant::now()) }
    }

    pub fn enable(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    fn play_later(&self, delay: f32, sounds: &[Sound], place: Place) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        self.add(Voice::new(sounds, place, delay));
    }

    fn add(&self, voice: Voice) {
        let mut voices = self.voices.lock().unwrap_or_else(PoisonError::into_inner);
        // Without a device nobody takes them away.
        if voices.len() < MOST {
            voices.push(voice);
        }
    }

    /// Let the announcer speak, in `wait` seconds or once the last line is over.
    pub fn say(&self, line: Line, wait: f32) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        let samples = line.samples();
        let len = samples.len() as f32 / Line::RATE as f32;
        let now = Instant::now();
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let start = (*said).max(now + Duration::from_secs_f32(wait));
        *said = start + Duration::from_secs_f32(len);
        let delay = (start - now).as_secs_f32();
        self.add(Voice { speech: samples.into_iter(), len, ..Voice::new(&[], HEAD, delay) });
    }

    /// Play sounds that belong together from one place.
    pub fn play(&self, sounds: &[Sound], place: Place) {
        self.play_later(0.0, sounds, place);
    }

    /// A tone sliding between two pitches.
    pub fn tone(&self, from: f32, to: f32, len: f32, vol: f32, wave: Wave, place: Place) {
        self.play(&[ears::tone(from, to, len, vol, wave)], place);
    }

    pub fn noise(&self, freq: f32, len: f32, vol: f32, place: Place, filter: Filter) {
        self.play(&[ears::noise(freq, len, vol, filter)], place);
    }

    pub fn noise_later(&self, delay: f32, freq: f32, len: f32, vol: f32, place: Place, filter: Filter) {
        self.play_later(delay, &[ears::noise(freq, len, vol, filter)], place);
    }

    /// Notes one after another, `gap` seconds apart.
    pub fn chime(&self, notes: &[f32], gap: f32, len: f32, vol: f32) {
        for (i, &f) in notes.iter().enumerate() {
            self.play_later(i as f32 * gap, &[ears::tone(f, f, len, vol, Wave::Triangle)], HEAD);
        }
    }
}

/// Both ears' next sample. Loud moments are squeezed instead of cut off.
fn mix(voices: &mut [Voice]) -> [f32; 2] {
    let mut sum = [0.0; 2];
    for v in voices {
        if v.age < v.len {
            let [left, right] = v.next();
            sum = [sum[0] + left, sum[1] + right];
        }
    }
    sum.map(|x| (x * 1.5).tanh() * 0.8)
}

/// Fits the mix to a device with another sample rate.
#[derive(Default)]
struct Fit {
    /// The last four samples of the mix.
    past: [[f32; 2]; 4],
    /// How far the device is between the middle two.
    between: f32,
}

impl Fit {
    /// The next sample for a device that plays one for every `step` of the mix.
    fn next(&mut self, step: f32, mut mix: impl FnMut() -> [f32; 2]) -> [f32; 2] {
        self.between += step;
        while self.between >= 1.0 {
            self.between -= 1.0;
            self.past.rotate_left(1);
            self.past[3] = mix();
        }
        let (t, [a, b, c, d]) = (self.between, self.past);
        // A smooth curve through all four.
        std::array::from_fn(|e| {
            let (a, b, c, d) = (a[e], b[e], c[e], d[e]);
            b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        })
    }
}

fn open(voices: &Voices, broken: impl FnMut() + Send + 'static) -> Option<Stream> {
    let device = cpal::default_host().default_output_device()?;
    let config = device.default_output_config().ok()?;
    let (format, config) = (config.sample_format(), config.config());
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, &config, voices, broken),
        SampleFormat::I16 => build::<i16>(&device, &config, voices, broken),
        SampleFormat::I32 => build::<i32>(&device, &config, voices, broken),
        SampleFormat::U16 => build::<u16>(&device, &config, voices, broken),
        _ => None,
    }?;
    stream.play().ok()?;
    Some(stream)
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    voices: &Voices,
    mut broken: impl FnMut() + Send + 'static,
) -> Option<Stream> {
    let (voices, channels) = (voices.clone(), config.channels as usize);
    let (mut fit, step) = (Fit::default(), RATE / config.sample_rate as f32);
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        let mut voices = voices.lock().unwrap_or_else(PoisonError::into_inner);
        for frame in out.chunks_mut(channels) {
            let [left, right] = fit.next(step, || mix(&mut voices)).map(|x| x.clamp(-1.0, 1.0));
            frame.fill(T::from_sample(0.0));
            match frame {
                [one] => *one = T::from_sample((left + right) / 2.0),
                [l, r, ..] => (*l, *r) = (T::from_sample(left), T::from_sample(right)),
                [] => {}
            }
        }
        voices.retain(|v| v.age < v.len);
    };
    device.build_output_stream(config, fill, move |_| broken(), None).ok()
}

#[cfg(test)]
mod tests {
    use sim::Vec3;

    use super::*;

    fn from(toward: Vec3) -> Place {
        Place { toward, wall: 0.0 }
    }

    fn render(make: impl FnOnce(&Synth), seconds: f32) -> Vec<[f32; 2]> {
        let synth = Synth { voices: Voices::default(), on: AtomicBool::new(true), said: Mutex::new(Instant::now()) };
        make(&synth);
        let mut voices = synth.voices.lock().unwrap();
        (0..(seconds * RATE) as usize).map(|_| mix(&mut voices)).collect()
    }

    fn loudest(part: &[[f32; 2]], ear: usize) -> f32 {
        part.iter().map(|s| s[ear].abs()).fold(0.0, f32::max)
    }

    #[test]
    fn sounds_are_heard_on_the_right_side_and_end() {
        let s = render(|s| s.tone(2440.0, 2220.0, 0.1, 0.3, Wave::Sine, from(Vec3::X)), 0.3);
        assert!(loudest(&s, 1) > 0.2 && loudest(&s, 1) > 2.0 * loudest(&s, 0));
        assert!(loudest(&s[9600..], 1) < 0.001);
        let s = render(|s| s.noise_later(0.1, 3500.0, 0.05, 0.3, HEAD, Filter::High), 0.3);
        assert_eq!(loudest(&s[..4300], 0), 0.0);
        assert!(loudest(&s[4410..], 0) > 0.05);
    }

    #[test]
    fn a_lot_at_once_stays_in_bounds() {
        let s = render(
            |s| (0..200).for_each(|i| s.noise(300.0 + 40.0 * i as f32, 0.5, 0.9, from(Vec3::new(i as f32 - 100.0, 30.0, 50.0)), Filter::Low)),
            0.6,
        );
        assert!(s.iter().flatten().all(|x| x.is_finite() && x.abs() <= 0.8));
    }

    #[test]
    fn other_sample_rates_keep_the_pitch() {
        for rate in [44100.0, 48000.0, 96000.0] {
            let (mut fit, mut n) = (Fit::default(), 0.0);
            let mut mix = || {
                n += 1.0;
                [(n * DT * 1000.0 * TAU).sin(); 2]
            };
            let out: Vec<f32> = (0..rate as usize).map(|_| fit.next(RATE / rate, &mut mix)[0]).collect();
            let waves = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
            assert!((998..=1001).contains(&waves), "{rate}: {waves}");
            assert!(out.iter().all(|x| x.abs() < 1.01));
        }
    }

    #[test]
    fn walls_make_sounds_duller_and_quieter() {
        let heard = |wall, filter| {
            let s = render(|s| s.noise(2000.0, 0.3, 0.3, Place { wall, toward: Vec3::Z }, filter), 0.3);
            s.iter().map(|s| s[0] * s[0]).sum::<f32>()
        };
        let (low, high) = (heard(1.0, Filter::Low) / heard(0.0, Filter::Low), heard(1.0, Filter::High) / heard(0.0, Filter::High));
        assert!(low < 0.3 && high < low / 3.0, "{low} {high}");
    }

    #[test]
    fn the_announcer_says_one_line_after_the_other() {
        let quiet = |s: &[[f32; 2]]| loudest(s, 0) < 1e-4;
        let s = render(
            |s| {
                s.say(Line::Defused, 0.3);
                s.say(Line::DefendersWin, 0.6);
            },
            4.0,
        );
        let at = |t: f32| (t * RATE) as usize;
        let first = Line::Defused.samples().len() as f32 / Line::RATE as f32;
        let both = first + Line::DefendersWin.samples().len() as f32 / Line::RATE as f32;
        assert!(quiet(&s[..at(0.29)]) && quiet(&s[at(0.31 + both)..]));
        for t in [0.3 + first / 2.0, 0.3 + (first + both) / 2.0] {
            assert!(loudest(&s[at(t - 0.2)..at(t + 0.2)], 1) > 0.05);
        }
    }

    /// Prints how loud things are next to each other.
    #[test]
    fn steps_shots_and_far_things_are_in_proportion() {
        let level = |sounds: &[Sound], toward| {
            let s = render(|s| s.play(sounds, from(toward)), 0.1);
            10.0 * (s.iter().flatten().map(|x| x * x).sum::<f32>() / s.len() as f32).log10()
        };
        let step = |dist| level(&ears::step(9, Vec3::ONE, 1.0, dist).unwrap(), Vec3::Z);
        let shot = |dist| level(&ears::shot(5, dist), Vec3::Z);
        println!("step at 3, 10, 18 m: {:.0} {:.0} {:.0} dB", step(3.0), step(10.0), step(18.0));
        println!("AK-47, own and at 10, 30 and 60 m: {:.0} {:.0} {:.0} {:.0} dB", shot(None), shot(Some(10.0)), shot(Some(30.0)), shot(Some(60.0)));
        assert!(shot(None) > shot(Some(10.0)) && shot(Some(10.0)) > step(3.0) && step(3.0) > step(10.0));
    }

    #[test]
    fn a_full_mix_is_quick_enough() {
        let start = std::time::Instant::now();
        render(|s| (0..MOST).for_each(|_| s.play(&ears::shot(4, Some(5.0)), from(Vec3::X))), 0.25);
        let took = start.elapsed();
        println!("a quarter second of {MOST} voices took {took:?}");
        assert!(took < Duration::from_millis(250));
    }
}
