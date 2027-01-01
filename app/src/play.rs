//! The frame loop: what happens in the game becomes sound, HUD and menus.

use std::time::Duration;

use game::{Heard, Mode, ears, status};
use leptos::prelude::*;
use sim::{
    Event, LoopEnd, MAX_LOOPS, Phase, Vec3, io,
    raid::Stage,
};
use web_sys::{BiquadFilterType as Filter, OscillatorType as Wave};

use crate::{
    controls::Controls,
    hud::{self, News},
    js,
    sound::{self, HEAD, noise, tone},
    state::{App, Menu},
    store,
};

const TIPS: [&str; 6] = [
    "Take down every enemy before the 20 seconds run out.",
    "Red crawlers latch on to the core and drain your time. Red columns show where enemies are about to appear.",
    "Lots of crawlers. Let each recording hold one side.",
    "Shield bearers always face whoever is closest. Use a recording as bait, then shoot them in the back.",
    "Two shield bearers. Late enemies appear in opposite corners.",
    "Final wave: everything at once.",
];

/// Small things remembered from frame to frame.
pub struct Live {
    /// Wave the current time-loop run began at.
    pub first_wave: usize,
    /// Large line, small line and when they go away.
    banner: (String, String, f64),
    beat: Option<u32>,
    news: u32,
    own_shots: u32,
    bot_shots: u32,
    last_frame: f64,
    frames: u32,
    slow_frames: u32,
    /// Canvas pixels per CSS pixel: capped, and lowered further if the device is slow.
    resolution: f64,
}

impl Live {
    pub fn new(touch: bool) -> Self {
        Self {
            first_wave: 0,
            banner: Default::default(),
            beat: None,
            news: 0,
            own_shots: 0,
            bot_shots: 0,
            last_frame: 0.0,
            frames: 0,
            slow_frames: 0,
            resolution: window().device_pixel_ratio().min(if touch { 1.6 } else { 2.0 }),
        }
    }

    pub fn scale(&self) -> f64 {
        self.resolution / window().device_pixel_ratio()
    }

    pub fn clear_text(&mut self) {
        self.banner = Default::default();
        self.beat = None;
    }

    fn banner(&mut self, big: impl Into<String>, small: impl Into<String>, ms: f64) {
        self.banner = (big.into(), small.into(), js::now() + ms);
    }

    /// Count slow frames; true when the resolution was lowered.
    fn too_slow(&mut self, now: f64, running: bool) -> bool {
        let dt = now - std::mem::replace(&mut self.last_frame, now);
        if !running || dt > 400.0 {
            return false;
        }
        self.frames += 1;
        self.slow_frames += (dt > 24.0) as u32;
        if self.frames < 120 {
            return false;
        }
        let slow = self.slow_frames > 60 && self.resolution > 0.7;
        if slow {
            self.resolution = (self.resolution * 0.8).max(0.7);
        }
        (self.frames, self.slow_frames) = (0, 0);
        slow
    }
}

/// Start the loop, which then runs for as long as the page lives.
pub fn start(app: App) {
    set_interval(
        move || {
            if app.running.get_untracked() {
                app.save_arena();
            }
        },
        Duration::from_secs(4),
    );
    request_animation_frame(move || frame(app));
}

fn frame(app: App) {
    request_animation_frame(move || frame(app));
    let slow = app.live.try_update_value(|l| {
        (l.own_shots, l.bot_shots) = (0, 0);
        l.too_slow(js::now(), app.running.get_untracked()).then(|| l.scale())
    });
    if let Some(Some(scale)) = slow {
        app.scale.set(scale);
    }
    for h in game::with(|g| std::mem::take(&mut g.heard)) {
        happen(app, h);
    }
    if !app.running.get_untracked() {
        return app.lan.send_frame(false);
    }
    let auto_fire = app.auto_fire.get_untracked();
    app.controls.update_value(|c| c.send(auto_fire));
    app.lan.send_frame(true);
    match app.mode.get_untracked() {
        Mode::Arena => show_arena(app),
        Mode::Loop => show_loop(app),
        Mode::Raid => show_raid(app),
    }
    let aimed = app.hud.me.with_untracked(|m| m.aimed);
    let yaw = app.controls.try_update_value(|c: &mut Controls| {
        c.aimed = aimed;
        c.yaw
    });
    hud::draw_map(app, yaw.unwrap_or(0.0));
}

fn show_arena(app: App) {
    let (dead, killer, gun) = game::with(|g| {
        app.hud.show_arena(&g.io, g.lens.tan_y);
        let killer = g.io.killer;
        (g.io.who[0].dead, killer, g.io.killed_with)
    });
    app.hud.tags.set(game::tags());
    if dead > 0 {
        let wait = (dead as f32 * sim::DT).ceil();
        app.hud.say(format!("{} got you", io::NAMES[killer]), format!("{gun}. Back in {wait} s"));
    } else {
        say_banner(app);
    }
}

fn show_raid(app: App) {
    let (stage, down, killer, watched) = game::with(|g| {
        let r = &g.raid;
        app.hud.show_raid(r, g.lan.as_ref().map(|l| l.mirror.ready), g.lens.tan_y);
        (r.stage, !r.units[0].alive(), r.units[0].killer, r.watched())
    });
    app.hud.tags.set(game::tags());
    if stage == Stage::Live && down {
        let big = killer.map_or("You are down".into(), |(k, _)| format!("{} got you", app.name(k)));
        let gun = killer.map(|(_, arm)| format!("{}. ", status::weapon(arm))).unwrap_or_default();
        let small = if watched > 0 { format!("{gun}Watching {}", app.name(watched)) } else { String::new() };
        app.hud.say(big, small);
    } else {
        say_banner(app);
    }
}

fn say_banner(app: App) {
    app.live.with_value(|l| {
        let (big, small, until) = &l.banner;
        if js::now() < *until { app.hud.say(big, small) } else { app.hud.say("", "") }
    });
}

fn show_loop(app: App) {
    let (phase, wave, ghosts, death, t, limit) = game::with(|g| {
        let s = &g.sim;
        let aimed = matches!(s.phase, Phase::Ready | Phase::Playing) && s.aimed().is_some();
        app.hud.show_loop(s, aimed);
        (s.phase, s.wave, s.ghosts.len(), s.last_end == LoopEnd::Death, s.view_tick(), s.limit)
    });
    if wave > app.unlocked.get_untracked() {
        app.unlocked.set(wave);
        store::set("unlocked", wave);
    }
    match phase {
        Phase::Ready if ghosts == 0 => app.hud.say(format!("Wave {}", wave + 1), format!("{} Move to start.", TIPS[wave])),
        Phase::Ready => {
            let big = if ghosts == MAX_LOOPS - 1 { "Last loop".into() } else { format!("Loop {}", ghosts + 1) };
            let who = if ghosts > 1 { "recordings fight" } else { "recording fights" };
            app.hud.say(big, format!("{ghosts} {who} alongside you. Move to start."));
        }
        Phase::Rewind => {
            app.hud.say(if death { "You are down" } else { "Rewinding" }, "That recording will fight alongside you");
        }
        Phase::Cleared => app.hud.say(format!("Wave {} cleared", wave + 1), ""),
        Phase::Playing => {
            say_banner(app);
            rhythm(app, t as f32 * sim::DT, limit as f32 * sim::DT);
        }
        Phase::Failed | Phase::Won => app.hud.say("", ""),
    }
}

/// A beat that speeds up in the last five seconds.
fn rhythm(app: App, t: f32, limit: f32) {
    let late = limit - t < 5.0;
    let beat = (t * if late { 4.0 } else { 2.0 }) as u32;
    if app.live.try_update_value(|l| l.beat.replace(beat)) == Some(Some(beat)) {
        return;
    }
    let strong = !late || beat.is_multiple_of(2);
    if strong {
        tone(120.0, 42.0, 0.16, 0.32, Wave::Sine, HEAD);
    } else {
        noise(6000.0, 0.04, 0.1, HEAD, Filter::Highpass);
    }
    if !late {
        let bass = [55.0, 55.0, 65.4, 49.0][(beat / 4 % 4) as usize];
        tone(bass, 50.0, 0.22, 0.12, Wave::Triangle, HEAD);
    } else if strong {
        tone(980.0, 980.0, 0.05, 0.12, Wave::Square, HEAD);
    }
}

fn news(app: App, text: String, mine: bool) {
    let id = app.live.try_update_value(|l| {
        l.news += 1;
        l.news
    });
    let Some(id) = id else { return };
    let low = window().inner_height().ok().and_then(|h| h.as_f64()).is_some_and(|h| h < 480.0);
    let room = if low { 2 } else { 3 };
    app.hud.feed.update(|f| {
        f.push(News { id, text, mine });
        let extra = f.len().saturating_sub(room);
        f.drain(..extra);
    });
    let ms = if mine { 3000 } else { 2200 };
    set_timeout(move || app.hud.feed.update(|f| f.retain(|n| n.id != id)), Duration::from_millis(ms));
}

fn arena_shot(app: App, bot: bool, vol: f32, at: Vec3) {
    // Shotguns send one event per pellet, and twelve fighters are loud: a few per frame is plenty.
    let heard = app.live.try_update_value(|l| {
        let (count, most) = if bot { (&mut l.bot_shots, 3) } else { (&mut l.own_shots, 1) };
        *count += 1;
        *count <= most
    });
    if heard != Some(true) {
    } else if bot {
        noise(1300.0, 0.08, 0.2 * vol * vol, at, Filter::Lowpass);
    } else {
        sound::gunshot(game::with(|g| match g.mode {
            Mode::Raid => g.raid.units[0].arm().model,
            _ => io::gun_at(g.io.who[0].level),
        }));
    }
}

fn level_up(app: App, level: u32) {
    sound::chime(&[392.0, 523.0, 659.0, 784.0], 70, 0.22, 0.2);
    let gun = io::GUNS[io::gun_at(level)].name;
    let text = if level == io::MAX_LEVEL {
        format!("{gun}. You reached the top level!")
    } else if io::gun_at(level) != io::gun_at(level - 1) {
        format!("New gun: {gun}")
    } else {
        format!("+8 health. {} at level {}", io::GUNS[io::gun_at(level + 1)].name, level + 1)
    };
    app.live.update_value(|l| l.banner(format!("Level {level}"), text, 2600.0));
    js::vibrate(40);
    app.save_arena();
}

fn round_over(app: App, won: bool) {
    let small = game::with(|g| status::round_end(&g.raid, won));
    app.live.update_value(|l| l.banner(if won { "Round won" } else { "Round lost" }, small, 4000.0));
    if won {
        sound::chime(&[523.0, 659.0, 784.0], 110, 0.3, 0.2);
    } else {
        sound::chime(&[392.0, 330.0, 262.0], 140, 0.3, 0.2);
    }
}

fn happen(app: App, Heard { event, at, bearing, dist }: Heard) {
    let vol = (1.2 - dist / 40.0).clamp(0.15, 1.0);
    match event {
        Event::Shot { ghost, .. } if app.mode.get_untracked() != Mode::Loop => arena_shot(app, ghost, vol, at),
        Event::Shot { ghost: true, .. } => {
            noise(1500.0, 0.09, 0.16 * vol, at, Filter::Lowpass);
            tone(300.0, 90.0, 0.08, 0.08 * vol, Wave::Triangle, at);
        }
        Event::Shot { ghost: false, .. } => {
            noise(2600.0, 0.12, 0.5, HEAD, Filter::Lowpass);
            tone(210.0, 55.0, 0.11, 0.4, Wave::Sawtooth, HEAD);
        }
        Event::Slash { ghost, .. } => {
            let (vol, at) = if ghost { (0.5 * vol * vol, at) } else { (0.3, HEAD) };
            noise(2400.0, 0.13, vol, at, Filter::Highpass);
        }
        Event::Swap => noise(3000.0, 0.05, 0.2, HEAD, Filter::Highpass),
        Event::Hit { ghost: false, .. } => {
            hud::hit_mark(false);
            tone(1250.0, 900.0, 0.05, 0.14, Wave::Square, HEAD);
        }
        Event::Blocked { ghost: false, .. } => tone(2300.0, 1500.0, 0.12, 0.13, Wave::Triangle, HEAD),
        Event::Hit { .. } | Event::Blocked { .. } => {}
        Event::Kill { ghost, .. } => {
            if !ghost {
                hud::hit_mark(true);
            }
            noise(700.0, 0.4, 0.55 * vol, at, Filter::Lowpass);
            tone(520.0, 60.0, 0.32, 0.25 * vol, Wave::Sawtooth, at);
        }
        Event::EnemyShot { .. } => tone(620.0, 260.0, 0.16, 0.11 * vol, Wave::Sawtooth, at),
        Event::Hurt { .. } => {
            noise(420.0, 0.2, 0.6, HEAD, Filter::Lowpass);
            tone(150.0, 60.0, 0.2, 0.4, Wave::Sine, HEAD);
            hud::hurt_from(bearing);
        }
        Event::Latched { .. } => {
            tone(90.0, 700.0, 0.5, 0.3, Wave::Sawtooth, at);
            app.live.update_value(|l| l.banner("", "A crawler is draining your time!", 1600.0));
        }
        Event::Reload => sound::reload(),
        Event::Jump => tone(180.0, 320.0, 0.1, 0.07, Wave::Sine, HEAD),
        Event::Step { who, loud, .. } => {
            if let Some((vol, pitch)) = ears::step(who, at, loud, dist) {
                noise(900.0 * pitch, 0.08, vol, at, Filter::Lowpass);
                noise(3600.0 * pitch, 0.04, vol * 0.4, at, Filter::Highpass);
                tone(120.0 * pitch, 60.0, 0.06, vol * 0.6, Wave::Sine, at);
            }
        }
        Event::LoopEnd(_) => {
            app.rewinding.set(true);
            tone(70.0, 1300.0, 1.3, 0.22, Wave::Sawtooth, HEAD);
            noise(1800.0, 1.3, 0.16, HEAD, Filter::Bandpass);
            js::vibrate(60);
        }
        Event::LoopStart => {
            app.rewinding.set(false);
            app.face_forward();
            app.controls.update_value(|c| c.wait = true);
            app.live.update_value(Live::clear_text);
            hud::pulse("flash", 500.0, 0.8);
            tone(440.0, 880.0, 0.18, 0.16, Wave::Triangle, HEAD);
        }
        Event::WaveClear => sound::chime(&[523.0, 659.0, 784.0, 1046.0], 110, 0.3, 0.2),
        Event::Failed => {
            app.rewinding.set(false);
            tone(300.0, 60.0, 0.9, 0.3, Wave::Sawtooth, HEAD);
            app.open_menu(Menu::OutOfLoops);
        }
        Event::Won => {
            sound::chime(&[523.0, 659.0, 784.0, 1046.0, 1318.0], 140, 0.5, 0.22);
            let won = move || app.open_menu(Menu::Won(game::with(|g| g.sim.loops_used.iter().sum())));
            set_timeout(won, Duration::from_millis(1200));
        }
        Event::LevelUp { level } => level_up(app, level),
        Event::Died { .. } => {
            tone(300.0, 50.0, 0.8, 0.35, Wave::Sawtooth, HEAD);
            js::vibrate(120);
            app.save_arena();
        }
        Event::Spawned => {
            app.face_forward();
            app.live.update_value(Live::clear_text);
            hud::pulse("flash", 400.0, 0.6);
            tone(440.0, 880.0, 0.18, 0.16, Wave::Triangle, HEAD);
        }
        Event::Frag { killer: 0, victim, xp } => {
            let prize = if app.arena() { format!("+{xp} EXP") } else { format!("+${xp}") };
            news(app, format!("{} down: {prize}", app.name(victim)), true);
        }
        Event::Frag { victim: 0, .. } => {}
        Event::Frag { killer, victim, .. } => {
            news(app, format!("{} took down {}", app.name(killer), app.name(victim)), false);
        }
        Event::Orb => tone(900.0, 1500.0, 0.07, 0.1, Wave::Triangle, HEAD),
        Event::RoundStart => {
            app.face_forward();
            app.live.update_value(Live::clear_text);
            app.hud.feed.update(Vec::clear);
            if app.lan.on.get_untracked() && !app.running.get_untracked() && app.menu.get_untracked() != Menu::Paused {
                // Somebody started a match, and everybody in it goes along.
                app.resume();
                if !app.touch.get_untracked() {
                    app.live.update_value(|l| l.banner("", "Click once so that the mouse stays in the game.", 6000.0));
                }
            }
            tone(440.0, 880.0, 0.18, 0.16, Wave::Triangle, HEAD);
        }
        Event::Beep { .. } => tone(1900.0, 1900.0, 0.07, 0.16 * vol, Wave::Square, at),
        Event::Planted { .. } => {
            sound::chime(&[988.0, 988.0, 1318.0], 130, 0.12, 0.2);
            app.live.update_value(|l| l.banner("The bomb is planted", "", 2200.0));
        }
        Event::Defused { .. } => tone(1318.0, 660.0, 0.3, 0.2, Wave::Triangle, HEAD),
        Event::Exploded { .. } => {
            noise(260.0, 1.0, 0.9 * vol.max(0.4), at, Filter::Lowpass);
            tone(110.0, 28.0, 0.9, 0.7 * vol.max(0.4), Wave::Sine, at);
            js::vibrate(200);
        }
        Event::RoundOver { won } => round_over(app, won),
        Event::MatchOver => app.open_menu(Menu::MatchOver(game::with(|g| g.raid.score))),
    }
}
