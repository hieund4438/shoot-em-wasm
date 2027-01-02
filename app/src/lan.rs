//! Playing with others over the local network. Only a page that a LAN server handed out has this.

use std::time::Duration;

use game::Mode;
use leptos::prelude::*;
use sim::{
    Input, io,
    lan::{Lobby, NAME, ToPage, ToServer, pack, unpack},
    raid::{MAPS, TEAM, UNITS, renumber},
};
use web_sys::{BinaryType, WebSocket};

use crate::{
    js,
    menu::RoundsRow,
    state::{App, Menu, use_app},
    store,
};

#[derive(Clone, Copy)]
pub struct Lan {
    /// Whether a LAN server handed out this page.
    pub here: bool,
    /// `None` while there is no connection.
    pub lobby: RwSignal<Option<Lobby>>,
    /// The team to be in, which also survives a lost connection.
    pub side: RwSignal<Option<usize>>,
    /// Whether the match on the server is the one on the screen.
    pub on: RwSignal<bool>,
    name: RwSignal<String>,
    socket: StoredValue<Option<WebSocket>, LocalStorage>,
}

impl Lan {
    pub fn new() -> Self {
        Self {
            here: document().query_selector("meta[name=lan]").ok().flatten().is_some(),
            lobby: RwSignal::new(None),
            side: RwSignal::new(None),
            on: RwSignal::new(false),
            name: RwSignal::new(store::get("name", String::new())),
            socket: StoredValue::new_local(None),
        }
    }

    pub fn send(&self, message: &ToServer) {
        self.socket.with_value(|s| {
            if let Some(s) = s.as_ref().filter(|s| s.ready_state() == WebSocket::OPEN) {
                let _ = s.send_with_u8_array(&pack(message));
            }
        });
    }

    /// Send what the player does now, and what they asked for since the last frame.
    pub fn send_frame(&self, running: bool) {
        let frame = game::with(|g| {
            let lan = g.lan.as_mut()?;
            let out = std::mem::take(&mut lan.out);
            let mut input = g.take_input();
            if !running {
                // Stand still while the menu is open.
                input = Input { yaw: input.yaw, pitch: input.pitch, ..Input::default() };
            }
            Some((input, out))
        });
        if let Some((input, out)) = frame {
            self.send(&ToServer::Act(input));
            out.iter().for_each(|m| self.send(m));
        }
    }

    fn join(&self, side: usize) {
        self.side.set(Some(side));
        self.send(&ToServer::Join(side));
    }
}

/// Connect, and again whenever the connection is lost.
pub fn connect(app: App) {
    let lan = app.lan;
    if !lan.here {
        return;
    }
    let host = window().location().host().unwrap_or_default();
    let Ok(socket) = WebSocket::new(&format!("ws://{host}/lan")) else { return };
    socket.set_binary_type(BinaryType::Arraybuffer);
    js::listen(&socket, "open", move |_| {
        let name = lan.name.get_untracked();
        if !name.is_empty() {
            lan.send(&ToServer::Name(name));
        }
        if let Some(side) = lan.side.get_untracked() {
            lan.send(&ToServer::Join(side));
        }
    });
    js::listen(&socket, "message", move |e| {
        let data = js::get(&e, "data");
        match unpack(&js_sys::Uint8Array::new(&data).to_vec()) {
            Some(ToPage::Lobby(lobby)) => {
                lan.lobby.set(Some(lobby));
                name_everybody(app);
            }
            // Some may still come in after leaving.
            Some(ToPage::Snapshot(s)) if lan.side.get_untracked().is_some() => {
                if game::show_lan(*s) {
                    lan.on.set(true);
                    app.enter_mode(Mode::Raid);
                    name_everybody(app);
                }
            }
            _ => {}
        }
    });
    js::listen(&socket, "close", move |_| {
        lan.lobby.set(None);
        if lan.on.get_untracked() {
            // Back to the start, but ready to go on once the server answers again.
            app.open_menu(Menu::Start);
            app.show_arena();
        }
        set_timeout(move || connect(app), Duration::from_secs(2));
    });
    lan.socket.set_value(Some(socket));
}

/// Hand the place back, and leave the match if there is one on the screen.
pub fn leave(app: App) {
    if app.lan.side.get_untracked().is_none() {
        return;
    }
    app.lan.side.set(None);
    app.lan.send(&ToServer::Leave);
    if app.lan.on.get_untracked() {
        app.show_arena();
        app.menu.set(Menu::Start);
    }
}

/// Put names to the numbers used on the screen.
fn name_everybody(app: App) {
    let mut names = default_names();
    if app.lan.on.get_untracked() {
        app.lan.lobby.with_untracked(|l| {
            if let Some(Lobby { places, you: Some(me), .. }) = l {
                for (i, place) in places.iter().enumerate() {
                    names[renumber(*me, i)] = place.clone().unwrap_or_else(|| bot(i).into());
                }
                names[0] = io::NAMES[0].into();
            }
        });
    }
    app.names.set(names);
}

/// The bot at a place in the server's numbering, which has the same name for everybody.
fn bot(place: usize) -> &'static str {
    io::NAMES[place + 1]
}

pub fn default_names() -> Vec<String> {
    io::NAMES.map(String::from).into()
}

/// Name, teams and the start button.
#[component]
pub fn LanPanel() -> impl IntoView {
    let app = use_app();
    let lan = app.lan;
    let lobby = Memo::new(move |_| lan.lobby.get().unwrap_or_default());
    let offline = move || lan.lobby.with(Option::is_none);
    let seated = move || lobby.with(|l| l.you.is_some());
    let playing = move || lobby.with(|l| l.playing);
    let rename = move |e| {
        let name: String = event_target_value(&e).trim().chars().take(NAME).collect();
        store::set("name", &name);
        lan.name.set(name.clone());
        lan.send(&ToServer::Name(name));
    };
    let place = move |i: usize| {
        let who = move || lobby.with(|l| l.places[i].clone());
        let me = move || lobby.with(|l| l.you == Some(i));
        view! {
            <li class:bot=move || who().is_none() class:me=me>
                {move || who().unwrap_or_else(|| format!("{} (bot)", bot(i)))}
            </li>
        }
    };
    let team = move |side: usize| {
        let mine = move || lobby.with(|l| l.you.is_some_and(|i| sim::raid::team(i) == side));
        let full = move || lobby.with(|l| l.places[side * TEAM..][..TEAM].iter().all(Option::is_some));
        let closed = move || offline() || mine() || full();
        let label = move || if mine() { "Your team" } else if full() { "Full" } else { "Join" };
        view! {
            <div>
                <h3>"Team " {side + 1}</h3>
                <ul>{(side * TEAM..(side + 1) * TEAM).map(place).collect_view()}</ul>
                <div class="row"><button id=format!("join{side}") disabled=closed on:click=move |_| lan.join(side)>{label}</button></div>
            </div>
        }
    };
    let closed = move || !seated() || playing();
    let map = move |k: usize| {
        let chosen = move || lobby.with(|l| l.map == k).to_string();
        view! {
            <button id=format!("lanMap{k}") title=MAPS[k].about aria-pressed=chosen disabled=closed
                on:click=move |_| lan.send(&ToServer::Map(k))>{MAPS[k].name}</button>
        }
    };
    let can_start = move || seated() && !playing() && app.menu.get() == Menu::Start;
    let status = move || {
        if offline() {
            return "Looking for the server…".to_string();
        }
        let people = lobby.with(|l| l.places.iter().flatten().count());
        match (playing(), seated()) {
            (true, false) => "A match is on. Join a team to take over from a bot.".into(),
            (true, true) => "The match is on.".into(),
            (false, false) => format!("Join a team. Bots take the free places, and {UNITS} people can play."),
            (false, true) if people == 1 => "You are the only person so far. Others can also join later.".into(),
            (false, true) => format!("{people} people are in. Any of you can start."),
        }
    };
    view! {
        <div id="lan">
            <label>"Your name " <input id="name" type="text" maxlength=NAME placeholder="Player" prop:value=move || lan.name.get() on:change=rename/></label>
            <div id="teams">{team(0)}{team(1)}</div>
            <div class="row" id="lanMaps"><b>"Map"</b>{(0..MAPS.len()).map(map).collect_view()}</div>
            <RoundsRow id="lanRounds" now=Signal::derive(move || lobby.with(|l| l.rounds)) closed=Signal::derive(closed)
                change=move |n| lan.send(&ToServer::Rounds(n))/>
            <p id="lanStatus" role="status">{status}</p>
            <button class="go" id="lanStart" class:off=move || !can_start() on:click=move |_| lan.send(&ToServer::Start)>"Start the match"</button>
            <div class="row" class:off=move || !seated()>
                <button id="lanLeave" on:click=move |_| leave(app)>{move || if lan.on.get() { "Leave the match" } else { "Leave the team" }}</button>
            </div>
        </div>
    }
}
