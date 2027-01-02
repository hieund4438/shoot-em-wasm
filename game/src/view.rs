//! Draws the simulation. Nothing in here changes the outcome of a run.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster},
    log::LogPlugin,
    math::Affine2,
    pbr::{DistanceFog, FogFalloff},
    post_process::bloom::Bloom,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    winit::{UpdateMode, WinitSettings},
};
use sim::{ARENA, DT, EYE, Event, Kind, MAX_LOOPS, Phase, knife, raid::{MAPS, Reach}};

use crate::{Lens, Mode, guns, mesh::{Paint, SIDE}, view_dust, view_io, view_raid, view_town, with};

const SKY: Color = Color::srgb(0.96, 0.76, 0.56);

/// Draws everything that stands on a map, under the given root.
type Build = fn(&mut Commands, &mut Assets<Mesh>, &mut Assets<StandardMaterial>, &mut Assets<Image>, Entity);

/// How a place looks.
struct Look {
    /// Tint and pattern of the floor.
    ground: (Color, Paint),
    /// A map that draws its own buildings and props. Without one, each solid is a plain box and
    /// the edge gets a wall.
    build: Option<Build>,
}

/// The loop, the arena and any map without a look of its own.
const PLAIN: Look = Look { ground: (Color::srgb(0.90, 0.72, 0.54), tiles), build: None };

/// The look of each map in [`MAPS`], in the same order.
static LOOKS: [Look; MAPS.len()] = [
    PLAIN,
    Look { ground: (Color::srgb(0.72, 0.62, 0.52), view_town::cobbles), build: Some(view_town::setup) },
    Look { ground: (Color::srgb(0.88, 0.76, 0.56), view_dust::sand), build: Some(view_dust::setup) },
    Look { ground: (Color::srgb(0.86, 0.72, 0.52), view_dust::sand), build: Some(view_dust::setup_medina) },
    Look { ground: (Color::srgb(0.70, 0.64, 0.56), view_town::cobbles), build: Some(view_town::setup_serra) },
];

#[derive(Resource)]
struct Low(bool);

#[derive(Resource, Default)]
pub struct Clock {
    pub acc: f32,
    /// Player position before the latest tick, for smooth drawing between ticks.
    prev: Vec3,
    kick: f32,
    shake: f32,
    pub time: f32,
}

#[derive(Resource)]
pub struct Kit {
    pub cube: Handle<Mesh>,
    pub ball: Handle<Mesh>,
    pub ring: Handle<Mesh>,
    pub cone: Handle<Mesh>,
    pub pill: Handle<Mesh>,
    pub beam: Handle<Mesh>,
    pub orb: Handle<Mesh>,
    pub dark: Handle<StandardMaterial>,
    pub red: Handle<StandardMaterial>,
    pub hot: Handle<StandardMaterial>,
    pub steel: Handle<StandardMaterial>,
    pub weak: Handle<StandardMaterial>,
    pub ghost: Handle<StandardMaterial>,
    pub teal: Handle<StandardMaterial>,
    pub mark: Handle<StandardMaterial>,
    pub dial_off: Handle<StandardMaterial>,
    pub trace_me: Handle<StandardMaterial>,
    pub trace_ghost: Handle<StandardMaterial>,
    pub white: Handle<StandardMaterial>,
    pub metal: Handle<StandardMaterial>,
    pub blade: Handle<StandardMaterial>,
    pub wood: Handle<StandardMaterial>,
    pub cream: Handle<StandardMaterial>,
    pub olive: Handle<StandardMaterial>,
    pub shirts: Vec<Handle<StandardMaterial>>,
}

/// Parents of everything that belongs to one mode only, or to one map of the bomb mode.
#[derive(Component)]
pub struct Root(Mode, Option<usize>);
#[derive(Component)]
struct Sun;
#[derive(Component)]
struct Eye;
/// First-person gun; holds the model it shows now.
#[derive(Component)]
struct Gun(Option<usize>);
#[derive(Component)]
struct Flash;
/// Floor marker for one second of the loop.
#[derive(Component)]
struct Dial(u32);
#[derive(Component)]
struct Foe(usize);
/// Column of light where an enemy is about to appear.
#[derive(Component)]
struct Omen(usize);
#[derive(Component)]
pub struct Spin(pub Vec3);
#[derive(Component)]
struct Ghost(usize);
#[derive(Component)]
struct Leg(usize, f32);
#[derive(Component)]
struct Shot(usize);
#[derive(Component)]
struct Fx {
    vel: Vec3,
    age: f32,
    life: f32,
    size: Vec3,
}

pub fn app(window: Window, low: bool) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: Some(window), ..default() })
            .set(LogPlugin { level: bevy::log::Level::WARN, ..default() }),
    )
    .insert_resource(WinitSettings {
        focused_mode: UpdateMode::Continuous,
        unfocused_mode: UpdateMode::Continuous,
    })
    .insert_resource(ClearColor(SKY))
    .insert_resource(DirectionalLightShadowMap { size: 2048 })
    .insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.95, 0.84, 0.95),
        brightness: 1500.0,
        ..default()
    })
    .insert_resource(Low(low))
    .init_resource::<Clock>()
    .add_systems(Startup, setup)
    .add_systems(
        Update,
        (
            advance,
            (camera, gun, sky, roots, reach, fx, spin),
            (foes, omens, ghosts, legs, shots).run_if(|| with(|g| g.mode == Mode::Loop)),
            (view_io::bots, view_io::guns).run_if(|| with(|g| g.mode != Mode::Loop)),
            view_io::orbs.run_if(|| with(|g| g.mode == Mode::Arena)),
            (view_raid::bomb, view_raid::drops).run_if(|| with(|g| g.mode == Mode::Raid)),
        )
            .chain(),
    );
    app
}

fn setup(
    mut cmd: Commands,
    low: Res<Low>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut matte = |r: f32, g: f32, b: f32| {
        mats.add(StandardMaterial {
            base_color: Color::srgb(r, g, b),
            perceptual_roughness: 0.92,
            reflectance: 0.2,
            ..default()
        })
    };
    let clay = matte(0.76, 0.40, 0.29);
    let cream = matte(0.95, 0.85, 0.70);
    let brick = matte(0.72, 0.43, 0.38);
    let dark = matte(0.20, 0.07, 0.14);
    let steel = matte(0.36, 0.13, 0.22);
    let dial_off = matte(0.70, 0.52, 0.38);
    let mesa = matte(0.86, 0.55, 0.42);
    let metal = matte(0.31, 0.29, 0.33);
    let blade = matte(0.80, 0.82, 0.86);
    let wood = matte(0.56, 0.28, 0.13);
    let container = matte(0.33, 0.45, 0.56);
    let olive = matte(0.40, 0.41, 0.24);
    let shirts = [
        (0.86, 0.20, 0.22), (0.16, 0.42, 0.78), (0.98, 0.74, 0.16), (0.20, 0.58, 0.36),
        (0.55, 0.26, 0.68), (0.95, 0.46, 0.62), (0.12, 0.62, 0.66), (0.92, 0.48, 0.12),
        (0.36, 0.30, 0.62), (0.62, 0.72, 0.18), (0.94, 0.92, 0.88),
    ]
    .map(|(r, g, b)| matte(r, g, b))
    .to_vec();

    let mut glow = |r: f32, g: f32, b: f32, power: f32, alpha: f32| {
        mats.add(StandardMaterial {
            base_color: Color::srgba(r, g, b, alpha),
            emissive: LinearRgba::rgb(r * r * power, g * g * power, b * b * power),
            alpha_mode: if alpha < 1.0 { AlphaMode::Blend } else { AlphaMode::Opaque },
            perceptual_roughness: 0.6,
            ..default()
        })
    };
    let kit = Kit {
        cube: meshes.add(Cuboid::from_length(1.0)),
        ball: meshes.add(Sphere::new(1.0).mesh().ico(3).unwrap()),
        ring: meshes.add(Torus { minor_radius: 0.12, major_radius: 0.85 }),
        cone: meshes.add(Cone { radius: 0.5, height: 1.0 }),
        pill: meshes.add(Capsule3d::new(0.5, 1.0)),
        orb: meshes.add(Sphere::new(1.0).mesh().ico(0).unwrap()),
        beam: meshes.add(Cylinder::new(0.5, 1.0)),
        red: glow(0.93, 0.12, 0.16, 1.2, 1.0),
        hot: glow(0.92, 0.04, 0.20, 1.6, 1.0),
        weak: glow(1.0, 0.78, 0.15, 5.0, 1.0),
        ghost: glow(0.05, 0.62, 0.64, 0.7, 0.62),
        teal: glow(0.08, 0.80, 0.78, 2.4, 1.0),
        mark: glow(0.95, 0.10, 0.20, 1.5, 0.28),
        trace_me: glow(1.0, 0.95, 0.75, 5.0, 0.85),
        trace_ghost: glow(0.10, 0.85, 0.85, 3.0, 0.6),
        white: glow(1.0, 0.95, 0.85, 8.0, 1.0),
        dark,
        steel,
        dial_off,
        metal,
        blade,
        wood,
        olive,
        cream: cream.clone(),
        shirts,
    };

    let loop_root = cmd.spawn((Root(Mode::Loop, None), Transform::default(), Visibility::Hidden)).id();
    let io_root = cmd.spawn((Root(Mode::Arena, None), Transform::default(), Visibility::Hidden)).id();
    let raid_root = cmd.spawn((Root(Mode::Raid, None), Transform::default(), Visibility::Hidden)).id();
    let maps: Vec<Entity> = (0..MAPS.len())
        .map(|k| cmd.spawn((Root(Mode::Raid, Some(k)), Transform::default(), Visibility::Hidden)).id())
        .collect();
    let world = cmd.spawn((Transform::default(), Visibility::default())).id();
    cmd.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(600.0, 600.0))),
        MeshMaterial3d(mesa.clone()),
        Transform::from_xyz(0.0, -0.3, 0.0),
    ));

    let slab =
        |cmd: &mut Commands, root: Entity, c: Vec3, size: Vec3, m: &Handle<StandardMaterial>| {
            cmd.spawn((
                ChildOf(root),
                Mesh3d(kit.cube.clone()),
                MeshMaterial3d(m.clone()),
                Transform::from_translation(c).with_scale(size),
            ));
        };
    let mut places = vec![(loop_root, ARENA, sim::solids(), &PLAIN), (io_root, sim::io::HALF, sim::io::solids(), &PLAIN)];
    for (k, (map, look)) in MAPS.iter().zip(&LOOKS).enumerate() {
        let solids = match look.build {
            Some(build) => {
                build(&mut cmd, &mut meshes, &mut mats, &mut images, maps[k]);
                vec![]
            }
            None => (map.solids)(),
        };
        places.push((maps[k], map.half, solids, look));
        view_raid::paint_sites(&mut cmd, &kit, maps[k], &map.sites);
    }
    for (root, half, solids, look) in places {
        let (base_color, paint) = look.ground;
        // floor with a tile grid
        let floor = mats.add(StandardMaterial {
            base_color,
            base_color_texture: Some(images.add(texture(SIDE, paint))),
            uv_transform: Affine2::from_scale(Vec2::splat(half)),
            perceptual_roughness: 0.95,
            reflectance: 0.15,
            ..default()
        });
        cmd.spawn((
            ChildOf(root),
            Mesh3d(meshes.add(Plane3d::default().mesh().size(half * 2.0, half * 2.0))),
            MeshMaterial3d(floor),
        ));
        for s in solids {
            let (c, size) = ((s.min + s.max) / 2.0, s.max - s.min);
            let m = match size.y {
                y if y > 2.9 => &brick,
                // shipping containers, only on the big maps
                y if y > 2.5 => &container,
                _ => &clay,
            };
            slab(&mut cmd, root, c, size, m);
            // pale edge on top, so that every ledge reads from a distance
            slab(
                &mut cmd,
                root,
                Vec3::new(c.x, s.max.y - 0.06, c.z),
                Vec3::new(size.x + 0.08, 0.14, size.z + 0.08),
                &cream,
            );
        }
        for i in (0..4).filter(|_| look.build.is_none()) {
            let turn = Quat::from_rotation_y(i as f32 * FRAC_PI_2);
            for (y, h, extra, m) in [(1.6, 3.2, 0.0, &clay), (3.3, 0.3, 0.3, &cream)] {
                cmd.spawn((
                    ChildOf(root),
                    Mesh3d(kit.cube.clone()),
                    MeshMaterial3d(m.clone()),
                    Transform::from_translation(turn * Vec3::new(0.0, y, -half - 0.5))
                        .with_rotation(turn)
                        .with_scale(Vec3::new(half * 2.0 + 2.0, h, 1.0 + extra)),
                ));
            }
        }
    }
    // mesas on the horizon (kept well clear of the largest map's corners)
    for i in 0..18 {
        let a = i as f32 / 18.0 * TAU;
        let r = 98.0 + (i * 37 % 11) as f32 * 6.0;
        let h = 14.0 + (i * 53 % 13) as f32 * 2.6;
        let w = 16.0 + (i * 29 % 7) as f32 * 3.0;
        slab(&mut cmd, world, Vec3::new(a.cos() * r, h / 2.0 - 1.0, a.sin() * r), Vec3::new(w, h, w), &mesa);
    }

    // core crystal and the twenty floor markers
    cmd.spawn((
        ChildOf(loop_root),
        Spin(Vec3::new(0.0, 0.9, 0.0)),
        Mesh3d(meshes.add(Sphere::new(0.62).mesh().ico(0).unwrap())),
        MeshMaterial3d(kit.teal.clone()),
        Transform::from_xyz(0.0, 1.9, 0.0),
    ));
    for i in 0..20 {
        let turn = Quat::from_rotation_y(-(i as f32) / 20.0 * TAU);
        cmd.spawn((
            ChildOf(loop_root),
            Dial(i),
            Mesh3d(kit.cube.clone()),
            MeshMaterial3d(kit.dial_off.clone()),
            NotShadowCaster,
            Transform::from_translation(turn * Vec3::new(0.0, 0.0, -2.7))
                .with_rotation(turn)
                .with_scale(Vec3::new(0.3, 0.06, if i % 5 == 0 { 1.5 } else { 0.9 })),
        ));
    }

    cmd.spawn((
        Sun,
        DirectionalLight {
            color: Color::srgb(1.0, 0.90, 0.74),
            illuminance: 7500.0,
            shadow_maps_enabled: !low.0,
            ..default()
        },
        shadows(&Reach::SMALL),
        Transform::default(),
    ));

    let mut cam = cmd.spawn((
        Eye,
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection { near: 0.05, ..default() }),
        Tonemapping::KhronosPbrNeutral,
        fog(&Reach::SMALL),
        if low.0 { Msaa::Off } else { Msaa::Sample4 },
        Transform::default(),
    ));
    if !low.0 {
        cam.insert((Hdr, Bloom { intensity: 0.12, ..Bloom::NATURAL }));
    }
    cam.with_child((Gun(None), Transform::default(), Visibility::default()));
    view_io::setup(&mut cmd, &kit, io_root, raid_root);
    view_raid::setup(&mut cmd, &kit, raid_root);

    for i in 0..MAX_LOOPS {
        cmd.spawn((ChildOf(loop_root), Ghost(i), Transform::default(), Visibility::Hidden)).with_children(|g| {
            let mut part = |mesh: &Handle<Mesh>, p: [f32; 3], s: [f32; 3]| {
                g.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(kit.ghost.clone()),
                    Transform::from_translation(p.into()).with_scale(s.into()),
                ))
                .id()
            };
            part(&kit.pill, [0.0, 1.12, 0.0], [0.46, 0.36, 0.32]);
            part(&kit.ball, [0.0, 1.62, 0.0], [0.17, 0.19, 0.18]);
            part(&kit.cube, [0.2, 1.35, -0.35], [0.08, 0.11, 0.65]);
            part(&kit.cube, [0.21, 1.25, -0.1], [0.11, 0.11, 0.4]);
            for side in [-1.0, 1.0] {
                g.spawn((Leg(i, side), Transform::from_xyz(0.11 * side, 0.85, 0.0), Visibility::default()))
                    .with_child((
                        Mesh3d(kit.pill.clone()),
                        MeshMaterial3d(kit.ghost.clone()),
                        Transform::from_xyz(0.0, -0.42, 0.0).with_scale(Vec3::new(0.17, 0.42, 0.18)),
                    ));
            }
        });
    }
    for i in 0..48 {
        cmd.spawn((
            ChildOf(loop_root),
            Shot(i),
            Mesh3d(kit.ball.clone()),
            MeshMaterial3d(kit.hot.clone()),
            NotShadowCaster,
            Transform::from_scale(Vec3::splat(0.17)),
            Visibility::Hidden,
        ));
    }
    cmd.insert_resource(kit);
}

fn tiles(x: usize, y: usize) -> u8 {
    if x < 2 || y < 2 { 188 } else { 240 + ((x * 7 + y * 13 + x * y) % 9) as u8 }
}

/// A square grey texture that repeats.
pub fn texture(side: usize, paint: fn(usize, usize) -> u8) -> Image {
    let mut px = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            let v = paint(x, y);
            px.extend([v, v, v, 255]);
        }
    }
    let size = Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 1 };
    let mut img = Image::new(
        size,
        TextureDimension::D2,
        px,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    img
}

/// Runs the simulation and turns its events into tracers, sparks and page events.
fn advance(mut cmd: Commands, time: Res<Time>, kit: Res<Kit>, mut clock: ResMut<Clock>) {
    let events = with(|g| {
        // A match on a LAN server goes on behind the menu.
        if g.paused && g.lan.is_none() {
            clock.prev = g.sim.player.pos;
            clock.acc = 0.0;
            return vec![];
        }
        clock.time += time.delta_secs();
        clock.acc += time.delta_secs().min(0.1);
        while clock.acc >= DT {
            clock.acc -= DT;
            clock.prev = g.sim.player.pos;
            g.tick();
            if g.sim.player.pos.distance(clock.prev) > 1.0 {
                clock.prev = g.sim.player.pos;
            }
        }
        let events = match g.mode {
            Mode::Loop => std::mem::take(&mut g.sim.events),
            Mode::Arena => std::mem::take(&mut g.io.events),
            Mode::Raid => {
                let events = g.raid.events_for(0);
                g.raid.events.clear();
                events
            }
        };
        for e in &events {
            g.hear(e);
        }
        events
    });

    let seed = clock.time;
    let mut spark = |at: Vec3, n: u32, speed: f32, size: f32, m: &Handle<StandardMaterial>| {
        for i in 0..n {
            let a = i as f32 * 2.399 + seed;
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - y * y).sqrt();
            let v = Vec3::new(a.cos() * r, y + 0.4, a.sin() * r);
            cmd.spawn((
                Fx {
                    vel: v * speed * (0.6 + 0.4 * (a * 5.0).sin()),
                    age: 0.0,
                    life: 0.45,
                    size: Vec3::splat(size),
                },
                Mesh3d(kit.cube.clone()),
                MeshMaterial3d(m.clone()),
                NotShadowCaster,
                Transform::from_translation(at).with_scale(Vec3::splat(size)),
            ));
        }
    };
    let mut tracers = vec![];
    for e in events {
        match e {
            Event::Shot { from, to, ghost, .. } => {
                if !ghost {
                    clock.kick = 1.0;
                }
                tracers.push((from, to, ghost));
            }
            Event::Hit { at, ghost } => {
                spark(at, 5, 4.0, 0.08, if ghost { &kit.teal } else { &kit.hot })
            }
            Event::Blocked { at, .. } => spark(at, 5, 5.0, 0.06, &kit.white),
            Event::Kill { at, ghost, .. } => {
                spark(at, 16, 8.0, 0.26, &kit.dark);
                spark(at, 12, 6.0, 0.16, if ghost { &kit.teal } else { &kit.hot });
            }
            Event::Hurt { .. } => clock.shake = 1.0,
            Event::LevelUp { .. } => {
                let at = with(|g| g.io.who[0].pos);
                spark(at + Vec3::Y * 0.6, 24, 6.0, 0.12, &kit.weak);
            }
            Event::Exploded { at } => {
                clock.shake = 1.0;
                spark(at + Vec3::Y, 60, 26.0, 0.9, &kit.weak);
                spark(at + Vec3::Y, 50, 18.0, 1.2, &kit.hot);
                spark(at + Vec3::Y, 40, 12.0, 1.0, &kit.dark);
            }
            Event::Defused { at } => spark(at + Vec3::Y * 0.3, 20, 5.0, 0.08, &kit.teal),
            _ => {}
        }
    }
    let arena = with(|g| g.mode != Mode::Loop);
    for (from, to, ghost) in tracers {
        // Start at the gun, not between the eyes.
        let d = (to - from).normalize_or_zero();
        let side = d.cross(Vec3::Y).normalize_or_zero();
        let from = from + side * 0.17 - Vec3::Y * 0.15 + d * 0.7;
        let len = from.distance(to);
        let w = if ghost { 0.035 } else { 0.022 };
        let size = Vec3::new(w, w, len);
        cmd.spawn((
            Fx { vel: Vec3::ZERO, age: 0.0, life: 0.09, size },
            Mesh3d(kit.cube.clone()),
            MeshMaterial3d(if ghost && !arena { kit.trace_ghost.clone() } else { kit.trace_me.clone() }),
            NotShadowCaster,
            Transform::from_translation((from + to) / 2.0).looking_at(to, Vec3::Y).with_scale(size),
        ));
    }
}

fn camera(
    time: Res<Time>,
    mut clock: ResMut<Clock>,
    mut eye: Single<(&mut Transform, &mut Projection), With<Eye>>,
) {
    clock.shake = (clock.shake - time.delta_secs() * 4.0).max(0.0);
    let (pos, yaw, pitch) = with(|g| {
        if g.mode == Mode::Arena {
            let me = &g.io.who[0];
            let at = me.prev.lerp(me.pos, clock.acc / DT);
            if !me.alive() {
                // Lie where you fell, watching whoever did it.
                let by = &g.io.who[g.io.killer];
                return (at - Vec3::Y * 0.9, sim::yaw_of(by.pos - at), 0.12);
            }
            let live = !g.paused;
            let (yaw, pitch) = if live { (g.input.yaw, g.input.pitch) } else { (me.yaw, me.pitch) };
            return (at, yaw + me.recoil.x, pitch + me.recoil.y);
        }
        if g.mode == Mode::Raid {
            let who = g.raid.watched();
            let u = &g.raid.units[who];
            let at = u.prev.lerp(u.pos, clock.acc / DT);
            if !u.alive() {
                return (at - Vec3::Y * 0.9, u.yaw, 0.12);
            }
            if who == 0 && !g.paused {
                return (at, g.input.yaw + u.recoil.x, g.input.pitch + u.recoil.y);
            }
            let (yaw, pitch) = u.aim();
            return (at, yaw, pitch);
        }
        let s = &g.sim;
        if s.phase == Phase::Rewind {
            // Fly back along your own path.
            if let Some(f) = s.rec.get(s.view_tick() as usize).or(s.rec.last()) {
                return (f.pos, f.yaw, f.pitch);
            }
        }
        let a = clock.acc / DT;
        let live = matches!(s.phase, Phase::Ready | Phase::Playing) && !g.paused;
        let (yaw, pitch) =
            if live { (g.input.yaw, g.input.pitch) } else { (s.player.yaw, s.player.pitch) };
        (clock.prev.lerp(s.player.pos, a), yaw, pitch)
    });
    let (t, proj) = &mut *eye;
    t.translation = pos + Vec3::Y * EYE;
    let roll = clock.shake * 0.05 * (clock.time * 45.0).sin();
    t.rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch + clock.kick * 0.008, roll);
    if let Projection::Perspective(p) = &mut **proj {
        // Hold about 90 degrees across, but never squeeze or stretch the height too far.
        p.fov = (2.0 * (1.0 / p.aspect_ratio).atan()).clamp(0.95, 1.4);
        let lens =
            Lens { pos: t.translation, yaw, pitch, tan_y: (p.fov / 2.0).tan(), aspect: p.aspect_ratio };
        with(|g| g.lens = lens);
    }
}

fn gun(
    mut cmd: Commands,
    time: Res<Time>,
    kit: Res<Kit>,
    mut clock: ResMut<Clock>,
    gun: Single<(Entity, &mut Gun, &mut Transform, &mut Visibility)>,
    mut flash: Query<&mut Transform, (With<Flash>, Without<Gun>)>,
) {
    // `draw` and `swing` run from 1 to 0.
    let (reload, vel, show, model, draw, swing) = with(|g| match g.mode {
        Mode::Loop => {
            let p = &g.sim.player;
            let part = p.reload as f32 / sim::RELOAD as f32;
            (part, p.vel, g.sim.phase != Phase::Rewind, guns::LOOP_GUN, 0.0, 0.0)
        }
        Mode::Arena => {
            let p = &g.io.who[0];
            let part = p.reload as f32 / p.gun().reload as f32;
            let model = if p.knife { knife::MODEL } else { sim::io::gun_at(p.level) };
            (part, p.vel, p.alive(), model, p.draw as f32 / knife::DRAW as f32, p.swing())
        }
        Mode::Raid => {
            let u = &g.raid.units[g.raid.watched()];
            let part = if u.reload > 0 { u.reload as f32 / u.arm().gun.reload as f32 } else { 0.0 };
            (part, u.vel, u.alive(), u.arm().model, u.draw as f32 / knife::DRAW as f32, u.swing())
        }
    });
    let (id, mut held, mut t, mut vis) = gun.into_inner();
    if held.0 != Some(model) {
        held.0 = Some(model);
        cmd.entity(id).despawn_related::<Children>();
        guns::build(&mut cmd, &kit, id, model, false);
        cmd.spawn((
            ChildOf(id),
            Flash,
            Mesh3d(kit.ball.clone()),
            MeshMaterial3d(kit.white.clone()),
            NotShadowCaster,
            Transform::from_xyz(0.0, 0.02, guns::muzzle(model)).with_scale(Vec3::ZERO),
        ));
    }
    let k = clock.kick;
    clock.kick = (k - time.delta_secs() * 9.0).max(0.0);
    let dip = if reload > 0.0 { (reload * PI).sin() } else { 0.0 };
    let pace = Vec2::new(vel.x, vel.z).length() / 8.0;
    let bob = Vec2::new((clock.time * 9.0).sin(), (clock.time * 18.0).sin().abs()) * 0.010 * pace;
    t.translation = Vec3::new(0.22 + bob.x, -0.20 + bob.y - dip * 0.14, -0.58 + k * 0.05);
    t.rotation = Quat::from_euler(EulerRot::YXZ, 0.03, k * 0.08 - dip * 0.9, dip * 0.5);
    if draw > 0.0 {
        // Comes up from below.
        t.translation.y -= 0.22 * draw * draw;
        t.rotate_local_x(-0.7 * draw * draw);
    }
    if model == knife::MODEL {
        // Cuts across from the right: quickly there, slowly back.
        let (cut, back) = (((1.0 - swing) / 0.3).min(1.0), (swing / 0.7).min(1.0));
        let arc = if swing > 0.0 { (cut * PI / 2.0).sin() * back } else { 0.0 };
        t.translation += Vec3::new(-0.26 * arc, 0.05 * arc, -0.16 * arc);
        t.rotation *= Quat::from_euler(EulerRot::YXZ, 0.25 + 0.9 * arc, 0.35 - 0.3 * arc, -0.3 - 0.9 * arc);
    }
    *vis = if show { Visibility::Inherited } else { Visibility::Hidden };
    for mut f in &mut flash {
        f.scale = Vec3::splat(if k > 0.72 { 0.05 } else { 0.0 });
    }
}

fn roots(mut q: Query<(&Root, &mut Visibility)>) {
    let (mode, map) = with(|g| (g.mode, g.raid.map));
    for (r, mut v) in &mut q {
        v.set_if_neq(if r.0 == mode && r.1.is_none_or(|m| m == map) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

fn shadows(r: &Reach) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder { num_cascades: 1, maximum_distance: r.shadow, ..default() }.build()
}

fn fog(r: &Reach) -> DistanceFog {
    DistanceFog { color: SKY, falloff: FogFalloff::Linear { start: r.fog[0], end: r.fog[1] }, ..default() }
}

/// Fog and shadows reach as far as the map being played needs.
fn reach(
    mut now: Local<Option<Reach>>,
    mut sun: Single<&mut CascadeShadowConfig, With<Sun>>,
    mut eye: Single<&mut DistanceFog, With<Eye>>,
) {
    let want = with(|g| if g.mode == Mode::Raid { g.raid.map().reach } else { Reach::SMALL });
    if *now != Some(want) {
        *now = Some(want);
        **sun = shadows(&want);
        **eye = fog(&want);
    }
}

/// The sun crosses the sky once per loop, so shadows are a clock too, and run back on a rewind.
fn sky(
    kit: Res<Kit>,
    mut sun: Single<&mut Transform, With<Sun>>,
    mut dials: Query<(&Dial, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    // In the arena a day takes ten minutes, there and back.
    let secs = with(|g| match g.mode {
        Mode::Loop => g.sim.view_tick() as f32 * DT,
        Mode::Arena => 10.0 - 9.0 * (g.io.tick as f32 * DT / 600.0 * TAU).cos(),
        Mode::Raid => 7.0,
    });
    let a = 0.6 + secs / 20.0 * 1.9;
    let from = Vec3::new(a.cos() * 0.9, 0.75, a.sin() * 0.9);
    **sun = Transform::from_translation(from).looking_at(Vec3::ZERO, Vec3::Y);
    for (d, mut m) in &mut dials {
        let want = if (d.0 as f32) < secs { &kit.teal } else { &kit.dial_off };
        if m.0 != *want {
            m.0 = want.clone();
        }
    }
}

fn foes(
    mut cmd: Commands,
    kit: Res<Kit>,
    clock: Res<Clock>,
    mut wave: Local<Option<usize>>,
    mut foes: Query<(Entity, &Foe, &mut Transform, &mut Visibility)>,
    omens: Query<Entity, With<Omen>>,
    roots: Query<(Entity, &Root)>,
) {
    let Some((root, _)) = roots.iter().find(|(_, r)| r.0 == Mode::Loop) else { return };
    let now = with(|g| g.sim.wave);
    if *wave != Some(now) {
        *wave = Some(now);
        for (e, ..) in &foes {
            cmd.entity(e).despawn();
        }
        for e in &omens {
            cmd.entity(e).despawn();
        }
        with(|g| {
            for (i, e) in g.sim.enemies.iter().enumerate() {
                spawn_foe(&mut cmd, &kit, root, i, e.spec.kind);
                let at = e.spec.pos(e.spec.delay);
                cmd.spawn((
                    ChildOf(root),
                    Omen(i),
                    Mesh3d(kit.beam.clone()),
                    MeshMaterial3d(kit.mark.clone()),
                    NotShadowCaster,
                    Transform::from_xyz(at.x, 4.0, at.z).with_scale(Vec3::new(0.0, 8.0, 0.0)),
                    Visibility::Hidden,
                ));
            }
        });
        return;
    }
    with(|g| {
        let s = &g.sim;
        let t = s.view_tick();
        let part = if s.phase == Phase::Playing { clock.acc / DT } else { 0.0 };
        for (_, foe, mut tr, mut vis) in &mut foes {
            let Some(e) = s.enemies.get(foe.0) else { continue };
            if !e.visible_at(t) {
                *vis = Visibility::Hidden;
                continue;
            }
            *vis = Visibility::Inherited;
            let (a, b) = (e.spec.pos(t), e.spec.pos(t + 1));
            tr.translation = a.lerp(b, part);
            let mut size = 1.0;
            if e.spec.delay > 0 {
                size = ((t - e.spec.delay) as f32 / 18.0).min(1.0);
            }
            if let Some(h) = e.hit_at {
                let since = t.saturating_sub(h) as f32;
                size *= 1.0 + 0.22 * (1.0 - since / 7.0).max(0.0);
            }
            tr.scale = Vec3::splat(size);
            let yaw = match e.spec.kind {
                Kind::Shield => e.yaw,
                Kind::Crawler if a.distance(b) > 0.001 => sim::yaw_of(b - a),
                Kind::Crawler => sim::yaw_of(-a) + (clock.time * 30.0).sin() * 0.08,
                Kind::Drone => {
                    tr.translation.y += (clock.time * 2.5 + foe.0 as f32).sin() * 0.08;
                    sim::yaw_of(s.player.pos - a)
                }
            };
            tr.rotation = Quat::from_rotation_y(yaw);
        }
    });
}

fn spawn_foe(cmd: &mut Commands, kit: &Kit, root: Entity, i: usize, kind: Kind) {
    cmd.spawn((ChildOf(root), Foe(i), Transform::default(), Visibility::Hidden)).with_children(|c| {
        let mut part = |mesh: &Handle<Mesh>, m: &Handle<StandardMaterial>, t: Transform| {
            c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), t)).id()
        };
        let at = Transform::from_xyz;
        match kind {
            Kind::Drone => {
                part(&kit.ball, &kit.dark, at(0.0, 0.0, 0.0).with_scale(Vec3::splat(0.5)));
                part(&kit.ball, &kit.hot, at(0.0, 0.0, -0.36).with_scale(Vec3::splat(0.21)));
                for x in [-1.0, 1.0] {
                    part(
                        &kit.cone,
                        &kit.red,
                        at(0.0, 0.62 * x, 0.0)
                            .with_rotation(Quat::from_rotation_x(if x < 0.0 { PI } else { 0.0 }))
                            .with_scale(Vec3::new(0.3, 0.42, 0.3)),
                    );
                }
                c.spawn((
                    Spin(Vec3::new(0.0, 3.0, 0.0)),
                    Mesh3d(kit.ring.clone()),
                    MeshMaterial3d(kit.red.clone()),
                    Transform::from_rotation(Quat::from_rotation_z(0.35)).with_scale(Vec3::splat(0.85)),
                ));
            }
            Kind::Crawler => {
                part(&kit.ball, &kit.red, at(0.0, 0.42, 0.0).with_scale(Vec3::new(0.42, 0.32, 0.55)));
                part(&kit.ball, &kit.hot, at(0.0, 0.45, -0.5).with_scale(Vec3::splat(0.15)));
                for k in 0..3 {
                    let z = -0.3 + 0.3 * k as f32;
                    part(
                        &kit.cone,
                        &kit.dark,
                        at(0.0, 0.8, z).with_scale(Vec3::new(0.24, 0.42, 0.24)),
                    );
                    for x in [-1.0, 1.0] {
                        part(
                            &kit.cube,
                            &kit.dark,
                            at(0.52 * x, 0.25, z)
                                .with_rotation(Quat::from_rotation_z(-0.8 * x))
                                .with_scale(Vec3::new(0.5, 0.09, 0.09)),
                        );
                    }
                }
            }
            Kind::Shield => {
                part(&kit.cube, &kit.dark, at(0.0, 1.35, 0.1).with_scale(Vec3::new(1.0, 1.1, 0.6)));
                part(&kit.cube, &kit.steel, at(0.0, 2.1, 0.05).with_scale(Vec3::splat(0.42)));
                part(&kit.cube, &kit.hot, at(0.0, 2.14, -0.17).with_scale(Vec3::new(0.3, 0.08, 0.04)));
                part(&kit.ball, &kit.weak, at(0.0, 1.45, 0.42).with_scale(Vec3::splat(0.27)));
                for x in [-1.0, 1.0] {
                    part(&kit.cube, &kit.steel, at(0.28 * x, 0.4, 0.1).with_scale(Vec3::new(0.3, 0.8, 0.36)));
                    part(
                        &kit.cube,
                        &kit.red,
                        at(0.42 * x, 1.2, -0.62)
                            .with_rotation(Quat::from_rotation_y(-0.35 * x))
                            .with_scale(Vec3::new(0.95, 1.9, 0.1)),
                    );
                }
                part(&kit.cube, &kit.steel, at(0.0, 1.2, -0.78).with_scale(Vec3::new(0.16, 2.0, 0.12)));
            }
        }
    });
}

fn omens(clock: Res<Clock>, mut q: Query<(&Omen, &mut Transform, &mut Visibility)>) {
    with(|g| {
        let t = g.sim.view_tick();
        for (o, mut tr, mut vis) in &mut q {
            let Some(e) = g.sim.enemies.get(o.0) else { continue };
            let left = e.spec.delay as f32 - t as f32;
            let on = left > 0.0 && left < 100.0 && g.sim.phase == Phase::Playing;
            *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
            let w = 1.3 * (1.0 - left / 100.0) + 0.1 * (clock.time * 20.0).sin().abs();
            tr.scale = Vec3::new(w, 8.0, w);
        }
    });
}

fn ghosts(clock: Res<Clock>, mut q: Query<(&Ghost, &mut Transform, &mut Visibility)>) {
    with(|g| {
        let s = &g.sim;
        let t = s.view_tick() as usize;
        let part = if s.phase == Phase::Playing { clock.acc / DT } else { 0.0 };
        for (ghost, mut tr, mut vis) in &mut q {
            let run = s.ghosts.get(ghost.0);
            let Some(f) = run.and_then(|r| r.get(t)) else {
                *vis = Visibility::Hidden;
                continue;
            };
            let next = run.and_then(|r| r.get(t + 1)).unwrap_or(f);
            tr.translation = f.pos.lerp(next.pos, part);
            tr.rotation = Quat::from_rotation_y(f.yaw);
            // Do not fill the screen when you start on top of an old run.
            let near = tr.translation.distance(s.player.pos) < 1.1;
            *vis = if near { Visibility::Hidden } else { Visibility::Inherited };
        }
    });
}

fn legs(mut q: Query<(&Leg, &mut Transform)>) {
    with(|g| {
        let t = g.sim.view_tick();
        for (leg, mut tr) in &mut q {
            let Some(run) = g.sim.ghosts.get(leg.0) else { continue };
            let i = t as usize;
            let moving = i > 0
                && run.get(i).zip(run.get(i - 1)).is_some_and(|(a, b)| a.pos.distance(b.pos) > 0.03);
            let swing = if moving { (t as f32 * 0.24).sin() * 0.75 } else { 0.06 };
            tr.rotation = Quat::from_rotation_x(swing * leg.1);
        }
    });
}

fn shots(clock: Res<Clock>, mut q: Query<(&Shot, &mut Transform, &mut Visibility)>) {
    with(|g| {
        for (shot, mut tr, mut vis) in &mut q {
            if let Some(b) = g.sim.bullets.get(shot.0) {
                tr.translation = b.pos + b.vel * clock.acc;
                *vis = Visibility::Inherited;
            } else {
                *vis = Visibility::Hidden;
            }
        }
    });
}

fn fx(mut cmd: Commands, time: Res<Time>, mut q: Query<(Entity, &mut Fx, &mut Transform)>) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut f, mut t) in &mut q {
        f.age += dt;
        if f.age >= f.life {
            cmd.entity(e).despawn();
            continue;
        }
        let left = 1.0 - f.age / f.life;
        if f.vel == Vec3::ZERO {
            t.scale = f.size * Vec3::new(left, left, 1.0);
        } else {
            f.vel.y -= 14.0 * dt;
            t.translation += f.vel * dt;
            t.rotate_local_x(dt * 9.0);
            t.scale = f.size * left;
        }
    }
}

fn spin(time: Res<Time>, mut q: Query<(&Spin, &mut Transform)>) {
    for (s, mut t) in &mut q {
        t.rotate_y(s.0.y * time.delta_secs());
    }
}
