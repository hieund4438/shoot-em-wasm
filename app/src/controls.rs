//! Keyboard, mouse, touch and tilt input.

use std::collections::{HashMap, HashSet};

use game::Mode;
use leptos::prelude::*;
use sim::{Input, Swap, Vec2};
use web_sys::{Element, KeyboardEvent, PointerEvent};

use crate::{
    fullscreen, js,
    state::{App, use_app},
    tilt,
};

const MOUSE: f64 = 0.0022;
const SWIPE: f64 = 0.0062;
/// How far the stick moves, in pixels.
const REACH: f64 = 52.0;
/// Milliseconds between two changes of weapons with the wheel. One flick sends many events.
const FLICK: f64 = 140.0;

/// The finger on the left half of the screen.
#[derive(Clone, Copy, PartialEq)]
struct Stick {
    finger: i32,
    origin: (f64, f64),
    /// In pixels, at most [`REACH`] long.
    pull: (f64, f64),
}

#[derive(Default)]
pub struct Controls {
    pub yaw: f64,
    pub pitch: f64,
    /// Keys held over from the last loop do not start the next one: wait until they are let go.
    pub wait: bool,
    /// Whether tilt readings turn the view.
    pub tilt: bool,
    /// Whether a target is under the crosshair.
    pub aimed: bool,
    locked: bool,
    held: HashSet<String>,
    jump: bool,
    reload: bool,
    swap: Option<Swap>,
    /// When the wheel last changed weapons.
    flicked: f64,
    mouse_fire: bool,
    fire_button: bool,
    /// The on-screen button for planting and defusing.
    act_button: bool,
    /// Set by a press of it or of the key, however short.
    act: bool,
    stick: Option<Stick>,
    /// Last position of each finger that turns the view.
    drags: HashMap<i32, (f64, f64)>,
}

impl Controls {
    /// Let go of everything, when play stops.
    pub fn release(&mut self) {
        self.held.clear();
        self.mouse_fire = false;
        self.fire_button = false;
        self.act_button = false;
    }

    fn turn(&mut self, left: f64, up: f64) {
        self.yaw += left;
        self.pitch = (self.pitch + up).clamp(-1.5, 1.5);
    }

    fn drag(&mut self, finger: i32, to: (f64, f64), sens: f64) {
        if let Some(from) = self.drags.get_mut(&finger) {
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            *from = to;
            // Slow down over a target.
            let k = SWIPE * sens * if self.aimed { 0.55 } else { 1.0 };
            self.turn(-dx * k, -dy * k);
        }
    }

    /// Hand this frame's input to the game.
    pub fn send(&mut self, auto_fire: bool) {
        let axis = |plus: [&str; 2], minus: [&str; 2]| {
            let any = |keys: [&str; 2]| keys.iter().any(|k| self.held.contains(*k)) as u32 as f64;
            any(plus) - any(minus)
        };
        let (px, py) = self.stick.map_or((0.0, 0.0), |s| s.pull);
        let mut x = px / REACH + axis(["KeyD", "ArrowRight"], ["KeyA", "ArrowLeft"]);
        let mut y = -py / REACH + axis(["KeyW", "ArrowUp"], ["KeyS", "ArrowDown"]);
        let fire = self.fire_button || self.mouse_fire;
        if self.wait {
            self.wait = x != 0.0 || y != 0.0 || fire;
            (x, y) = (0.0, 0.0);
        }
        let input = Input {
            mv: Vec2::new(x as f32, y as f32),
            slow: self.held.contains("ShiftLeft") || self.held.contains("ShiftRight"),
            yaw: self.yaw as f32,
            pitch: self.pitch as f32,
            fire: fire && !self.wait,
            auto_fire,
            act: self.act_button || self.held.contains("KeyE"),
            ..Input::default()
        };
        let (jump, reload) = (std::mem::take(&mut self.jump), std::mem::take(&mut self.reload));
        let (act, swap) = (std::mem::take(&mut self.act), self.swap.take());
        game::with(|g| {
            g.input = input;
            g.jump |= jump;
            g.reload |= reload;
            g.act |= act;
            g.swap = swap.or(g.swap);
        });
    }
}

fn end_loop(app: App) {
    if app.mode.get_untracked() == Mode::Loop {
        game::with(|g| g.sim.end_loop_now());
    }
}

/// Listeners for the whole page, which stay for as long as it lives.
pub fn listen(app: App) {
    let (win, doc) = (window(), document());
    let c = app.controls;
    let running = move || app.running.get_untracked();
    window_event_listener(leptos::ev::keydown, move |e: KeyboardEvent| {
        if !running() {
            return;
        }
        let key = e.code();
        if key == "Escape" || key == "KeyP" {
            return app.pause();
        }
        if ["KeyW", "KeyA", "KeyS", "KeyD", "KeyR", "KeyQ", "KeyE", "Space"].contains(&&*key) || key.starts_with("Arrow") {
            e.prevent_default();
        }
        if e.repeat() {
            return;
        }
        if key == "KeyQ" {
            end_loop(app);
        }
        if let Some(n) = key.strip_prefix("Digit").and_then(|d| d.parse().ok()) {
            game::digit(n);
        }
        if key == "Enter" && app.mode.get_untracked() == Mode::Raid {
            game::ready();
        }
        c.update_value(|c| {
            c.wait = false;
            c.jump |= key == "Space";
            c.reload |= key == "KeyR";
            c.act |= key == "KeyE";
            if key == "KeyQ" {
                c.swap = Some(Swap::Last);
            }
            c.held.insert(key);
        });
    });
    window_event_listener(leptos::ev::keyup, move |e| {
        c.update_value(|c| {
            c.held.remove(&e.code());
        });
    });
    window_event_listener(leptos::ev::mouseup, move |_| c.update_value(|c| c.mouse_fire = false));
    window_event_listener(leptos::ev::contextmenu, |e| e.prevent_default());
    window_event_listener(leptos::ev::mousemove, move |e| {
        // Without pointer lock (some embedded views refuse it) plain movement still turns the view.
        if running() && !app.touch.get_untracked() {
            let k = MOUSE * app.sens.get_untracked();
            let (dx, dy) = (js::num(&e, "movementX").unwrap_or(0.0), js::num(&e, "movementY").unwrap_or(0.0));
            c.update_value(|c| c.turn(-dx * k, -dy * k));
        }
    });
    window_event_listener(leptos::ev::wheel, move |e| {
        if !running() || e.delta_y() == 0.0 {
            return;
        }
        let swap = if e.delta_y() > 0.0 { Swap::Next } else { Swap::Back };
        c.update_value(|c| {
            if js::now() - c.flicked > FLICK {
                (c.swap, c.flicked) = (Some(swap), js::now());
            }
        });
    });
    js::listen(&win, "blur", move |_| {
        c.update_value(|c| {
            c.held.clear();
            c.mouse_fire = false;
        });
        // On phones entering fullscreen can blur the window; there visibilitychange does the pausing.
        if !app.touch.get_untracked() {
            app.pause();
        }
    });
    js::listen(&win, "deviceorientation", move |e| {
        if !c.with_value(|c| c.tilt) {
            return;
        }
        if let Some((left, up)) = tilt::read(&e).filter(|_| running()) {
            let k = app.tilt_sens.get_untracked();
            c.update_value(|c| c.turn(left * k, up * k));
        }
    });
    js::listen(&doc, "visibilitychange", move |_| {
        if document().hidden() {
            app.pause();
        }
    });
    js::listen(&doc, "pointerlockchange", move |_| {
        let now = document().pointer_lock_element().is_some();
        let was = c.try_update_value(|c| std::mem::replace(&mut c.locked, now));
        if was == Some(true) && !now {
            app.pause();
        }
    });
    for name in ["fullscreenchange", "webkitfullscreenchange"] {
        js::listen(&doc, name, move |_| app.is_full.set(fullscreen::active()));
    }
}

fn place(e: &PointerEvent) -> (f64, f64) {
    (js::num(e, "clientX").unwrap_or(0.0), js::num(e, "clientY").unwrap_or(0.0))
}

fn capture(e: &PointerEvent) {
    let target: Element = event_target(e);
    let _ = target.set_pointer_capture(e.pointer_id());
}

/// The surface over the game that takes clicks and swipes, and the on-screen buttons.
#[component]
pub fn TouchControls() -> impl IntoView {
    let app = use_app();
    let c = app.controls;
    // The stick as drawn; the one in `controls` is what the game reads.
    let stick = RwSignal::new(None::<Stick>);
    let set_stick = move |s| {
        c.update_value(|c| c.stick = s);
        stick.set(s);
    };
    let down = move |e: PointerEvent| {
        if !app.running.get_untracked() {
            return;
        }
        c.update_value(|c| c.wait = false);
        if e.pointer_type() == "mouse" {
            app.lock_pointer();
            if e.button() == 0 {
                c.update_value(|c| c.mouse_fire = true);
            }
            return;
        }
        app.touch.set(true);
        capture(&e);
        let (at, finger) = (place(&e), e.pointer_id());
        let width = window().inner_width().ok().and_then(|w| w.as_f64()).unwrap_or(0.0);
        if at.0 < width * 0.45 && stick.get_untracked().is_none() {
            set_stick(Some(Stick { finger, origin: at, pull: (0.0, 0.0) }));
        } else {
            c.update_value(|c| {
                c.drags.insert(finger, at);
            });
        }
    };
    let drag = move |e: PointerEvent| {
        let sens = app.sens.get_untracked();
        c.update_value(|c| c.drag(e.pointer_id(), place(&e), sens));
    };
    let slide = move |e: PointerEvent| match stick.get_untracked().filter(|s| s.finger == e.pointer_id()) {
        Some(s) => {
            let at = place(&e);
            let (x, y) = (at.0 - s.origin.0, at.1 - s.origin.1);
            let k = REACH / x.hypot(y).max(REACH);
            set_stick(Some(Stick { pull: (x * k, y * k), ..s }));
        }
        None => drag(e),
    };
    let lift = move |e: PointerEvent| {
        if e.pointer_type() == "mouse" {
            return c.update_value(|c| c.mouse_fire = false);
        }
        c.update_value(|c| {
            c.drags.remove(&e.pointer_id());
        });
        if stick.get_untracked().is_some_and(|s| s.finger == e.pointer_id()) {
            set_stick(None);
        }
    };
    let button = move |id: &'static str, label: &'static str, class: &'static str, press: fn(App, bool), icon: AnyView| {
        let on = RwSignal::new(false);
        let up = move |e: PointerEvent| {
            c.update_value(|c| {
                c.drags.remove(&e.pointer_id());
            });
            on.set(false);
            press(app, false);
        };
        view! {
            <button id=id class=class class:on=on aria-label=label
                on:pointerdown=move |e| {
                    e.prevent_default();
                    capture(&e);
                    on.set(true);
                    // Buttons also turn the view when dragged.
                    c.update_value(|c| {
                        c.wait = false;
                        c.drags.insert(e.pointer_id(), place(&e));
                    });
                    press(app, true);
                }
                on:pointermove=drag on:pointerup=up on:pointercancel=up
            ><svg viewBox="0 0 24 24">{icon}</svg></button>
        }
    };
    view! {
        <div id="pad" on:pointerdown=down on:pointermove=slide on:pointerup=lift on:pointercancel=lift></div>
        <div id="touch" class:off=move || !app.touch.get() || !app.running.get()>
            <div id="stick" style=move || stick.get().map(|s| format!("left:{}px;top:{}px;bottom:auto", s.origin.0, s.origin.1))>
                <i style=move || stick.get().map(|s| format!("transform:translate({}px,{}px)", s.pull.0, s.pull.1))></i>
            </div>
            {button("fire", "Fire", "", |app, on| app.controls.update_value(|c| c.fire_button = on),
                view! { <circle cx="12" cy="12" r="7"/><path d="M12 2v5M12 17v5M2 12h5M17 12h5"/> }.into_any())}
            {button("jump", "Jump", "", |app, on| app.controls.update_value(|c| c.jump |= on),
                view! { <path d="M5 14l7-8 7 8M12 6v14"/> }.into_any())}
            {button("load", "Reload", "", |app, on| app.controls.update_value(|c| c.reload |= on),
                view! { <path d="M8 21V9l4-6 4 6v12zM8 16h8"/> }.into_any())}
            {button("swap", "Change weapon", "arn rd", |app, on| if on { app.controls.update_value(|c| c.swap = Some(Swap::Next)) },
                view! { <path d="M4 8h14l-4-4M20 16H6l4 4"/> }.into_any())}
            {button("use", "Plant, defuse or pick up", "rd", |app, on| app.controls.update_value(|c| {
                c.act_button = on;
                c.act |= on;
            }),
                view! { <rect x="4" y="9" width="16" height="10" rx="1"/><path d="M9 9V6h6v3M8 14h3M15 13v2"/> }.into_any())}
            {button("skip", "Rewind now", "loop", |app, on| if on { end_loop(app) },
                view! { <path d="M12 6l-8 6 8 6zM21 6l-8 6 8 6z"/> }.into_any())}
        </div>
    }
}
