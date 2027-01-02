//! What happens in the match becomes sound, banners and flashes.

use bevy::prelude::*;
use game::{
    Mode,
    ears::{self, Shots},
    status,
};
use sim::{DT, Event, io};

use crate::{
    session::{self, Session},
    sound::Synth,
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
    let mut shots = Shots::default();
    for heard in game::with(|g| std::mem::take(&mut g.heard)) {
        // The time loop is not in the desktop app.
        ears::sound(&*synth, &heard, false, &mut shots);
        match heard.event {
            Event::Hit { ghost: false, .. } => (show.hit, show.killed) = (Fade::new(0.18), false),
            Event::Kill { ghost: false, .. } => (show.hit, show.killed) = (Fade::new(0.38), true),
            Event::Hurt { .. } => (show.hurt, show.hurt_from) = (Fade::new(0.9), heard.bearing),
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
            }
            Event::Planted { .. } => show.say("The bomb is planted", "", 2.2),
            Event::RoundOver { won } => {
                let why = game::with(|g| status::round_end(&g.raid, won));
                show.say(if won { "Round won" } else { "Round lost" }, why, 4.0);
            }
            Event::MatchOver => session.finish(game::with(|g| g.raid.score)),
            Event::LevelUp { level } => show.say(&format!("Level {level}"), status::level_up(level), 2.6),
            Event::Spawned => *show = Show { flash: Fade::new(0.4), ..default() },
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
