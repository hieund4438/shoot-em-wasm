//! What happens in the match becomes sound, banners and flashes.

use bevy::prelude::*;
use game::{Heard, ears, status};
use sim::{Event, io};

use crate::{
    session::Session,
    sound::{Filter, HEAD, Synth, Wave},
};

/// A line in the middle, or something that lights up, until its time is over.
#[derive(Default, Clone, Copy)]
pub struct Fade {
    left: f32,
    whole: f32,
}

impl Fade {
    fn new(seconds: f32) -> Self {
        Self { left: seconds, whole: seconds }
    }

    /// 1 at the beginning, 0 at the end.
    pub fn now(&self) -> f32 {
        if self.left > 0.0 { self.left / self.whole } else { 0.0 }
    }
}

pub struct Note {
    pub text: String,
    pub mine: bool,
    time: Fade,
}

/// Passing things on the HUD.
#[derive(Resource, Default)]
pub struct Show {
    /// Large and small line.
    pub banner: (String, String),
    banner_time: Fade,
    pub notes: Vec<Note>,
    pub hit: Fade,
    pub killed: bool,
    pub hurt: Fade,
    /// Where the damage came from, clockwise from straight ahead.
    pub hurt_from: f32,
    pub flash: Fade,
}

/// Most lines of news at once.
pub const NOTES: usize = 3;

impl Show {
    pub fn banner(&self) -> Option<(&str, &str)> {
        (self.banner_time.now() > 0.0).then_some((&self.banner.0, &self.banner.1))
    }

    fn say(&mut self, big: &str, small: impl Into<String>, seconds: f32) {
        self.banner = (big.into(), small.into());
        self.banner_time = Fade::new(seconds);
    }

    fn note(&mut self, text: String, mine: bool) {
        self.notes.push(Note { text, mine, time: Fade::new(if mine { 3.0 } else { 2.2 }) });
        let extra = self.notes.len().saturating_sub(NOTES);
        self.notes.drain(..extra);
    }

    fn pass(&mut self, dt: f32) {
        for f in [&mut self.banner_time, &mut self.hit, &mut self.hurt, &mut self.flash] {
            f.left -= dt;
        }
        self.notes.retain_mut(|n| {
            n.time.left -= dt;
            n.time.left > 0.0
        });
    }
}

pub fn listen(time: Res<Time>, mut show: ResMut<Show>, mut session: ResMut<Session>, synth: Res<Synth>) {
    show.pass(time.delta_secs());
    // Shotguns send one event per pellet, and ten fighters are loud: a few per frame is plenty.
    let (mut own_shots, mut other_shots) = (0, 0);
    for Heard { event, at, bearing, dist } in game::with(|g| std::mem::take(&mut g.heard)) {
        let vol = (1.2 - dist / 40.0).clamp(0.15, 1.0);
        match event {
            Event::Shot { ghost: true, .. } => {
                other_shots += 1;
                if other_shots <= 3 {
                    synth.noise(1300.0, 0.08, 0.2 * vol * vol, at, Filter::Low);
                }
            }
            Event::Shot { ghost: false, .. } => {
                own_shots += 1;
                if own_shots == 1 {
                    let (hiss, thump, len, vol) = status::VOICE[game::with(|g| g.raid.units[0].arm().model)];
                    synth.noise(hiss, len as f32 + 0.03, vol, HEAD, Filter::Low);
                    synth.tone(thump, 50.0, len as f32, vol * 0.8, Wave::Saw, HEAD);
                }
            }
            Event::Slash { ghost, .. } => {
                let vol = if ghost { 0.5 * vol * vol } else { 0.3 };
                synth.noise(2400.0, 0.13, vol, if ghost { at } else { HEAD }, Filter::High);
            }
            Event::Swap => synth.noise(3000.0, 0.05, 0.2, HEAD, Filter::High),
            Event::Hit { ghost: false, .. } => {
                (show.hit, show.killed) = (Fade::new(0.18), false);
                synth.tone(1250.0, 900.0, 0.05, 0.14, Wave::Square, HEAD);
            }
            Event::Kill { ghost, .. } => {
                if !ghost {
                    (show.hit, show.killed) = (Fade::new(0.38), true);
                }
                synth.noise(700.0, 0.4, 0.55 * vol, at, Filter::Low);
                synth.tone(520.0, 60.0, 0.32, 0.25 * vol, Wave::Saw, at);
            }
            Event::Hurt { .. } => {
                synth.noise(420.0, 0.2, 0.6, HEAD, Filter::Low);
                synth.tone(150.0, 60.0, 0.2, 0.4, Wave::Sine, HEAD);
                (show.hurt, show.hurt_from) = (Fade::new(0.9), bearing);
            }
            Event::Reload => {
                synth.noise_later(0.12, 3500.0, 0.05, 0.25, HEAD, Filter::High);
                synth.noise_later(0.78, 2500.0, 0.07, 0.35, HEAD, Filter::High);
            }
            Event::Jump => synth.tone(180.0, 320.0, 0.1, 0.07, Wave::Sine, HEAD),
            Event::Step { who, loud, .. } => {
                if let Some((vol, pitch)) = ears::step(who, at, loud, dist) {
                    synth.noise(900.0 * pitch, 0.08, vol, at, Filter::Low);
                    synth.noise(3600.0 * pitch, 0.04, vol * 0.4, at, Filter::High);
                    synth.tone(120.0 * pitch, 60.0, 0.06, vol * 0.6, Wave::Sine, at);
                }
            }
            Event::Died { .. } => synth.tone(300.0, 50.0, 0.8, 0.35, Wave::Saw, HEAD),
            Event::Frag { killer: 0, victim, xp } => {
                show.note(format!("{} down: +${xp}", session.names[victim]), true);
            }
            Event::Frag { victim: 0, .. } => {}
            Event::Frag { killer, victim, .. } => {
                show.note(format!("{} took down {}", session.names[killer], session.names[victim]), false);
            }
            Event::RoundStart => {
                session.round_starts();
                *show = Show { flash: Fade::new(0.5), ..default() };
                synth.tone(440.0, 880.0, 0.18, 0.16, Wave::Triangle, HEAD);
            }
            Event::Beep { .. } => synth.tone(1900.0, 1900.0, 0.07, 0.16 * vol, Wave::Square, at),
            Event::Planted { .. } => {
                synth.chime(&[988.0, 988.0, 1318.0], 0.13, 0.12, 0.2);
                show.say("The bomb is planted", "", 2.2);
            }
            Event::Defused { .. } => synth.tone(1318.0, 660.0, 0.3, 0.2, Wave::Triangle, HEAD),
            Event::Exploded { .. } => {
                let vol = vol.max(0.4);
                synth.noise(260.0, 1.0, 0.9 * vol, at, Filter::Low);
                synth.tone(110.0, 28.0, 0.9, 0.7 * vol, Wave::Sine, at);
            }
            Event::RoundOver { won } => {
                let why = game::with(|g| status::round_end(&g.raid, won));
                show.say(if won { "Round won" } else { "Round lost" }, why, 4.0);
                if won {
                    synth.chime(&[523.0, 659.0, 784.0], 0.11, 0.3, 0.2);
                } else {
                    synth.chime(&[392.0, 330.0, 262.0], 0.14, 0.3, 0.2);
                }
            }
            Event::MatchOver => session.finish(game::with(|g| g.raid.score)),
            // The other modes are not in the desktop app yet.
            _ => {}
        }
    }
}

/// The lines in the middle of the screen now.
pub fn lines(show: &Show, session: &Session) -> (String, String) {
    let down = game::with(|g| {
        let r = &g.raid;
        let out = r.stage == sim::raid::Stage::Live && !r.units[0].alive();
        out.then(|| (r.units[0].killer.map(|(k, arm)| (k, status::weapon(arm))), r.watched()))
    });
    let Some((killer, watched)) = down else {
        return show.banner().map_or_else(Default::default, |(a, b)| (a.into(), b.into()));
    };
    let big = killer.map_or("You are down".into(), |(k, _)| format!("{} got you", session.names[k]));
    let gun = killer.map_or(String::new(), |(_, gun)| format!("{gun}. "));
    let small = if watched > 0 { format!("{gun}Watching {}", session.names[watched]) } else { String::new() };
    (big, small)
}

const _: () = assert!(io::NAMES.len() >= sim::raid::UNITS);
