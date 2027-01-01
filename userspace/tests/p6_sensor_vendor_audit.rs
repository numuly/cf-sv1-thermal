mod common;

use common::*;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::model::FanMode;
use sv::sysfs::THERMAL_ROOT;

fn vendor_perf_fail_writes_remaining(
    state: &std::rc::Rc<std::cell::RefCell<MockState>>,
) -> Option<usize> {
    state
        .borrow()
        .fail_writes
        .get(&hw("panasonic_vendor_perf"))
        .copied()
}

fn mode_of(st: &sv::json::Json) -> &str {
    as_str(get(st, "fan_control_mode"))
}

fn assert_safety_hold(
    paths: &sv::backend::Paths,
    state: &std::rc::Rc<std::cell::RefCell<MockState>>,
    label: &str,
) {
    let st = state_json(paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware", "{label}");
    assert_eq!(as_str(get(&st, "ownership")), "firmware", "{label}");
    assert_eq!(mode_of(&st), "firmware", "{label}");
    assert!(
        as_str(get(&st, "last_error")).contains("safety hold: temperatures"),
        "{label}: {}",
        as_str(get(&st, "last_error"))
    );
    let w = state.borrow().writes.clone();
    assert!(
        w.iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n"),
        "{label}: handback write required"
    );
    for (p, v) in &w {
        let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
            || (p == &hw("panasonic_ownership") && v == "firmware\n");
        assert!(allowed, "{label}: unexpected control write {p}={v:?}");
    }
}

#[test]
fn off_pending_retries_stay_vendor_exit_pending_while_failing() {
    // Off-pending dominates: daemon keeps trying to leave vendor 0xFF and must
    // NOT resume PI control until the off write succeeds.
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    assert_eq!(cfg.fan, FanMode::Pi);
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-pending-retry", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 10);
    }

    // t=100: first off attempt fails => vendor_exit_pending.
    let r = d.tick_at(100);
    assert!(r.is_ok(), "tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_eq!(vendor_perf_fail_writes_remaining(&state), Some(9));

    // t=160: retry window reached; off still fails => still pending.
    let fail_before = vendor_perf_fail_writes_remaining(&state).unwrap();
    let r = d.tick_at(160);
    assert!(r.is_ok(), "retry tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(
        mode_of(&st),
        "vendor_exit_pending",
        "pending off must dominate while off keeps failing"
    );
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(fail_before - 1),
        "retry should still be attempted"
    );

    // t=220: still failing/pending.
    let fail_before = vendor_perf_fail_writes_remaining(&state).unwrap();
    let r = d.tick_at(220);
    assert!(r.is_ok(), "retry tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "vendor_exit_pending");
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(fail_before - 1)
    );
}

#[test]
fn external_vendor_on_off_succeeds_returns_to_pi_same_tick() {
    // If external vendor=on is observed with safe temperatures and the off write
    // succeeds immediately, the same tick returns to normal managed PI control
    // (not vendor_exit_pending).
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    assert_eq!(cfg.fan, FanMode::Pi);
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-off-success", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    d.tick_at(5).expect("baseline tick");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "pi");

    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.clear_writes();
    }

    let r = d.tick_at(10);
    assert!(r.is_ok(), "tick must not abort: {r:?}");

    let vendor_off_writes = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .count();
    assert!(
        vendor_off_writes >= 1,
        "daemon must attempt to force vendor off"
    );

    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(
        mode_of(&st),
        "pi",
        "successful off with valid temps should return to pi same tick"
    );
    assert_eq!(as_str(get(&st, "curve")), "cool");

    let observed = state
        .borrow()
        .files
        .get(&hw("panasonic_vendor_perf"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(observed, "off\n");
}

#[test]
fn non_numeric_or_invalid_temp_strings_hold_firmware() {
    // Sysfs parsing uses parse_num::<i32>(); non-numeric tokens become None.
    // Any missing/invalid sensor during Managed triggers F-001 safety hold
    // (firmware handback, no curve/PL/turbo control writes).
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-nonnumeric-temps", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(5).expect("baseline tick");
    assert_eq!(mode_of(&state_json(&paths)), "pi");

    // Non-numeric VR (single sensor) => safety hold.
    state
        .borrow_mut()
        .files
        .insert(hw("temp4_input"), "N/A\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(10).expect("tick with non-numeric vr");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state, "vr");
    let st = state_json(&paths);
    assert!(matches!(get(&st, "vr_c"), sv::json::Json::Null));

    // Restore VR and reload; then make both skin sources non-numeric => hold.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.clear_writes();
    }
    d.reload_at(15).expect("reload after VR restore");
    assert_eq!(as_str(get(&state_json(&paths), "phase")), "managed");
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "garbage\n".into());
        s.files.insert(hw("temp3_input"), "\n".into());
        s.clear_writes();
    }
    d.tick_at(20).expect("tick with non-numeric skin sources");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state, "skin");

    // Restore skin and reload; then make die non-numeric => hold.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "40000\n".into());
        s.files.insert(hw("temp3_input"), "41000\n".into());
        s.clear_writes();
    }
    d.reload_at(25).expect("reload after skin restore");
    assert_eq!(as_str(get(&state_json(&paths), "phase")), "managed");
    {
        let mut s = state.borrow_mut();
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/temp"),
            "oops\n".into(),
        );
        s.clear_writes();
    }
    d.tick_at(30).expect("tick with non-numeric die");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state, "die");

    // Restore die and reload; then all temps invalid at once => hold + nulls.
    {
        let mut s = state.borrow_mut();
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/temp"),
            "45000\n".into(),
        );
        s.clear_writes();
    }
    d.reload_at(35).expect("reload after die restore");
    assert_eq!(as_str(get(&state_json(&paths), "phase")), "managed");
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "abc\n".into());
        s.files.insert(hw("temp3_input"), "def\n".into());
        s.files.insert(hw("temp4_input"), "ghi\n".into());
        s.files
            .insert(format!("{THERMAL_ROOT}/thermal_zone0/temp"), "jkl\n".into());
        s.clear_writes();
    }
    d.tick_at(40).expect("tick with all invalid temps");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state, "all");
    let st = state_json(&paths);
    assert!(matches!(get(&st, "skin_c"), sv::json::Json::Null));
    assert!(matches!(get(&st, "vr_c"), sv::json::Json::Null));
    assert!(matches!(get(&st, "die_c"), sv::json::Json::Null));

    // Restore all sensors and reload => returns to PI.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "40000\n".into());
        s.files.insert(hw("temp3_input"), "41000\n".into());
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/temp"),
            "45000\n".into(),
        );
    }
    d.reload_at(45).expect("reload after restore");
    for t in [50u64, 55, 60] {
        d.tick_at(t).expect("recover tick");
    }
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "pi");
}

#[test]
fn vendor_off_pending_recovers_to_pi_after_off_succeeds() {
    // Vendor observed on + off write fails => vendor_exit_pending. Once the off
    // write succeeds with valid temperatures, daemon returns to PI.
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-pending-then-recover", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(5).expect("baseline tick");
    assert_eq!(mode_of(&state_json(&paths)), "pi");

    // Vendor observed on + off write fails.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 1);
    }
    d.tick_at(10).expect("fault tick");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "vendor_exit_pending");

    // Next retry: off succeeds => normal PI control resumes.
    d.tick_at(70).expect("off succeeds tick");
    let st = state_json(&paths);
    assert_eq!(
        mode_of(&st),
        "pi",
        "off success with valid temps should return to pi"
    );
    assert_eq!(as_str(get(&st, "phase")), "managed");

    // Additional ticks keep PI and gate active.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "off\n".into());
    }
    for t in [75u64, 80, 85, 90, 95] {
        d.tick_at(t).expect("recovery tick");
    }
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "pi");
    assert!(as_bool(get(&st, "fan_gate_active")));
}
