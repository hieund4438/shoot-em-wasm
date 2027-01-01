//! What is drawn over the game while playing.

use game::{Mode, Tag};
use leptos::prelude::*;
use sim::{Kind, MAX_LOOPS, Phase, Sim, io};
use wasm_bindgen::JsCast;
use web_sys::CanvasRenderingContext2d;

use crate::{
    js,
    state::{App, use_app},
};

/// The player, in either mode.
#[derive(Clone, PartialEq, Default)]
pub struct Me {
    pub hp: u32,
    /// Only the arena shows it.
    pub max_hp: Option<u32>,
    pub low: bool,
    /// `None` while reloading.
    pub ammo: Option<u32>,
    pub aimed: bool,
}

#[derive(Clone, PartialEq, Default)]
pub struct ArenaView {
    pub level: u32,
    /// Percent of the way to the next level.
    pub xp: f32,
    pub gun: usize,
    pub rank: usize,
    pub kills: u32,
    /// Fighter and level, best first.
    pub board: Vec<(usize, u32)>,
}

#[derive(Clone, PartialEq, Default)]
pub struct LoopView {
    pub left: f32,
    pub late: bool,
    pub wave: usize,
    pub attempt: usize,
    pub enemies: usize,
}

#[derive(Clone, PartialEq)]
pub struct News {
    pub id: u32,
    pub text: String,
    pub mine: bool,
}

/// The HUD's contents. Written every frame, but only changes reach the page.
#[derive(Clone, Copy)]
pub struct Hud {
    pub me: RwSignal<Me>,
    pub arena: RwSignal<ArenaView>,
    pub looped: RwSignal<LoopView>,
    pub tags: RwSignal<Vec<Tag>>,
    /// Large and small line in the middle.
    pub say: RwSignal<(String, String)>,
    pub feed: RwSignal<Vec<News>>,
}

/// Set a signal only when the value is new.
fn put<T: PartialEq + Send + Sync + 'static>(signal: RwSignal<T>, value: T) {
    if signal.with_untracked(|old| *old != value) {
        signal.set(value);
    }
}

impl Hud {
    pub fn new() -> Self {
        Self {
            me: RwSignal::default(),
            arena: RwSignal::default(),
            looped: RwSignal::default(),
            tags: RwSignal::default(),
            say: RwSignal::default(),
            feed: RwSignal::default(),
        }
    }

    pub fn say(&self, big: impl Into<String>, small: impl Into<String>) {
        put(self.say, (big.into(), small.into()));
    }

    pub fn show_arena(&self, io: &io::Io) {
        let me = &io.who[0];
        let max = io::max_hp(me.level);
        put(self.me, Me {
            hp: me.hp.max(0.0).ceil() as u32,
            max_hp: Some(max as u32),
            low: me.hp / max <= 0.3,
            ammo: (me.reload == 0).then_some(me.ammo),
            aimed: io.aimed(0),
        });
        let mut board: Vec<_> = (0..io.who.len()).collect();
        board.sort_by(|&a, &b| io.who[b].score().total_cmp(&io.who[a].score()));
        // The best five, or the best four and the player.
        let mine = board.iter().position(|&i| i == 0).unwrap_or(0);
        if mine > 4 {
            board[4] = 0;
        }
        board.truncate(5);
        put(self.arena, ArenaView {
            level: me.level,
            xp: if me.level == io::MAX_LEVEL { 100.0 } else { me.xp as f32 / io::need(me.level) as f32 * 100.0 },
            gun: io::gun_at(me.level),
            rank: io.rank(0),
            kills: me.kills,
            board: board.into_iter().map(|i| (i, io.who[i].level)).collect(),
        });
    }

    pub fn show_loop(&self, s: &Sim, aimed: bool) {
        put(self.me, Me {
            hp: s.player.hp.max(0.0).round() as u32,
            max_hp: None,
            low: s.player.hp <= 30.0,
            ammo: (s.player.reload == 0).then_some(s.player.ammo),
            aimed,
        });
        let left = s.limit.saturating_sub(s.view_tick()) as f32 * sim::DT;
        put(self.looped, LoopView {
            left,
            late: s.phase == Phase::Playing && left < 5.0,
            wave: s.wave,
            attempt: (s.ghosts.len() + 1).min(MAX_LOOPS),
            enemies: s.alive(),
        });
    }
}

#[component]
pub fn HudView() -> impl IntoView {
    let app = use_app();
    let Hud { me, arena, looped, tags, say, feed } = app.hud;
    let board = Memo::new(move |_| arena.with(|a| a.board.clone()));
    let name_tag = move |fighter: usize| {
        let tag = Memo::new(move |_| tags.with(|t| t.iter().find(|t| t.fighter == fighter).copied()));
        let style = move || match tag.get() {
            Some(t) => format!(
                "transform:translate({:.2}vw,{:.2}vh) scale({:.3})",
                t.x * 100.0,
                t.y * 100.0,
                (1.15 - t.dist / 70.0).clamp(0.7, 1.1)
            ),
            None => "display:none".into(),
        };
        let level = move || tag.get().map(|t| t.level);
        let health = move || format!("width:{:.0}%", tag.get().map_or(0.0, |t| t.health * 100.0));
        view! {
            <div class="tag" style=style>
                <span>{io::NAMES[fighter]} " · " {level}</span>
                <u><i style=health></i></u>
            </div>
        }
    };
    let seconds = move |i: usize| view! { <i class:on=move || (i as f32) < looped.with(|l| l.left)></i> };
    view! {
        <div id="hud" class:off=move || !app.running.get()>
            <div id="back"></div><div id="hurt"></div><div id="flash"></div>
            <canvas id="map" width="300" height="300" node_ref=app.map></canvas>
            <div id="tags" class="arn">{(1..io::FIGHTERS).map(name_tag).collect_view()}</div>
            <div id="top" class="arn">
                <div id="lv" class="num">"Level " {move || arena.with(|a| a.level)}</div>
                <div id="xp"><i style=move || format!("width:{:.1}%", arena.with(|a| a.xp))></i></div>
                <div class="info">
                    <span>{move || io::GUNS[arena.with(|a| a.gun)].name}</span>
                    <span>"Rank " {move || arena.with(|a| a.rank)}</span>
                    <span>"Kills " {move || arena.with(|a| a.kills)}</span>
                </div>
            </div>
            <ol id="board" class="arn">
                {move || board.get().into_iter().map(|(i, level)| view! {
                    <li class:me=i == 0><b>{level}</b>{io::NAMES[i]}</li>
                }).collect_view()}
            </ol>
            <div id="feed" class="arn">
                <For each=move || feed.get() key=|n| n.id let:n><span class:mine=n.mine>{n.text}</span></For>
            </div>
            <div id="ltop" class="loop">
                <div id="time" class="num" class:late=move || looped.with(|l| l.late)>{move || format!("{:.1}", looped.with(|l| l.left))}</div>
                <div id="secs" class:late=move || looped.with(|l| l.late)>{(0..20).map(seconds).collect_view()}</div>
                <div class="info">
                    <span>"Wave " {move || looped.with(|l| l.wave) + 1} "/" {Sim::wave_count()}</span>
                    <span>"Loop " {move || looped.with(|l| l.attempt)} "/" {MAX_LOOPS}</span>
                    <span>"Enemies " {move || looped.with(|l| l.enemies)}</span>
                </div>
            </div>
            <svg id="cross" viewBox="0 0 26 26" class:aim=move || me.with(|m| m.aimed)><path d="M13 1v7M13 18v7M1 13h7M18 13h7"/></svg>
            <svg id="mark" viewBox="0 0 40 40"><path d="M5 5l9 9M35 5l-9 9M5 35l9-9M35 35l-9-9"/></svg>
            <div id="hurtdir"></div>
            <div id="say" aria-live="polite"><b>{move || say.with(|s| s.0.clone())}</b><span>{move || say.with(|s| s.1.clone())}</span></div>
            <div id="hp" class="stat" class:low=move || me.with(|m| m.low)>
                <span class="num">{move || me.with(|m| m.hp)}</span>
                <span>{move || me.with(|m| m.max_hp.map(|m| format!("/{m} ")))} "health"</span>
            </div>
            <div id="gun" class="stat">
                <span class="num">{move || me.with(|m| m.ammo.map_or("–".into(), |a| a.to_string()))}</span>
                <span>{move || me.with(|m| if m.ammo.is_some() { "rounds" } else { "reloading" })}</span>
            </div>
            <button id="fullBtn" aria-label=move || if app.is_full.get() { "Exit fullscreen" } else { "Fullscreen" }
                on:click=move |_| app.toggle_fullscreen()>
                <svg viewBox="0 0 24 24"><path d=move || if app.is_full.get() {
                    "M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5"
                } else {
                    "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"
                }/></svg>
            </button>
            <button id="menuBtn" aria-label="Pause" on:click=move |_| app.pause()>
                <svg viewBox="0 0 24 24"><path d="M8 5v14M16 5v14"/></svg>
            </button>
        </div>
    }
}

// ---- minimap ----

const SIZE: f64 = 300.0;
/// Pixels per metre.
const ZOOM: f64 = SIZE / 48.0;
const INK: &str = "#2b0d1c";
const TEAL: &str = "#0b9a9a";
const RED: &str = "#d3163a";
const WALL: &str = "#99453d";

fn px(metres: f32) -> f64 {
    (metres as f64 + 24.0) * ZOOM
}

/// Draw on the map at a place, turned by `yaw`.
fn at(c: &CanvasRenderingContext2d, pos: sim::Vec3, yaw: f32, draw: impl FnOnce()) {
    c.save();
    let _ = c.translate(px(pos.x), px(pos.z));
    let _ = c.rotate(-yaw as f64);
    c.begin_path();
    draw();
    c.fill();
    c.restore();
}

fn arrow(c: &CanvasRenderingContext2d, pos: sim::Vec3, yaw: f32, color: &str, q: f64) {
    c.set_fill_style_str(color);
    at(c, pos, yaw, || {
        c.move_to(0.0, -q * 1.2);
        c.line_to(q * 0.8, q);
        c.line_to(-q * 0.8, q);
    });
}

fn dot(c: &CanvasRenderingContext2d, pos: sim::Vec3, r: f64) {
    at(c, pos, 0.0, || {
        let _ = c.arc(0.0, 0.0, r, 0.0, std::f64::consts::TAU);
    });
}

pub fn draw_map(app: App, yaw: f64) {
    let Some(canvas) = app.map.get_untracked() else { return };
    let Some(c) = canvas.get_context("2d").ok().flatten().and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok()) else { return };
    c.clear_rect(0.0, 0.0, SIZE, SIZE);
    c.set_fill_style_str("#ffe9cfcc");
    c.fill_rect(0.0, 0.0, SIZE, SIZE);
    c.save();
    game::with(|g| {
        let (me, solids) = match g.mode {
            Mode::Arena => (g.io.who[0].pos, &g.io.solids),
            Mode::Loop => (g.sim.player.pos, &g.sim.solids),
        };
        if g.mode == Mode::Arena {
            // Centred on the player and turned with them: up is ahead.
            let _ = c.translate(SIZE / 2.0, SIZE / 2.0);
            let _ = c.rotate(yaw);
            let _ = c.translate(-px(me.x), -px(me.z));
            c.set_stroke_style_str(WALL);
            c.set_line_width(5.0);
            let side = io::HALF as f64 * 2.0 * ZOOM;
            c.stroke_rect(px(-io::HALF), px(-io::HALF), side, side);
        }
        for s in solids {
            c.set_fill_style_str(if s.max.y > 2.5 { WALL } else { "#d99a78" });
            c.fill_rect(px(s.min.x), px(s.min.z), (s.max.x - s.min.x) as f64 * ZOOM, (s.max.z - s.min.z) as f64 * ZOOM);
        }
        match g.mode {
            Mode::Arena => {
                c.set_fill_style_str(TEAL);
                for o in &g.io.orbs {
                    c.fill_rect(px(o.pos.x) - 3.0, px(o.pos.z) - 3.0, 6.0, 6.0);
                }
                c.set_fill_style_str(RED);
                for f in g.io.who.iter().skip(1).filter(|f| f.alive()) {
                    dot(&c, f.pos, 9.0);
                }
                arrow(&c, me, g.io.who[0].yaw, INK, 13.0);
            }
            Mode::Loop => {
                let t = g.sim.view_tick();
                c.set_fill_style_str(RED);
                for e in g.sim.enemies.iter().filter(|e| e.visible_at(t)) {
                    let pos = e.spec.pos(t);
                    match e.spec.kind {
                        Kind::Drone => dot(&c, pos, 9.0),
                        Kind::Crawler => dot(&c, pos, 6.0),
                        Kind::Shield => at(&c, pos, e.yaw, || {
                            c.rect(-10.0, -4.0, 20.0, 13.0);
                            c.rect(-14.0, -10.0, 28.0, 5.0);
                        }),
                    }
                }
                for f in g.sim.ghosts.iter().filter_map(|g| g.get(t as usize)) {
                    arrow(&c, f.pos, f.yaw, TEAL, 10.0);
                }
                arrow(&c, me, g.sim.player.yaw, INK, 13.0);
            }
        }
    });
    c.restore();
}

// ---- one-off animations ----

/// Show the element `id` and let it fade.
pub fn pulse(id: &str, ms: f64, peak: f64) {
    js::animate(id, &format!(r#"[{{"opacity":{peak}}},{{"opacity":0}}]"#), ms);
}

/// The tick around the crosshair after a hit.
pub fn hit_mark(kill: bool) {
    if let Some(e) = document().get_element_by_id("mark") {
        let _ = e.set_attribute("class", if kill { "kill" } else { "" });
    }
    let (size, ms) = if kill { (1.5, 380.0) } else { (1.0, 180.0) };
    js::animate("mark", &format!(r#"[{{"opacity":1,"transform":"scale({size})"}},{{"opacity":0,"transform":"scale(.8)"}}]"#), ms);
}

/// Point to where the damage came from, in radians clockwise from straight ahead.
pub fn hurt_from(angle: f32) {
    pulse("hurt", 450.0, 1.0);
    let turn = format!("rotate({angle}rad)");
    js::animate("hurtdir", &format!(r#"[{{"opacity":1,"transform":"{turn}"}},{{"opacity":0,"transform":"{turn}"}}]"#), 900.0);
}
