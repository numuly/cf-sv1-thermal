mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::json::Json;
use sv::policy::{TurboGuard, desired_no_turbo, temp_physically_valid};
use sv::sysfs::{NO_TURBO, THERMAL_ROOT};

fn die_path() -> String {
    format!("{THERMAL_ROOT}/thermal_zone0/temp")
}

fn set_die(state: &std::rc::Rc<std::cell::RefCell<MockState>>, mc: &str) {
    state
        .borrow_mut()
        .files
        .insert(die_path(), format!("{mc}\n"));
}

fn assert_no_managed_takeover_writes(state: &std::rc::Rc<std::cell::RefCell<MockState>>) {
    let w = state.borrow().writes.clone();
    assert!(
        !w.iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n"),
        "must not write ownership=managed: {w:?}"
    );
    assert!(
        !w.iter()
            .any(|(p, v)| p == &hw("panasonic_heartbeat") && v == "1\n"),
        "must not write heartbeat=1: {w:?}"
    );
    assert!(
        !w.iter().any(|(p, v)| p.as_str() == NO_TURBO && v == "0\n"),
        "must not write no_turbo=0: {w:?}"
    );
}

fn assert_control_writes_absent_after_clear(state: &std::rc::Rc<std::cell::RefCell<MockState>>) {
    let w = state.borrow().writes.clone();
    for (p, v) in &w {
        let allowed = p == &hw("panasonic_heartbeat")
            || (p == &hw("panasonic_ownership") && v == "firmware\n");
        assert!(
            allowed,
            "unexpected control write during safety hold: {p}={v:?}"
        );
    }
    assert!(
        !w.iter().any(|(p, _)| p.as_str() == NO_TURBO),
        "no_turbo must not be written during safety hold: {w:?}"
    );
    for name in [
        "pwm1",
        "pwm1_enable",
        "panasonic_curve",
        "panasonic_pl1_w",
        "panasonic_pl2_w",
        "power1_cap",
        "panasonic_vendor_perf",
    ] {
        assert!(
            !w.iter().any(|(p, _)| p == &hw(name)),
            "control write {name} must not happen during safety hold: {w:?}"
        );
    }
}

#[test]
fn f001_negative_die_at_start_holds_firmware_not_managed() {
    for raw in ["-50000", "-1", "-274000"] {
        let cfg = Config::default();
        let (dir, paths, backend, state) = daemon_fixture(&format!("f001-start-die-{raw}"), &cfg);
        set_die(&state, raw);
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start with negative die");
        assert_eq!(d.phase(), Phase::Firmware, "raw={raw}");
        let st = state_json(&paths);
        assert_eq!(as_str(get(&st, "phase")), "firmware");
        assert_eq!(as_str(get(&st, "ownership")), "firmware");
        assert!(!as_bool(get(&st, "heartbeat_ok")));
        assert!(matches!(get(&st, "die_c"), Json::Null));
        let err = error_text(&st).unwrap_or("");
        assert!(
            err.contains("safety hold: temperatures"),
            "raw={raw} err={err}"
        );
        assert_no_managed_takeover_writes(&state);
        assert!(state.borrow().writes.is_empty());

        // Firmware hold rejects ticks; still not safe on reload stays held.
        assert!(d.tick_at(5).is_err());
        assert!(d.reload_at(10).is_err());
        assert_eq!(d.phase(), Phase::Firmware);
        assert_no_managed_takeover_writes(&state);

        // Only once temperature is physically safe may reload take over.
        set_die(&state, "45000");
        d.reload_at(15).expect("reload with safe die");
        assert_eq!(d.phase(), Phase::Managed);
        let st_ok = state_json(&paths);
        assert_eq!(as_str(get(&st_ok, "phase")), "managed");
        assert!(
            state
                .borrow()
                .writes
                .iter()
                .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "managed\n" })
        );
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn f001_degraded_die_source_holds_firmware_not_managed() {
    let cfg = Config::default();
    let (dir, paths, backend, state) = daemon_fixture("f001-degraded-die", &cfg);
    state.borrow_mut().files.insert(
        hw("panasonic_errors"),
        "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=degraded\nlast_reason=none\n"
            .into(),
    );
    let d = Daemon::start(backend, paths.clone(), 0).expect("start degraded");
    assert_eq!(d.phase(), Phase::Firmware);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "ownership")), "firmware");
    assert!(!as_bool(get(&st, "heartbeat_ok")));
    let err = error_text(&st).unwrap_or("");
    assert!(err.contains("die_source=degraded"), "err={err}");
    assert_no_managed_takeover_writes(&state);
    assert!(state.borrow().writes.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn f001_managed_tick_negative_die_hands_back_firmware() {
    let cfg = Config::default();
    let (dir, paths, backend, state) = daemon_fixture("f001-managed-die", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), Phase::Managed);
    d.tick_at(5).expect("normal tick");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p.as_str() == NO_TURBO),
        "precondition: normal managed tick writes no_turbo"
    );

    set_die(&state, "-50000");
    state.borrow_mut().clear_writes();
    d.tick_at(10).expect("fault tick returns safety snapshot");
    assert_eq!(d.phase(), Phase::Firmware);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "ownership")), "firmware");
    assert!(!as_bool(get(&st, "heartbeat_ok")));
    assert!(matches!(get(&st, "die_c"), Json::Null));
    let err = error_text(&st).unwrap_or("");
    assert!(err.contains("safety hold: temperatures"), "err={err}");
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "firmware\n" }),
        "safety hold must write ownership=firmware"
    );
    assert_control_writes_absent_after_clear(&state);

    // Firmware hold tick is rejected and writes nothing.
    state.borrow_mut().clear_writes();
    assert!(d.tick_at(15).is_err());
    assert!(state.borrow().writes.is_empty());

    // Recovery only when temperature is safe again.
    set_die(&state, "45000");
    d.reload_at(20).expect("reload with safe die");
    assert_eq!(d.phase(), Phase::Managed);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn f001_managed_tick_negative_skin_or_vr_hands_back_firmware() {
    let cases: [(&str, &[(&str, &str)]); 2] = [
        (
            "skin",
            &[("temp2_input", "-1000"), ("temp3_input", "-1000")],
        ),
        ("vr", &[("temp4_input", "-1000")]),
    ];
    for (label, patches) in cases {
        let cfg = Config::default();
        let (dir, paths, backend, state) = daemon_fixture(&format!("f001-managed-{label}"), &cfg);
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
        assert_eq!(d.phase(), Phase::Managed);
        d.tick_at(5).expect("normal tick");
        for (name, value) in patches {
            state
                .borrow_mut()
                .files
                .insert(hw(name), format!("{value}\n"));
        }
        state.borrow_mut().clear_writes();
        d.tick_at(10).expect("fault tick");
        assert_eq!(d.phase(), Phase::Firmware, "{label}");
        let st = state_json(&paths);
        assert_eq!(as_str(get(&st, "phase")), "firmware", "{label}");
        assert_eq!(as_str(get(&st, "ownership")), "firmware", "{label}");
        assert!(!as_bool(get(&st, "heartbeat_ok")), "{label}");
        let err = error_text(&st).unwrap_or("");
        assert!(
            err.contains("safety hold: temperatures"),
            "{label} err={err}"
        );
        assert!(
            state
                .borrow()
                .writes
                .iter()
                .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "firmware\n" }),
            "{label}: handback write required"
        );
        assert_control_writes_absent_after_clear(&state);
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn f001_turbo_guard_rejects_negative_and_non_finite_temps() {
    let mut g = TurboGuard::new();
    assert!(
        g.step(
            1,
            Some(30.0),
            None,
            Some(40.0),
            Some(60.0),
            Some(false),
            false,
            false,
            true
        )
        .allow
    );

    for bad in [
        Some(-1.0),
        Some(-50.0),
        Some(-274.0),
        Some(f32::NAN),
        Some(f32::INFINITY),
        Some(f32::NEG_INFINITY),
    ] {
        for (skin, skin2, vr, die) in [
            (Some(30.0), None, Some(40.0), bad),
            (bad, None, Some(40.0), Some(60.0)),
            (Some(30.0), bad, Some(40.0), Some(60.0)),
            (Some(30.0), None, bad, Some(60.0)),
            (None, None, None, bad),
        ] {
            let mut guard = TurboGuard::new();
            let out = guard.step(2, skin, skin2, vr, die, Some(false), false, false, true);
            assert!(
                !out.allow,
                "bad={bad:?} inputs=({skin:?},{skin2:?},{vr:?},{die:?})"
            );
            assert_eq!(out.reason, "sensor invalid");
        }
    }

    // An invalid reading clears the latch so a subsequent safe reading can
    // recover immediately (it must not leave Turbo disallowed from latched).
    let mut g = TurboGuard::new();
    assert!(
        !g.step(
            1,
            None,
            None,
            None,
            Some(85.0),
            Some(false),
            false,
            false,
            true
        )
        .allow
    );
    let invalid = g.step(
        2,
        None,
        None,
        None,
        Some(-50.0),
        Some(false),
        false,
        false,
        true,
    );
    assert!(!invalid.allow);
    assert_eq!(invalid.reason, "sensor invalid");
    assert!(
        g.step(
            3,
            None,
            None,
            None,
            Some(60.0),
            Some(false),
            false,
            false,
            true
        )
        .allow
    );

    // Negative die must converge no_turbo to 1 (Turbo disallowed).
    let mut g = TurboGuard::new();
    let out = g.step(
        1,
        Some(30.0),
        None,
        Some(40.0),
        Some(-50.0),
        Some(false),
        false,
        false,
        true,
    );
    assert!(!out.allow);
    assert_eq!(
        desired_no_turbo(
            sv::model::TurboMode::Auto,
            sv::model::Tier::Balanced,
            Some(false),
            out.allow
        ),
        1
    );
    assert_eq!(
        desired_no_turbo(
            sv::model::TurboMode::On,
            sv::model::Tier::Performance,
            Some(false),
            out.allow
        ),
        1
    );
    assert!(temp_physically_valid(Some(0.0)));
    assert!(!temp_physically_valid(Some(-0.001)));
    assert!(!temp_physically_valid(Some(f32::NAN)));
    assert!(!temp_physically_valid(None));
}

#[test]
fn f001_sysfs_negative_die_maps_to_none_and_daemon_safety_hold() {
    let cfg = Config::default();
    let (dir, paths, mut backend, state) = daemon_fixture("f001-sysfs-negative-die", &cfg);
    set_die(&state, "-50000");
    let tel = sv::sysfs::read_telemetry(&mut backend, Some(HW));
    assert_eq!(tel.die_c, None, "negative die must map to None");
    assert_eq!(tel.skin_c, Some(41.0));
    assert_eq!(tel.vr_c, Some(40.0));

    let d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), Phase::Firmware);
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "ownership")), "firmware");
    assert!(matches!(get(&st, "die_c"), Json::Null));
    let err = error_text(&st).unwrap_or("");
    assert!(err.contains("safety hold: temperatures"), "err={err}");
    assert!(err.contains("die=None"), "err={err}");
    assert_no_managed_takeover_writes(&state);
    assert!(state.borrow().writes.is_empty());
    let _ = fs::remove_dir_all(&dir);
}
