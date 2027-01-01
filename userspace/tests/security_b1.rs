mod common;
use common::*;
use std::fs;
use sv::backend::MAX_ERROR_CHARS;
use sv::config::Config;
use sv::daemon::{DAEMON_TICK_S, Daemon, HEARTBEAT_INTERVAL_S, Phase};
use sv::model::FanMode;

#[test]
fn heartbeat_interval_margin_against_min_kernel_timeout() {
    // Kernel minimum legal heartbeat_timeout is 5 s (unchanged ABI).
    const MIN_KERNEL_HEARTBEAT_TIMEOUT_S: u64 = 5;
    const {
        assert!(HEARTBEAT_INTERVAL_S == 1);
        assert!(DAEMON_TICK_S == 5);
        assert!(HEARTBEAT_INTERVAL_S < MIN_KERNEL_HEARTBEAT_TIMEOUT_S);
        assert!(
            HEARTBEAT_INTERVAL_S * MIN_KERNEL_HEARTBEAT_TIMEOUT_S <= MIN_KERNEL_HEARTBEAT_TIMEOUT_S
        );
        assert!(
            MIN_KERNEL_HEARTBEAT_TIMEOUT_S - HEARTBEAT_INTERVAL_S >= 4,
            "1 s heartbeat keeps >=4 s margin at heartbeat_timeout=5"
        );
        assert!(DAEMON_TICK_S >= HEARTBEAT_INTERVAL_S * MIN_KERNEL_HEARTBEAT_TIMEOUT_S);
    }
}

#[test]
fn manual_marker_arbitration_survives_sensor_loss_hold_and_restores() {
    let mut cfg = Config {
        fan: FanMode::Auto,
        vendor_perf: false,
        ..Config::default()
    };
    cfg.set_fan(FanMode::Auto).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("b1-manual-arb", &cfg);
    state.borrow_mut().files.insert(
        paths.manual_fan_file.clone(),
        "boottime=0\nboot_id=boot\nspeed=55\n".to_string(),
    );
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual");
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:55");
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");

    // Missing sensors keep the F-001 firmware safety hold; marker stays and
    // no manual/PI/PWM control write is emitted.
    state.borrow_mut().files.remove(&hw("temp2_input"));
    state.borrow_mut().files.remove(&hw("temp3_input"));
    state.borrow_mut().clear_writes();
    d.tick_at(1).expect("sensor loss hold tick");
    assert_eq!(d.phase(), Phase::Firmware);
    assert!(
        state.borrow().files.contains_key(&paths.manual_fan_file),
        "manual marker preserved during sensor loss hold"
    );
    assert!(
        !state.borrow().writes.iter().any(|(p, _)| p == &hw("pwm1")),
        "no pwm1 write during sensor loss hold: {:?}",
        state.borrow().writes
    );

    // Restoring temps and reloading returns to manual arbitration and rewrites
    // the stored manual duty.
    state
        .borrow_mut()
        .files
        .insert(hw("temp2_input"), "40000\n".to_string());
    state
        .borrow_mut()
        .files
        .insert(hw("temp3_input"), "41000\n".to_string());
    state.borrow_mut().clear_writes();
    d.reload_at(2).expect("reload after sensor restore");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(as_str(get(&state_json(&paths), "fan")), "manual:55");
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "55\n");
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("pwm1") && v == "55\n"),
        "manual duty restored after sensor recovery"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn heartbeat_at_managed_writes_only_heartbeat() {
    let (dir, paths, backend, state) = daemon_fixture("b1-hb-managed", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), Phase::Managed);
    state.borrow_mut().clear_writes();
    d.heartbeat_at(1).expect("managed heartbeat");
    assert_eq!(
        state.borrow().writes,
        vec![(hw("panasonic_heartbeat"), "1\n".to_string())],
        "1 s heartbeat must write only panasonic_heartbeat=1"
    );
    assert!(d.heartbeat_ok());
    assert!(d.last_error().is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn heartbeat_at_non_managed_phases_do_not_write() {
    // Firmware phase.
    let cfg = Config {
        firmware_handback: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("b1-hb-firmware", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start firmware");
    assert_eq!(d.phase(), Phase::Firmware);
    state.borrow_mut().clear_writes();
    d.heartbeat_at(1).expect("firmware heartbeat no-op");
    assert!(state.borrow().writes.is_empty());
    assert!(!d.heartbeat_ok());
    let _ = fs::remove_dir_all(&dir);

    // Stopped phase.
    let (dir, paths, backend, state) = daemon_fixture("b1-hb-stopped", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.shutdown(1).expect("shutdown");
    assert_eq!(d.phase(), Phase::Stopped);
    state.borrow_mut().clear_writes();
    d.heartbeat_at(2).expect("stopped heartbeat no-op");
    assert!(state.borrow().writes.is_empty());
    assert!(!d.heartbeat_ok());
    let _ = fs::remove_dir_all(&dir);

    // Error phase (non-resume heartbeat failure aborts to Error).
    let (dir, paths, backend, state) = daemon_fixture("b1-hb-error", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_heartbeat"), 1);
    assert!(d.tick_at(1).is_err());
    assert_eq!(d.phase(), Phase::Error);
    state.borrow_mut().clear_writes();
    d.heartbeat_at(2).expect("error heartbeat no-op");
    assert!(state.borrow().writes.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn heartbeat_at_failure_is_bounded_and_next_tick_recovers() {
    let (dir, paths, backend, state) = daemon_fixture("b1-hb-fail", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), Phase::Managed);
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_heartbeat"), 1);
    let err = d.heartbeat_at(1).expect_err("injected heartbeat failure");
    let msg = err.to_string();
    assert!(msg.starts_with("heartbeat failed:"), "{msg}");
    assert!(!d.heartbeat_ok());
    assert_eq!(
        d.phase(),
        Phase::Managed,
        "must not panic/abort or hand back"
    );
    assert_eq!(
        d.last_error(),
        Some(msg.as_str()),
        "bounded last_error records heartbeat failure"
    );
    assert!(
        msg.chars().count() <= MAX_ERROR_CHARS,
        "heartbeat error must be bounded, got {}",
        msg.chars().count()
    );
    assert!(
        state.borrow().writes.is_empty(),
        "failure must not issue EC control writes: {:?}",
        state.borrow().writes
    );

    // Successful lightweight heartbeat clears the heartbeat error.
    d.heartbeat_at(2).expect("heartbeat retry succeeds");
    assert!(d.heartbeat_ok());
    assert!(d.last_error().is_none());
    assert_eq!(
        state.borrow().writes,
        vec![(hw("panasonic_heartbeat"), "1\n".to_string())]
    );

    // A fresh failure is recovered by the existing 5 s control tick logic.
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_heartbeat"), 1);
    assert!(d.heartbeat_at(3).is_err());
    assert!(!d.heartbeat_ok());
    d.tick_at(5).expect("next control tick recovers");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(d.heartbeat_ok());
    assert!(d.last_error().is_none());
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert!(as_bool(get(&st, "heartbeat_ok")));
    assert!(error_text(&st).is_none(), "heartbeat error cleared");
    let _ = fs::remove_dir_all(&dir);
}
