//! What is drawn over the game while playing.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use game::{
    Mode,
    status::{ArenaView, BOARD, Me, RaidView},
};
use sim::{
    Slot,
    io::FIGHTERS,
    raid::{SHOP, TEAM},
};

use crate::{
    map::{self, Map},
    play::{NOTES, Show, lines},
    session::{Screen, Session},
    ui::{BLUE, Fonts, GLOW, INK, RED, SAND, TEAL},
};

/// Everything that changes, updated in [`draw`].
#[derive(Component, Clone, Copy)]
pub enum Part {
    Hud,
    /// Only in the arena.
    LevelBox,
    Level,
    Xp,
    Rank,
    Place(usize),
    PlaceText(usize),
    /// Only in the bomb mode.
    ScoreBox,
    Score(usize),
    Pip(usize, usize),
    Clock,
    Info,
    Tag(usize),
    TagName(usize),
    TagBar(usize),
    Note(usize),
    /// Right, down, left, up.
    Cross(usize),
    Mark,
    Hurt,
    HurtTurn,
    HurtArrow,
    Flash,
    Big,
    Small,
    HpBox,
    Hp,
    Armor,
    GunBox,
    Ammo,
    AmmoWord,
    /// A weapon that is carried: its line and the words on it.
    Arm(usize),
    ArmName(usize),
    MoneyBox,
    Money,
    Job,
    JobText,
    JobBar,
    Offer,
    Shop,
    Task,
    ItemText(usize),
    Ready,
}

/// The picture of the minimap, and what it is painted with.
#[derive(Resource)]
pub struct MapImage(Handle<Image>, Map);

const PAPER: Color = Color::srgba(1.0, 0.914, 0.812, 0.85);

fn absolute() -> Node {
    Node { position_type: PositionType::Absolute, ..default() }
}

/// A box across the whole width whose content is centred.
fn centred(top: Val, bottom: Val) -> Node {
    Node {
        width: percent(100),
        top,
        bottom,
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: px(4),
        ..absolute()
    }
}

pub fn setup(mut cmd: Commands, fonts: Res<Fonts>, mut images: ResMut<Assets<Image>>) {
    let size = Extent3d { width: map::SIDE as u32, height: map::SIDE as u32, depth_or_array_layers: 1 };
    let usage = RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD;
    let picture = images.add(Image::new_fill(size, TextureDimension::D2, &[0; 4], TextureFormat::Rgba8UnormSrgb, usage));
    cmd.insert_resource(MapImage(picture.clone(), Map::default()));

    // Every text here is one line. If it may wrap, rounding at some window sizes breaks it in two.
    let text = |part: Part, font: TextFont, colour: Color| {
        (part, Text::default(), TextLayout::no_wrap(), font, TextColor(colour))
    };
    let (body, head) = (|size| fonts.body(size), |size| fonts.head(size));
    let whole = || Node { width: percent(100), height: percent(100), ..absolute() };
    cmd.spawn((Part::Hud, Node { display: Display::None, ..whole() }, Pickable::IGNORE)).with_children(|hud| {
        hud.spawn((Part::Hurt, whole(), BackgroundColor::default()));
        hud.spawn((Part::Flash, whole(), BackgroundColor::default()));
        hud.spawn((ImageNode::new(picture), Node { left: px(10), top: px(10), width: px(160), height: px(160), ..absolute() }));

        for i in 1..FIGHTERS {
            let tag = Node {
                width: px(160),
                margin: UiRect { left: px(-80), top: px(-30), ..default() },
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..absolute()
            };
            hud.spawn((Part::Tag(i), tag)).with_children(|t| {
                t.spawn((text(Part::TagName(i), body(13.0), Color::WHITE), TextShadow { offset: Vec2::splat(1.5), color: INK }));
                let bar = Node { width: px(54), height: px(5), ..default() };
                t.spawn((bar, BackgroundColor(INK.with_alpha(0.6)))).with_child((
                    Part::TagBar(i),
                    Node { height: percent(100), ..default() },
                    BackgroundColor(TEAL),
                ));
            });
        }

        // score and clock
        hud.spawn(centred(px(0), auto())).with_children(|top| {
            let paper = Node {
                padding: UiRect::axes(px(14), px(5)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            };
            top.spawn((Part::ScoreBox, paper.clone(), BackgroundColor(PAPER))).with_children(|b| {
                b.spawn(Node { column_gap: px(14), align_items: AlignItems::Center, ..default() }).with_children(|row| {
                    let team = |row: &mut ChildSpawnerCommands, side: usize| {
                        let column = Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, ..default() };
                        row.spawn(column).with_children(|c| {
                            c.spawn(text(Part::Score(side), head(34.0), [BLUE, RED][side]));
                            c.spawn(Node { column_gap: px(2), ..default() }).with_children(|pips| {
                                for i in 0..TEAM {
                                    let node = Node { width: px(8), height: px(8), ..default() };
                                    pips.spawn((Part::Pip(side, i), node, BackgroundColor::default()));
                                }
                            });
                        });
                    };
                    team(row, 0);
                    row.spawn(Node { width: px(104), justify_content: JustifyContent::Center, ..default() })
                        .with_child(text(Part::Clock, head(50.0), INK));
                    team(row, 1);
                });
                b.spawn(text(Part::Info, body(14.0), INK));
            });
            top.spawn((Part::LevelBox, Node { row_gap: px(3), ..paper }, BackgroundColor(PAPER))).with_children(|b| {
                b.spawn(text(Part::Level, head(34.0), INK));
                b.spawn((Node { width: px(220), height: px(8), ..default() }, BackgroundColor(INK.with_alpha(0.25))))
                    .with_child((Part::Xp, Node { height: percent(100), ..default() }, BackgroundColor(TEAL)));
                b.spawn(text(Part::Rank, body(14.0), INK));
            });
        });

        // leaderboard
        let list = Node { right: px(10), top: px(10), width: px(170), flex_direction: FlexDirection::Column, row_gap: px(2), ..absolute() };
        hud.spawn(list).with_children(|c| {
            for i in 0..BOARD {
                let node = Node { padding: UiRect::axes(px(10), px(2)), ..default() };
                c.spawn((Part::Place(i), node, BackgroundColor(PAPER))).with_child(text(Part::PlaceText(i), body(14.0), INK));
            }
        });

        // large and small line
        hud.spawn(centred(percent(25), auto())).with_children(|say| {
            let pad = |x, y| Node { padding: UiRect::axes(px(x), px(y)), ..default() };
            say.spawn((text(Part::Big, head(54.0), INK), pad(18, 4), BackgroundColor(PAPER)));
            say.spawn((text(Part::Small, body(15.0), SAND), pad(14, 5), BackgroundColor(INK)));
        });

        // crosshair, hit mark and the direction of damage, all around the middle
        let middle = Node { left: percent(50), top: percent(50), ..absolute() };
        hud.spawn(middle.clone()).with_children(|c| {
            for dir in 0..4 {
                let (w, h) = if dir % 2 == 0 { (8.0, 3.0) } else { (3.0, 8.0) };
                let edge = Outline::new(px(1), px(0), INK.with_alpha(0.7));
                c.spawn((Part::Cross(dir), Node { width: px(w), height: px(h), ..absolute() }, BackgroundColor::default(), edge));
            }
            for (x, y) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let node = Node { width: px(13), height: px(3), left: px(x * 13.0 - 6.5), top: px(y * 13.0 - 1.5), ..absolute() };
                let turn = UiTransform::from_rotation(Rot2::degrees(45.0 * x * y));
                c.spawn((Part::Mark, node, turn, BackgroundColor::default()));
            }
            let ring = Node { width: px(200), height: px(200), left: px(-100), top: px(-100), ..absolute() };
            c.spawn((Part::HurtTurn, ring, UiTransform::IDENTITY)).with_child((
                Part::HurtArrow,
                Node { left: px(66), width: px(68), height: px(9), ..absolute() },
                BackgroundColor::default(),
            ));
        });

        // planting and defusing
        hud.spawn(centred(percent(60), auto())).with_children(|c| {
            let node = Node { padding: UiRect::axes(px(14), px(7)), row_gap: px(5), flex_direction: FlexDirection::Column, ..default() };
            c.spawn((Part::Job, node, BackgroundColor(INK))).with_children(|j| {
                j.spawn(text(Part::JobText, body(15.0), SAND));
                j.spawn((Node { height: px(6), width: percent(100), ..default() }, BackgroundColor(SAND.with_alpha(0.25))))
                    .with_child((Part::JobBar, Node { height: percent(100), ..default() }, BackgroundColor(GLOW)));
            });
        });

        // a gun on the ground
        hud.spawn(centred(percent(60), auto())).with_children(|c| {
            let node = Node { padding: UiRect::axes(px(14), px(7)), ..default() };
            c.spawn((text(Part::Offer, body(15.0), SAND), node, BackgroundColor(INK)));
        });

        // who took down whom
        hud.spawn(centred(auto(), px(84))).with_children(|c| {
            for i in 0..NOTES {
                let node = Node { padding: UiRect::axes(px(10), px(2)), ..default() };
                c.spawn((text(Part::Note(i), body(14.0), SAND), node, BackgroundColor(INK)));
            }
        });

        // health, ammunition and money
        let stat = |node: Node| Node {
            padding: UiRect::axes(px(12), px(3)),
            column_gap: px(8),
            align_items: AlignItems::Center,
            ..node
        };
        hud.spawn((Part::HpBox, stat(Node { left: px(16), bottom: px(16), ..absolute() }), BackgroundColor::default()))
            .with_children(|c| {
                c.spawn(text(Part::Hp, head(40.0), INK));
                c.spawn(text(Part::Armor, body(14.0), INK));
            });
        hud.spawn((Part::GunBox, stat(Node { right: px(16), bottom: px(16), ..absolute() }), BackgroundColor(PAPER)))
            .with_children(|c| {
                c.spawn(text(Part::Ammo, head(40.0), INK));
                c.spawn(text(Part::AmmoWord, body(14.0), INK));
            });
        let list = Node { right: px(16), bottom: px(82), row_gap: px(3), flex_direction: FlexDirection::Column, align_items: AlignItems::End, ..absolute() };
        hud.spawn(list).with_children(|c| {
            for i in 0..Slot::ALL.len() {
                let node = Node { padding: UiRect::axes(px(10), px(2)), ..default() };
                c.spawn((Part::Arm(i), node, BackgroundColor(PAPER))).with_child(text(Part::ArmName(i), body(14.0), INK));
            }
        });
        hud.spawn((Part::MoneyBox, stat(Node { left: px(16), bottom: px(82), ..absolute() }), BackgroundColor(PAPER)))
            .with_child(text(Part::Money, head(26.0), INK));

        // shop
        hud.spawn(centred(percent(42), auto())).with_children(|c| {
            let node = Node { width: px(606), padding: px(12).all(), row_gap: px(8), flex_direction: FlexDirection::Column, ..default() };
            c.spawn((Part::Shop, node, BackgroundColor(SAND.with_alpha(0.95)))).with_children(|shop| {
                shop.spawn(text(Part::Task, body(15.0), INK));
                let grid = Node {
                    display: Display::Grid,
                    grid_template_columns: RepeatedGridTrack::flex(3, 1.0),
                    column_gap: px(6),
                    row_gap: px(6),
                    ..default()
                };
                shop.spawn(grid).with_children(|grid| {
                    for (i, item) in SHOP.iter().enumerate() {
                        let node = Node {
                            height: px(40),
                            padding: UiRect::axes(px(8), px(0)),
                            border: px(2).all(),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::SpaceBetween,
                            ..default()
                        };
                        grid.spawn((node, BorderColor::all(INK))).with_children(|b| {
                            let label = format!("{}  {}", i + 1, item.name());
                            for label in [label, format!("${}", item.price())] {
                                b.spawn((Part::ItemText(i), Text::new(label), TextLayout::no_wrap(), body(14.0), TextColor(INK)));
                            }
                        });
                    }
                });
                let button = Node { height: px(38), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() };
                shop.spawn((button, BackgroundColor(RED))).with_child(text(Part::Ready, body(15.0), Color::WHITE));
            });
        });
    });
}

/// Bring every part up to date. Only real changes reach the layout.
pub fn draw(
    session: Res<Session>,
    show: Res<Show>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    mut picture: ResMut<MapImage>,
    mut images: ResMut<Assets<Image>>,
    mut parts: Query<(
        &Part,
        &mut Node,
        Option<&mut Text>,
        Option<&mut TextColor>,
        Option<&mut BackgroundColor>,
        Option<&mut UiTransform>,
    )>,
) {
    let playing = session.screen == Screen::Playing;
    let (me, v, arena, yaw) = game::with(|g| {
        let r = &g.raid;
        if g.mode == Mode::Arena {
            return (Me::in_arena(&g.io, g.lens.tan_y), RaidView::default(), Some(ArenaView::new(&g.io)), g.input.yaw);
        }
        let yaw = if r.watched() == 0 { g.input.yaw } else { r.units[r.watched()].yaw };
        (Me::in_raid(r, g.lens.tan_y), RaidView::new(r, g.lan.as_ref().map(|l| l.mirror.ready)), None, yaw)
    });
    let tags = if playing { game::tags() } else { vec![] };
    let (big, small) = lines(&show, &session);
    if playing {
        let MapImage(handle, map) = &mut *picture;
        if let Some(pixels) = images.get_mut(&*handle).and_then(|mut i| i.data.take()) {
            let mut pixels = pixels;
            game::with(|g| match g.mode {
                Mode::Arena => map.paint_arena(&g.io, yaw, &mut pixels),
                _ => map.paint_raid(&g.raid, yaw, &mut pixels),
            });
            if let Some(mut i) = images.get_mut(&*handle) {
                i.data = Some(pixels);
            }
        }
    }
    // The lines of the crosshair touch the edge of where shots can go.
    let gap = (me.spread as f32 / 1000.0 * window.height() / scale.0).max(5.0);
    let shopping = v.shop.is_some();

    for (part, mut node, text, colour, back, turn) in &mut parts {
        let mut new = node.clone();
        let mut shown = true;
        let (mut words, mut ink, mut fill, mut spin) = (None, None, None, None);
        match *part {
            Part::Hud => shown = playing,
            Part::LevelBox => shown = arena.is_some(),
            Part::Level => words = arena.as_ref().map(|a| format!("Level {}", a.level)),
            Part::Xp => new.width = percent(arena.as_ref().map_or(0.0, |a| a.xp.round())),
            Part::Rank => words = arena.as_ref().map(|a| format!("Rank {}    Kills {}", a.rank, a.kills)),
            Part::Place(i) => {
                let place = arena.as_ref().map(|a| a.board[i].0);
                (shown, fill) = (place.is_some(), Some(if place == Some(0) { INK } else { PAPER }));
            }
            Part::PlaceText(i) => {
                if let Some((who, level)) = arena.as_ref().map(|a| a.board[i]) {
                    words = Some(format!("{level}  {}", session.names[who]));
                    ink = Some(if who == 0 { SAND } else { INK });
                }
            }
            Part::ScoreBox | Part::MoneyBox => shown = arena.is_none(),
            Part::Score(side) => words = Some(v.score[side].to_string()),
            Part::Pip(side, i) => {
                let c = [BLUE, RED][side];
                fill = Some(if v.alive[side] > i { c } else { c.with_alpha(0.22) });
            }
            Part::Clock => (words, ink) = (Some(v.clock.clone()), Some(if v.urgent { RED } else { INK })),
            Part::Info => words = Some(format!("Round {} of {}    {}", v.round, v.rounds, v.bomb)),
            Part::Tag(i) => match tags.iter().find(|t| t.fighter == i) {
                Some(t) => (new.left, new.top) = (percent(t.x * 100.0), percent(t.y * 100.0)),
                None => shown = false,
            },
            Part::TagName(i) => {
                let level = tags.iter().find(|t| t.fighter == i).map_or(0, |t| t.level);
                let name = &session.names[i];
                words = Some(if level > 0 { format!("{name} · {level}") } else { name.clone() });
            }
            Part::TagBar(i) => {
                let health = tags.iter().find(|t| t.fighter == i).map_or(0.0, |t| t.health);
                new.width = percent((health * 100.0).round());
            }
            Part::Note(i) => match show.notes.get(i) {
                Some(n) => (words, fill) = (Some(n.text.clone()), Some(if n.mine { TEAL } else { INK })),
                None => shown = false,
            },
            Part::Cross(dir) => {
                shown = !shopping;
                let along = [gap, gap, -gap - 8.0, -gap - 8.0][dir];
                let (x, y) = if dir % 2 == 0 { (along, -1.5) } else { (-1.5, along) };
                (new.left, new.top) = (px(x), px(y));
                fill = Some(if me.aimed { Color::srgb(1.0, 0.2, 0.33) } else { Color::WHITE });
            }
            Part::Mark => {
                let c = if show.killed { RED } else { Color::WHITE };
                fill = Some(c.with_alpha(show.hit.now()));
            }
            Part::Hurt => fill = Some(RED.with_alpha((show.hurt.now() * 2.0 - 1.0).max(0.0) * 0.3)),
            Part::HurtTurn => spin = Some(Rot2::radians(show.hurt_from)),
            Part::HurtArrow => fill = Some(RED.with_alpha(show.hurt.now())),
            Part::Flash => fill = Some(GLOW.with_alpha(show.flash.now() * 0.8)),
            Part::Big => (shown, words) = (!big.is_empty(), Some(big.clone())),
            Part::Small => (shown, words) = (!small.is_empty(), Some(small.clone())),
            Part::HpBox => (shown, fill) = (!shopping, Some(if me.low { RED } else { PAPER })),
            Part::Hp => (words, ink) = (Some(me.hp.to_string()), Some(if me.low { Color::WHITE } else { INK })),
            Part::Armor => {
                words = Some(match me.max_hp {
                    Some(max) => format!("/{max} health"),
                    None => format!("health   {} armor", me.armor),
                });
                ink = Some(if me.low { Color::WHITE } else { INK });
            }
            Part::GunBox => shown = !shopping,
            Part::Ammo => (shown, words) = (me.slot != Slot::Knife, Some(me.rounds().0)),
            Part::AmmoWord => words = Some(me.rounds().1.into()),
            Part::Arm(i) => {
                shown = !shopping && me.arms[i].is_some();
                fill = Some(if me.slot == Slot::ALL[i] { INK } else { PAPER });
            }
            Part::ArmName(i) => {
                words = me.arms[i].map(|name| format!("{}  {name}", i + 1));
                ink = Some(if me.slot == Slot::ALL[i] { SAND } else { INK });
            }
            Part::Money => words = Some(format!("${}", v.money)),
            Part::Job => shown = v.job.is_some(),
            Part::JobText => {
                let plant = v.job.is_some_and(|j| j.0);
                words = Some(format!("Hold E to {} the bomb", if plant { "plant" } else { "defuse" }));
            }
            Part::JobBar => new.width = percent((v.job.map_or(0.0, |j| j.1) * 100.0).round()),
            Part::Offer => (shown, words) = (v.offer.is_some(), v.offer.map(|gun| format!("Press E to pick up {gun}"))),
            Part::Shop => shown = shopping,
            Part::Task => words = Some(v.task().into()),
            Part::ItemText(i) => {
                let open = v.shop.is_some_and(|s| s[i]);
                ink = Some(if open { INK } else { INK.with_alpha(0.35) });
            }
            Part::Ready => {
                words = Some(match v.ready {
                    Some((ready, all)) => format!("Press Enter when ready: {ready} of {all}"),
                    None => "Press Enter to start the round".into(),
                });
            }
        }
        new.display = if shown { Display::Flex } else { Display::None };
        node.set_if_neq(new);
        if let (Some(mut t), Some(words)) = (text, words)
            && t.0 != words
        {
            t.0 = words;
        }
        if let (Some(mut c), Some(ink)) = (colour, ink) {
            c.set_if_neq(TextColor(ink));
        }
        if let (Some(mut b), Some(fill)) = (back, fill) {
            b.set_if_neq(BackgroundColor(fill));
        }
        if let (Some(mut t), Some(rotation)) = (turn, spin) {
            t.set_if_neq(UiTransform { rotation, ..*t });
        }
    }
}
