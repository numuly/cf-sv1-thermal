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

#[test]
fn resume_rediscovers_vendor_on_after_drift_reassert() {
    // Case 1: daemon running managed, vendor off (normal). Simulate a resume-like
    // condition via ownership drift reassert path (last_reason=resume, ownership
    // not managed). The resume-like reassert resets vendor controller state.
    // After reset + same tick, observed vendor_perf="on" must trigger leave
    // (attempt off), not be silently ignored.
    let cfg = Config::default(); // Pi, vendor_perf=false
    assert_eq!(cfg.fan, FanMode::Pi);
    let (_dir, paths, backend, state) = daemon_fixture("p6-vendor-resume-rediscovers", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    let r = d.tick_at(1);
    assert!(r.is_ok(), "initial tick: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "pi");

    // Simulate resume-like drift: firmware took ownership back, kernel reports
    // last_reason=resume (clean counters), and vendor firmware is observed ON.
    {
        let mut s = state.borrow_mut();
        s.files
            .insert(hw("panasonic_ownership"), "firmware\n".into());
        s.files.insert(
            hw("panasonic_errors"),
            "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason=resume\n"
                .into(),
        );
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.clear_writes();
    }

    let r = d.tick_at(2);
    assert!(r.is_ok(), "resume drift tick must not abort: {r:?}");

    // Concrete proof it did NOT silently ignore: an off write was attempted.
    let vendor_off_writes = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, v)| p == &hw("panasonic_vendor_perf") && v == "off\n")
        .count();
    assert!(
        vendor_off_writes >= 1,
        "resume reset must rediscover observed vendor=on and attempt off write; writes={:?}",
        state.borrow().writes
    );

    // Off write succeeded in mock, so daemon should not be stuck in vendor_exit_pending.
    let st = state_json(&paths);
    let mode = as_str(get(&st, "fan_control_mode"));
    assert!(
        mode == "pi" || mode == "fixed" || mode == "sensor_loss_cool",
        "after successful off, should not be stuck in vendor/vendor_exit_pending; got {mode}"
    );
    assert_ne!(mode, "vendor", "must not remain in vendor mode");
    assert_ne!(
        mode, "vendor_exit_pending",
        "off succeeded so should not be pending"
    );

    // Ownership was reasserted back to managed.
    let ownership = state
        .borrow()
        .files
        .get(&hw("panasonic_ownership"))
        .cloned()
        .unwrap_or_default();
    assert_eq!(ownership, "managed\n");
}

#[test]
fn persistent_off_pending_retries_every_60s_then_escalates_on_timeout() {
    // Case 2: observed vendor on + sensor loss, off write fails persistently.
    // Daemon retries every 60s with backoff, but escalates to fail-closed error
    // after VENDOR_OFF_PENDING_TIMEOUT_S (prevents infinite "managed but not controlling").
    // Note: injected write failures are NOT recorded in mock.writes (the mock
    // returns Err without pushing). So retry attempts are proven by the
    // fail_writes remaining counter decrementing.
    let cfg = Config {
        gap_reset: 1000, // avoid resume-gap resets over the deterministic timeline
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-vendor-off-pending-persistent", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_reads.insert(hw("temp4_input")); // VR missing => sensor loss
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 100); // fail for many retries
    }

    // t=100: first attempt fails => vendor_exit_pending.
    let r = d.tick_at(100);
    assert!(r.is_ok(), "off_pending must not abort tick: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(99),
        "first off attempt should consume one injected failure"
    );

    // t=130: within 60s backoff window => no retry attempt.
    let fail_before = vendor_perf_fail_writes_remaining(&state);
    let r = d.tick_at(130);
    assert!(r.is_ok(), "backoff tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        fail_before,
        "backoff (30s since t=100) must not consume injected failure"
    );

    // t=160: 60s elapsed since first attempt (t=100) => retry attempted, still fails.
    let fail_before = vendor_perf_fail_writes_remaining(&state);
    let r = d.tick_at(160);
    assert!(r.is_ok(), "retry tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(fail_before.unwrap() - 1),
        "retry at t=160 (60s after t=100) must attempt and consume one failure"
    );

    // t=190: backoff again (30s since t=160 retry).
    let fail_before = vendor_perf_fail_writes_remaining(&state);
    let r = d.tick_at(190);
    assert!(r.is_ok(), "backoff tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        fail_before,
        "backoff (30s since t=160) must not consume injected failure"
    );

    // t=220: another 60s since t=160 => retry attempted, still fails. No escalation.
    let fail_before = vendor_perf_fail_writes_remaining(&state);
    let r = d.tick_at(220);
    assert!(r.is_ok(), "retry tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(fail_before.unwrap() - 1),
        "retry at t=220 must attempt and consume one failure"
    );

    // t=280: still retrying, still pending, still not error (no abort).
    let fail_before = vendor_perf_fail_writes_remaining(&state);
    let r = d.tick_at(280);
    assert!(r.is_ok(), "retry tick must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(fail_before.unwrap() - 1),
        "retry at t=280 must attempt and consume one failure"
    );

    // t=340: still before the 300s timeout (off_pending_since=100), so no escalation yet.
    let fail_before = vendor_perf_fail_writes_remaining(&state);
    let r = d.tick_at(340);
    assert!(
        r.is_ok(),
        "before timeout, pending must not escalate to error: {r:?}"
    );
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_eq!(
        vendor_perf_fail_writes_remaining(&state),
        Some(fail_before.unwrap() - 1),
        "retry at t=340 must attempt and consume one failure; timeout is at t=400"
    );
}

#[test]
fn observed_vendor_none_parse_unknown_does_not_trigger_leave_tier_envelope() {
    // Case 3: documents blind spot. When vendor_perf sysfs contains an unknown
    // value (e.g. "garbage" or "1"), parsing yields None. With controller in
    // TierEnvelope, this does NOT trigger a leave/off attempt.
    let cfg = Config::default();
    let (_dir, paths, backend, state) = daemon_fixture("p6-vendor-unknown-no-leave", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    // Establish normal managed baseline.
    let r = d.tick_at(1);
    assert!(r.is_ok());

    // Unknown/garbage vendor_perf value => observed becomes None per sysfs parse.
    {
        let mut s = state.borrow_mut();
        s.files
            .insert(hw("panasonic_vendor_perf"), "garbage\n".into());
        s.clear_writes();
    }
    let r = d.tick_at(2);
    assert!(
        r.is_ok(),
        "tick with unknown vendor_perf must not abort: {r:?}"
    );

    let vendor_writes: Vec<_> = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_vendor_perf"))
        .cloned()
        .collect();
    assert!(
        vendor_writes.is_empty(),
        "unknown observed (None) must not trigger vendor off write; writes={vendor_writes:?}"
    );
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "pi");

    // Also check a numeric "1" form (not "on"/"off") - same blind spot.
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "1\n".into());
        s.clear_writes();
    }
    let r = d.tick_at(3);
    assert!(
        r.is_ok(),
        "tick with numeric vendor_perf must not abort: {r:?}"
    );
    let vendor_writes: Vec<_> = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_vendor_perf"))
        .cloned()
        .collect();
    assert!(
        vendor_writes.is_empty(),
        "numeric '1' observed (None) must not trigger vendor off write; writes={vendor_writes:?}"
    );
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "pi");
}

#[test]
fn vendor_off_timeout_then_shutdown_preserves_error_phase() {
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-vendor-off-timeout-shutdown", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_reads.insert(hw("temp4_input")); // sensor loss keeps want_vendor=false
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 200);
    }

    let r = d.tick_at(100);
    assert!(r.is_ok(), "initial off_pending must not abort: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");

    // Reach timeout (pending_since=100, timeout=300s).
    let r = d.tick_at(400);
    assert!(r.is_err(), "timeout must escalate: {r:?}");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "error");

    // Simulate process exit path: main calls shutdown() after tick error.
    let sr = d.shutdown(401);
    assert!(
        sr.is_ok(),
        "shutdown after error should still attempt handback: {sr:?}"
    );
    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "phase")),
        "error",
        "shutdown must not overwrite Error with Stopped"
    );
    let last = as_str(get(&st, "last_error"));
    assert!(
        last.contains("off still pending") || last.contains("vendor perf"),
        "original reason preserved: {last}"
    );
}

#[test]
fn eple_inside_blocks_mirror_off_reconcile() {
    // EPLE is the stronger truth: if EPLE says inside, mirror saying off must not reconcile.
    let cfg = Config::default();
    let (_dir, paths, backend, state) = daemon_fixture("p6-eple-inside-blocks", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let _ = d.tick_at(1).expect("tick");
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "off\n".into()); // mirror off
        s.files.insert(hw("panasonic_eple"), "0x0\n".into()); // but EPLE says inside
        s.files
            .insert(hw("panasonic_ownership"), "firmware\n".into());
        s.files.insert(
            hw("panasonic_errors"),
            "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason=resume\n".into(),
        );
        s.clear_writes();
    }
    let r = d.tick_at(2);
    assert!(r.is_ok(), "tick should not crash: {r:?}");
    let st = state_json(&paths);
    // Must not be normal PI/auto_curve as if safely reconciled; should be attempting/blocked on vendor exit.
    let mode = as_str(get(&st, "fan_control_mode"));
    assert!(
        mode == "vendor_exit_pending" || mode == "error" || mode == "firmware",
        "EPLE inside must not be treated as left: {mode}"
    );
}

#[test]
fn off_pending_warning_persists_during_backoff_and_clears_after_off_succeeds() {
    let cfg = Config {
        gap_reset: 1000,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-vendor-off-warn-lifecycle", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("panasonic_vendor_perf"), "on\n".into());
        s.fail_writes.insert(hw("panasonic_vendor_perf"), 10);
    }

    d.tick_at(100).expect("first off attempt fails");
    let st = state_json(&paths);
    assert!(
        error_text(&st).unwrap_or("").starts_with("vendor perf:"),
        "first off failure must be visible: {:?}",
        error_text(&st)
    );

    // Within the 60s backoff window no write is attempted, but the fault is still active.
    d.tick_at(130).expect("backoff tick");
    let st = state_json(&paths);
    let err = error_text(&st).unwrap_or("");
    assert!(
        err.starts_with("vendor perf:"),
        "off-pending failure must stay visible during backoff, got: {err}"
    );

    // Off succeeds on the next retry: transient vendor warning must clear.
    state.borrow_mut().fail_writes.clear();
    d.tick_at(160).expect("retry succeeds");
    let st = state_json(&paths);
    assert!(
        error_text(&st).is_none(),
        "vendor warning must clear after off succeeds: {:?}",
        error_text(&st)
    );
    assert_ne!(as_str(get(&st, "fan_control_mode")), "vendor_exit_pending");
}
