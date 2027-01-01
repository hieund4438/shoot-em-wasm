use super::*;

fn run(sim: &mut Sim, n: u32, input: Input) {
    for _ in 0..n {
        sim.step(&input);
    }
}

const WALK: Input = Input {
    mv: Vec2::new(0.0, 1.0),
    yaw: 0.0,
    pitch: 0.0,
    fire: false,
    jump: false,
    slow: false,
    reload: false,
    auto_fire: false,
    act: false,
    swap: None,
};

#[test]
fn enemy_paths_stay_clear_of_walls() {
    let solids = solids();
    for (w, wave) in waves().iter().enumerate() {
        for (i, s) in wave.iter().enumerate() {
            for t in s.delay..LOOP_TICKS {
                let p = s.pos(t);
                assert!(p.x.abs() < ARENA && p.z.abs() < ARENA);
                let r = if s.kind == Kind::Shield { 0.8 } else { 0.5 };
                for b in &solids {
                    let q = p + Vec3::Y * if s.kind == Kind::Drone { 0.0 } else { 0.6 };
                    let d = q.clamp(b.min, b.max).distance(q);
                    assert!(d >= r - 0.01, "wave {w} enemy {i} at {p} is {d} from {b:?}");
                }
            }
        }
    }
}

#[test]
fn clock_waits_for_the_first_input() {
    let mut s = Sim::new(0);
    run(&mut s, 300, Input::default());
    assert_eq!((s.phase, s.tick), (Phase::Ready, 0));
    s.step(&WALK);
    assert_eq!((s.phase, s.tick), (Phase::Playing, 1));
}

#[test]
fn loop_becomes_a_ghost_that_retraces_it() {
    let mut s = Sim::new(0);
    while s.phase != Phase::Rewind {
        s.step(&WALK);
    }
    let rec = s.rec.clone();
    assert!(s.last_end == LoopEnd::Death || rec.len() == LOOP_TICKS as usize);
    while s.phase == Phase::Rewind {
        s.step(&WALK);
    }
    assert_eq!(s.ghosts, vec![rec]);
    assert_eq!(s.phase, Phase::Ready);
    assert!(s.enemies.iter().all(|e| e.died.is_none()));
}

#[test]
fn unfinished_loops_fail_the_wave() {
    let mut s = Sim::new(0);
    for _ in 0..30_000 {
        s.step(&WALK);
    }
    assert_eq!(s.phase, Phase::Failed);
    s.retry_wave();
    assert_eq!((s.phase, s.ghosts.len()), (Phase::Ready, 0));
}

#[test]
fn walls_muffle_and_edges_let_sound_past() {
    let wall = |half: f32, top: f32| [Solid { min: Vec3::new(-half, 0.0, -0.2), max: Vec3::new(half, top, 0.2) }];
    let (ear, p) = (Vec3::new(0.0, EYE, 4.0), Vec3::new(0.0, 0.0, -4.0));
    assert_eq!(muffled(&[], ear, p), 0.0);
    assert_eq!(muffled(&wall(20.0, 5.0), ear, p), 1.0);
    let crate_ = muffled(&wall(1.0, 1.2), ear, p);
    assert!(crate_ > 0.0 && crate_ < 1.0, "{crate_}");
    assert_eq!(muffled(&wall(20.0, 5.0), ear, ear), 0.0);
}

#[test]
fn stairs_lead_up_to_the_platform() {
    let mut s = Sim::new(0);
    s.enemies.truncate(1);
    s.player.pos = Vec3::new(10.0, 0.0, 19.8);
    let west = Input { yaw: std::f32::consts::FRAC_PI_2, ..WALK };
    run(&mut s, 60, west);
    assert!((s.player.pos.y - 2.0).abs() < 0.01, "{:?}", s.player.pos);
}

#[test]
fn shield_blocks_the_front_only() {
    let mut s = Sim::new(3);
    let i = s.enemies.iter().position(|e| e.spec.kind == Kind::Shield).unwrap();
    s.enemies[i].yaw = 0.0; // faces -z
    assert!(s.shielded(i, Vec3::Z));
    assert!(!s.shielded(i, -Vec3::Z));
    assert!(!s.shielded(i, Vec3::X));
}

#[test]
fn latched_crawler_drains_the_clock() {
    let mut s = Sim::new(1);
    s.player.hp = 1e9;
    while s.phase != Phase::Rewind {
        s.step(&WALK);
    }
    assert!(s.tick < LOOP_TICKS, "{}", s.tick);
}

/// A clumsy player: turns at a limited rate, aims with error, walks at its target.
fn bot(s: &Sim, seed: u32, yaw: &mut f32, pitch: &mut f32) -> Input {
    // A blink of hesitation after every kill.
    let slow = s.enemies.iter().any(|e| e.died.is_some_and(|d| s.tick - d < 20));
    let eye = s.player.eye();
    let mut best: Option<(f32, Vec3, bool, bool)> = None;
    for (i, e) in s.enemies.iter().enumerate() {
        if !e.visible_at(s.tick) {
            continue;
        }
        let c = e.spec.pos(s.tick) + e.spec.kind.spheres()[0].0;
        let d = c - eye;
        let clear = s.wall_dist(eye, d.normalize()) > d.length() - 0.6;
        let sh = s.shielded(i, d.normalize());
        let turn = wrap(yaw_of(d) - *yaw).abs();
        let score = d.length() + turn * 6.0 + if clear { 0.0 } else { 25.0 } + if sh { 20.0 } else { 0.0 };
        if best.is_none_or(|b| score < b.0) {
            best = Some((score, c, clear, sh));
        }
    }
    let t = s.tick as f32 * DT + seed as f32;
    let strafe = (t * 1.7).sin();
    let Some((_, c, clear, sh)) = best else {
        return Input { mv: Vec2::new(strafe, 0.3), yaw: *yaw, pitch: *pitch, ..Default::default() };
    };
    let d = c - eye;
    let err = Vec2::new((t * 3.1).sin(), (t * 2.3).cos()) * 0.05;
    let max = if slow { 0.0 } else { 0.04 }; // about 140 degrees a second
    *yaw += wrap(yaw_of(d) + err.x - *yaw).clamp(-max, max);
    *pitch += ((d.y / Vec2::new(d.x, d.z).length()).atan() + err.y - *pitch).clamp(-max, max);
    let mv = if sh {
        Vec2::new(1.0, 0.45)
    } else if clear {
        Vec2::new(strafe, if d.length() > 12.0 { 0.8 } else { 0.0 })
    } else {
        Vec2::new(strafe * 0.9, 1.0)
    };
    Input {
        mv,
        yaw: *yaw,
        pitch: *pitch,
        fire: false,
        jump: !clear && s.tick % 50 == 0,
        slow: false,
        reload: false,
        auto_fire: s.tick % 60 > 8,
        act: false,
        swap: None,
    }
}

/// Every wave can be beaten within the loop budget; prints how many loops the bot took.
#[test]
fn a_clumsy_bot_can_clear_every_wave() {
    for w in 0..Sim::wave_count() {
        let mut line = vec![];
        for seed in 0..12 {
            let mut s = Sim::new(w);
            let (mut yaw, mut pitch) = (s.player.yaw, 0.0);
            while !matches!(s.phase, Phase::Cleared | Phase::Won | Phase::Failed) {
                if s.phase == Phase::Ready {
                    (yaw, pitch) = (s.player.yaw, 0.0);
                }
                let mut i = bot(&s, seed * 7 + s.ghosts.len() as u32 * 3, &mut yaw, &mut pitch);
                i.fire |= s.phase == Phase::Ready;
                s.step(&i);
            }
            line.push(if s.phase == Phase::Failed { 0 } else { s.loops_used[0] });
        }
        println!("wave {}: loops {:?}", w + 1, line);
        assert!(line.iter().any(|&l| l > 0), "wave {w} looks impossible");
    }
}

#[test]
fn same_inputs_give_the_same_run() {
    let play = || {
        let mut s = Sim::new(3);
        let (mut yaw, mut pitch) = (s.player.yaw, 0.0);
        for _ in 0..4000 {
            let mut i = bot(&s, 1, &mut yaw, &mut pitch);
            i.fire |= s.phase == Phase::Ready;
            s.step(&i);
        }
        (s.tick, s.alive(), s.player.pos, s.ghosts)
    };
    assert_eq!(play(), play());
}
