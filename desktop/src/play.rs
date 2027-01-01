//! What happens in the match becomes sound, banners and flashes.

use bevy::prelude::*;
use game::{Heard, Mode, status};
use sim::{DT, Event, io};

use crate::{
    session::{self, Session},
    sound::{Filter, Synth, Wave},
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

pub fn listen(
    time: Res<Time>,
    mut show: ResMut<Show>,
    mut session: ResMut<Session>,
    synth: Res<Synth>,
    mut was_arena: Local<bool>,
) {
    show.pass(time.delta_secs());
    let arena = session::arena();
    if arena != std::mem::replace(&mut *was_arena, arena) {
        *show = Show::default();
    }
    // Shotguns send one event per pellet, and ten fighters are loud: a few per frame is plenty.
    let (mut own_shots, mut other_shots) = (0, 0);
    for Heard { event, pan, dist } in game::with(|g| std::mem::take(&mut g.heard)) {
        let vol = (1.2 - dist / 40.0).clamp(0.15, 1.0);
        match event {
            Event::Shot { ghost: true, .. } => {
                other_shots += 1;
                if other_shots <= 3 {
                    synth.noise(1300.0, 0.08, 0.2 * vol * vol, pan, Filter::Low);
                }
            }
            Event::Shot { ghost: false, .. } => {
                own_shots += 1;
                if own_shots == 1 {
                    let (hiss, thump, len, vol) = status::VOICE[game::with(|g| match g.mode {
                        Mode::Arena => io::gun_at(g.io.who[0].level),
                        _ => g.raid.units[0].arm().model,
                    })];
                    synth.noise(hiss, len as f32 + 0.03, vol, 0.0, Filter::Low);
                    synth.tone(thump, 50.0, len as f32, vol * 0.8, Wave::Saw, 0.0);
                }
            }
            Event::Slash { ghost, .. } => {
                let vol = if ghost { 0.5 * vol * vol } else { 0.3 };
                synth.noise(2400.0, 0.13, vol, if ghost { pan } else { 0.0 }, Filter::High);
            }
            Event::Swap => synth.noise(3000.0, 0.05, 0.2, 0.0, Filter::High),
            Event::Hit { ghost: false, .. } => {
                (show.hit, show.killed) = (Fade::new(0.18), false);
                synth.tone(1250.0, 900.0, 0.05, 0.14, Wave::Square, 0.0);
            }
            Event::Kill { ghost, .. } => {
                if !ghost {
                    (show.hit, show.killed) = (Fade::new(0.38), true);
                }
                synth.noise(700.0, 0.4, 0.55 * vol, pan, Filter::Low);
                synth.tone(520.0, 60.0, 0.32, 0.25 * vol, Wave::Saw, pan);
            }
            Event::Hurt { .. } => {
                synth.noise(420.0, 0.2, 0.6, 0.0, Filter::Low);
                synth.tone(150.0, 60.0, 0.2, 0.4, Wave::Sine, 0.0);
                (show.hurt, show.hurt_from) = (Fade::new(0.9), pan.atan2(dist));
            }
            Event::Reload => {
                synth.noise_later(0.12, 3500.0, 0.05, 0.25, 0.0, Filter::High);
                synth.noise_later(0.78, 2500.0, 0.07, 0.35, 0.0, Filter::High);
            }
            Event::Jump => synth.tone(180.0, 320.0, 0.1, 0.07, Wave::Sine, 0.0),
            Event::Died { .. } => synth.tone(300.0, 50.0, 0.8, 0.35, Wave::Saw, 0.0),
            Event::Frag { killer: 0, victim, xp } => {
                let prize = if arena { format!("+{xp} EXP") } else { format!("+${xp}") };
                show.note(format!("{} down: {prize}", session.names[victim]), true);
            }
            Event::Frag { victim: 0, .. } => {}
            Event::Frag { killer, victim, .. } => {
                show.note(format!("{} took down {}", session.names[killer], session.names[victim]), false);
            }
            Event::RoundStart => {
                session.round_starts();
                *show = Show { flash: Fade::new(0.5), ..default() };
                synth.tone(440.0, 880.0, 0.18, 0.16, Wave::Triangle, 0.0);
            }
            Event::Beep { .. } => synth.tone(1900.0, 1900.0, 0.07, 0.16 * vol, Wave::Square, pan),
            Event::Planted { .. } => {
                synth.chime(&[988.0, 988.0, 1318.0], 0.13, 0.12, 0.2);
                show.say("The bomb is planted", "", 2.2);
            }
            Event::Defused { .. } => synth.tone(1318.0, 660.0, 0.3, 0.2, Wave::Triangle, 0.0),
            Event::Exploded { .. } => {
                let vol = vol.max(0.4);
                synth.noise(260.0, 1.0, 0.9 * vol, pan, Filter::Low);
                synth.tone(110.0, 28.0, 0.9, 0.7 * vol, Wave::Sine, pan);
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
            Event::LevelUp { level } => {
                show.say(&format!("Level {level}"), status::level_up(level), 2.6);
                synth.chime(&[392.0, 523.0, 659.0, 784.0], 0.07, 0.22, 0.2);
            }
            Event::Orb => synth.tone(900.0, 1500.0, 0.07, 0.1, Wave::Triangle, 0.0),
            Event::Spawned => {
                *show = Show { flash: Fade::new(0.4), ..default() };
                synth.tone(440.0, 880.0, 0.18, 0.16, Wave::Triangle, 0.0);
            }
            // The time loop is not in the desktop app.
            _ => {}
        }
    }
}

/// The lines in the middle of the screen now.
pub fn lines(show: &Show, session: &Session) -> (String, String) {
    let back = game::with(|g| {
        let dead = g.io.who[0].dead;
        (g.mode == Mode::Arena && dead > 0).then(|| (g.io.killer, g.io.killed_with, (dead as f32 * DT).ceil()))
    });
    if let Some((killer, weapon, secs)) = back {
        return (format!("{} got you", session.names[killer]), format!("{weapon}. Back in {secs} s"));
    }
    let down = game::with(|g| {
        let r = &g.raid;
        let out = g.mode == Mode::Raid && r.stage == sim::raid::Stage::Live && !r.units[0].alive();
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
