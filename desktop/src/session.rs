//! Which screen is open, and the match behind it: alone, or on a server.

use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use game::Mode;
use server::Server;
use sim::{
    Input, io,
    lan::{Lobby, ToPage, ToServer},
    raid::{USUAL_ROUNDS, renumber},
};

use crate::{
    net::{Link, News, address},
    settings::{Progress, Settings},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Home,
    /// Connected or about to be, without a match on the screen.
    Lobby,
    Playing,
    Paused,
    /// With the final score, the player's team first.
    Over([u32; 2]),
}

#[derive(Resource)]
pub struct Session {
    pub screen: Screen,
    /// Set while this computer hosts.
    pub server: Option<Server>,
    link: Option<Link>,
    pub online: bool,
    pub lobby: Lobby,
    /// The team to be in, which also survives a lost connection.
    side: Option<usize>,
    /// Shown on the home screen.
    pub problem: String,
    /// What the fighters are called, the player first.
    pub names: Vec<String>,
}

/// Whether the match on the screen runs on a server.
fn remote() -> bool {
    game::with(|g| g.lan.is_some())
}

/// Whether the arena is on the screen, and not the bomb mode.
pub fn arena() -> bool {
    game::with(|g| g.mode == Mode::Arena)
}

impl Session {
    pub fn new() -> Self {
        new_match(0, USUAL_ROUNDS);
        Self {
            screen: Screen::Home,
            server: None,
            link: None,
            online: false,
            lobby: Lobby::default(),
            side: None,
            problem: String::new(),
            names: default_names(),
        }
    }

    pub fn lan(&self) -> bool {
        self.link.is_some()
    }

    fn open(&mut self, screen: Screen) {
        self.screen = screen;
        game::with(|g| {
            g.paused = screen != Screen::Playing;
            if g.paused {
                // Stand still while the menu is open.
                g.input = Input { yaw: g.input.yaw, pitch: g.input.pitch, ..Input::default() };
            }
        });
    }

    pub fn solo(&mut self, map: usize, rounds: u32) {
        new_match(map, rounds);
        self.names = default_names();
        self.open(Screen::Playing);
    }

    pub fn enter_arena(&mut self, Progress { level, xp }: Progress) {
        game::start_arena(level, xp, seed());
        self.names = default_names();
        self.open(Screen::Playing);
    }

    /// Run a server here and go to its lobby.
    pub fn host(&mut self) {
        match server::start(None) {
            Ok(server) => {
                self.connect(format!("127.0.0.1:{}", server.port));
                self.server = Some(server);
            }
            Err(e) => self.problem = format!("This computer cannot host: {e}"),
        }
    }

    /// True if the address makes sense.
    pub fn join(&mut self, typed: &str) -> bool {
        let host = address(typed);
        match &host {
            Some(host) => self.connect(host.clone()),
            None => self.problem = "Enter the address that the host sees, such as 192.168.1.5:8080.".into(),
        }
        host.is_some()
    }

    fn connect(&mut self, host: String) {
        self.problem.clear();
        self.link = Some(Link::open(host));
        self.open(Screen::Lobby);
    }

    /// Back to the home screen, out of any match.
    pub fn leave(&mut self) {
        (self.link, self.server, self.side, self.online) = (None, None, None, false);
        self.lobby = Lobby::default();
        self.names = default_names();
        new_match(0, USUAL_ROUNDS);
        self.open(Screen::Home);
    }

    pub fn tell(&self, message: ToServer) {
        if let Some(link) = self.link.as_ref().filter(|_| self.online) {
            link.send(message);
        }
    }

    pub fn take_side(&mut self, side: usize) {
        self.side = Some(side);
        self.tell(ToServer::Join(side));
    }

    pub fn pause(&mut self) {
        if self.screen == Screen::Playing {
            self.open(Screen::Paused);
        }
    }

    pub fn resume(&mut self) {
        self.open(Screen::Playing);
    }

    pub fn finish(&mut self, score: [u32; 2]) {
        self.open(Screen::Over(score));
    }

    /// Somebody started a match, and everybody in it goes along unless they are in the menu.
    pub fn round_starts(&mut self) {
        if remote() && matches!(self.screen, Screen::Lobby | Screen::Over(_)) {
            self.open(Screen::Playing);
        }
    }

    /// Put names to the numbers used on the screen.
    fn name_everybody(&mut self) {
        let Some(me) = self.lobby.you.filter(|_| remote()) else { return };
        for (i, place) in self.lobby.places.iter().enumerate() {
            self.names[renumber(me, i)] = place.clone().unwrap_or_else(|| bot(i).into());
        }
        self.names[0] = io::NAMES[0].into();
    }

    fn hear(&mut self, news: News, name: &str) {
        match news {
            News::Online => {
                self.online = true;
                if !name.is_empty() {
                    self.tell(ToServer::Name(name.into()));
                }
                if let Some(side) = self.side {
                    self.tell(ToServer::Join(side));
                }
            }
            News::Message(ToPage::Lobby(lobby)) => {
                self.lobby = lobby;
                self.name_everybody();
            }
            News::Message(ToPage::Snapshot(s)) => {
                if self.side.is_some() && game::show_lan(*s) {
                    self.name_everybody();
                }
            }
            News::Offline => {
                self.online = false;
                self.lobby = Lobby::default();
                if remote() {
                    new_match(0, USUAL_ROUNDS);
                }
                // Ready to go on once the server answers again.
                self.open(Screen::Lobby);
            }
            News::Refused(why) => {
                self.leave();
                self.problem = why.into();
            }
        }
    }
}

/// A match against bots, which also is the background of the menu.
fn new_match(map: usize, rounds: u32) {
    game::start_raid(map, rounds, seed());
}

fn seed() -> u32 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    now.subsec_nanos() ^ now.as_secs() as u32
}

/// The bot at a place in the server's numbering, which has the same name for everybody.
pub fn bot(place: usize) -> &'static str {
    io::NAMES[place + 1]
}

fn default_names() -> Vec<String> {
    io::NAMES.map(String::from).into()
}

pub fn receive(mut session: ResMut<Session>, settings: Res<Settings>) {
    let news = session.link.as_ref().map(Link::news).unwrap_or_default();
    for n in news {
        session.hear(n, &settings.name);
    }
}

/// Keep the progress in the arena: now and then while playing, and at once when something stops it.
pub fn keep(
    time: Res<Time<Real>>,
    session: Res<Session>,
    mut settings: ResMut<Settings>,
    mut exits: MessageReader<AppExit>,
    mut last: Local<f32>,
) {
    let soon = exits.read().count() > 0 || session.screen != Screen::Playing;
    if !soon && time.elapsed_secs() - *last < 4.0 {
        return;
    }
    *last = time.elapsed_secs();
    let now = game::with(|g| (g.mode == Mode::Arena).then(|| Progress { level: g.io.who[0].level, xp: g.io.who[0].xp }));
    if let Some(now) = now.filter(|now| *now != settings.arena) {
        settings.arena = now;
        settings.save();
    }
}

/// Send what the player does now, and what they asked for since the last frame.
pub fn send(session: Res<Session>) {
    let frame = game::with(|g| {
        let lan = g.lan.as_mut()?;
        let out = std::mem::take(&mut lan.out);
        Some((g.take_input(), out))
    });
    if let Some((input, out)) = frame {
        session.tell(ToServer::Act(input));
        out.into_iter().for_each(|m| session.tell(m));
    }
}
