//! Sound effects, all synthesised.

use std::{cell::RefCell, time::Duration};

use leptos::prelude::set_timeout;
use sim::Vec3;
use wasm_bindgen::JsValue;
use web_sys::{AudioBuffer, AudioContext, AudioNode, BiquadFilterType as Filter, GainNode, OscillatorType as Wave, PannerNode, PanningModelType};

struct Synth {
    ac: AudioContext,
    bus: GainNode,
    /// Leads to the bus, as loud in each ear as what comes from straight ahead.
    middle: GainNode,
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

/// The place of sounds that have none.
pub const HEAD: Vec3 = Vec3::ZERO;

/// Lets sound come from a direction, given as in [`game::Heard`], the way a head hears it.
fn around(ac: &AudioContext, at: Vec3) -> Result<PannerNode, JsValue> {
    let p = ac.create_panner()?;
    p.set_panning_model(PanningModelType::Hrtf);
    // The game works out how loud things are itself.
    p.set_rolloff_factor(0.0);
    p.set_position(at.x as f64, at.y as f64, -at.z as f64);
    Ok(p)
}

impl Synth {
    fn new() -> Result<Self, JsValue> {
        let ac = AudioContext::new()?;
        let bus = ac.create_gain()?;
        bus.connect_with_audio_node(&ac.create_dynamics_compressor()?.into())?.connect_with_audio_node(&ac.destination())?;
        let middle = ac.create_gain()?;
        middle.gain().set_value(std::f32::consts::FRAC_1_SQRT_2);
        middle.connect_with_audio_node(&bus)?;
        // Browsers load what they need for this only once it is used, so do not wait for the first sound.
        around(&ac, Vec3::Z)?.connect_with_audio_node(&bus)?;
        let rate = ac.sample_rate();
        let hiss = ac.create_buffer(1, rate as u32, rate)?;
        let samples: Vec<f32> = (0..rate as u32).map(|_| js_sys::Math::random() as f32 * 2.0 - 1.0).collect();
        hiss.copy_to_channel(&samples, 0)?;
        Ok(Self { ac, bus, middle, hiss, on: false })
    }

    /// A fading volume and a place around the head.
    fn out(&self, vol: f32, len: f64, at: Vec3) -> Result<AudioNode, JsValue> {
        let (g, t) = (self.ac.create_gain()?, self.ac.current_time());
        g.gain().set_value_at_time(vol, t)?;
        g.gain().exponential_ramp_to_value_at_time(0.0008, t + len)?;
        if at == HEAD {
            g.connect_with_audio_node(&self.middle)?;
        } else {
            g.connect_with_audio_node(&around(&self.ac, at)?.into())?.connect_with_audio_node(&self.bus)?;
        }
        Ok(g.into())
    }

    fn tone(&self, from: f32, to: f32, len: f64, vol: f32, wave: Wave, at: Vec3) -> Result<(), JsValue> {
        let (o, t) = (self.ac.create_oscillator()?, self.ac.current_time());
        o.set_type(wave);
        o.frequency().set_value_at_time(from, t)?;
        o.frequency().exponential_ramp_to_value_at_time(to.max(1.0), t + len)?;
        o.connect_with_audio_node(&self.out(vol, len, at)?)?;
        o.start_with_when(t)?;
        o.stop_with_when(t + len)
    }

    fn noise(&self, freq: f32, len: f64, vol: f32, at: Vec3, filter: Filter) -> Result<(), JsValue> {
        let (s, f, t) = (self.ac.create_buffer_source()?, self.ac.create_biquad_filter()?, self.ac.current_time());
        s.set_buffer(Some(&self.hiss));
        f.set_type(filter);
        f.frequency().set_value(freq);
        s.connect_with_audio_node(&f)?.connect_with_audio_node(&self.out(vol, len, at)?)?;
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
pub fn tone(from: f32, to: f32, len: f64, vol: f32, wave: Wave, at: Vec3) {
    play(|s| s.tone(from, to, len, vol, wave, at));
}

pub fn noise(freq: f32, len: f64, vol: f32, at: Vec3, filter: Filter) {
    play(|s| s.noise(freq, len, vol, at, filter));
}

/// Notes one after another, `gap` milliseconds apart.
pub fn chime(notes: &[f32], gap: u64, len: f64, vol: f32) {
    for (i, &f) in notes.iter().enumerate() {
        set_timeout(move || tone(f, f, len, vol, Wave::Triangle, HEAD), Duration::from_millis(i as u64 * gap));
    }
}

/// The magazine going out and in.
pub fn reload() {
    for (ms, freq, len, vol) in [(120, 3500.0, 0.05, 0.25), (780, 2500.0, 0.07, 0.35)] {
        set_timeout(move || noise(freq, len, vol, HEAD, Filter::Highpass), Duration::from_millis(ms));
    }
}

pub fn gunshot(gun: usize) {
    let (hiss, thump, len, vol) = game::status::VOICE[gun];
    noise(hiss, len + 0.03, vol, HEAD, Filter::Lowpass);
    tone(thump, 50.0, len, vol * 0.8, Wave::Sawtooth, HEAD);
}
