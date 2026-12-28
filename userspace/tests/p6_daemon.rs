mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::json::Json;
use sv::model::PlMode;
use sv::sysfs::POWER_SUPPLY_ROOT;

fn pair_writes(state: &std::rc::Rc<std::cell::RefCell<MockState>>) -> Vec<(String, String)> {
    state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w"))
        .cloned()
        .collect()
}

#[test]
fn a3_daemon_asymmetric_pair_battery_restore_resend_and_write_failure() {
    let cfg = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 12, pl2: 18 },
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p6-a3-pair", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pair");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "12\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "18\n"
    );
    let st = state_json(&paths);
    assert_eq!(as_i64(get(&st, "pl1_w")), 12);
    assert_eq!(as_i64(get(&st, "pl2_w")), 18);
    assert_eq!(as_i64(get(&st, "pl_w")), 18);

    // Battery/unknown fail-safe caps each value to 10 W (each still >= 3).
    let ac_online = format!("{POWER_SUPPLY_ROOT}/AC/online");
    state
        .borrow_mut()
        .files
        .insert(ac_online.clone(), "0\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(5).expect("battery tick");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "10\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "10\n"
    );
    let st = state_json(&paths);
    assert_eq!(as_i64(get(&st, "pl1_w")), 10);
    assert_eq!(as_i64(get(&st, "pl2_w")), 10);

    // Back on AC the asymmetric pair is restored.
    state
        .borrow_mut()
        .files
        .insert(ac_online.clone(), "1\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(10).expect("ac tick");
    assert_eq!(
        pair_writes(&state),
        vec![
            (hw("panasonic_pl1_w"), "12\n".to_string()),
            (hw("panasonic_pl2_w"), "18\n".to_string()),
        ]
    );
    let st = state_json(&paths);
    assert_eq!(as_i64(get(&st, "pl1_w")), 12);
    assert_eq!(as_i64(get(&st, "pl2_w")), 18);

    // Manual resend timer (pl_reassert=60) resends the same asymmetric pair once.
    state.borrow_mut().clear_writes();
    d.tick_at(30).expect("pre resend 30");
    d.tick_at(59).expect("pre resend 59");
    d.tick_at(69).expect("pre resend 69");
    assert!(
        pair_writes(&state).is_empty(),
        "no early pair resend: {:?}",
        pair_writes(&state)
    );
    d.tick_at(70).expect("pair resend");
    assert_eq!(
        pair_writes(&state),
        vec![
            (hw("panasonic_pl1_w"), "12\n".to_string()),
            (hw("panasonic_pl2_w"), "18\n".to_string()),
        ]
    );
    let _ = fs::remove_dir_all(&dir);

    // Write failure on the second pair member fails safe (abort + firmware ownership).
    let cfg2 = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 12, pl2: 18 },
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p6-a3-pair-fail", &cfg2);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start pair fail");
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_pl2_w"), 1);
    let err = d2.tick_at(60).expect_err("resend failure");
    assert!(err.to_string().contains("panasonic_pl2_w"), "{err}");
    assert_eq!(d2.phase(), Phase::Error);
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn a3_daemon_legacy_module_fallback_writes_min_pair_with_battery_floor() {
    // Module without panasonic_pl1_w/pl2_w falls back to power1_cap = min(pl1, pl2).
    let cfg = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 12, pl2: 18 },
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p6-a3-fallback", &cfg);
    state.borrow_mut().files.remove(&hw("panasonic_pl1_w"));
    state.borrow_mut().files.remove(&hw("panasonic_pl2_w"));
    state.borrow_mut().clear_writes();
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start fallback");
    assert_eq!(
        state.borrow().files.get(&hw("power1_cap")).unwrap(),
        "12000000\n",
        "fallback writes safe min(12,18) = 12 W"
    );
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w")),
        "legacy fallback must not touch missing pair attrs"
    );

    // Battery caps each value to 10 W first; min stays 10 W.
    let ac_online = format!("{POWER_SUPPLY_ROOT}/AC/online");
    state
        .borrow_mut()
        .files
        .insert(ac_online.clone(), "0\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(5).expect("fallback battery");
    assert_eq!(
        state.borrow().files.get(&hw("power1_cap")).unwrap(),
        "10000000\n"
    );
    let _ = fs::remove_dir_all(&dir);

    // PL1 below PL2: min stays PL1 and battery clamp keeps each >= 3 W.
    let cfg2 = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 3, pl2: 20 },
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p6-a3-fallback-low", &cfg2);
    state2.borrow_mut().files.remove(&hw("panasonic_pl1_w"));
    state2.borrow_mut().files.remove(&hw("panasonic_pl2_w"));
    state2.borrow_mut().clear_writes();
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start fallback low");
    assert_eq!(
        state2.borrow().files.get(&hw("power1_cap")).unwrap(),
        "3000000\n",
        "fallback min(3,20) = 3 W"
    );
    state2.borrow_mut().files.insert(ac_online, "0\n".into());
    state2.borrow_mut().clear_writes();
    d2.tick_at(5).expect("fallback low battery");
    assert_eq!(
        state2.borrow().files.get(&hw("power1_cap")).unwrap(),
        "3000000\n",
        "battery clamp preserves the 3 W floor"
    );
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn a4_state_exposes_fan_gate_power_diagnostics_without_decision_changes() {
    use sv::json::Json;
    use sv::model::FanMode;
    use sv::sysfs::THERMAL_ROOT;
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Pi).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p6-a4-diag", &cfg);
    // Cool idle baseline: skin 26, die 30.
    for (name, val) in [
        ("temp1_input", 20000),
        ("temp2_input", 25000),
        ("temp3_input", 26000),
        ("temp4_input", 27000),
        ("temp5_input", 24000),
    ] {
        state
            .borrow_mut()
            .files
            .insert(hw(name), format!("{val}\n"));
    }
    state.borrow_mut().files.insert(
        format!("{THERMAL_ROOT}/thermal_zone0/temp"),
        "30000\n".into(),
    );
    let base_energy: u64 = 123_456_789_012;
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start diag");
    let st = state_json(&paths);
    // Existing keys are preserved; diagnostics are appended (backward compatible).
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert!(matches!(get(&st, "power_w"), Json::Null));
    assert_eq!(as_str(get(&st, "fan_gate")), "idle");
    assert_eq!(as_i64(get(&st, "fan_target_c")), 34);
    assert_eq!(as_i64(get(&st, "fan_duty_pct")), i64::from(d.fan_duty()));
    assert_eq!(as_i64(get(&st, "fan_duty_pct")), 0);
    assert_eq!(as_i64(get(&st, "fan_integral_centi")), 0);
    assert!(matches!(get(&st, "fan_gate_kick_pct"), Json::Null));
    assert!(as_bool(get(&st, "fan_gate_initialized")));

    // 10 W over 5 s drives the existing idle->load gate after load_dwell_s=5.
    for (t, energy) in [
        (5u64, base_energy + 50_000_000),
        (10, base_energy + 100_000_000),
        (15, base_energy + 150_000_000),
    ] {
        state
            .borrow_mut()
            .files
            .insert(sv::sysfs::RAPL_ENERGY.into(), format!("{energy}\n"));
        d.tick_at(t).expect("tick");
        let st = state_json(&paths);
        let pw = match get(&st, "power_w") {
            Json::Float(w) => *w,
            Json::Num(n) => *n as f64,
            other => panic!("power_w not numeric: {other}"),
        };
        assert!((pw - 10.0).abs() < 1e-6, "power_w={pw}");
        if t == 5 {
            assert_eq!(as_str(get(&st, "fan_gate")), "idle");
            assert_eq!(as_i64(get(&st, "fan_target_c")), 34);
            assert!(matches!(get(&st, "fan_gate_kick_pct"), Json::Null));
        } else if t == 10 {
            // Existing gate transition: load target 28 and one 30% kick.
            assert_eq!(as_str(get(&st, "fan_gate")), "load");
            assert_eq!(as_i64(get(&st, "fan_target_c")), 28);
            assert_eq!(as_i64(get(&st, "fan_gate_kick_pct")), 30);
            assert_eq!(as_i64(get(&st, "fan_duty_pct")), 30);
            assert!(as_bool(get(&st, "fan_gate_initialized")));
        } else {
            assert_eq!(as_str(get(&st, "fan_gate")), "load");
            assert_eq!(as_i64(get(&st, "fan_target_c")), 28);
            assert!(matches!(get(&st, "fan_gate_kick_pct"), Json::Null));
            assert_eq!(as_i64(get(&st, "fan_duty_pct")), i64::from(d.fan_duty()));
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

fn resume_clean_errors(state: &std::rc::Rc<std::cell::RefCell<MockState>>, reason: &str) {
    state.borrow_mut().files.insert(
        hw("panasonic_errors"),
        format!(
            "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason={reason}\n"
        ),
    );
}

#[test]
fn resume_last_reason_auto_recovers_on_start() {
    let (dir, paths, backend, state) = daemon_fixture("p6-resume-start", &Config::default());
    resume_clean_errors(&state, "resume");
    let d = Daemon::start(backend, paths.clone(), 0).expect("start on clean resume");
    assert_eq!(d.phase(), Phase::Managed);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "ownership")), "managed");
    assert!(as_bool(get(&st, "heartbeat_ok")));
    assert!(match &st {
        Json::Obj(entries) => !entries.iter().any(|(k, _)| k == "last_error"),
        _ => false,
    });
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn resume_last_reason_auto_recovers_on_tick() {
    let (dir, paths, backend, state) = daemon_fixture("p6-resume-tick", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), Phase::Managed);

    // Kernel reports a clean suspend/resume lifecycle marker.
    resume_clean_errors(&state, "resume");
    d.tick_at(5).expect("tick on clean resume");
    assert_eq!(d.phase(), Phase::Managed);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "ownership")), "managed");
    assert!(as_bool(get(&st, "heartbeat_ok")));
    assert!(match &st {
        Json::Obj(entries) => !entries.iter().any(|(k, _)| k == "last_error"),
        _ => false,
    });

    // suspend/reboot are also clean lifecycle markers (counters 0).
    resume_clean_errors(&state, "suspend");
    d.tick_at(10).expect("tick on clean suspend");
    assert_eq!(d.phase(), Phase::Managed);
    resume_clean_errors(&state, "reboot");
    d.tick_at(15).expect("tick on clean reboot");
    assert_eq!(d.phase(), Phase::Managed);
    let st = state_json(&paths);
    assert!(match &st {
        Json::Obj(entries) => !entries.iter().any(|(k, _)| k == "last_error"),
        _ => false,
    });
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn resume_last_reason_with_thermal_counter_still_holds() {
    let (dir, paths, backend, state) = daemon_fixture("p6-resume-thermal", &Config::default());
    state.borrow_mut().files.insert(
        hw("panasonic_errors"),
        "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=1\ndie_source=ok\nlast_reason=resume\n"
            .into(),
    );
    let d = Daemon::start(backend, paths.clone(), 0).expect("start holds but does not error");
    assert_eq!(d.phase(), Phase::Firmware);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "ownership")), "firmware");
    assert!(!as_bool(get(&st, "heartbeat_ok")));
    let err = as_str(get(&st, "last_error"));
    assert!(err.contains("safety hold"), "{err}");
    assert!(err.contains("thermal=Some(1)"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn resume_last_reason_with_unsafe_temp_still_holds() {
    let (dir, paths, backend, state) = daemon_fixture("p6-resume-hot", &Config::default());
    resume_clean_errors(&state, "resume");
    // Die over SAFETY_DIE_MAX_C (100C): 101000 mC.
    state.borrow_mut().files.insert(
        format!("{}/thermal_zone0/temp", sv::sysfs::THERMAL_ROOT),
        "101000\n".into(),
    );
    let d = Daemon::start(backend, paths.clone(), 0).expect("start holds but does not error");
    assert_eq!(d.phase(), Phase::Firmware);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    let err = as_str(get(&st, "last_error"));
    assert!(err.contains("safety hold"), "{err}");
    assert!(err.contains("temperatures"), "{err}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reload_clean_resume_recovers_to_managed() {
    let (dir, paths, backend, state) = daemon_fixture("p6-resume-reload", &Config::default());
    // Start in a held non-clean state so reload is the recovery path.
    state.borrow_mut().files.insert(
        hw("panasonic_errors"),
        "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=1\ndie_source=ok\nlast_reason=thermal\n"
            .into(),
    );
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start holds");
    assert_eq!(d.phase(), Phase::Firmware);

    // After suspend/resume the kernel reports clean resume; explicit reload recovers.
    resume_clean_errors(&state, "resume");
    d.reload_at(10).expect("reload on clean resume");
    assert_eq!(d.phase(), Phase::Managed);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "ownership")), "managed");
    assert!(as_bool(get(&st, "heartbeat_ok")));
    assert!(match &st {
        Json::Obj(entries) => !entries.iter().any(|(k, _)| k == "last_error"),
        _ => false,
    });
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn resume_last_reason_ownership_drift_reasserts_and_resumes() {
    let (dir, paths, backend, state) = daemon_fixture("p6-resume-drift", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), Phase::Managed);

    // Simulate suspend/resume ownership drift: firmware took ownership back while
    // the errors snapshot reports a clean resume reason.
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    resume_clean_errors(&state, "resume");
    state.borrow_mut().clear_writes();

    d.tick_at(5).expect("resume drift tick");
    assert_eq!(d.phase(), Phase::Managed);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "ownership")), "managed");
    assert_eq!(as_i64(get(&st, "drift_count")), 1);
    assert!(as_bool(get(&st, "heartbeat_ok")));
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n"),
        "ownership should be reasserted: {:?}",
        state.borrow().writes
    );

    // suspend takes the same resume/drift bundle.
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    resume_clean_errors(&state, "suspend");
    state.borrow_mut().clear_writes();
    d.tick_at(10).expect("suspend drift tick");
    assert_eq!(d.phase(), Phase::Managed);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_i64(get(&st, "drift_count")), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn resume_drift_resets_vendor_staging_and_reasserts() {
    fn proc_text(g: u64) -> String {
        (0..4)
            .map(|i| format!("cpu{i} {} 0 0 {} 0 0 0 0\n", g * 80, g * 20))
            .collect()
    }
    let cfg = Config {
        tier: sv::model::TierIntent::Fixed(sv::model::Tier::Performance),
        fan: sv::model::FanMode::Auto,
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p6-resume-vendor", &cfg);
    state
        .borrow_mut()
        .files
        .insert(sv::sysfs::PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    for t in 1..=7u64 {
        state
            .borrow_mut()
            .files
            .insert(sv::sysfs::PROC_STAT.into(), proc_text(1 + t));
        d.tick_at(t).expect("stage tick");
    }
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::Staging);

    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    resume_clean_errors(&state, "resume");
    state.borrow_mut().clear_writes();
    d.tick_at(8).expect("resume drift tick");

    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(d.vendor_mode(), sv::vendor::PlModeInternal::TierEnvelope);
    assert_eq!(d.fan_duty(), 0);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "ownership")), "managed");
    assert_eq!(as_str(get(&st, "fan")), "auto:cool");
    assert!(as_bool(get(&st, "heartbeat_ok")));
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n"),
        "ownership should be reasserted: {:?}",
        state.borrow().writes
    );
    let _ = fs::remove_dir_all(&dir);
}
