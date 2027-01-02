mod common;

use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::FanMode;

fn vendor_writes(state: &std::rc::Rc<std::cell::RefCell<MockState>>) -> Vec<(String, String)> {
    state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_vendor_perf"))
        .cloned()
        .collect()
}

fn cfg() -> Config {
    Config {
        gap_reset: 1000,
        ..Config::default()
    }
}

#[test]
fn postreboot_startup_eple_inside_mirror_off_uses_off_force() {
    let cfg = cfg();
    assert_eq!(cfg.fan, FanMode::Pi);
    let (dir, paths, backend, state) = daemon_fixture("security-b3-startup", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_eple"), "0x0\n".into());
        s.files
            .insert(hw("panasonic_ownership"), "firmware\n".into());
        s.files.insert(hw("panasonic_vendor_perf"), "off\n".into());
        s.clear_writes();
    }

    let d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), sv::daemon::Phase::Managed);

    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "ownership")), "managed");
    assert!(as_bool(get(&st, "vendor_off_pending")));
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "vendor_mirror")));
    assert_eq!(as_str(get(&st, "eple_raw")), "0x0");
    assert_eq!(as_str(get(&st, "vendor_truth")), "inside");
    assert!(
        as_str(get(&st, "last_error")).contains("EPLE still inside"),
        "expected awaiting-confirmation warning: {:?}",
        error_text(&st)
    );

    let writes = state.borrow().writes.clone();
    assert!(
        writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n"),
        "startup must take managed ownership: {writes:?}"
    );
    let vw = vendor_writes(&state);
    assert_eq!(
        vw,
        vec![(hw("panasonic_vendor_perf"), "off-force\n".to_string())],
        "EPLE=0x0 with mirror off must use the explicit off-force token, not plain off"
    );
    assert!(
        !vw.iter().any(|(_, v)| v == "off\n"),
        "plain off would be short-circuited by the kernel idempotent guard"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn recovery_eple_left_clears_pending_without_write_and_survives_timeout() {
    let cfg = cfg();
    let (dir, paths, backend, state) = daemon_fixture("security-b3-recovery", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_eple"), "0x0\n".into());
        s.files
            .insert(hw("panasonic_ownership"), "firmware\n".into());
        s.files.insert(hw("panasonic_vendor_perf"), "off\n".into());
        s.clear_writes();
    }
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let st = state_json(&paths);
    assert!(as_bool(get(&st, "vendor_off_pending")));
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert_eq!(
        vendor_writes(&state),
        vec![(hw("panasonic_vendor_perf"), "off-force\n".to_string())]
    );

    // EC EPLE becomes 0x1 (left) while kernel mirror still reads off.
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_eple"), "0x1\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "off\n".into());
    state.borrow_mut().clear_writes();

    // Next tick (well inside the 60 s write backoff) confirms off without writing.
    let snap = d.tick_at(5).expect("recovery tick");
    assert_eq!(as_str(get(&snap, "phase")), "managed");
    assert_eq!(as_str(get(&snap, "ownership")), "managed");
    assert!(!as_bool(get(&snap, "vendor_off_pending")));
    assert_eq!(as_str(get(&snap, "fan_control_mode")), "pi");
    assert_eq!(as_str(get(&snap, "eple_raw")), "0x1");
    assert_eq!(as_str(get(&snap, "vendor_truth")), "left");
    assert!(
        error_text(&snap).is_none(),
        "vendor pending error must clear: {:?}",
        error_text(&snap)
    );
    assert!(
        vendor_writes(&state).is_empty(),
        "EPLE-left confirmation must not write vendor_perf: {:?}",
        vendor_writes(&state)
    );

    // Crossing the 300 s pending timeout later must not error: pending was cleared.
    for now in [100u64, 200, 305, 400] {
        state.borrow_mut().clear_writes();
        let snap = d.tick_at(now).expect("post-recovery tick");
        assert_eq!(as_str(get(&snap, "phase")), "managed", "t={now}");
        assert_eq!(as_str(get(&snap, "ownership")), "managed", "t={now}");
        assert!(!as_bool(get(&snap, "vendor_off_pending")), "t={now}");
        assert_eq!(as_str(get(&snap, "fan_control_mode")), "pi", "t={now}");
        assert!(error_text(&snap).is_none(), "t={now}");
        assert!(
            vendor_writes(&state).is_empty(),
            "no vendor write after confirmation at t={now}: {:?}",
            vendor_writes(&state)
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn persistent_eple_inside_retries_off_force_at_60s_and_times_out_at_300s() {
    let cfg = cfg();
    let (dir, paths, backend, state) = daemon_fixture("security-b3-persistent", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_eple"), "0x0\n".into());
        s.files
            .insert(hw("panasonic_ownership"), "firmware\n".into());
        s.files.insert(hw("panasonic_vendor_perf"), "off\n".into());
        s.clear_writes();
    }
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(
        vendor_writes(&state),
        vec![(hw("panasonic_vendor_perf"), "off-force\n".to_string())]
    );

    // t=30: within 60 s backoff from the t=0 attempt => no write.
    state.borrow_mut().clear_writes();
    let snap = d.tick_at(30).expect("backoff tick");
    assert!(as_bool(get(&snap, "vendor_off_pending")));
    assert_eq!(
        as_str(get(&snap, "fan_control_mode")),
        "vendor_exit_pending"
    );
    assert!(
        vendor_writes(&state).is_empty(),
        "no write inside 60 s backoff: {:?}",
        vendor_writes(&state)
    );

    // t=60: retry fires and still uses off-force (plain off would short-circuit).
    state.borrow_mut().clear_writes();
    let snap = d.tick_at(60).expect("first retry tick");
    assert!(as_bool(get(&snap, "vendor_off_pending")));
    assert!(
        as_str(get(&snap, "last_error")).contains("EPLE still inside"),
        "retry keeps awaiting-confirmation warning"
    );
    assert_eq!(
        vendor_writes(&state),
        vec![(hw("panasonic_vendor_perf"), "off-force\n".to_string())],
        "60 s retry must resend off-force"
    );

    // t=90: backoff again; t=120: second retry still off-force.
    state.borrow_mut().clear_writes();
    d.tick_at(90).expect("backoff tick 2");
    assert!(vendor_writes(&state).is_empty());
    state.borrow_mut().clear_writes();
    let snap = d.tick_at(120).expect("second retry tick");
    assert!(as_bool(get(&snap, "vendor_off_pending")));
    assert_eq!(
        vendor_writes(&state),
        vec![(hw("panasonic_vendor_perf"), "off-force\n".to_string())]
    );

    // t=300: pending timeout still escalates to error; no off-force write at timeout.
    state.borrow_mut().clear_writes();
    let r = d.tick_at(300);
    assert!(r.is_err(), "300 s pending timeout must still error: {r:?}");
    assert!(
        vendor_writes(&state).is_empty(),
        "timeout tick must fail before writing vendor_perf: {:?}",
        vendor_writes(&state)
    );
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert!(
        as_str(get(&st, "last_error")).contains("off still pending"),
        "timeout error wording preserved: {:?}",
        error_text(&st)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vendor_on_exit_with_mirror_on_uses_plain_off_not_off_force() {
    let cfg = cfg();
    let (dir, paths, backend, state) = daemon_fixture("security-b3-on-plain-off", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(1).expect("baseline tick");

    // Normal vendor_on exit: mirror reads on, EPLE=0x0 (inside this tick sample).
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.files.insert(hw("panasonic_eple"), "0x0\n".into());
        s.clear_writes();
    }
    let r = d.tick_at(10);
    assert!(r.is_ok(), "vendor_on exit tick must not abort: {r:?}");
    let vw = vendor_writes(&state);
    assert_eq!(
        vw,
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())],
        "mirror on with EPLE inside must use plain off (not forced)"
    );
    let st = state_json(&paths);
    assert!(as_bool(get(&st, "vendor_off_pending")));
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    let _ = fs::remove_dir_all(&dir);

    // EPLE unavailable (legacy accept): mirror on -> plain off, legacy wording.
    let (dir2, paths2, backend2, state2) = daemon_fixture("security-b3-legacy", &cfg);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start");
    d2.tick_at(1).expect("baseline tick");
    {
        let mut s = state2.borrow_mut();
        s.files.remove(&hw("panasonic_eple"));
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.clear_writes();
    }
    let snap = d2.tick_at(10).expect("legacy accept tick");
    assert_eq!(
        vendor_writes(&state2),
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())],
        "EPLE unavailable with mirror on must use plain off"
    );
    assert!(!as_bool(get(&snap, "vendor_off_pending")));
    assert_eq!(as_str(get(&snap, "fan_control_mode")), "pi");
    assert!(error_text(&snap).is_none());
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn mirror_on_with_eple_left_still_writes_off_to_clear_mirror() {
    let cfg = cfg();
    let (dir, paths, backend, state) = daemon_fixture("security-b3-mirror-on-left", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(1).expect("baseline tick");
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.files.insert(hw("panasonic_eple"), "0x1\n".into());
        s.clear_writes();
    }
    let snap = d.tick_at(10).expect("mirror-on EPLE-left tick");
    assert_eq!(
        vendor_writes(&state),
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())],
        "mirror explicitly on must still be cleared with a plain off write"
    );
    assert!(!as_bool(get(&snap, "vendor_off_pending")));
    assert_eq!(as_str(get(&snap, "fan_control_mode")), "pi");
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_vendor_perf"))
            .map(String::as_str),
        Some("off\n")
    );
    let _ = fs::remove_dir_all(&dir);
}
