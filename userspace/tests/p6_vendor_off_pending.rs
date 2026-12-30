mod common;

use common::*;
use std::fs;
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

#[test]
fn vendor_off_pending_backoff_then_sensor_loss_cool_then_recovers_pi() {
    let cfg = Config {
        gap_reset: 1000, // avoid resume-gap resets over the deterministic timeline
        ..Config::default()
    }; // Pi, vendor_perf=false
    assert_eq!(cfg.fan, FanMode::Pi);
    let (dir, paths, backend, state) = daemon_fixture("p6-vendor-off-pending", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    // External vendor observed on + VR sensor missing (sensor loss) + off write fails.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_reads.insert(hw("temp4_input"));
        // Fail first two actual off attempts (t=100 and t=160); t=130 is backoff (no attempt).
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 2);
    }

    // t=100: first off attempt fails => vendor_exit_pending.
    let r = d.tick_at(100);
    assert!(r.is_ok(), "off_pending must not abort tick: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(1),
        "first off attempt should have consumed one injected failure"
    );

    // t=130: within 60s backoff window, failure still present => no new attempt.
    state.borrow_mut().clear_writes();
    let fail_remaining_before_backoff = vendor_perf_fail_writes_remaining(&state);
    let r = d.tick_at(130);
    assert!(r.is_ok(), "backoff tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    let vendor_writes_backoff = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_vendor_perf"))
        .count();
    assert_eq!(
        vendor_writes_backoff, 0,
        "no vendor_perf write should be attempted during backoff window"
    );
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        fail_remaining_before_backoff,
        "backoff tick must not consume fail_writes (no attempt)"
    );

    // t=160: 60s after first attempt => retry; failure still present.
    state.borrow_mut().clear_writes();
    let r = d.tick_at(160);
    assert!(r.is_ok(), "retry tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(0),
        "retry at t=160 should have attempted and consumed the second injected failure"
    );

    // t=220: clear fail_writes, off succeeds; sensor loss still present => sensor_loss_cool same tick.
    {
        let mut s = state.borrow_mut();
        s.fail_writes.remove(&hw("panasonic_vendor_perf"));
        // keep VR missing (sensor loss) and observed vendor still "on" in sysfs until write lands
        s.clear_writes();
    }
    let r = d.tick_at(220);
    assert!(r.is_ok(), "successful off tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "fan_control_mode")),
        "sensor_loss_cool",
        "after off succeeds, sensor loss should take over same tick"
    );
    assert_eq!(as_str(get(&st, "curve")), "cool");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    // The off write should have happened.
    let vendor_writes_success = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .count();
    assert!(
        vendor_writes_success >= 1,
        "expected vendor_perf=off write at t=220"
    );

    // Restore VR sensor and tick a few times => returns to pi with gate active.
    {
        let mut s = state.borrow_mut();
        s.fail_reads.remove(&hw("temp4_input"));
        s.files.insert(hw("temp4_input"), "40000\n".into());
        // observed vendor is now off (the successful write set it); keep consistent.
        s.files.insert(hw("panasonic_vendor_perf"), "off\n".into());
    }
    let mut now = 220u64;
    for _ in 0..3 {
        now += 5;
        d.tick_at(now).expect("recovery tick");
    }
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "pi");
    assert!(as_bool(get(&st, "fan_gate_active")));
    assert_eq!(as_str(get(&st, "phase")), "managed");

    let _ = fs::remove_dir_all(&dir);
}
