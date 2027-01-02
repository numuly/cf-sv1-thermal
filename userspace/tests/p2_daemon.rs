mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::model::{FanMode, TierIntent};
use sv::sysfs::{NO_TURBO, POWER_SUPPLY_ROOT, PROC_STAT, RAPL_ENERGY};

fn proc_text(g: u64) -> String {
    (0..4)
        .map(|i| format!("cpu{i} {} 0 0 {} 0 0 0 0\n", g * 80, g * 20))
        .collect()
}
fn temp_mc(state: &std::rc::Rc<std::cell::RefCell<MockState>>, name: &str, mc: i32) {
    state.borrow_mut().files.insert(hw(name), format!("{mc}\n"));
}
const RAPL_BASE: u64 = 123_456_789_012;
fn set_load(state: &std::rc::Rc<std::cell::RefCell<MockState>>, sec: u64) {
    state.borrow_mut().files.insert(
        RAPL_ENERGY.into(),
        format!("{}\n", RAPL_BASE + sec * 10_000_000),
    );
}
fn marker_text(boottime: u64, speed: u8) -> String {
    format!("boottime={boottime}\nboot_id=boot\nspeed={speed}\n")
}

#[test]
fn auto_curve_uses_configured_skin_gate_hysteresis_and_die_reflex() {
    let cfg = Config {
        fan: FanMode::Auto,
        skin_gate_c: Some(37),
        skin_gate_hyst_c: 2,
        die_reflex_c: 75,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("auto-curve-config", &cfg);
    temp_mc(&state, "temp2_input", 34000);
    temp_mc(&state, "temp3_input", 34000);
    let mut d = Daemon::start(backend, paths.clone(), 0).unwrap();
    assert_eq!(state.borrow().files[&hw("panasonic_curve")], "quiet\n");
    for (t, skin, die, expected) in [
        (5, 37000, 45000, "cool"),
        (10, 36000, 45000, "cool"),
        (15, 35000, 45000, "quiet"),
        (20, 35000, 75000, "cool"),
    ] {
        temp_mc(&state, "temp2_input", skin);
        state.borrow_mut().files.insert(
            format!("{}/thermal_zone0/temp", sv::sysfs::THERMAL_ROOT),
            format!("{die}\n"),
        );
        d.tick_at(t).unwrap();
        assert_eq!(d.phase(), Phase::Managed);
        assert_eq!(
            state.borrow().files[&hw("panasonic_curve")].trim(),
            expected,
            "t={t}"
        );
        assert_eq!(as_str(get(&state_json(&paths), "curve")), expected);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn auto_curve_gate_off_on_reload_keeps_curve_but_vr_still_hands_back() {
    let mut cfg = Config {
        fan: FanMode::Auto,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("auto-gate-off", &cfg);
    temp_mc(&state, "temp2_input", 34000);
    temp_mc(&state, "temp3_input", 34000);
    let mut d = Daemon::start(backend, paths.clone(), 0).unwrap();
    assert_eq!(state.borrow().files[&hw("panasonic_curve")], "quiet\n");

    cfg.skin_gate_c = None;
    install_config(&state, &paths, &cfg);
    temp_mc(&state, "temp2_input", 42000);
    d.reload_at(5).unwrap();
    assert_eq!(state.borrow().files[&hw("panasonic_curve")], "quiet\n");

    temp_mc(&state, "temp2_input", 39050);
    temp_mc(&state, "temp4_input", 52250);
    d.tick_at(10).unwrap();
    assert_eq!(d.phase(), Phase::Firmware);
    assert_eq!(
        state.borrow().files[&hw("panasonic_ownership")],
        "firmware\n"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pi_fan_daemon_acquires_releases_and_missing_skin_max() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-pi-daemon", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pi");
    {
        let s = state.borrow();
        let en = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
            .expect("pwm1_enable written");
        let pwm = s
            .writes
            .iter()
            .position(|(p, _)| p == &hw("pwm1"))
            .expect("pwm1 written");
        assert!(en < pwm, "pwm1_enable must precede pwm1");
    }
    let first = d.fan_duty();
    assert!(first > 0, "hot skin at start drives PI duty");
    assert!(
        state
            .borrow()
            .files
            .get(&hw("pwm1"))
            .unwrap()
            .trim()
            .parse::<u8>()
            .unwrap()
            == first
    );
    // Cool the skin; gate reaches Idle and cold-side bleed walks duty to 0 / release.
    temp_mc(&state, "temp1_input", 25000);
    temp_mc(&state, "temp2_input", 30000);
    temp_mc(&state, "temp3_input", 31000);
    temp_mc(&state, "temp4_input", 38000);
    for t in (5..=300).step_by(5) {
        d.tick_at(t).expect("cool tick");
        if d.fan_duty() == 0 {
            break;
        }
    }
    assert_eq!(d.fan_duty(), 0, "cold skin must bleed PI duty to release");
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("pwm1") && v == "0\n"),
        "release writes pwm1=0"
    );
    let _ = fs::remove_dir_all(&dir);

    // Missing skin after takeover -> F-001 safety hold: hand back FIRMWARE with
    // no normal PI/curve control writes (missing sensor is not safe, not low temp).
    let mut cfg2 = Config::default();
    cfg2.set_fan(FanMode::Pi).unwrap();
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-pi-missing-skin", &cfg2);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start missing skin");
    state2.borrow_mut().files.remove(&hw("temp2_input"));
    state2.borrow_mut().files.remove(&hw("temp3_input"));
    state2.borrow_mut().clear_writes();
    d2.tick_at(1).expect("missing skin tick");
    assert_eq!(d2.phase(), Phase::Firmware);
    let writes2 = state2.borrow().writes.clone();
    assert!(
        writes2
            .iter()
            .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "firmware\n" })
    );
    for (p, v) in &writes2 {
        let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
            || (p == &hw("panasonic_ownership") && v == "firmware\n");
        assert!(
            allowed,
            "missing sensor must not issue control writes: {p}={v:?}"
        );
    }
    assert!(
        !writes2
            .iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("panasonic_curve")),
        "no PI/manual/curve control writes on missing sensor"
    );
    let st2 = state_json(&paths2);
    assert_eq!(as_str(get(&st2, "phase")), "firmware");
    assert_eq!(as_str(get(&st2, "ownership")), "firmware");
    assert!(!as_bool(get(&st2, "heartbeat_ok")));
    assert!(
        as_str(get(&st2, "last_error")).contains("safety hold: temperatures"),
        "{}",
        as_str(get(&st2, "last_error"))
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn skin_trust_untrusted_fail_safe_cool_envelope_and_recovery() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-skin-trust", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    // Healthy samples through the 120 s settle window.
    for t in (5..=120).step_by(5) {
        d.tick_at(t).expect("healthy tick");
    }
    // Out-of-range cold skin: 2 C (<5) looks stuck-low. Debounce 3 ticks.
    temp_mc(&state, "temp2_input", 2000);
    temp_mc(&state, "temp3_input", 2000);
    d.tick_at(125).expect("bad1");
    assert_eq!(as_str(get(&state_json(&paths), "curve")), "quiet");
    d.tick_at(130).expect("bad2");
    assert_eq!(as_str(get(&state_json(&paths), "curve")), "quiet");
    d.tick_at(135).expect("bad3 untrusted");
    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "curve")),
        "cool",
        "untrusted curve fails safe cool"
    );
    assert!(
        d.fan_duty() > 0,
        "die-envelope estimate drives PI instead of trusting cold 2 C skin"
    );
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("pwm1") && v != "0\n")
    );
    // Recovery needs 300 s of all-pass with a healthy skin consistent with the die envelope.
    temp_mc(&state, "temp2_input", 33000);
    temp_mc(&state, "temp3_input", 32000);
    for t in (140..=460).step_by(5) {
        d.tick_at(t).expect("recovery ticks");
    }
    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "curve")),
        "quiet",
        "trust recovered to quiet"
    );
    let _ = fs::remove_dir_all(&dir);

    // skin_trust=false uses raw skin (no fail-safe cool for out-of-range low skin).
    let mut cfg2 = Config {
        skin_trust: false,
        ..Config::default()
    };
    cfg2.set_fan(FanMode::Pi).unwrap();
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-skin-trust-off", &cfg2);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start off");
    for t in (5..=130).step_by(5) {
        d2.tick_at(t).expect("healthy");
    }
    temp_mc(&state2, "temp2_input", 2000);
    temp_mc(&state2, "temp3_input", 2000);
    // 5 %/tick rate limit: from 100 % to release takes 20 ticks.
    for t in (135..=260).step_by(5) {
        d2.tick_at(t).expect("bad");
        if d2.fan_duty() == 0 {
            break;
        }
    }
    assert_eq!(as_str(get(&state_json(&paths2), "curve")), "quiet");
    assert_eq!(
        d2.fan_duty(),
        0,
        "raw cold skin bleeds PI to release when trust disabled"
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn skin_trust_skill_and_missing_sensor_with_safety_gate() {
    // Invalid safety snapshot still holds FIRMWARE before any skin/PI control.
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-skin-safety", &cfg);
    state.borrow_mut().files.remove(&hw("panasonic_errors"));
    let d = Daemon::start(backend, paths.clone(), 0).expect("start hold");
    assert_eq!(d.phase(), Phase::Firmware);
    assert!(state.borrow().writes.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vendor_daemon_staging_trip_suppression_and_off_failure() {
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-daemon", &cfg);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start vendor cfg");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    set_load(&state, 1);
    d.tick_at(1).expect("busy1");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(3));
    set_load(&state, 2);
    d.tick_at(2).expect("busy2 stage");
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    for t in 3..=7 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("staging tick");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    // Vendor on: no PL pair / manual PWM writes.
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(20));
    set_load(&state, 8);
    d.tick_at(8).expect("vendor on tick");
    let w = state.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")));
    // VR fallback trip (safe VR 50 C, below 52 C safety limit) leaves 0xFF with
    // only heartbeat + off this tick.
    temp_mc(&state, "temp4_input", 50000);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(21));
    set_load(&state, 9);
    state.borrow_mut().clear_writes();
    d.tick_at(9).expect("trip");
    let w = state.borrow().writes.clone();
    assert!(
        w.iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
    );
    // Same-tick reassert: leave falls through to normal fan control (no EC auto window).
    assert!(
        w.iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "fan reasserted on vendor leave tick"
    );
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let _ = fs::remove_dir_all(&dir);

    // Off failure: pending non-fatal, no other controls, retried after 60 s.
    let cfg2 = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-vendor-off-fail", &cfg2);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start2");
    for (t, g) in [(1u64, 2u64), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8)] {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(g));
        set_load(&state2, t);
        d2.tick_at(t).expect("to vendor");
    }
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    temp_mc(&state2, "temp4_input", 50000);
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(9));
    set_load(&state2, 8);
    state2.borrow_mut().clear_writes();
    d2.tick_at(8).expect("off fail tick");
    assert_eq!(d2.phase(), Phase::Managed);
    let w = state2.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_vendor_perf")));
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")
        || p.as_str() == NO_TURBO));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(10));
    set_load(&state2, 9);
    state2.borrow_mut().clear_writes();
    d2.tick_at(9).expect("off backoff tick");
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_vendor_perf"))
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(11));
    set_load(&state2, 68);
    state2.borrow_mut().clear_writes();
    d2.tick_at(68).expect("off retry");
    assert!(
        state2
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
    );
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn vendor_daemon_startup_observed_on_leaves_before_controls_and_off_failure_pending() {
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-startup-on", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    let d = Daemon::start(backend, paths.clone(), 0).expect("start observed on");
    assert_eq!(d.phase(), Phase::Managed);
    let writes = state.borrow().writes.clone();
    let off = writes
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("off written first");
    // Same-tick reassert: leave falls through to normal control (no EC auto window).
    assert!(
        writes
            .iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "fan reasserted on startup leave tick"
    );
    assert!(off > 0);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    let _ = fs::remove_dir_all(&dir);

    // Off failure at startup: pending non-fatal, no other controls until 60 s retry.
    let (dir2, paths2, backend2, state2) =
        daemon_fixture("p2-vendor-startup-fail", &Config::default());
    state2
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start pending off");
    assert_eq!(d2.phase(), Phase::Managed);
    let w = state2.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")
        || p.as_str() == NO_TURBO));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2.borrow_mut().clear_writes();
    d2.tick_at(30).expect("backoff tick");
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_vendor_perf"))
    );
    state2.borrow_mut().clear_writes();
    d2.tick_at(60).expect("retry off");
    assert!(
        state2
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn manual_marker_drives_fan_in_auto_and_pi_and_restores() {
    // Auto mode: active marker writes pwm1_enable=1 then pwm1=N and is not overwritten.
    let auto_cfg = Config {
        fan: FanMode::Auto,
        vendor_perf: false,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-manual-auto", &auto_cfg);
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 55));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual auto");
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:55");
    {
        let s = state.borrow();
        let en = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
            .expect("enable written");
        let pwm = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1") && v == "55\n")
            .expect("pwm written");
        assert!(en < pwm, "pwm1_enable must precede pwm1");
    }
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    d.tick_at(1).expect("manual tick");
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "manual duty stays without rewrite"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    // Marker removal restores automatic policy (auto curve releases manual fan).
    state.borrow_mut().files.remove(&paths.manual_fan_file);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    state.borrow_mut().clear_writes();
    d.tick_at(2).expect("restore auto");
    assert_eq!(
        as_str(get(&state_json(&paths), "fan")),
        "auto:cool",
        "marker removal restores curve policy"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "0\n");
    let _ = fs::remove_dir_all(&dir);

    // PI mode: manual wins and PI does not overwrite it.
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-manual-pi", &cfg);
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), marker_text(0, 55));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start manual pi");
    assert_eq!(as_str(get(&state_json(&paths2), "fan")), "manual:55");
    assert_eq!(state2.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    state2.borrow_mut().clear_writes();
    for t in [1u64, 2] {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(t));
        d2.tick_at(t).expect("manual pi tick");
    }
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "PI must not write while manual marker owns the fan"
    );
    assert_eq!(state2.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    state2.borrow_mut().files.remove(&paths2.manual_fan_file);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(3));
    d2.tick_at(3).expect("restore pi");
    assert_ne!(
        state2.borrow().files.get(&hw("pwm1")).unwrap(),
        "55\n",
        "PI resumes after marker removal"
    );
    let _ = fs::remove_dir_all(&dir2);

    // Clock/boot_id semantics: marker BOOTTIME/boot_id come from /proc, not daemon elapsed.
    let (dir3, paths3, backend3, state3) = daemon_fixture("p2-manual-clock", &Config::default());
    {
        let mut s = state3.borrow_mut();
        s.files.insert("/proc/uptime".into(), "500.0 0.0\n".into());
        s.files.insert(
            "/proc/sys/kernel/random/boot_id".into(),
            "boot-now\n".into(),
        );
        s.files.insert(
            paths3.manual_fan_file.clone(),
            "boottime=495\nboot_id=boot-now\nspeed=55\n".into(),
        );
    }
    let mut d3 = Daemon::start(backend3, paths3.clone(), 0).expect("start manual clock");
    assert_eq!(as_str(get(&state_json(&paths3), "fan")), "manual:55");
    assert_eq!(state3.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    state3.borrow_mut().clear_writes();
    state3.borrow_mut().files.insert(
        paths3.manual_fan_file.clone(),
        "boottime=495\nboot_id=old-boot\nspeed=55\n".into(),
    );
    d3.tick_at(1).expect("old boot_id tick");
    assert_ne!(as_str(get(&state_json(&paths3), "fan")), "manual:55");
    assert!(
        !state3
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("pwm1") && v == "55\n")
    );
    assert_ne!(state3.borrow().files.get(&hw("pwm1")).unwrap().trim(), "55");
    state3.borrow_mut().clear_writes();
    state3.borrow_mut().files.insert(
        paths3.manual_fan_file.clone(),
        "boottime=600\nboot_id=boot-now\nspeed=55\n".into(),
    );
    d3.tick_at(2).expect("future boottime tick");
    assert_ne!(as_str(get(&state_json(&paths3), "fan")), "manual:55");
    assert!(
        !state3
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("pwm1") && v == "55\n")
    );
    let _ = fs::remove_dir_all(&dir3);
}

#[test]
fn manual_marker_blocks_vendor_staging() {
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-manual-vendor-block", &cfg);
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 40));
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual block");
    for t in 1..=5u64 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("busy tick");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let w = state.borrow().writes.clone();
    assert!(
        !w.iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n"),
        "manual marker must block staging/vendor on"
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "40\n");
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:40");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vendor_leave_manual_order_and_off_failure_retry() {
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-leave-manual", &cfg);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start leave manual");
    for (t, g) in [(1u64, 2u64), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8)] {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(g));
        set_load(&state, t);
        d.tick_at(t).expect("to vendor");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 60));
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(9));
    set_load(&state, 8);
    state.borrow_mut().clear_writes();
    d.tick_at(8).expect("vendor leave manual");
    let w = state.borrow().writes.clone();
    let off = w
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("off written");
    let en = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
        .expect("enable written");
    let pwm = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1") && v == "60\n")
        .expect("pwm written");
    assert!(off < en && en < pwm, "strict off -> enable -> pwm order");
    assert!(
        !w.iter()
            .any(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w")),
        "leave manual tick suppresses PL writes"
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "60\n");
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:60");
    let _ = fs::remove_dir_all(&dir);

    // Off failure: keep on, no manual writes, 60 s retry then off+manual.
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-vendor-leave-manual-fail", &cfg);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start leave fail");
    for (t, g) in [(1u64, 2u64), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8)] {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(g));
        set_load(&state2, t);
        d2.tick_at(t).expect("to vendor2");
    }
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::VendorPerf);
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), marker_text(0, 60));
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(9));
    set_load(&state2, 8);
    state2.borrow_mut().clear_writes();
    d2.tick_at(8).expect("off fail leave manual");
    assert_eq!(d2.phase(), Phase::Managed);
    let w = state2.borrow().writes.clone();
    assert!(!w.iter().any(|(p, _)| p == &hw("panasonic_vendor_perf")
        || p == &hw("pwm1_enable")
        || p == &hw("pwm1")));
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(10));
    set_load(&state2, 30);
    state2.borrow_mut().clear_writes();
    d2.tick_at(30).expect("off backoff leave manual");
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_vendor_perf")
                || p == &hw("pwm1_enable")
                || p == &hw("pwm1"))
    );
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(11));
    set_load(&state2, 68);
    state2.borrow_mut().clear_writes();
    d2.tick_at(68).expect("off retry leave manual");
    let w = state2.borrow().writes.clone();
    let off = w
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("retry off written");
    let en = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
        .expect("retry enable written");
    let pwm = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1") && v == "60\n")
        .expect("retry pwm written");
    assert!(off < en && en < pwm);
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    assert_eq!(state2.borrow().files.get(&hw("pwm1")).unwrap(), "60\n");
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert_eq!(as_str(get(&state_json(&paths2), "fan")), "manual:60");
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn vendor_staging_requires_actual_duty_and_idle_never_prespin() {
    // PI write refused: actual duty stays <90 so ready never grows and 0xFF is never entered.
    let mut cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-pi-refuse", &cfg);
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pi refuse");
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("pwm1"), usize::MAX);
    for t in 1..=10u64 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("pi refuse tick");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    for t in 11..=50u64 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("staging wait");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    for t in 51..=92u64 {
        state
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        set_load(&state, t);
        d.tick_at(t).expect("staging timeout");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n"),
        "refused fan write must never enter vendor 0xFF"
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    let _ = fs::remove_dir_all(&dir);

    // Idle (power < load): no staging pre-spin to 100 and no vendor entry.
    let cfg2 = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        fan: FanMode::Auto,
        vendor_perf: true,
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-vendor-idle", &cfg2);
    state2
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start idle vendor");
    for t in 1..=7u64 {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        d2.tick_at(t).expect("idle staging tick");
    }
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::Staging);
    let w = state2.borrow().writes.clone();
    assert!(
        !w.iter()
            .any(|(p, _)| p == &hw("pwm1") || p == &hw("pwm1_enable")),
        "idle staging must not force pwm 100"
    );
    assert!(
        !w.iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n"),
        "idle staging must not enter vendor"
    );
    for t in 8..=92u64 {
        state2
            .borrow_mut()
            .files
            .insert(PROC_STAT.into(), proc_text(1 + t));
        d2.tick_at(t).expect("idle staging timeout");
    }
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "on\n")
    );
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn bootstrap_45_180_resume_short_suspend_and_drift_reassert() {
    let (dir, paths, backend, state) = daemon_fixture("p2-reassert-daemon", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();
    // Intermediate ticks keep the gap below gap_reset (30 s) so no resume fires.
    for t in [15u64, 30] {
        d.tick_at(t).expect("pre-bootstrap tick");
    }
    state.borrow_mut().clear_writes();
    d.tick_at(44).expect("44");
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_curve")
                || p == &hw("panasonic_pl1_w")
                || p.as_str() == NO_TURBO)
    );
    state.borrow_mut().clear_writes();
    d.tick_at(45).expect("45");
    let w = state.borrow().writes.clone();
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_curve")));
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
    assert!(w.iter().any(|(p, _)| p.as_str() == NO_TURBO));
    state.borrow_mut().clear_writes();
    d.tick_at(46).expect("46");
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_curve")
                || p == &hw("panasonic_pl1_w")
                || p.as_str() == NO_TURBO)
    );
    for t in [60u64, 90, 120, 150, 170] {
        d.tick_at(t).expect("tick");
    }
    state.borrow_mut().clear_writes();
    d.tick_at(180).expect("180");
    let w = state.borrow().writes.clone();
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_curve")));
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
    state.borrow_mut().clear_writes();
    d.tick_at(181).expect("181");
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_curve"))
    );
    let _ = fs::remove_dir_all(&dir);

    // Short 22 s BOOTTIME/MONOTONIC suspend forces re-assert below gap_reset=30.
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-resume-daemon", &Config::default());
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start resume");
    d2.tick_clock_at(1, 1, Some(1)).expect("normal clock tick");
    state2.borrow_mut().clear_writes();
    d2.tick_clock_at(2, 23, Some(1)).expect("22s suspend tick");
    let w = state2.borrow().writes.clone();
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_curve")));
    assert!(w.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
    assert!(w.iter().any(|(p, _)| p.as_str() == NO_TURBO));
    // Ordinary equal-clock slow tick does not force.
    state2.borrow_mut().clear_writes();
    d2.tick_clock_at(3, 28, Some(6)).expect("slow tick");
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_curve"))
    );
    let _ = fs::remove_dir_all(&dir2);

    // Drift on curve, PL pair and no_turbo -> immediate reassert and drift count.
    let (dir3, paths3, backend3, state3) = daemon_fixture("p2-drift-daemon", &Config::default());
    let mut d3 = Daemon::start(backend3, paths3.clone(), 0).expect("start drift");
    state3
        .borrow_mut()
        .files
        .insert(hw("panasonic_curve"), "quiet\n".into());
    state3
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "5\n".into());
    state3
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl2_w"), "5\n".into());
    state3
        .borrow_mut()
        .files
        .insert(NO_TURBO.into(), "1\n".into());
    state3.borrow_mut().clear_writes();
    d3.tick_at(1).expect("drift tick");
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_curve")).unwrap(),
        "cool\n"
    );
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state3.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "17\n"
    );
    assert_eq!(state3.borrow().files.get(NO_TURBO).unwrap(), "0\n");
    assert!(d3.drift_count() >= 3, "drift={}", d3.drift_count());
    let _ = fs::remove_dir_all(&dir3);
}

#[test]
fn intent_files_merge_into_daemon_and_ac_edge_writes_defaults() {
    let (dir, paths, backend, state) = daemon_fixture("p2-intent-daemon", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "performance\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "off\n".into());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start intent");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "effective_tier")), "performance");
    assert_eq!(as_i64(get(&st, "pl1_w")), 17);
    assert_eq!(as_i64(get(&st, "pl2_w")), 20);
    assert_eq!(
        state.borrow().files.get(NO_TURBO).unwrap(),
        "1\n",
        "turbo off from intent file"
    );
    // Invalid tier file -> conservative Manual(Balanced), effective balanced.
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "bogus\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "auto\n".into());
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    d.tick_at(1).expect("invalid tier tick");
    assert_eq!(
        as_str(get(&state_json(&paths), "effective_tier")),
        "balanced"
    );
    assert_eq!(state.borrow().files.get(NO_TURBO).unwrap(), "0\n");
    // System mode: live handback to firmware ownership (item 3 safety).
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "performance\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    let handback = d.tick_at(2).expect("system handback tick");
    assert_eq!(as_str(get(&handback, "phase")), "firmware");
    assert_eq!(as_str(get(&handback, "ownership")), "firmware");
    let _ = fs::remove_dir_all(&dir);

    // Invalid mode file -> conservative System handback (item 3 safety).
    let (dir1b, paths1b, backend1b, state1b) =
        daemon_fixture("p2-intent-daemon-invalid-mode", &Config::default());
    state1b
        .borrow_mut()
        .files
        .insert(paths1b.tier_file.clone(), "performance\n".into());
    let mut d1b = Daemon::start(backend1b, paths1b.clone(), 0).expect("start intent invalid mode");
    state1b
        .borrow_mut()
        .files
        .insert(paths1b.mode_file.clone(), "bogus\n".into());
    state1b
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let handback = d1b.tick_at(1).expect("invalid mode handback tick");
    assert_eq!(as_str(get(&handback, "phase")), "firmware");
    assert_eq!(as_str(get(&handback, "ownership")), "firmware");
    let _ = fs::remove_dir_all(&dir1b);
    let _ = fs::remove_dir_all(&dir);

    // AC edge writes /var/lib/sv/{tier,turbo} only on a real edge in sv+manual.
    let cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-ac-edge", &cfg);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start ac");
    assert!(
        !state2.borrow().files.contains_key(&paths2.tier_file),
        "first read no write"
    );
    state2
        .borrow_mut()
        .files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "0\n".into());
    d2.tick_at(1).expect("unplug");
    assert_eq!(
        state2.borrow().files.get(&paths2.tier_file).unwrap(),
        "power-saver\n"
    );
    assert_eq!(
        state2.borrow().files.get(&paths2.turbo_file).unwrap(),
        "off\n"
    );
    state2
        .borrow_mut()
        .files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "1\n".into());
    d2.tick_at(2).expect("plug");
    assert_eq!(
        state2.borrow().files.get(&paths2.tier_file).unwrap(),
        "balanced\n"
    );
    assert_eq!(
        state2.borrow().files.get(&paths2.turbo_file).unwrap(),
        "on\n"
    );
    let _ = fs::remove_dir_all(&dir2);

    // Failed AC edge write is non-fatal, stays pending and retries with warning bound.
    let cfg3 = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        ..Config::default()
    };
    let (dir3, paths3, backend3, state3) = daemon_fixture("p2-ac-edge-fail", &cfg3);
    let mut d3 = Daemon::start(backend3, paths3.clone(), 0).expect("start ac fail");
    state3
        .borrow_mut()
        .files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "0\n".into());
    state3
        .borrow_mut()
        .fail_writes
        .insert(paths3.turbo_file.clone(), 1);
    d3.tick_at(1).expect("failed edge tick");
    assert_eq!(d3.phase(), Phase::Managed);
    assert_eq!(state3.borrow().files.get(&paths3.turbo_file), None);
    assert_eq!(
        as_str(get(&state_json(&paths3), "last_error")),
        "AC edge defaults not written (retrying)"
    );
    state3.borrow_mut().clear_writes();
    for t in [2u64, 30, 60] {
        d3.tick_at(t).expect("ac backoff tick");
        assert_eq!(d3.phase(), Phase::Managed);
        assert_eq!(state3.borrow().files.get(&paths3.turbo_file), None);
        assert_eq!(
            as_str(get(&state_json(&paths3), "last_error")),
            "AC edge defaults not written (retrying)",
            "warning stays while pending within 60 s"
        );
    }
    assert!(
        !state3
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| { p == &paths3.tier_file || p == &paths3.turbo_file }),
        "no tier/turbo rewrites within 60 s backoff"
    );
    state3.borrow_mut().clear_writes();
    d3.tick_at(61).expect("retry edge tick");
    assert_eq!(d3.phase(), Phase::Managed);
    let edge_writes: Vec<_> = state3
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &paths3.tier_file || p == &paths3.turbo_file)
        .cloned()
        .collect();
    assert_eq!(
        edge_writes.len(),
        2,
        "one retry writes tier+turbo: {edge_writes:?}"
    );
    assert_eq!(
        state3.borrow().files.get(&paths3.turbo_file),
        Some(&"off\n".to_string())
    );
    assert_eq!(
        state3.borrow().files.get(&paths3.tier_file),
        Some(&"power-saver\n".to_string())
    );
    assert!(
        !state_json(&paths3).to_string().contains("last_error"),
        "successful retry clears the AC edge warning"
    );
    let _ = fs::remove_dir_all(&dir3);
}

#[test]
fn external_vendor_on_with_manual_marker_leaves_off_enable_pwm_and_retries() {
    // Startup observes vendor on + valid manual marker: off -> enable -> pwm, state manual.
    let (dir, paths, backend, state) = daemon_fixture("p2-vendor-ext-manual", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 55));
    let d = Daemon::start(backend, paths.clone(), 0).expect("start ext manual");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let w = state.borrow().writes.clone();
    let off = w
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("off written");
    let en = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
        .expect("enable written");
    let pwm = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1") && v == "55\n")
        .expect("pwm written");
    assert!(off < en && en < pwm, "strict off -> enable -> pwm order");
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "off\n"
    );
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:55");
    let _ = fs::remove_dir_all(&dir);

    // Off failure keeps vendor on/pending, never writes manual or fakes manual state; retries at 60 s.
    let (dir2, paths2, backend2, state2) =
        daemon_fixture("p2-vendor-ext-manual-fail", &Config::default());
    state2
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), marker_text(0, 55));
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start ext fail");
    assert_eq!(d2.phase(), Phase::Managed);
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let w = state2.borrow().writes.clone();
    assert!(
        !w.iter().any(|(p, _)| p == &hw("pwm1_enable")
            || p == &hw("pwm1")
            || p == &hw("panasonic_vendor_perf")),
        "failed off must not write manual controls: {w:?}"
    );
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .unwrap(),
        "on\n"
    );
    assert_eq!(as_str(get(&state_json(&paths2), "fan")), "auto:cool");
    state2.borrow_mut().clear_writes();
    d2.tick_at(30).expect("backoff tick");
    assert!(
        !state2
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_vendor_perf")
                || p == &hw("pwm1_enable")
                || p == &hw("pwm1")),
        "no retry/manual writes inside 60 s"
    );
    assert_eq!(as_str(get(&state_json(&paths2), "fan")), "auto:cool");
    state2.borrow_mut().clear_writes();
    d2.tick_at(60).expect("retry off");
    let w = state2.borrow().writes.clone();
    let off = w
        .iter()
        .position(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .expect("retry off");
    let en = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
        .expect("retry enable");
    let pwm = w
        .iter()
        .position(|(p, v)| p == &hw("pwm1") && v == "55\n")
        .expect("retry pwm");
    assert!(off < en && en < pwm, "retry strict order");
    assert_eq!(state2.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    assert_eq!(
        as_str(get(&state_json(&paths2), "fan")),
        "manual:55",
        "only after successful off+manual write"
    );
    assert_eq!(d2.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    let _ = fs::remove_dir_all(&dir2);

    // Manual write failure after off returns Err -> fail-safe abort, state not manual.
    let (dir3, paths3, backend3, state3) =
        daemon_fixture("p2-vendor-ext-manual-pwm-fail", &Config::default());
    state3
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    state3
        .borrow_mut()
        .files
        .insert(paths3.manual_fan_file.clone(), marker_text(0, 55));
    state3.borrow_mut().fail_writes.insert(hw("pwm1"), 1);
    let err = match Daemon::start(backend3, paths3.clone(), 0) {
        Ok(_) => panic!("expected manual write failure abort"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains("manual fan after vendor_perf=off failed"),
        "{err}"
    );
    assert_eq!(
        state3
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let st = state_json(&paths3);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert!(as_str(get(&st, "fan")) != "manual:55");
    assert_ne!(
        state3.borrow().files.get(&hw("pwm1")).map(String::as_str),
        Some("55\n")
    );
    let _ = fs::remove_dir_all(&dir3);

    // pwm1_enable failure after off also aborts fail-safe without a manual state.
    let (dir4, paths4, backend4, state4) =
        daemon_fixture("p2-vendor-ext-manual-en-fail", &Config::default());
    state4
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    state4
        .borrow_mut()
        .files
        .insert(paths4.manual_fan_file.clone(), marker_text(0, 55));
    state4.borrow_mut().fail_writes.insert(hw("pwm1_enable"), 1);
    let err = match Daemon::start(backend4, paths4.clone(), 0) {
        Ok(_) => panic!("expected enable write failure abort"),
        Err(e) => e.to_string(),
    };
    assert!(
        err.contains("manual fan after vendor_perf=off failed"),
        "{err}"
    );
    assert_eq!(
        state4
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let st = state_json(&paths4);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert!(as_str(get(&st, "fan")) != "manual:55");
    assert!(!state4.borrow().files.contains_key(&hw("pwm1")));
    let _ = fs::remove_dir_all(&dir4);
}

#[test]
fn daemon_auto_pl_duty_stability_gate_nonfar_vs_far() {
    let mut cfg = Config {
        tier: TierIntent::Fixed(sv::model::Tier::Performance),
        bootstrap_at: vec![],
        ..Config::default()
    };
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-pl-duty-gate", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start duty gate");
    assert_eq!(as_i64(get(&state_json(&paths), "pl_w")), 20);
    // Step down once at t=20 (VR50) and record duty at that step.
    temp_mc(&state, "temp4_input", 50000);
    for t in [5u64, 10, 15, 20, 35] {
        set_load(&state, t);
        d.tick_at(t).expect("prime/down tick");
    }
    assert_eq!(as_i64(get(&state_json(&paths), "pl_w")), 19);
    // t=60: VR44 (not far), enough fan duty movement since last step -> blocked.
    temp_mc(&state, "temp4_input", 44000);
    temp_mc(&state, "temp2_input", 28000);
    temp_mc(&state, "temp3_input", 28000);
    set_load(&state, 60);
    d.tick_at(60).expect("unstable nonfar tick");
    assert_eq!(
        as_i64(get(&state_json(&paths), "pl_w")),
        19,
        "VR44 nonfar with >=2% duty change must not step up"
    );
    // t=80: same stable duty, VR44 nonfar -> allowed up to ceiling 20.
    set_load(&state, 80);
    d.tick_at(80).expect("stable nonfar tick");
    assert_eq!(
        as_i64(get(&state_json(&paths), "pl_w")),
        20,
        "stable duty <2% steps up at VR44"
    );
    // Drop with safe VR51 at t=100, then big duty change and far VR42 at t=120 -> up anyway.
    temp_mc(&state, "temp4_input", 51000);
    set_load(&state, 100);
    d.tick_at(100).expect("drop tick");
    assert_eq!(as_i64(get(&state_json(&paths), "pl_w")), 19);
    for t in [105u64, 110, 115] {
        temp_mc(&state, "temp2_input", 40000);
        temp_mc(&state, "temp3_input", 41000);
        set_load(&state, t);
        d.tick_at(t).expect("duty move tick");
    }
    temp_mc(&state, "temp4_input", 42000);
    set_load(&state, 120);
    d.tick_at(120).expect("far unstable tick");
    assert_eq!(
        as_i64(get(&state_json(&paths), "pl_w")),
        20,
        "VR<=43 far allows up despite >=2% duty change"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn daemon_tick_constant_is_5s_with_heartbeat_margin_and_schedule() {
    const {
        assert!(sv::daemon::DAEMON_TICK_S == 5);
    }
    const {
        assert!(sv::daemon::DAEMON_TICK_S < 15);
    }
    assert!(!sv::daemon::tick_due(0, 0));
    assert!(!sv::daemon::tick_due(0, 4));
    assert!(sv::daemon::tick_due(0, 5));
    assert!(!sv::daemon::tick_due(5, 9));
    assert!(sv::daemon::tick_due(5, 10));
    assert!(!sv::daemon::tick_due(10, 10));
    assert!(sv::daemon::tick_due(10, 15));
    assert!(!sv::daemon::tick_due(10, 5), "backwards clock never due");
    let mut last_tick = 0u64;
    let mut ticks = Vec::new();
    for now in 1..=20u64 {
        if sv::daemon::tick_due(last_tick, now) {
            ticks.push(now);
            last_tick = now;
        }
    }
    assert_eq!(
        ticks,
        vec![5, 10, 15, 20],
        "first tick at 5 s then every 5 s"
    );
}

#[test]
fn reload_restarts_skin_settle_before_trust_votes_again() {
    let (dir, paths, backend, state) = daemon_fixture("p2-reload-skin-settle", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start settle");
    // Complete the startup settle window with healthy skin samples.
    for t in (5..=125u64).step_by(5) {
        d.tick_at(t).expect("healthy settle tick");
    }
    // Two bad-skin ticks are inside the debounce allowance (still trusted; quiet curve).
    temp_mc(&state, "temp2_input", 2000);
    temp_mc(&state, "temp3_input", 2000);
    d.tick_at(130).expect("bad tick 1");
    d.tick_at(135).expect("bad tick 2");
    assert_ne!(
        as_str(get(&state_json(&paths), "curve")),
        "cool",
        "two bad ticks not yet untrusted"
    );
    // Reload restarts the settle window; bad readings inside 120 s must not vote.
    d.reload_at(140).expect("reload restarts settle");
    assert_eq!(d.phase(), Phase::Managed);
    for t in (145..=165u64).step_by(5) {
        d.tick_at(t).expect("settle bad tick");
        assert_ne!(
            as_str(get(&state_json(&paths), "curve")),
            "cool",
            "reload settle must mute bad skin votes (t={t})"
        );
    }
    // Still inside settle just before 120 s after reload.
    for t in (170..=255u64).step_by(5) {
        d.tick_at(t).expect("below settle");
    }
    assert_ne!(
        as_str(get(&state_json(&paths), "curve")),
        "cool",
        "no bad-skin vote before 120 s settle ends"
    );
    // After settle closes, three debounce ticks of out-of-range skin drop trust -> cool.
    for t in [260u64, 265, 270] {
        d.tick_at(t).expect("post settle bad tick");
    }
    assert_eq!(
        as_str(get(&state_json(&paths), "curve")),
        "cool",
        "bad skin still untrusts after the reloaded settle window"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn invalid_intent_files_surface_additive_policy_errors_without_last_error() {
    let (dir, paths, backend, state) = daemon_fixture("p2-policy-errors", &Config::default());
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "turbo\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "of\n".into());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start policy errors");
    let st = state_json(&paths);
    let errs = match get(&st, "policy_errors") {
        sv::json::Json::Arr(items) => items.clone(),
        other => panic!("policy_errors not array: {other}"),
    };
    assert_eq!(errs.len(), 2);
    assert!(
        errs.iter()
            .any(|e| as_str(e).contains("intent file invalid"))
    );
    assert!(
        errs.iter()
            .any(|e| as_str(e).contains("turbo file invalid"))
    );
    assert_eq!(as_str(get(&st, "effective_tier")), "balanced");
    assert_eq!(state.borrow().files.get(NO_TURBO).unwrap(), "1\n");
    assert!(
        !st.to_string().contains("last_error"),
        "policy errors must not overwrite last_error"
    );
    // Invalid mode file is conservative System: daemon hands back to firmware (item 3 safety).
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "s v\n".into());
    let handback = d.tick_at(1).expect("invalid mode handback tick");
    assert_eq!(as_str(get(&handback, "phase")), "firmware");
    assert_eq!(as_str(get(&handback, "ownership")), "firmware");
    let errs = match get(&handback, "policy_errors") {
        sv::json::Json::Arr(items) => items.clone(),
        other => panic!("policy_errors not array: {other}"),
    };
    assert!(errs.iter().any(|e| as_str(e).contains("mode file invalid")));
    let _ = fs::remove_dir_all(&dir);

    // Valid files clear the additive field entirely on a fresh managed daemon.
    let (dir1c, paths1c, backend1c, state1c) =
        daemon_fixture("p2-policy-errors-valid", &Config::default());
    state1c
        .borrow_mut()
        .files
        .insert(paths1c.tier_file.clone(), "balanced\n".into());
    state1c
        .borrow_mut()
        .files
        .insert(paths1c.mode_file.clone(), "sv\n".into());
    state1c
        .borrow_mut()
        .files
        .insert(paths1c.turbo_file.clone(), "auto\n".into());
    let mut d1c = Daemon::start(backend1c, paths1c.clone(), 0).expect("start valid intents");
    d1c.tick_at(1).expect("valid policy tick");
    assert!(
        !state_json(&paths1c).to_string().contains("policy_errors"),
        "valid/missing intents omit policy_errors"
    );
    let _ = fs::remove_dir_all(&dir1c);

    // Default/missing files never emit policy_errors.
    let (dir2, paths2, backend2, _state2) =
        daemon_fixture("p2-policy-errors-none", &Config::default());
    let _d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start clean intents");
    assert!(!state_json(&paths2).to_string().contains("policy_errors"));
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn missing_sensor_matrix_holds_firmware_and_blocks_pi_manual_vendor() {
    // Missing sensor x {Pi, manual-marker, vendor-request}: F-001 safety hold
    // (ownership=firmware) with no control writes, no manual duty, no vendor entry/staging.
    for (name, remove_hwmon, remove_paths) in [
        ("skin", vec!["temp2_input", "temp3_input"], vec![]),
        ("vr", vec!["temp4_input"], vec![]),
        (
            "die",
            vec![],
            vec!["/sys/class/thermal/thermal_zone0/temp".to_string()],
        ),
        (
            "skin+vr",
            vec!["temp2_input", "temp3_input", "temp4_input"],
            vec![],
        ),
    ] {
        // Pi mode: missing sensor holds FIRMWARE and emits no control writes.
        let mut cfg = Config::default();
        cfg.set_fan(FanMode::Pi).unwrap();
        let (dir, paths, backend, state) = daemon_fixture(&format!("p2-loss-pi-{name}"), &cfg);
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pi");
        for r in &remove_hwmon {
            state.borrow_mut().files.remove(&hw(r));
        }
        for p in &remove_paths {
            state.borrow_mut().files.remove(p);
        }
        state.borrow_mut().clear_writes();
        d.tick_at(1).expect("missing sensor pi tick");
        assert_eq!(d.phase(), Phase::Firmware, "{name}");
        let st = state_json(&paths);
        assert_eq!(as_str(get(&st, "phase")), "firmware", "{name}");
        assert_eq!(as_str(get(&st, "ownership")), "firmware", "{name}");
        assert_eq!(as_str(get(&st, "fan_control_mode")), "firmware", "{name}");
        assert!(!as_bool(get(&st, "heartbeat_ok")), "{name}");
        let w = state.borrow().writes.clone();
        assert!(
            w.iter()
                .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n"),
            "{name}: handback write required"
        );
        for (p, v) in &w {
            let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
                || (p == &hw("panasonic_ownership") && v == "firmware\n");
            assert!(allowed, "{name}: unexpected control write {p}={v:?}");
        }
        assert!(
            !w.iter().any(|(p, _)| p == &hw("pwm1")
                || p == &hw("pwm1_enable")
                || p == &hw("panasonic_curve")),
            "{name}: no PI/curve control writes"
        );
        let _ = fs::remove_dir_all(&dir);

        // Manual-marker mode: marker preserved but no manual duty write; FIRMWARE held.
        let mut cfgm = Config::default();
        cfgm.set_fan(FanMode::Pi).unwrap();
        let (dir, paths, backend, state) = daemon_fixture(&format!("p2-loss-manual-{name}"), &cfgm);
        state
            .borrow_mut()
            .files
            .insert(paths.manual_fan_file.clone(), marker_text(0, 55));
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual");
        for r in &remove_hwmon {
            state.borrow_mut().files.remove(&hw(r));
        }
        for p in &remove_paths {
            state.borrow_mut().files.remove(p);
        }
        state.borrow_mut().clear_writes();
        d.tick_at(1).expect("missing sensor manual tick");
        let w = state.borrow().writes.clone();
        assert!(
            w.iter()
                .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n"),
            "{name}: manual case handback write required"
        );
        for (p, v) in &w {
            let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
                || (p == &hw("panasonic_ownership") && v == "firmware\n");
            assert!(allowed, "{name}: manual unexpected control write {p}={v:?}");
        }
        assert!(
            !w.iter().any(|(p, _)| p == &hw("pwm1")),
            "{name}: no manual duty write"
        );
        assert!(
            state.borrow().files.contains_key(&paths.manual_fan_file),
            "{name}: marker preserved"
        );
        assert_eq!(
            as_str(get(&state_json(&paths), "phase")),
            "firmware",
            "{name}: safety hold phase"
        );
        let _ = fs::remove_dir_all(&dir);

        // Vendor requested: missing sensor holds FIRMWARE and never enters/stages vendor.
        let cfgv = Config {
            vendor_perf: true,
            tier: TierIntent::Fixed(sv::model::Tier::Performance),
            ..Config::default()
        };
        let (dir, paths, backend, state) = daemon_fixture(&format!("p2-loss-vendor-{name}"), &cfgv);
        // make vendor conditions tempting: AC, high load/power
        state
            .borrow_mut()
            .files
            .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "1\n".into());
        state.borrow_mut().files.insert(
            RAPL_ENERGY.into(),
            (RAPL_BASE + 20_000_000).to_string() + "\n",
        );
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start vendor");
        // stable perf ticks
        d.tick_at(5).ok();
        for r in &remove_hwmon {
            state.borrow_mut().files.remove(&hw(r));
        }
        for p in &remove_paths {
            state.borrow_mut().files.remove(p);
        }
        state.borrow_mut().clear_writes();
        d.tick_at(10).expect("missing sensor vendor tick");
        let st = state_json(&paths);
        assert_eq!(as_str(get(&st, "phase")), "firmware", "{name}");
        assert_eq!(as_str(get(&st, "ownership")), "firmware", "{name}");
        let w = state.borrow().writes.clone();
        assert!(
            w.iter()
                .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n"),
            "{name}: vendor case handback write required"
        );
        for (p, v) in &w {
            let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
                || (p == &hw("panasonic_ownership") && v == "firmware\n");
            assert!(allowed, "{name}: vendor unexpected control write {p}={v:?}");
        }
        // must not have vendor on
        assert_ne!(
            state
                .borrow()
                .files
                .get(&hw("panasonic_vendor_perf"))
                .map(|s| s.as_str()),
            Some("on\n"),
            "{name}: vendor must not be on during sensor loss"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn reload_discovers_hwmon_after_index_change() {
    let (dir, paths, backend, state) = daemon_fixture("p6-hwmon-reindex", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start managed");
    assert!(d.hwmon().ends_with("/hwmon0"), "{}", d.hwmon());

    let old_prefix = format!("{HW}/");
    let new_prefix = old_prefix.replace("hwmon0", "hwmon1");
    let moved: Vec<(String, String)> = state
        .borrow()
        .files
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix(&old_prefix)
                .map(|rest| (format!("{new_prefix}{rest}"), v.clone()))
        })
        .collect();
    {
        let mut s = state.borrow_mut();
        s.files.retain(|k, _| !k.starts_with(&old_prefix));
        for (k, v) in moved {
            s.files.insert(k, v);
        }
        s.dirs
            .insert(sv::sysfs::HWMON_ROOT.into(), vec!["hwmon1".into()]);
    }
    state.borrow_mut().clear_writes();

    d.reload_at(10).expect("reload after reindex");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(d.hwmon().ends_with("/hwmon1"), "{}", d.hwmon());
    assert_eq!(
        state
            .borrow()
            .files
            .get(&format!("{new_prefix}panasonic_ownership"))
            .map(String::as_str),
        Some("managed\n")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn clock_domains_keep_bootstrap_on_monotonic_and_gap_on_boottime() {
    let cfg = Config {
        bootstrap_at: vec![45],
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-clock-domains", &cfg);
    state
        .borrow_mut()
        .files
        .insert("/proc/uptime".into(), "500.0 0.0\n".into());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();
    // Boot time 505 vs daemon mono 5: no false resume/reassert.
    d.tick_clock_at(5, 505, Some(5)).expect("first tick");
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_curve")
                || p == &hw("panasonic_pl1_w")
                || p.as_str() == NO_TURBO),
        "first tick must not force reassert: {:?}",
        state.borrow().writes
    );
    state.borrow_mut().clear_writes();
    // Bootstrap at 45 s is relative to daemon start (mono), not uptime.
    d.tick_clock_at(45, 545, Some(45)).expect("bootstrap tick");
    let writes = state.borrow().writes.clone();
    assert!(writes.iter().any(|(p, _)| p == &hw("panasonic_curve")));
    assert!(writes.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
    assert!(writes.iter().any(|(p, _)| p.as_str() == NO_TURBO));

    // Reload at mono 50 with real uptime 550; next tick must not be a fake gap.
    state
        .borrow_mut()
        .files
        .insert("/proc/uptime".into(), "550.0 0.0\n".into());
    d.reload_at(50).expect("reload");
    state.borrow_mut().clear_writes();
    d.tick_clock_at(55, 555, Some(55))
        .expect("post-reload tick");
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_curve")
                || p == &hw("panasonic_pl1_w")
                || p.as_str() == NO_TURBO),
        "post-reload tick must not force reassert: {:?}",
        state.borrow().writes
    );
    let _ = fs::remove_dir_all(&dir);
}
