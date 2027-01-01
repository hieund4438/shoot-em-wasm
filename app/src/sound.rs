//! Sound effects, all synthesised.

use std::{cell::RefCell, time::Duration};

use leptos::prelude::set_timeout;
use wasm_bindgen::JsValue;
use web_sys::{AudioBuffer, AudioContext, AudioNode, BiquadFilterType as Filter, GainNode, OscillatorType as Wave};

struct Synth {
    ac: AudioContext,
    bus: GainNode,
    hiss: AudioBuffer,
    on: bool,
}

thread_local!(static SYNTH: RefCell<Option<Synth>> = const { RefCell::new(None) });

/// Browsers only allow sound after a tap or click, so call this from one.
pub fn enable(on: bool) {
    SYNTH.with_borrow_mut(|s| {
        if s.is_none() {
            *s = Synth::new().ok();
        }
        if let Some(s) = s {
            s.on = on;
            s.bus.gain().set_value(if on { 0.6 } else { 0.0 });
            crate::js::ignore(s.ac.resume().map(Into::into));
        }
    });
}

impl Synth {
    fn new() -> Result<Self, JsValue> {
        let ac = AudioContext::new()?;
        let bus = ac.create_gain()?;
        bus.connect_with_audio_node(&ac.create_dynamics_compressor()?.into())?.connect_with_audio_node(&ac.destination())?;
        let rate = ac.sample_rate();
        let hiss = ac.create_buffer(1, rate as u32, rate)?;
        let samples: Vec<f32> = (0..rate as u32).map(|_| js_sys::Math::random() as f32 * 2.0 - 1.0).collect();
        hiss.copy_to_channel(&samples, 0)?;
        Ok(Self { ac, bus, hiss, on: false })
    }

    /// A fading volume and a place between the ears.
    fn out(&self, vol: f32, len: f64, pan: f32) -> Result<AudioNode, JsValue> {
        let (g, p, t) = (self.ac.create_gain()?, self.ac.create_stereo_panner()?, self.ac.current_time());
        g.gain().set_value_at_time(vol, t)?;
        g.gain().exponential_ramp_to_value_at_time(0.0008, t + len)?;
        p.pan().set_value(pan.clamp(-1.0, 1.0));
        g.connect_with_audio_node(&p)?.connect_with_audio_node(&self.bus)?;
        Ok(g.into())
    }

    fn tone(&self, from: f32, to: f32, len: f64, vol: f32, wave: Wave, pan: f32) -> Result<(), JsValue> {
        let (o, t) = (self.ac.create_oscillator()?, self.ac.current_time());
        o.set_type(wave);
        o.frequency().set_value_at_time(from, t)?;
        o.frequency().exponential_ramp_to_value_at_time(to.max(1.0), t + len)?;
        o.connect_with_audio_node(&self.out(vol, len, pan)?)?;
        o.start_with_when(t)?;
        o.stop_with_when(t + len)
    }

    fn noise(&self, freq: f32, len: f64, vol: f32, pan: f32, filter: Filter) -> Result<(), JsValue> {
        let (s, f, t) = (self.ac.create_buffer_source()?, self.ac.create_biquad_filter()?, self.ac.current_time());
        s.set_buffer(Some(&self.hiss));
        f.set_type(filter);
        f.frequency().set_value(freq);
        s.connect_with_audio_node(&f)?.connect_with_audio_node(&self.out(vol, len, pan)?)?;
        s.start_with_when_and_grain_offset_and_grain_duration(t, js_sys::Math::random() * 0.5, len)
    }
}

fn play(f: impl FnOnce(&Synth) -> Result<(), JsValue>) {
    SYNTH.with_borrow(|s| {
        if let Some(s) = s.as_ref().filter(|s| s.on) {
            let _ = f(s);
        }
    });
}

/// A tone sliding between two pitches.
pub fn tone(from: f32, to: f32, len: f64, vol: f32, wave: Wave, pan: f32) {
    play(|s| s.tone(from, to, len, vol, wave, pan));
}

pub fn noise(freq: f32, len: f64, vol: f32, pan: f32, filter: Filter) {
    play(|s| s.noise(freq, len, vol, pan, filter));
}

/// Notes one after another, `gap` milliseconds apart.
pub fn chime(notes: &[f32], gap: u64, len: f64, vol: f32) {
    for (i, &f) in notes.iter().enumerate() {
        set_timeout(move || tone(f, f, len, vol, Wave::Triangle, 0.0), Duration::from_millis(i as u64 * gap));
    }
}

/// The magazine going out and in.
pub fn reload() {
    for (ms, freq, len, vol) in [(120, 3500.0, 0.05, 0.25), (780, 2500.0, 0.07, 0.35)] {
        set_timeout(move || noise(freq, len, vol, 0.0, Filter::Highpass), Duration::from_millis(ms));
    }
}

/// The player's gun in the arena, by index in `sim::io::GUNS`: noise pitch, thump pitch, thump length, loudness.
const VOICE: [(f32, f32, f64, f32); sim::io::GUNS.len()] = [
    (2600.0, 230.0, 0.1, 0.4),
    (1500.0, 160.0, 0.18, 0.6),
    (3200.0, 260.0, 0.06, 0.32),
    (3000.0, 240.0, 0.07, 0.34),
    (1100.0, 130.0, 0.26, 0.7),
    (1900.0, 170.0, 0.1, 0.46),
    (2300.0, 200.0, 0.09, 0.42),
    (3100.0, 250.0, 0.06, 0.34),
    (1200.0, 140.0, 0.18, 0.62),
    (1500.0, 150.0, 0.13, 0.55),
    (2200.0, 190.0, 0.08, 0.45),
    (1700.0, 150.0, 0.09, 0.5),
    (2800.0, 180.0, 0.05, 0.36),
];

pub fn gunshot(gun: usize) {
    let (hiss, thump, len, vol) = VOICE[gun];
    noise(hiss, len + 0.03, vol, 0.0, Filter::Lowpass);
    tone(thump, 50.0, len, vol * 0.8, Wave::Sawtooth, 0.0);
}
