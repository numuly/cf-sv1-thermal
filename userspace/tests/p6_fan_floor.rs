mod common;
use common::*;
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;
use sv::config::Config;
use sv::daemon::Daemon;
use sv::fan::{FanController, FanDutyCfg, FanInput};
use sv::model::{BootTime, FanMode, TierIntent};
use sv::sysfs::{PROC_STAT, RAPL_ENERGY};

const RAPL_BASE: u64 = 123_456_789_012;

fn pi_cfg() -> Config {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    cfg
}

fn set_temps(state: &Rc<RefCell<MockState>>, skin_mc: i32, vr_mc: i32) {
    let mut s = state.borrow_mut();
    s.files.insert(hw("temp2_input"), format!("{skin_mc}\n"));
    s.files.insert(hw("temp3_input"), format!("{skin_mc}\n"));
    s.files.insert(hw("temp4_input"), format!("{vr_mc}\n"));
}

fn set_power_w(state: &Rc<RefCell<MockState>>, sec: u64, watts: u64) {
    state.borrow_mut().files.insert(
        RAPL_ENERGY.into(),
        format!("{}\n", RAPL_BASE + sec * watts * 1_000_000),
    );
}

fn proc_text(g: u64) -> String {
    (0..4)
        .map(|i| format!("cpu{i} {} 0 0 {} 0 0 0 0\n", g * 80, g * 20))
        .collect()
}

fn drive_to_load_cold_skin(state: &Rc<RefCell<MockState>>, d: &mut Daemon<MockBackend>) {
    set_temps(state, 26000, 33000);
    for t in 1..=8 {
        set_power_w(state, t, 12);
        d.tick_at(t).expect("load tick");
    }
}

#[test]
fn load_gate_holds_duty_floor_and_does_not_bleed_to_zero() {
    let cfg = pi_cfg();
    let (dir, paths, backend, state) = daemon_fixture("p6e-floor-load", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    drive_to_load_cold_skin(&state, &mut d);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_gate")), "load");
    assert_eq!(d.fan_duty(), 30, "load floor = kick_pct");
    // Repeated cold-skin ticks under load must not bleed the duty away.
    for t in 9..=40 {
        set_power_w(&state, t, 12);
        d.tick_at(t).expect("hold tick");
        assert_eq!(d.fan_duty(), 30, "duty floor held at tick {t}");
    }
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_gate")), "load");
    assert_eq!(as_i64(get(&st, "fan_duty_pct")), 30);
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap().trim(), "30");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn idle_gate_has_no_duty_floor() {
    let cfg = pi_cfg();
    let (dir, paths, backend, state) = daemon_fixture("p6e-floor-idle", &cfg);
    set_temps(&state, 26000, 33000);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    // Unknown power at start => fail-safe Load; known low power + dwell => Idle.
    for t in 1..=70 {
        set_power_w(&state, t, 0);
        d.tick_at(t).expect("idle tick");
    }
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_gate")), "idle");
    assert_eq!(as_i64(get(&st, "fan_duty_pct")), 0);
    assert_eq!(d.fan_duty(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_gate_floor_tracks_vr_thresholds() {
    let cfg = pi_cfg();
    let (dir, paths, backend, state) = daemon_fixture("p6e-floor-vr", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    drive_to_load_cold_skin(&state, &mut d);
    assert_eq!(d.fan_duty(), 30);
    let mut t = 8;
    for (vr_mc, expect) in [(44990, 30), (45000, 45), (47990, 45), (48000, 70)] {
        t += 1;
        set_temps(&state, 26000, vr_mc);
        set_power_w(&state, t, 12);
        d.tick_at(t).expect("vr tick");
        assert_eq!(d.fan_duty(), expect, "vr_mc={vr_mc}");
        assert_eq!(as_str(get(&state_json(&paths), "fan_gate")), "load");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn staging_floor_100_wins_over_load_floor() {
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..pi_cfg()
    };
    let (dir, paths, backend, state) = daemon_fixture("p6e-floor-staging", &cfg);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    set_power_w(&state, 1, 10);
    d.tick_at(1).expect("busy1");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(3));
    set_power_w(&state, 2, 10);
    d.tick_at(2).expect("busy2 stage");
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    // Cold skin would bleed PI to 0, but staging floor keeps 100; VR>=48 floor 70 still < 100.
    set_temps(&state, 26000, 33000);
    for (t, vr_mc) in [(3u64, 33000), (4, 48000), (5, 48000)] {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_temps(&state, 26000, vr_mc);
        set_power_w(&state, t, 10);
        d.tick_at(t).expect("staging tick");
        assert_eq!(d.fan_duty(), 100, "staging floor held at tick {t}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_kick_100_is_capped_by_duty_max() {
    let mut cfg = pi_cfg();
    cfg.fan_tuning.duty_max = 80;
    cfg.fan_tuning.load_kick_pct = 100;
    let (dir, paths, backend, state) = daemon_fixture("p6e-floor-max100", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    drive_to_load_cold_skin(&state, &mut d);
    assert_eq!(d.fan_duty(), 80, "load kick 100 must respect duty_max");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fan_duty_floor_is_lower_bound_including_kick_tick() {
    let c = FanDutyCfg::default();
    let mk = |kick: Option<u8>, floor: Option<u8>| FanInput {
        fan_continuous: true,
        skin: Some(20.0),
        die: 40,
        envelope: false,
        trusted: true,
        applied: false,
        manual: false,
        now: BootTime(0),
        untrusted_for: None,
        reassert_cool: 300,
        dry_run: false,
        kick,
        duty_floor: floor,
        cfg: &c,
    };
    let mut f1 = FanController::default();
    let mut sink = |_d: u8| Ok(());
    f1.step(mk(Some(30), Some(70)), &mut sink);
    assert_eq!(f1.duty(), 70, "floor beats a lower kick");
    let mut f2 = FanController::default();
    let mut sink2 = |_d: u8| Ok(());
    f2.step(mk(Some(50), Some(30)), &mut sink2);
    assert_eq!(f2.duty(), 50, "kick above floor still applies");
    let mut f3 = FanController::default();
    let mut sink3 = |_d: u8| Ok(());
    f3.step(mk(Some(30), None), &mut sink3);
    assert_eq!(f3.duty(), 30, "kick semantics unchanged without floor");
}
