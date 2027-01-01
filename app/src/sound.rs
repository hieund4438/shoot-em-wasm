//! Plays sound effects, all synthesised.

use std::{cell::RefCell, time::Duration};

use game::ears::{self, Filter, HEAD, Line, Place, Sound, Source, Wave};
use leptos::prelude::set_timeout;
use wasm_bindgen::JsValue;
use web_sys::{
    AudioBuffer, AudioContext, AudioNode, BiquadFilterNode, BiquadFilterType, GainNode, OscillatorType, PannerNode,
    PanningModelType,
};

struct Synth {
    ac: AudioContext,
    bus: GainNode,
    /// Leads to the bus, as loud in each ear as what comes from straight ahead.
    middle: GainNode,
    hiss: AudioBuffer,
    on: bool,
    /// When the announcer is done with the last line.
    said: f64,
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
        let middle = ac.create_gain()?;
        middle.gain().set_value(std::f32::consts::FRAC_1_SQRT_2);
        middle.connect_with_audio_node(&bus)?;
        let rate = ac.sample_rate();
        let hiss = ac.create_buffer(1, rate as u32, rate)?;
        let samples: Vec<f32> = (0..rate as u32).map(|_| js_sys::Math::random() as f32 * 2.0 - 1.0).collect();
        hiss.copy_to_channel(&samples, 0)?;
        let synth = Self { ac, bus, middle, hiss, on: false, said: 0.0 };
        // Browsers load what they need for this only once it is used, so do not wait for the first sound.
        synth.around(Place { toward: sim::Vec3::Z, ..HEAD })?;
        Ok(synth)
    }

    fn filter(&self, kind: BiquadFilterType, freq: f32) -> Result<BiquadFilterNode, JsValue> {
        let f = self.ac.create_biquad_filter()?;
        f.set_type(kind);
        f.frequency().set_value(freq);
        Ok(f)
    }

    /// Lets sound come from a direction the way a head hears it.
    fn around(&self, place: Place) -> Result<PannerNode, JsValue> {
        let p = self.ac.create_panner()?;
        p.set_panning_model(PanningModelType::Hrtf);
        // The game works out how loud things are itself.
        p.set_rolloff_factor(0.0);
        let at = place.toward;
        p.set_position(at.x as f64, at.y as f64, -at.z as f64);
        p.connect_with_audio_node(&self.bus)?;
        Ok(p)
    }

    /// Where sounds from a place go in, and how loud.
    fn way_in(&self, place: Place) -> Result<(AudioNode, f32), JsValue> {
        if place.toward == HEAD.toward {
            return Ok((self.middle.clone().into(), 1.0));
        }
        let around = self.around(place)?;
        let (vol, highest) = place.muffle();
        let Some(highest) = highest else { return Ok((around.into(), vol)) };
        let wall = self.filter(BiquadFilterType::Lowpass, highest)?;
        wall.connect_with_audio_node(&around)?;
        Ok((wall.into(), vol))
    }

    fn say(&mut self, line: Line, wait: f32) -> Result<(), JsValue> {
        let samples = line.samples();
        let voice = self.ac.create_buffer(1, samples.len() as u32, Line::RATE as f32)?;
        voice.copy_to_channel(&samples, 0)?;
        let start = self.said.max(self.ac.current_time() + wait as f64);
        self.said = start + voice.duration();
        let n = self.ac.create_buffer_source()?;
        n.set_buffer(Some(&voice));
        n.connect_with_audio_node(&self.middle)?;
        n.start_with_when(start)
    }

    fn play(&self, sounds: &[Sound], place: Place) -> Result<(), JsValue> {
        let (way_in, through) = self.way_in(place)?;
        let t = self.ac.current_time();
        for s in sounds {
            let (g, len) = (self.ac.create_gain()?, s.len as f64);
            g.gain().set_value_at_time(s.vol * through, t)?;
            g.gain().exponential_ramp_to_value_at_time(0.0008, t + len)?;
            g.connect_with_audio_node(&way_in)?;
            match s.source {
                Source::Tone { from, to, wave } => {
                    let o = self.ac.create_oscillator()?;
                    o.set_type(match wave {
                        Wave::Sine => OscillatorType::Sine,
                        Wave::Triangle => OscillatorType::Triangle,
                        Wave::Saw => OscillatorType::Sawtooth,
                        Wave::Square => OscillatorType::Square,
                    });
                    o.frequency().set_value_at_time(from, t)?;
                    o.frequency().exponential_ramp_to_value_at_time(to.max(1.0), t + len)?;
                    o.connect_with_audio_node(&g)?;
                    o.start_with_when(t)?;
                    o.stop_with_when(t + len)?;
                }
                Source::Noise { freq, filter } => {
                    let n = self.ac.create_buffer_source()?;
                    n.set_buffer(Some(&self.hiss));
                    let kind = match filter {
                        Filter::Low => BiquadFilterType::Lowpass,
                        Filter::High => BiquadFilterType::Highpass,
                        Filter::Band => BiquadFilterType::Bandpass,
                    };
                    n.connect_with_audio_node(&self.filter(kind, freq)?.into())?.connect_with_audio_node(&g)?;
                    n.start_with_when_and_grain_offset_and_grain_duration(t, js_sys::Math::random() * 0.5, len)?;
                }
            }
        }
        Ok(())
    }
}

/// Play sounds that belong together from one place.
pub fn play(sounds: &[Sound], place: Place) {
    SYNTH.with_borrow(|s| {
        if let Some(s) = s.as_ref().filter(|s| s.on) {
            let _ = s.play(sounds, place);
        }
    });
}

/// Let the announcer speak, in `wait` seconds or once the last line is over.
pub fn say(line: Line, wait: f32) {
    SYNTH.with_borrow_mut(|s| {
        if let Some(s) = s.as_mut().filter(|s| s.on) {
            let _ = s.say(line, wait);
        }
    });
}

/// A tone sliding between two pitches.
pub fn tone(from: f32, to: f32, len: f32, vol: f32, wave: Wave, place: Place) {
    play(&[ears::tone(from, to, len, vol, wave)], place);
}

pub fn noise(freq: f32, len: f32, vol: f32, place: Place, filter: Filter) {
    play(&[ears::noise(freq, len, vol, filter)], place);
}

/// Notes one after another, `gap` milliseconds apart.
pub fn chime(notes: &[f32], gap: u64, len: f32, vol: f32) {
    for (i, &f) in notes.iter().enumerate() {
        set_timeout(move || tone(f, f, len, vol, Wave::Triangle, HEAD), Duration::from_millis(i as u64 * gap));
    }
}

/// The magazine going out and in.
pub fn reload() {
    for (ms, freq, len, vol) in [(120, 3500.0, 0.05, 0.25), (780, 2500.0, 0.07, 0.35)] {
        set_timeout(move || noise(freq, len, vol, HEAD, Filter::High), Duration::from_millis(ms));
    }
}
