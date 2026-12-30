mod common;

use common::*;
use sv::config::Config;
use sv::daemon::Daemon;

#[test]
fn fan_write_refused_warning_persists_during_backoff_and_clears_after_recovery() {
    let cfg = Config::default();
    let (_dir, paths, backend, state) = daemon_fixture("p6-fan-warn-lifecycle", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    // Establish normal PI control with a fan duty write.
    d.tick_at(1).expect("warmup tick");
    let st = state_json(&paths);
    assert!(!error_text(&st).unwrap_or("").starts_with("fan duty write"));

    // One failed fan duty write produces a warning.
    state.borrow_mut().fail_writes.insert(hw("pwm1"), 1);
    d.tick_at(5).expect("refused-write tick");
    let st = state_json(&paths);
    let err = as_str(get(&st, "last_error"));
    assert!(
        err.starts_with("fan duty write"),
        "expected fan refusal warning, got: {err}"
    );

    // During 60s retry backoff the warning must stay visible (not flicker away).
    d.tick_at(10).expect("backoff tick");
    let st = state_json(&paths);
    let err = as_str(get(&st, "last_error"));
    assert!(
        err.starts_with("fan duty write"),
        "warning must persist during backoff, got: {err}"
    );

    // After backoff the write succeeds: the stale warning must clear.
    d.tick_at(70).expect("recovery tick");
    let st = state_json(&paths);
    let err = error_text(&st).unwrap_or("");
    assert!(
        !err.starts_with("fan duty write") && !err.starts_with("fan writes refused"),
        "stale fan refusal warning must clear after recovery, got: {err}"
    );
}

#[test]
fn fan_fallback_warning_holds_until_fallback_expires_then_clears() {
    let cfg = Config {
        reassert_cool: 10,
        gap_reset: 300,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-fan-fallback-warn", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(1).expect("warmup tick");

    // Fan write retries back off for 60s; step in 5s ticks to avoid gap_reset.
    state.borrow_mut().fail_writes.insert(hw("pwm1"), 3);
    d.tick_at(5).expect("refusal 1");
    for t in (10..=60).step_by(5) {
        d.tick_at(t).expect("backoff/warm tick");
    }
    d.tick_at(65).expect("refusal 2");
    for t in (70..=120).step_by(5) {
        d.tick_at(t).expect("backoff/warm tick");
    }
    d.tick_at(125).expect("refusal 3 triggers cool fallback");
    let st = state_json(&paths);
    let err = error_text(&st).unwrap_or("");
    assert!(
        err.contains("falling back to the EC curve"),
        "cool fallback warning must be visible: {err}"
    );

    // Inside the fallback window the warning must stay visible.
    d.tick_at(130).expect("fallback tick");
    let st = state_json(&paths);
    let err = error_text(&st).unwrap_or("");
    assert!(
        err.contains("falling back to the EC curve"),
        "fallback warning must persist during fallback: {err}"
    );

    // After fallback expires and fan writes succeed, the warning clears.
    state.borrow_mut().fail_writes.clear();
    d.tick_at(140).expect("post-fallback recovery tick");
    let st = state_json(&paths);
    let err = error_text(&st).unwrap_or("");
    assert!(
        !err.contains("falling back to the EC curve"),
        "fallback warning must clear after recovery: {err}"
    );
}
