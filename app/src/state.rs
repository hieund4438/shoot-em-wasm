//! Everything the components share, and what the buttons do.

use std::time::Duration;

use game::Mode;
use leptos::{html, prelude::*};
use sim::{
    Phase,
    lan::ToServer,
    raid::{ROUNDS, USUAL_ROUNDS},
};

use crate::{
    controls::Controls,
    fullscreen, hud, js, lan, play::Live, sound,
    store::{self, Saved},
    tilt,
};

/// Why the menu is open.
#[derive(Clone, PartialEq)]
pub enum Menu {
    Start,
    Paused,
    OutOfLoops,
    /// With the number of loops used.
    Won(usize),
    /// The bomb mode's final score, the player's team first.
    MatchOver([u32; 2]),
}

/// Handles to the shared state; cheap to copy into every closure.
#[derive(Clone, Copy)]
pub struct App {
    // Preferences.
    pub touch: RwSignal<bool>,
    pub sens: RwSignal<f64>,
    pub sound: RwSignal<bool>,
    pub auto_fire: RwSignal<bool>,
    /// Go fullscreen whenever play starts.
    pub full: RwSignal<bool>,
    pub tilt: RwSignal<bool>,
    pub tilt_sens: RwSignal<f64>,
    /// Length of a bomb-mode match played alone.
    pub rounds: RwSignal<u32>,
    // Progress.
    pub unlocked: RwSignal<usize>,
    pub best: RwSignal<Option<usize>>,
    pub saved: RwSignal<Option<Saved>>,
    // What is on screen.
    pub mode: RwSignal<Mode>,
    pub running: RwSignal<bool>,
    pub rewinding: RwSignal<bool>,
    pub is_full: RwSignal<bool>,
    pub menu: RwSignal<Menu>,
    pub note: RwSignal<&'static str>,
    pub hud: hud::Hud,
    /// What the fighters are called, the player first.
    pub names: RwSignal<Vec<String>>,
    pub lan: lan::Lan,
    /// Render resolution relative to the screen's.
    pub scale: RwSignal<f64>,
    pub map: NodeRef<html::Canvas>,
    /// Changes every frame, so nothing is drawn from these.
    pub controls: StoredValue<Controls, LocalStorage>,
    pub live: StoredValue<Live, LocalStorage>,
}

impl App {
    pub fn new() -> Self {
        let touch = window().match_media("(pointer: coarse)").ok().flatten().is_some_and(|m| m.matches());
        let live = Live::new(touch);
        Self {
            touch: RwSignal::new(touch),
            sens: RwSignal::new(store::get("sens", 1.0)),
            sound: RwSignal::new(store::get("sound", true)),
            auto_fire: RwSignal::new(store::get("auto", touch)),
            full: RwSignal::new(store::get("full", touch)),
            tilt: RwSignal::new(store::get("tilt", false)),
            tilt_sens: RwSignal::new(store::get("tiltSens", 1.5)),
            rounds: RwSignal::new(store::get("rounds", USUAL_ROUNDS).clamp(*ROUNDS.start(), *ROUNDS.end())),
            unlocked: RwSignal::new(store::get("unlocked", 0)),
            best: RwSignal::new(store::get("best", None)),
            saved: RwSignal::new(store::get("arena", None)),
            mode: RwSignal::new(Mode::Arena),
            running: RwSignal::new(false),
            rewinding: RwSignal::new(false),
            is_full: RwSignal::new(false),
            menu: RwSignal::new(Menu::Start),
            note: RwSignal::new(""),
            hud: hud::Hud::new(),
            names: RwSignal::new(lan::default_names()),
            lan: lan::Lan::new(),
            scale: RwSignal::new(live.scale()),
            map: NodeRef::new(),
            controls: StoredValue::new_local(Controls::default()),
            live: StoredValue::new_local(live),
        }
    }

    pub fn arena(&self) -> bool {
        self.mode.get_untracked() == Mode::Arena
    }

    /// What fighter `i` is called.
    pub fn name(&self, i: usize) -> String {
        self.names.with_untracked(|n| n[i].clone())
    }

    // ---- starting and stopping ----

    pub fn open_menu(&self, menu: Menu) {
        self.running.set(false);
        game::with(|g| g.paused = true);
        document().exit_pointer_lock();
        self.controls.update_value(Controls::release);
        if let Menu::Won(used) = menu {
            let whole = self.live.with_value(|l| l.first_wave == 0);
            if whole && self.best.get_untracked().is_none_or(|b| used < b) {
                self.best.set(Some(used));
                store::set("best", used);
            }
        }
        self.save_arena();
        self.menu.set(menu);
    }

    pub fn pause(&self) {
        if self.running.get_untracked() {
            self.open_menu(Menu::Paused);
        }
    }

    /// Start or go on playing. Call from a tap or click: sound, fullscreen and sensors need one.
    pub fn resume(&self) {
        let (app, touch) = (*self, self.touch.get_untracked());
        sound::enable(self.sound.get_untracked());
        let looping = self.mode.get_untracked() == Mode::Loop;
        self.controls.update_value(|c| c.wait = looping);
        self.rewinding.set(looping && game::with(|g| g.sim.phase == Phase::Rewind));
        self.note.set("");
        self.running.set(true);
        game::with(|g| g.paused = false);
        if self.full.get_untracked() {
            let entering = fullscreen::enter(touch);
            leptos::task::spawn_local(async move {
                entering.await;
            });
        }
        if self.tilt.get_untracked() && touch {
            app.start_tilt();
        }
        self.lock_pointer();
    }

    /// The button at the top of the menu.
    pub fn go(&self) {
        match self.menu.get_untracked() {
            // Play goes on when the server says so.
            Menu::MatchOver(_) if self.lan.on.get_untracked() => return self.lan.send(&ToServer::Start),
            // The arena waits behind this menu, and nobody can be in two games.
            Menu::Start => lan::leave(*self),
            Menu::OutOfLoops => game::retry_wave(),
            Menu::Won(_) => self.begin_loop(0),
            Menu::MatchOver(_) => self.begin_raid(game::with(|g| g.raid.map)),
            Menu::Paused => {}
        }
        self.resume();
    }

    pub fn begin_loop(&self, wave: usize) {
        lan::leave(*self);
        self.live.update_value(|l| l.first_wave = wave);
        game::start_wave(wave);
        self.enter_mode(Mode::Loop);
    }

    pub fn begin_arena(&self) {
        lan::leave(*self);
        self.show_arena();
    }

    /// Put the arena on the screen, with the player's saved level.
    pub fn show_arena(&self) {
        let Saved { level, xp } = self.saved.get_untracked().unwrap_or_default();
        game::start_arena(level, xp, (js_sys::Math::random() * 1e9) as u32);
        self.enter_mode(Mode::Arena);
        self.face_forward();
    }

    pub fn begin_raid(&self, map: usize) {
        lan::leave(*self);
        game::start_raid(map, self.rounds.get_untracked(), (js_sys::Math::random() * 1e9) as u32);
        self.enter_mode(Mode::Raid);
        self.face_forward();
    }

    pub fn enter_mode(&self, mode: Mode) {
        if game::with(|g| g.lan.is_none()) {
            self.lan.on.set(false);
            self.names.set(lan::default_names());
        }
        self.mode.set(mode);
        self.rewinding.set(false);
        self.hud.feed.update(Vec::clear);
        self.live.update_value(Live::clear_text);
    }

    pub fn forget_arena(&self) {
        self.saved.set(None);
        store::set("arena", None::<Saved>);
    }

    pub fn save_arena(&self) {
        if self.arena() {
            let now = game::with(|g| Saved { level: g.io.who[0].level, xp: g.io.who[0].xp });
            self.saved.set(Some(now));
            store::set("arena", now);
        }
    }

    /// Look the way the player was just placed.
    pub fn face_forward(&self) {
        let yaw = game::with(|g| match g.mode {
            Mode::Loop => g.sim.player.yaw,
            Mode::Arena => g.io.who[0].yaw,
            // Newer news from a LAN server may already have overwritten the unit.
            Mode::Raid => g.input.yaw,
        });
        self.controls.update_value(|c| {
            c.yaw = yaw as f64;
            c.pitch = 0.0;
        });
    }

    pub fn lock_pointer(&self) {
        if self.touch.get_untracked() || document().pointer_lock_element().is_some() {
            return;
        }
        if let Some(pad) = document().get_element_by_id("pad") {
            js::ignore(js::call(&pad, "requestPointerLock", &[]));
        }
    }

    // ---- preferences ----

    pub fn tell(&self, note: &'static str) {
        self.pause();
        self.note.set(note);
    }

    pub fn toggle_sound(&self) {
        self.sound.update(|s| *s = !*s);
        store::set("sound", self.sound.get_untracked());
        sound::enable(self.sound.get_untracked());
    }

    pub fn toggle_auto_fire(&self) {
        self.auto_fire.update(|a| *a = !*a);
        store::set("auto", self.auto_fire.get_untracked());
    }

    pub fn toggle_fullscreen(&self) {
        let app = *self;
        if fullscreen::active() {
            fullscreen::leave();
            app.full.set(false);
            store::set("full", false);
            return;
        }
        let entering = fullscreen::enter(app.touch.get_untracked());
        leptos::task::spawn_local(async move {
            let entered = entering.await;
            app.full.set(entered);
            store::set("full", entered);
            if !entered {
                app.tell("Fullscreen is not allowed here. Open the link in Chrome or another browser on your phone.");
            }
        });
    }

    pub fn toggle_tilt(&self) {
        let on = !self.tilt.get_untracked();
        self.tilt.set(on);
        store::set("tilt", on);
        self.tell("");
        if on {
            self.start_tilt();
        } else {
            self.controls.update_value(|c| c.tilt = false);
        }
    }

    fn start_tilt(&self) {
        let app = *self;
        if app.controls.with_value(|c| c.tilt) {
            return;
        }
        app.controls.update_value(|c| c.tilt = true);
        let give_up = move || {
            if app.controls.with_value(|c| c.tilt) && !tilt::seen() {
                app.controls.update_value(|c| c.tilt = false);
                app.tilt.set(false);
                store::set("tilt", false);
                app.tell("No tilt sensor data. The Claude app does not let pages use motion sensors, so open the link in Chrome on your phone and allow access when asked.");
            }
        };
        leptos::task::spawn_local(async move {
            if tilt::allowed().await {
                set_timeout(give_up, Duration::from_millis(2500));
            } else {
                give_up();
            }
        });
    }
}

pub fn use_app() -> App {
    expect_context()
}
