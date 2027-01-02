//! The menu shown before the game, when paused and at the end of a run.

use game::status;
use leptos::prelude::*;
use sim::{MAX_LOOPS, Sim, raid::{MAPS, ROUNDS}};

use crate::{
    lan::LanPanel,
    state::{Menu, use_app},
    store::{self, Saved},
};

#[component]
pub fn MenuView() -> impl IntoView {
    let app = use_app();
    let arena = move || app.mode.get() == game::Mode::Arena;
    // The wave only changes while playing, when the menu is closed.
    let wave = move || {
        app.running.track();
        game::with(|g| g.sim.wave)
    };
    let title = move || match app.menu.get() {
        Menu::Start => "Shoot 'em WASM",
        Menu::Paused if app.lan.on.get() => "Match menu",
        Menu::Paused => "Paused",
        Menu::OutOfLoops => "Out of loops",
        Menu::Won(_) => "Out of the time loop",
        Menu::MatchOver(score) => status::match_end(score),
    };
    let lead = move || match app.menu.get() {
        Menu::Start if app.lan.here => "5v5 bomb mode over your local network. Everybody who opens this page can join.".into(),
        Menu::Start => "Twelve fighters, and everyone is an enemy. Take them down and collect EXP to climb 25 levels, from a Glock to a minigun.".into(),
        Menu::Paused if arena() => {
            app.running.track();
            let (level, kills) = game::with(|g| (g.io.who[0].level, g.io.who[0].kills));
            format!("You are level {level} with {kills} kills. Your level and EXP are saved on this device.")
        }
        Menu::Paused if app.lan.on.get() => "The match goes on while this menu is open.".into(),
        Menu::Paused => "The clock is stopped.".into(),
        Menu::OutOfLoops => format!(
            "Wave {} still has enemies after {MAX_LOOPS} loops. Split the work: let each recording take one corner.",
            wave() + 1
        ),
        Menu::MatchOver([us, them]) => {
            app.running.track();
            let (kills, deaths) = game::with(|g| (g.raid.units[0].kills, g.raid.units[0].deaths));
            format!("Final score {us} to {them}. You took down {kills} and went down {deaths} times.")
        }
        Menu::Won(used) => {
            let best = app.best.get().map(|b| format!(" Best run from wave 1 to 6: {b} loops."));
            format!("You cleared the final wave in {used} loops.{}", best.unwrap_or_default())
        }
    };
    let go = move || match app.menu.get() {
        Menu::Start => match app.saved.get() {
            Some(s) => format!("Continue at level {}", s.level),
            None => "Enter the arena".into(),
        },
        Menu::Paused if app.lan.on.get() => "Back to the match".into(),
        Menu::Paused => "Resume".into(),
        Menu::OutOfLoops => "Retry this wave".into(),
        Menu::Won(_) => "Play again from wave 1".into(),
        Menu::MatchOver(_) => "Play another match".into(),
    };
    let nothing_to_forget = move || arena() && app.saved.get().is_none_or(|s| s == Saved::default());
    let fresh = move |_| {
        if app.arena() {
            app.forget_arena();
        }
        app.begin_arena();
        app.resume();
    };
    let map_button = move |map: usize| {
        let play = move |_| {
            app.begin_raid(map);
            app.resume();
        };
        view! { <button id=format!("map{map}") on:click=play>"Play on " {MAPS[map].name}</button> }
    };
    let wave_button = move |i: usize| {
        let locked = move || app.unlocked.get() < i;
        let current = move || (app.mode.get() == game::Mode::Loop && wave() == i).to_string();
        let play = move |_| {
            app.begin_loop(i);
            app.resume();
        };
        view! { <button disabled=locked aria-pressed=current on:click=play>"Wave " {i + 1}</button> }
    };
    let rounds = move |n| {
        app.rounds.set(n);
        store::set("rounds", n);
    };
    let slider = move |id: &'static str, key: &'static str, value: RwSignal<f64>, min: &'static str, max: &'static str| {
        view! {
            <input type="range" id=id min=min max=max step="0.1" prop:value=move || value.get().to_string()
                on:input=move |e| {
                    if let Ok(v) = event_target_value(&e).parse() {
                        value.set(v);
                        store::set(key, v);
                    }
                }/>
        }
    };
    let keys = move || {
        let touch: &[_] = &[
            ("Left side", "drag to move, a little to walk quietly"),
            ("Right side", "drag to aim"),
            ("Arrows button", "change weapons"),
            ("Bomb button", "bomb mode only: hold to plant or defuse, tap to pick up a gun"),
            ("Rewind button", "time loop only: end the loop early"),
        ];
        let desk: &[_] = &[
            ("WASD", "move"),
            ("Shift", "hold to walk quietly"),
            ("Mouse", "aim and shoot"),
            ("Space", "jump"),
            ("R", "reload"),
            ("1 to 3, wheel, Q", "change weapons"),
            ("E", "bomb mode only: hold to plant or defuse, press to pick up a gun"),
            ("1 to 9", "bomb mode only: buy before a round"),
            ("Q", "time loop only: rewind early"),
            ("Esc", "pause"),
        ];
        let keys = if app.touch.get() { touch } else { desk };
        keys.iter().map(|&(key, what)| view! { <dt>{key}</dt><dd>{what}</dd> }).collect_view()
    };
    let note = NodeRef::<leptos::html::P>::new();
    Effect::new(move |_| {
        if let Some(e) = note.get().filter(|_| !app.note.get().is_empty()) {
            e.scroll_into_view();
        }
    });
    view! {
        <div id="menu" class:off=move || app.running.get()>
            <div id="card">
                <h1 id="title">{title}</h1>
                <p id="lead">{lead}</p>
                {app.lan.here.then(|| view! {
                    <LanPanel/>
                    <h2 class:off=move || app.menu.get() != Menu::Start>"Or play alone"</h2>
                })}
                <button class="go" id="go" on:click=move |_| app.go()>{go}</button>
                <div class="row" class:off=nothing_to_forget>
                    <button id="fresh" on:click=fresh>
                        {move || if arena() { "Restart from level 1" } else { "Go to the 25-level arena" }}
                    </button>
                </div>
                <dl id="keys">{keys}</dl>
                <label>"Sensitivity " {slider("sens", "sens", app.sens, "0.3", "2.5")}</label>
                <label class:off=move || !app.touch.get() || !app.tilt.get()>
                    "Tilt sensitivity " {slider("tiltSens", "tiltSens", app.tilt_sens, "0.4", "4")}
                </label>
                <div class="row">
                    <button id="snd" aria-pressed=move || app.sound.get().to_string() on:click=move |_| app.toggle_sound()>"Sound"</button>
                    <button id="auto" aria-pressed=move || app.auto_fire.get().to_string() on:click=move |_| app.toggle_auto_fire()>"Auto-fire on target"</button>
                    <button id="full" aria-pressed=move || app.is_full.get().to_string() on:click=move |_| app.toggle_fullscreen()>"Fullscreen"</button>
                    <button id="tilt" class:off=move || !app.touch.get() aria-pressed=move || app.tilt.get().to_string() on:click=move |_| app.toggle_tilt()>"Tilt to aim"</button>
                    // Only claude.ai gives this element a look and a meaning.
                    <claude-share></claude-share>
                </div>
                <p id="note" role="status" node_ref=note class:off=move || app.note.get().is_empty()>{move || app.note.get()}</p>
                <div id="modes">
                    <h2>"5v5 bomb mode"</h2>
                    <p>"You and four bots against five others. Buy guns before each round, then plant the bomb or stop it."</p>
                    <ul>{MAPS.map(|m| view! { <li><b>{m.name}</b> ": " {m.about}</li> }).collect_view()}</ul>
                    <RoundsRow id="rounds" now=app.rounds change=rounds/>
                    <div class="row">{(0..MAPS.len()).map(map_button).collect_view()}</div>
                    <h2>"20-second time loop"</h2>
                    <p>"When the 20 seconds run out, time rewinds and recordings of your own runs fight alongside you."</p>
                    <div class="row" id="waves">{(0..Sim::wave_count()).map(wave_button).collect_view()}</div>
                </div>
            </div>
        </div>
    }
}

/// Chooses how many rounds a match has.
#[component]
pub fn RoundsRow(
    id: &'static str,
    #[prop(into)] now: Signal<u32>,
    #[prop(into, default = false.into())] closed: Signal<bool>,
    change: impl Fn(u32) + Copy + Send + 'static,
) -> impl IntoView {
    let step = move |name: &'static str, label: &'static str, by: i32| {
        let new = move || now.get().saturating_add_signed(by);
        view! {
            <button id=format!("{id}{name}") aria-label=format!("{name} rounds") disabled=move || closed.get() || !ROUNDS.contains(&new())
                on:click=move |_| change(new())>{label}</button>
        }
    };
    view! {
        <div class="row" id=id>
            <b>"Match"</b>
            {step("Fewer", "–", -1)}
            {step("More", "+", 1)}
            <span role="status">{move || status::rounds(now.get())}</span>
        </div>
    }
}
