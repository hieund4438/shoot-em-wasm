//! Everything with buttons: the home screen, the lobby, and the menu during and after a match.

use bevy::{
    ecs::relationship::RelatedSpawnerCommands,
    input_focus::tab_navigation::{TabGroup, TabIndex},
    input_focus::InputFocus,
    picking::hover::Hovered,
    prelude::*,
    text::{EditableText, LineHeight, TextCursorStyle},
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button, TextInput},
    window::PrimaryWindow,
};
use game::status;
use sim::{
    lan::{Lobby, NAME, ToServer},
    raid::{MAPS, ROUNDS, TEAM, UNITS, team},
};

use crate::{
    controls::full_screen,
    session::{self, Screen, Session, bot},
    settings::{Progress, Settings},
    sound::Synth,
    ui::{Fonts, INK, RED, SAND, TEAL},
};

/// What a button does.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Do {
    /// Go on in the arena.
    Arena,
    /// Into the arena from level 1.
    Fresh,
    /// Play alone on this map.
    Solo(usize),
    Host,
    Join,
    Side(usize),
    Map(usize),
    /// Play this many rounds, alone or in the lobby.
    Rounds(u32),
    Start,
    Again,
    Resume,
    Leave,
    Sens(i32),
    Sound,
    Full,
    Quit,
}

#[derive(Component, Clone, Copy)]
pub enum Field {
    Name,
    Address,
}

/// The large button of a screen.
#[derive(Component)]
pub struct Main;

#[derive(Component)]
pub struct Menu;

/// What the open menu was made from. It is made anew when any of this changes.
#[derive(Clone, PartialEq)]
struct Look {
    screen: Screen,
    lan: bool,
    online: bool,
    lobby: Lobby,
    hosting: Vec<String>,
    problem: String,
    sens: u32,
    rounds: u32,
    sound: bool,
    full: bool,
    progress: Progress,
}

#[derive(Resource, Default)]
pub struct Shown(Option<Look>);

type Spawner<'a> = RelatedSpawnerCommands<'a, ChildOf>;

/// Puts elements under each other or side by side.
struct Maker<'a> {
    fonts: &'a Fonts,
}

impl Maker<'_> {
    fn text(&self, to: &mut Spawner, text: impl Into<String>, size: f32, colour: Color) {
        to.spawn((Text::new(text), self.fonts.body(size), TextColor(colour)));
    }

    /// Text beside other things in a row, always on one line.
    fn label(&self, to: &mut Spawner, text: impl Into<String>) {
        to.spawn((Text::new(text), TextLayout::no_wrap(), self.fonts.body(15.0), TextColor(INK)));
    }

    fn title(&self, to: &mut Spawner, text: &str) {
        to.spawn((Text::new(text), self.fonts.head(60.0), TextColor(INK), LineHeight::RelativeToFont(1.0)));
    }

    fn row(&self, to: &mut Spawner, fill: impl FnOnce(&mut Spawner)) {
        to.spawn(Node {
            column_gap: px(8),
            row_gap: px(8),
            align_items: AlignItems::Center,
            // All rows fit. If they may wrap, rounding at some window sizes moves the last button down.
            flex_wrap: FlexWrap::NoWrap,
            ..default()
        })
        .with_children(fill);
    }

    fn button(&self, to: &mut Spawner, what: Do, label: &str, main: bool, enabled: bool) {
        let node = Node {
            padding: if main { UiRect::axes(px(24), px(11)) } else { UiRect::axes(px(13), px(7)) },
            border: px(2).all(),
            ..default()
        };
        let mut b = to.spawn((Button, Hovered::default(), what, node, BackgroundColor::default(), BorderColor::all(INK)));
        if main {
            b.insert(Main);
        }
        if enabled {
            b.insert(TabIndex(0));
        } else {
            b.insert(InteractionDisabled);
        }
        let font = if main { self.fonts.head(24.0) } else { self.fonts.body(15.0) };
        b.with_child((Text::new(label), TextLayout::no_wrap(), font, TextColor(INK), Pickable::IGNORE));
    }

    /// Chooses how many rounds a match has.
    fn rounds(&self, to: &mut Spawner, now: u32, open: bool) {
        self.row(to, |r| {
            self.label(r, "Match:");
            for (label, new) in [("–", now - 1), ("+", now + 1)] {
                self.button(r, Do::Rounds(new), label, false, open && ROUNDS.contains(&new));
            }
            self.label(r, status::rounds(now));
        });
    }

    fn input(&self, to: &mut Spawner, field: Field, value: &str, most: usize, width: f32) {
        to.spawn((
            TextInput,
            EditableText {
                allow_newlines: false,
                max_characters: Some(most),
                visible_lines: Some(1.0),
                ..EditableText::new(value)
            },
            field,
            TextLayout::no_wrap(),
            self.fonts.body(16.0),
            TextColor(INK),
            TextCursorStyle { color: INK, selection_color: TEAL.with_alpha(0.4), ..default() },
            TabIndex(0),
            Node { width: px(width), padding: UiRect::axes(px(9), px(7)), border: px(2).all(), ..default() },
            BorderColor::all(INK),
            BackgroundColor(SAND),
        ));
    }
}

/// Keep what is typed, and build the menu that belongs to the current state.
pub fn show(
    mut cmd: Commands,
    fonts: Res<Fonts>,
    session: Res<Session>,
    mut settings: ResMut<Settings>,
    mut shown: ResMut<Shown>,
    fields: Query<(&Field, Ref<EditableText>)>,
    menus: Query<Entity, With<Menu>>,
) {
    for (field, text) in &fields {
        if text.is_changed() {
            let value = text.value().to_string();
            match field {
                Field::Name => settings.name = value.trim().into(),
                Field::Address => settings.address = value.trim().into(),
            }
        }
    }
    let port = session.server.as_ref().map_or(0, |s| s.port);
    let addresses = session.server.as_ref().map(|s| &s.addresses[..]).unwrap_or_default();
    let look = Look {
        screen: session.screen,
        lan: session.lan(),
        online: session.online,
        lobby: session.lobby.clone(),
        hosting: addresses.iter().map(|ip| format!("{ip}:{port}")).collect(),
        problem: session.problem.clone(),
        sens: settings.sens,
        rounds: settings.rounds,
        sound: settings.sound,
        full: settings.fullscreen,
        progress: settings.arena,
    };
    if shown.0.as_ref() == Some(&look) {
        return;
    }
    for menu in &menus {
        cmd.entity(menu).despawn();
    }
    if look.screen != Screen::Playing {
        build(&mut cmd, &Maker { fonts: &fonts }, &look, &session, &settings);
    }
    shown.0 = Some(look);
}

fn build(cmd: &mut Commands, m: &Maker, look: &Look, session: &Session, settings: &Settings) {
    let panel = Node {
        position_type: PositionType::Absolute,
        width: px(590),
        height: percent(100),
        padding: UiRect::axes(px(40), px(22)),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::FlexEnd,
        align_items: AlignItems::FlexStart,
        row_gap: px(13),
        ..default()
    };
    let back = BackgroundColor(Color::srgba(0.961, 0.761, 0.561, 0.94));
    cmd.spawn((Menu, TabGroup::new(0), panel, back, GlobalZIndex(1))).with_children(|p| {
        match look.screen {
            Screen::Home | Screen::Playing => home(p, m, look, settings),
            Screen::Lobby => {
                m.title(p, "Play together");
                lobby(p, m, look);
                let ready = look.online && look.lobby.you.is_some() && !look.lobby.playing;
                m.row(p, |r| {
                    m.button(r, Do::Start, "Start the match", true, ready);
                    m.button(r, Do::Leave, if session.server.is_some() { "Stop hosting" } else { "Leave" }, false, true);
                });
            }
            Screen::Paused if session::arena() => {
                m.title(p, "Paused");
                let (level, kills) = game::with(|g| (g.io.who[0].level, g.io.who[0].kills));
                let text = format!("You are level {level} with {kills} kills. Your level and EXP are saved on this computer.");
                m.text(p, text, 16.0, INK);
                m.row(p, |r| {
                    m.button(r, Do::Resume, "Resume", true, true);
                    m.button(r, Do::Fresh, "Restart from level 1", false, look.progress != Progress::NONE);
                    m.button(r, Do::Leave, "Leave the arena", false, true);
                });
            }
            Screen::Paused => {
                m.title(p, if look.lan { "Match menu" } else { "Paused" });
                if look.lan {
                    m.text(p, "The match goes on while this menu is open.", 16.0, INK);
                    lobby(p, m, look);
                }
                m.row(p, |r| {
                    m.button(r, Do::Resume, if look.lan { "Back to the match" } else { "Resume" }, true, true);
                    m.button(r, Do::Leave, leave_label(session), false, true);
                });
            }
            Screen::Over([us, them]) => {
                m.title(p, status::match_end([us, them]));
                let (kills, deaths) = game::with(|g| (g.raid.units[0].kills, g.raid.units[0].deaths));
                let text = format!("Final score {us} to {them}. You took down {kills} and went down {deaths} times.");
                m.text(p, text, 16.0, INK);
                if look.lan {
                    lobby(p, m, look);
                }
                m.row(p, |r| {
                    m.button(r, Do::Again, "Play another match", true, !look.lan || look.online);
                    m.button(r, Do::Leave, leave_label(session), false, true);
                });
            }
        }
        m.row(p, |r| {
            m.label(r, format!("Mouse speed {}%", look.sens));
            m.button(r, Do::Sens(-10), "–", false, true);
            m.button(r, Do::Sens(10), "+", false, true);
            m.button(r, Do::Sound, if look.sound { "Sound: on" } else { "Sound: off" }, false, true);
            m.button(r, Do::Full, if look.full { "Fullscreen: on" } else { "Fullscreen: off" }, false, true);
        });
        let keys = "WASD move, Shift walk quietly, mouse aim and shoot, Space jump, R reload\n\
            1 to 3, wheel or Q change weapons, E pick up a gun, hold E for the bomb\n\
            1 to 9 buy, Enter ready, Esc menu, F11 fullscreen";
        m.text(p, keys, 13.0, INK);
    });
}

fn leave_label(session: &Session) -> &'static str {
    if session.server.is_some() {
        "End the match for everybody"
    } else {
        "Leave the match"
    }
}

fn home(p: &mut Spawner, m: &Maker, look: &Look, settings: &Settings) {
    m.title(p, "Shoot 'em WASM");
    m.text(p, "Arena: everyone is an enemy. Take down eleven bots and climb 25 levels, from a Glock to a minigun.", 16.0, INK);
    m.row(p, |r| {
        let Progress { level, .. } = look.progress;
        if look.progress == Progress::NONE {
            m.button(r, Do::Arena, "Enter the arena", true, true);
        } else {
            m.button(r, Do::Arena, &format!("Continue at level {level}"), true, true);
            m.button(r, Do::Fresh, "Restart from level 1", false, true);
        }
    });
    m.text(p, "5v5 bomb mode: buy guns before each round, then plant the bomb or stop it.", 16.0, INK);
    m.row(p, |r| {
        for (k, map) in MAPS.iter().enumerate() {
            m.button(r, Do::Solo(k), &format!("Play on {}", map.name), true, true);
        }
    });
    m.rounds(p, look.rounds, true);
    m.text(p, "Or play 5v5 over your local network, together with browsers:", 16.0, INK);
    m.row(p, |r| {
        m.label(r, "Your name");
        m.input(r, Field::Name, &settings.name, NAME, 230.0);
    });
    m.row(p, |r| {
        m.button(r, Do::Host, "Host a match", false, true);
        m.label(r, "or join");
        m.input(r, Field::Address, &settings.address, 60, 200.0);
        m.button(r, Do::Join, "Join", false, true);
    });
    if !look.problem.is_empty() {
        m.text(p, &look.problem, 15.0, RED);
    }
    m.row(p, |r| m.button(r, Do::Quit, "Quit", false, true));
}

/// Who is in which team, and how others can join.
fn lobby(p: &mut Spawner, m: &Maker, look: &Look) {
    if let [first, rest @ ..] = &look.hosting[..] {
        m.text(p, "Others on your network join at this address, in the app or in a browser:", 15.0, INK);
        m.text(p, first, 22.0, TEAL);
        if !rest.is_empty() {
            m.text(p, format!("If that does not work: {}", rest.join(", ")), 13.0, INK);
        }
    }
    let Lobby { places, you, playing, map, rounds } = &look.lobby;
    p.spawn(Node { column_gap: px(24), ..default() }).with_children(|teams| {
        for side in 0..2 {
            let column = Node { width: px(240), flex_direction: FlexDirection::Column, row_gap: px(3), ..default() };
            teams.spawn(column).with_children(|c| {
                m.text(c, format!("Team {}", side + 1), 17.0, INK);
                for i in side * TEAM..(side + 1) * TEAM {
                    let colour = if *you == Some(i) { RED } else { INK };
                    match &places[i] {
                        Some(name) => m.text(c, name, 15.0, colour),
                        None => m.text(c, format!("{} (bot)", bot(i)), 15.0, INK.with_alpha(0.6)),
                    }
                }
                let mine = you.is_some_and(|i| team(i) == side);
                let full = places[side * TEAM..][..TEAM].iter().all(Option::is_some);
                let label = if mine { "Your team" } else if full { "Full" } else { "Join" };
                c.spawn(Node { margin: UiRect::top(px(5)), ..default() })
                    .with_children(|b| m.button(b, Do::Side(side), label, false, look.online && !mine && !full));
            });
        }
    });
    let open = look.online && you.is_some() && !playing;
    m.row(p, |r| {
        m.label(r, format!("Map: {}", MAPS.get(*map).map_or("", |m| m.name)));
        for (k, other) in MAPS.iter().enumerate().filter(|(k, _)| k != map) {
            m.button(r, Do::Map(k), &format!("Change to {}", other.name), false, open);
        }
    });
    m.rounds(p, *rounds, open);
    let people = places.iter().flatten().count();
    let status = match (look.online, playing, you) {
        (false, ..) => "Looking for the host… The Windows firewall there has to allow the game on private networks.".into(),
        (_, true, None) => "A match is on. Join a team to take over from a bot.".into(),
        (_, true, Some(_)) => "The match is on.".into(),
        (_, false, None) => format!("Join a team. Bots take the free places, and {UNITS} people can play."),
        (_, false, Some(_)) if people == 1 => "You are the only person so far. Others can also join later.".into(),
        (_, false, Some(_)) => format!("{people} people are in. Any of you can start."),
    };
    m.text(p, status, 15.0, INK);
}

pub fn activate(
    on: On<Activate>,
    buttons: Query<&Do>,
    mut session: ResMut<Session>,
    mut settings: ResMut<Settings>,
    synth: Res<Synth>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(what) = buttons.get(on.entity) else { return };
    match *what {
        Do::Arena => session.enter_arena(settings.arena),
        Do::Fresh => {
            settings.arena = Progress::NONE;
            session.enter_arena(settings.arena);
        }
        Do::Solo(map) => session.solo(map, settings.rounds),
        Do::Host => session.host(),
        Do::Join => {
            session.join(&settings.address);
        }
        Do::Side(side) => session.take_side(side),
        Do::Map(map) => session.tell(ToServer::Map(map)),
        Do::Rounds(rounds) if session.lan() => session.tell(ToServer::Rounds(rounds)),
        Do::Rounds(rounds) => settings.rounds = rounds,
        Do::Start => session.tell(ToServer::Start),
        // On a server, play goes on when it says so.
        Do::Again if session.lan() => session.tell(ToServer::Start),
        Do::Again => session.solo(game::with(|g| g.raid.map), settings.rounds),
        Do::Resume => session.resume(),
        Do::Leave => session.leave(),
        Do::Sens(by) => settings.change_sens(by),
        Do::Sound => {
            settings.sound = !settings.sound;
            synth.enable(settings.sound);
        }
        Do::Full => full_screen(&mut window, &mut settings),
        Do::Quit => {
            exit.write(AppExit::Success);
        }
    }
    settings.save();
}

/// Enter in the address field joins.
pub fn enter(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    fields: Query<&Field>,
    settings: Res<Settings>,
    mut session: ResMut<Session>,
) {
    let field = focus.get().and_then(|e| fields.get(e).ok());
    if keys.just_pressed(KeyCode::Enter) && matches!(field, Some(Field::Address)) && session.join(&settings.address) {
        settings.save();
    }
}

/// Show which button the mouse or the keyboard is on.
pub fn colour(
    focus: Res<InputFocus>,
    mut buttons: Query<
        (Entity, &Hovered, Has<InteractionDisabled>, Has<Main>, &Children, &mut BackgroundColor, &mut BorderColor),
        With<Do>,
    >,
    mut texts: Query<&mut TextColor>,
) {
    for (id, hovered, disabled, main, children, mut back, mut border) in &mut buttons {
        let lit = !disabled && (hovered.get() || focus.get() == Some(id));
        let (fill, text, edge) = match (main, disabled, lit) {
            (true, true, _) => (INK.with_alpha(0.45), SAND, Color::NONE),
            (true, false, false) => (RED, Color::WHITE, RED),
            (_, _, true) => (INK, SAND, INK),
            (false, true, _) => (Color::NONE, INK.with_alpha(0.4), INK.with_alpha(0.3)),
            (false, false, false) => (Color::NONE, INK, INK),
        };
        back.set_if_neq(BackgroundColor(fill));
        border.set_if_neq(BorderColor::all(edge));
        for child in children {
            if let Ok(mut t) = texts.get_mut(*child) {
                t.set_if_neq(TextColor(text));
            }
        }
    }
}
