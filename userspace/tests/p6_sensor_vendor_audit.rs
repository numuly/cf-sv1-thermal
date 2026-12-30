mod common;

use common::*;
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::FanMode;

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

#[test]
fn sensor_recovers_while_off_pending_still_failing_stays_vendor_exit_pending() {
    // Off-pending dominates: even if sensors recover, daemon must keep trying to
    // leave vendor 0xFF and must NOT report sensor_loss_cool / resume PI control.
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    assert_eq!(cfg.fan, FanMode::Pi);
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-recover-while-pending", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_reads.insert(hw("temp4_input")); // VR missing => sensor loss
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 10);
    }

    // t=100: first off attempt fails => vendor_exit_pending.
    let r = d.tick_at(100);
    assert!(r.is_ok(), "tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_eq!(vendor_perf_fail_writes_remaining(&state), Some(9));

    // Recover VR sensor, but keep off write failing.
    {
        let mut s = state.borrow_mut();
        s.fail_reads.remove(&hw("temp4_input"));
        s.files.insert(hw("temp4_input"), "40000\n".into());
        // observed vendor still on (off write keeps failing)
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
    }

    // t=160: retry window reached; off still fails. Sensor is healthy now, but
    // off_pending must still dominate.
    let fail_before = vendor_perf_fail_writes_remaining(&state).unwrap();
    let r = d.tick_at(160);
    assert!(r.is_ok(), "retry tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(
        mode_of(&st),
        "vendor_exit_pending",
        "sensor recovery must not clear off_pending or resume PI while vendor off fails"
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
fn external_vendor_on_sensor_loss_off_succeeds_becomes_sensor_loss_cool_same_tick() {
    // If external vendor=on is observed and sensors are missing, daemon must
    // force leave. When the off write succeeds immediately, the same tick should
    // end in sensor_loss_cool (fail-safe), not vendor_exit_pending.
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    assert_eq!(cfg.fan, FanMode::Pi);
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-off-success-sensor-loss", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    // Stabilize managed baseline.
    d.tick_at(5).expect("baseline tick");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "pi");

    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_reads.insert(hw("temp4_input")); // VR missing => sensor loss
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
        "daemon must attempt to force vendor off on sensor loss"
    );

    let st = state_json(&paths);
    assert_eq!(
        mode_of(&st),
        "sensor_loss_cool",
        "successful off + sensor loss should land in sensor_loss_cool same tick"
    );
    assert_eq!(as_str(get(&st, "curve")), "cool");
    assert!(!as_bool(get(&st, "fan_gate_active")));

    // Observed vendor should be off after successful write.
    let observed = state
        .borrow()
        .files
        .get(&hw("panasonic_vendor_perf"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(observed, "off\n");
}

#[test]
fn non_numeric_or_invalid_temp_strings_are_treated_as_sensor_loss() {
    // Sysfs parsing uses parse_num::<i32>(); non-numeric tokens become None.
    // Sensor loss is any of skin/vr/die missing, so invalidating a required
    // sensor must trigger fail-safe cool (not be treated as a valid temp).
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-nonnumeric-temps", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(5).expect("baseline tick");
    assert_eq!(mode_of(&state_json(&paths)), "pi");

    // Non-numeric VR (single sensor) => sensor loss.
    state
        .borrow_mut()
        .files
        .insert(hw("temp4_input"), "N/A\n".into());
    d.tick_at(10).expect("tick with non-numeric vr");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "sensor_loss_cool");
    assert_eq!(as_str(get(&st, "curve")), "cool");
    assert!(!as_bool(get(&st, "fan_gate_active")));

    // Recover VR, make both skin sources non-numeric => skin missing => sensor loss.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(hw("temp2_input"), "garbage\n".into());
        s.files.insert(hw("temp3_input"), "\n".into());
    }
    d.tick_at(15).expect("tick with non-numeric skin sources");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "sensor_loss_cool");

    // Recover skin, make die non-numeric => sensor loss.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "40000\n".into());
        s.files.insert(hw("temp3_input"), "41000\n".into());
        s.files.insert(
            sv::sysfs::THERMAL_ROOT.to_string() + "/thermal_zone0/temp",
            "oops\n".into(),
        );
    }
    d.tick_at(20).expect("tick with non-numeric die");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "sensor_loss_cool");

    // All temps invalid/non-numeric at once => sensor loss.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "abc\n".into());
        s.files.insert(hw("temp3_input"), "def\n".into());
        s.files.insert(hw("temp4_input"), "ghi\n".into());
        s.files.insert(
            sv::sysfs::THERMAL_ROOT.to_string() + "/thermal_zone0/temp",
            "jkl\n".into(),
        );
    }
    d.tick_at(25).expect("tick with all invalid temps");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "sensor_loss_cool");
    // Temps should be reported as missing/null.
    assert!(matches!(get(&st, "skin_c"), sv::json::Json::Null));
    assert!(matches!(get(&st, "vr_c"), sv::json::Json::Null));
    assert!(matches!(get(&st, "die_c"), sv::json::Json::Null));

    // Restore all sensors => returns to PI.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "40000\n".into());
        s.files.insert(hw("temp3_input"), "41000\n".into());
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(
            sv::sysfs::THERMAL_ROOT.to_string() + "/thermal_zone0/temp",
            "45000\n".into(),
        );
    }
    for t in [30u64, 35, 40, 45, 50] {
        d.tick_at(t).expect("recover tick");
    }
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "pi");
}

#[test]
fn sensor_loss_during_off_pending_then_off_succeeds_then_sensor_recovers() {
    // Sensor loss appears while vendor is being forced off (off_pending).
    // While off fails, mode stays vendor_exit_pending. Once off succeeds (sensor
    // still missing) -> sensor_loss_cool. Then sensor recovers -> PI.
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-audit-pending-then-recover", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(5).expect("baseline tick");
    assert_eq!(mode_of(&state_json(&paths)), "pi");

    // Vendor observed on + sensor loss + off write fails.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_reads.insert(hw("temp4_input")); // VR missing
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 1);
    }
    d.tick_at(10).expect("fault tick");
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "vendor_exit_pending");

    // Next retry: off succeeds, but sensor still missing => sensor_loss_cool.
    // (fail_writes was 1 and was consumed at t=10; no more failures injected)
    d.tick_at(70).expect("off succeeds tick");
    let st = state_json(&paths);
    assert_eq!(
        mode_of(&st),
        "sensor_loss_cool",
        "off success with sensor still missing must become sensor_loss_cool"
    );
    assert_eq!(as_str(get(&st, "curve")), "cool");

    // Sensor recovers => PI.
    {
        let mut s = state.borrow_mut();
        s.fail_reads.remove(&hw("temp4_input"));
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(hw("panasonic_vendor_perf"), "off\n".into());
    }
    for t in [75u64, 80, 85, 90, 95] {
        d.tick_at(t).expect("recovery tick");
    }
    let st = state_json(&paths);
    assert_eq!(mode_of(&st), "pi");
    assert!(as_bool(get(&st, "fan_gate_active")));
}
