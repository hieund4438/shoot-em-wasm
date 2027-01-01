//! Keyboard and mouse.

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow, WindowMode},
};
use sim::{Swap, Vec2, raid::SHOP, wrap};

use crate::{
    FULL,
    session::{Screen, Session},
    settings::Settings,
};

/// Radians per count of the mouse.
const MOUSE: f32 = 0.0022;
const DIGITS: [KeyCode; SHOP.len()] = [
    KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6,
    KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
];

/// Keys that work on every screen, and the window losing its focus.
pub fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut session: ResMut<Session>,
    mut settings: ResMut<Settings>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut focused: Local<bool>,
) {
    if keys.just_pressed(KeyCode::F11) {
        full_screen(&mut window, &mut settings);
    }
    let was_focused = std::mem::replace(&mut *focused, window.focused);
    if was_focused && !window.focused {
        session.pause();
    } else if keys.just_pressed(KeyCode::Escape) {
        match session.screen {
            Screen::Playing => session.pause(),
            Screen::Paused => session.resume(),
            _ => {}
        }
    }
}

pub fn full_screen(window: &mut Window, settings: &mut Settings) {
    settings.fullscreen = window.mode == WindowMode::Windowed;
    window.mode = if settings.fullscreen { FULL } else { WindowMode::Windowed };
    settings.save();
}

/// Hand this frame's input to the game.
pub fn play(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    wheel: Res<AccumulatedMouseScroll>,
    session: Res<Session>,
    settings: Res<Settings>,
) {
    if session.screen != Screen::Playing {
        return;
    }
    let axis = |plus: [KeyCode; 2], minus: [KeyCode; 2]| {
        keys.any_pressed(plus) as i32 as f32 - keys.any_pressed(minus) as i32 as f32
    };
    let mv = Vec2::new(
        axis([KeyCode::KeyD, KeyCode::ArrowRight], [KeyCode::KeyA, KeyCode::ArrowLeft]),
        axis([KeyCode::KeyW, KeyCode::ArrowUp], [KeyCode::KeyS, KeyCode::ArrowDown]),
    );
    let turn = motion.delta * MOUSE * settings.sens as f32 / 100.0;
    game::with(|g| {
        // The game also turns these itself when it puts the player somewhere.
        g.input.yaw = wrap(g.input.yaw - turn.x);
        g.input.pitch = (g.input.pitch - turn.y).clamp(-1.5, 1.5);
        g.input.mv = mv;
        g.input.slow = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        g.input.fire = buttons.pressed(MouseButton::Left);
        g.input.act = keys.pressed(KeyCode::KeyE);
        g.jump |= keys.just_pressed(KeyCode::Space);
        g.act |= keys.just_pressed(KeyCode::KeyE);
        g.reload |= keys.just_pressed(KeyCode::KeyR);
        if keys.just_pressed(KeyCode::KeyQ) {
            g.swap = Some(Swap::Last);
        } else if wheel.delta.y != 0.0 {
            g.swap = Some(if wheel.delta.y < 0.0 { Swap::Next } else { Swap::Back });
        }
    });
    for (n, key) in (1..).zip(DIGITS) {
        if keys.just_pressed(key) {
            game::digit(n);
        }
    }
    if keys.just_pressed(KeyCode::Enter) {
        game::ready();
    }
}

/// The mouse belongs to the game while playing. A match that somebody else starts must not take it
/// away from another window.
pub fn cursor(session: Res<Session>, window: Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>) {
    let (window, mut cursor) = window.into_inner();
    let playing = session.screen == Screen::Playing && window.focused;
    if cursor.visible == playing {
        cursor.visible = !playing;
        cursor.grab_mode = if playing { CursorGrabMode::Locked } else { CursorGrabMode::None };
    }
}
