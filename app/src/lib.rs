//! The page around the game, in Leptos: menu, HUD, controls and sound. `web/index.html` shows a
//! progress bar while this module downloads and then calls [`run`].

mod controls;
mod fullscreen;
mod hud;
mod js;
mod lan;
mod menu;
mod play;
mod sound;
mod state;
mod store;
mod tilt;

use leptos::prelude::*;
use wasm_bindgen::prelude::wasm_bindgen;

use state::App;

#[component]
fn Page(app: App) -> impl IntoView {
    provide_context(app);
    let resolution = move || {
        let k = app.scale.get();
        format!("width:{0}%;height:{0}%;transform:scale({1})", k * 100.0, 1.0 / k)
    };
    view! {
        <div id="page"
            class:arena=move || app.mode.get() == game::Mode::Arena
            class:looping=move || app.mode.get() == game::Mode::Loop
            class:raid=move || app.mode.get() == game::Mode::Raid
            class:touch=move || app.touch.get()
            class:rewind=move || app.rewinding.get()
        >
            <div id="stage"><div id="scale" style=resolution><canvas id="game"></canvas></div></div>
            <controls::TouchControls/>
            <hud::HudView/>
            <menu::MenuView/>
        </div>
    }
}

/// Put the page into the body and start the game behind the menu.
#[wasm_bindgen]
pub fn run() {
    mount_to_body(|| {
        let app = App::new();
        controls::listen(app);
        tilt::prepare();
        app.show_arena();
        // The engine looks for the canvas, so it starts once the page is in place.
        request_animation_frame(move || {
            game::start(app.touch.get_untracked());
            play::start(app);
            lan::connect(app);
        });
        view! { <Page app=app/> }
    });
}
