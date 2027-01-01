//! Sound effects, all synthesised, like the page's but mixed here.

use std::{
    f32::consts::{PI, TAU},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::channel,
    },
    time::Duration,
};

use bevy::prelude::Resource;
use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

#[derive(Clone, Copy)]
pub enum Wave {
    Sine,
    Triangle,
    Saw,
    Square,
}

#[derive(Clone, Copy)]
pub enum Filter {
    Low,
    High,
}

enum Source {
    Tone { from: f32, to: f32, wave: Wave, phase: f32 },
    Noise { freq: f32, filter: Filter, seed: u32, past: [f32; 4] },
}

struct Voice {
    source: Source,
    /// Seconds since it began; negative while it waits.
    age: f32,
    len: f32,
    vol: f32,
    /// Share for the left and the right ear.
    ears: [f32; 2],
}

/// Loudness at which a voice has faded.
const SILENCE: f32 = 0.0008;
/// More at once would only be noise.
const MOST: usize = 48;

impl Voice {
    /// The next sample, `dt` seconds after the last one.
    fn next(&mut self, dt: f32) -> f32 {
        self.age += dt;
        if self.age < 0.0 {
            return 0.0;
        }
        let part = (self.age / self.len).min(1.0);
        let fade = self.vol * (SILENCE / self.vol).powf(part);
        fade * match &mut self.source {
            Source::Tone { from, to, wave, phase } => {
                *phase = (*phase + *from * (*to / *from).powf(part) * dt).fract();
                match wave {
                    Wave::Sine => (*phase * TAU).sin(),
                    Wave::Triangle => 1.0 - 4.0 * (*phase - 0.5).abs(),
                    Wave::Saw => 2.0 * *phase - 1.0,
                    Wave::Square => if *phase < 0.5 { 1.0 } else { -1.0 },
                }
            }
            Source::Noise { freq, filter, seed, past } => {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 17;
                *seed ^= *seed << 5;
                let x = *seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                // A second-order filter with the resonance that browsers use unless told otherwise.
                let w = TAU * (*freq * dt).min(0.45);
                let (sin, cos) = w.sin_cos();
                let alpha = sin / 2.0 / 1.122;
                let b = match filter {
                    Filter::Low => (1.0 - cos) / 2.0,
                    Filter::High => (1.0 + cos) / 2.0,
                };
                let middle = match filter {
                    Filter::Low => 2.0 * b,
                    Filter::High => -2.0 * b,
                };
                let [x1, x2, y1, y2] = *past;
                let y = (b * x + middle * x1 + b * x2 + 2.0 * cos * y1 - (1.0 - alpha) * y2) / (1.0 + alpha);
                *past = [x, x1, y, y1];
                y
            }
        }
    }
}

type Voices = Arc<Mutex<Vec<Voice>>>;

#[derive(Resource)]
pub struct Synth {
    voices: Voices,
    on: AtomicBool,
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
        Self { voices, on: AtomicBool::new(on) }
    }

    pub fn enable(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    fn add(&self, source: Source, delay: f32, len: f32, vol: f32, pan: f32) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        let mut voices = self.voices.lock().unwrap_or_else(PoisonError::into_inner);
        // Without a device nobody takes them away.
        if voices.len() < MOST {
            let turn = (pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
            voices.push(Voice { source, age: -delay, len, vol, ears: [turn.cos(), turn.sin()] });
        }
    }

    fn tone_later(&self, delay: f32, from: f32, to: f32, len: f32, vol: f32, wave: Wave, pan: f32) {
        self.add(Source::Tone { from, to, wave, phase: 0.0 }, delay, len, vol, pan);
    }

    /// A tone sliding between two pitches.
    pub fn tone(&self, from: f32, to: f32, len: f32, vol: f32, wave: Wave, pan: f32) {
        self.tone_later(0.0, from, to, len, vol, wave, pan);
    }

    pub fn noise_later(&self, delay: f32, freq: f32, len: f32, vol: f32, pan: f32, filter: Filter) {
        self.add(Source::Noise { freq, filter, seed: 0x9e3779b9, past: [0.0; 4] }, delay, len, vol, pan);
    }

    pub fn noise(&self, freq: f32, len: f32, vol: f32, pan: f32, filter: Filter) {
        self.noise_later(0.0, freq, len, vol, pan, filter);
    }

    /// Notes one after another, `gap` seconds apart.
    pub fn chime(&self, notes: &[f32], gap: f32, len: f32, vol: f32) {
        for (i, &f) in notes.iter().enumerate() {
            self.tone_later(i as f32 * gap, f, f, len, vol, Wave::Triangle, 0.0);
        }
    }
}

/// Both ears' next sample. Loud moments are squeezed instead of cut off.
fn mix(voices: &mut [Voice], dt: f32) -> [f32; 2] {
    let mut sum = [0.0; 2];
    for v in voices {
        if v.age < v.len {
            let x = v.next(dt);
            sum = [sum[0] + x * v.ears[0], sum[1] + x * v.ears[1]];
        }
    }
    sum.map(|x| (x * 1.5).tanh() * 0.8)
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
    let dt = 1.0 / config.sample_rate as f32;
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        let mut voices = voices.lock().unwrap_or_else(PoisonError::into_inner);
        for frame in out.chunks_mut(channels) {
            let [left, right] = mix(&mut voices, dt);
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
    use super::*;

    fn render(make: impl FnOnce(&Synth), seconds: f32) -> Vec<[f32; 2]> {
        let synth = Synth { voices: Voices::default(), on: AtomicBool::new(true) };
        make(&synth);
        let mut voices = synth.voices.lock().unwrap();
        (0..(seconds * 48000.0) as usize).map(|_| mix(&mut voices, 1.0 / 48000.0)).collect()
    }

    fn loudest(part: &[[f32; 2]], ear: usize) -> f32 {
        part.iter().map(|s| s[ear].abs()).fold(0.0, f32::max)
    }

    #[test]
    fn sounds_are_heard_on_the_right_side_and_end() {
        let s = render(|s| s.tone(440.0, 220.0, 0.1, 0.3, Wave::Sine, 1.0), 0.3);
        assert!(loudest(&s, 1) > 0.2 && loudest(&s, 0) < 0.01);
        assert!(loudest(&s[9600..], 1) < 0.001);
        let s = render(|s| s.noise_later(0.1, 3500.0, 0.05, 0.3, 0.0, Filter::High), 0.3);
        assert_eq!(loudest(&s[..4700], 0), 0.0);
        assert!(loudest(&s[4800..], 0) > 0.05);
    }

    #[test]
    fn a_lot_at_once_stays_in_bounds() {
        let s = render(
            |s| (0..200).for_each(|i| s.noise(300.0 + 40.0 * i as f32, 0.5, 0.9, 0.0, Filter::Low)),
            0.6,
        );
        assert!(s.iter().flatten().all(|x| x.is_finite() && x.abs() <= 0.8));
    }
}
