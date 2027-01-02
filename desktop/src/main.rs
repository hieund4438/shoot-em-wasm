//! The game as a desktop program, without a browser. It plays the arena, and the bomb mode alone or
//! over a local network. It can host the match itself, for other desktop players and for browsers alike.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controls;
mod hrtf;
mod hud;
mod map;
mod menu;
mod net;
mod play;
mod session;
mod settings;
mod sound;
mod ui;

use bevy::{
    camera::visibility::VisibilitySystems,
    input::InputSystems,
    input_focus::tab_navigation::TabNavigationPlugin,
    prelude::*,
    ui::UiSystems,
    window::{ExitSystems, MonitorSelection, WindowMode, WindowResolution},
};

use session::Session;
use settings::Settings;

/// What to do right after the start, from the command line.
#[derive(Default, PartialEq, Debug)]
struct Options {
    host: bool,
    join: Option<String>,
}

fn options(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options::default();
    while let Some(arg) = args.next() {
        match &*arg {
            "--host" => o.host = true,
            "--join" => o.join = Some(args.next().ok_or("--join needs an address, such as 192.168.1.5:8080.")?),
            _ => return Err(format!("Unknown option {arg}\n\nUsage: shoot-em [--host | --join <address>]")),
        }
    }
    Ok(o)
}

/// Tell about a fatal problem. On Windows there is no console to print it to.
fn complain(text: &str) {
    eprintln!("{text}");
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(owner: *mut std::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
        }
        const ERROR: u32 = 0x10;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (text, title) = (wide(text), wide("Shoot 'em WASM"));
        // SAFETY: both strings end with a zero and live until the call returns.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), ERROR) };
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        complain(&format!("The game has to close because of an error. Updating the graphics driver may help.\n\n{info}"));
    }));
    let options = match options(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            complain(&e);
            std::process::exit(2);
        }
    };
    let settings = Settings::load();
    let window = Window {
        title: "Shoot 'em WASM".into(),
        resolution: WindowResolution::new(1280, 720),
        mode: if settings.fullscreen { FULL } else { WindowMode::Windowed },
        ..default()
    };
    let mut session = Session::new();
    if options.host {
        session.host();
    } else if let Some(address) = options.join {
        session.join(&address);
    }
    game::app(window, false)
        .add_plugins(TabNavigationPlugin)
        .insert_resource(sound::Synth::start(settings.sound))
        .insert_resource(settings)
        .insert_resource(session)
        .init_resource::<play::Show>()
        .init_resource::<menu::Shown>()
        .add_systems(Startup, (ui::load, hud::setup).chain())
        .add_systems(PreUpdate, (session::receive, menu::enter, controls::keys, controls::play).chain().after(InputSystems))
        // The game itself moves on in `Update`.
        .add_systems(
            PostUpdate,
            (play::listen, session::send, controls::cursor, menu::show, menu::colour, hud::draw, ui::scale)
                .chain()
                .before(UiSystems::Prepare)
                // So that a new menu is visible at once.
                .before(VisibilitySystems::VisibilityPropagate),
        )
        // After the last window has closed, this is the last thing that runs.
        .add_systems(Last, session::keep.after(ExitSystems))
        .add_observer(menu::activate)
        .run();
}

const FULL: WindowMode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_options() {
        let read = |line: &str| options(line.split_whitespace().map(String::from));
        assert_eq!(read(""), Ok(Options::default()));
        assert_eq!(read("--host"), Ok(Options { host: true, join: None }));
        assert_eq!(read("--join a:1"), Ok(Options { host: false, join: Some("a:1".into()) }));
        assert!(read("--join").is_err() && read("--huh").is_err());
    }
}
