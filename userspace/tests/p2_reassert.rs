mod common;
use sv::model::{RETRY_BACKOFF_S, SKIN_LOW_C};
use sv::reassert::{
    reassert_period, resume_trigger, Bootstrap, GapTracker, ReassertSchedule, ResumeGap,
};

#[test]
fn constants_and_bootstrap_45_180_once_in_order() {
    assert_eq!((RETRY_BACKOFF_S, SKIN_LOW_C), (60, 40.0));
    let pts = sv::model::BOOTSTRAP_AT.to_vec();
    assert_eq!(pts, vec![45, 180]);
    let mut b = Bootstrap::new(0, pts);
    assert_eq!(b.due(44), None);
    assert_eq!(b.due(45), Some(45));
    // Not consumed until success.
    assert_eq!(b.due(46), Some(45));
    b.note_result(45, 46, true);
    assert_eq!(b.due(46), None);
    assert_eq!(b.due(179), None);
    // Delayed loop skips past 180: only the remaining point due, 45 not replayed.
    assert_eq!(b.due(200), Some(180));
    b.note_result(180, 200, true);
    assert_eq!(b.due(1000), None);
    assert_eq!(b.done().len(), 2);
    // Delayed loop at 200 before 45 consumed catches up one point per round: 45 then 180.
    let mut slow = Bootstrap::new(0, vec![45, 180]);
    assert_eq!(slow.due(200), Some(45));
    slow.note_result(45, 200, true);
    assert_eq!(slow.due(200), Some(180));
    slow.note_result(180, 200, true);
    assert_eq!(slow.due(200), None);
}

#[test]
fn bootstrap_failure_backoff_60s_success_not_armed_and_resume_clears() {
    let mut b = Bootstrap::new(0, vec![45, 180]);
    assert_eq!(b.due(45), Some(45));
    b.note_result(45, 45, false);
    assert_eq!(b.fail_at(), Some(45));
    assert_eq!(b.due(46), None);
    assert_eq!(b.due(104), None);
    assert_eq!(b.due(105), Some(45));
    // Success clears backoff and consumes.
    b.note_result(45, 105, true);
    assert_eq!(b.fail_at(), None);
    assert_eq!(b.due(105), None);
    // Failure at 180 arms backoff again; resume clears it to retry immediately.
    assert_eq!(b.due(180), Some(180));
    b.note_result(180, 180, false);
    assert_eq!(b.due(190), None);
    b.clear_backoff();
    assert_eq!(b.due(190), Some(180));
    b.note_result(180, 190, true);
    // Success at any point never arms a backoff.
    assert_eq!(b.fail_at(), None);
    // Empty bootstrap never due.
    let empty = Bootstrap::new(0, vec![]);
    assert_eq!(empty.due(10_000), None);
}

#[test]
fn reassert_period_cool_quiet_low_boundary_and_skin_missing() {
    assert_eq!(reassert_period(true, Some(40.0), 300, 1800, 40.0), 300);
    assert_eq!(reassert_period(true, Some(41.0), 300, 1800, 40.0), 300);
    assert_eq!(reassert_period(true, Some(39.9), 300, 1800, 40.0), 1800);
    assert_eq!(reassert_period(true, None, 300, 1800, 40.0), 300);
    assert_eq!(reassert_period(false, Some(50.0), 300, 1800, 40.0), 1800);
    assert_eq!(reassert_period(false, None, 300, 1800, 40.0), 1800);

    let mut r = ReassertSchedule::new(0);
    // Cool+warm -> 300 s boundary.
    assert!(!r.due(299, true, Some(42.0), 300, 1800, 40.0));
    assert!(r.due(300, true, Some(42.0), 300, 1800, 40.0));
    r.record(300, true);
    assert!(!r.due(599, true, Some(42.0), 300, 1800, 40.0));
    // Quiet -> 1800 s from last success.
    assert!(!r.due(2099, false, Some(30.0), 300, 1800, 40.0));
    assert!(r.due(2100, false, Some(30.0), 300, 1800, 40.0));
    r.record(2100, true);
    // Cool with skin missing or high -> 300 s.
    assert!(r.due(2400, true, None, 300, 1800, 40.0));
    r.record(2400, true);
    assert!(!r.due(2699, true, None, 300, 1800, 40.0));
    assert!(r.due(2700, true, None, 300, 1800, 40.0));
}

#[test]
fn reassert_failure_backoff_60s_only_failure_and_resume_clears_forces() {
    let mut r = ReassertSchedule::new(0);
    assert!(!r.due(299, true, Some(42.0), 300, 1800, 40.0));
    assert!(r.due(300, true, Some(42.0), 300, 1800, 40.0));
    // Failure arms 60 s backoff; retries only after bound even though period also due.
    r.record(300, false);
    assert_eq!(r.fail_at(), Some(300));
    assert!(!r.due(359, true, Some(42.0), 300, 1800, 40.0));
    assert!(r.due(360, true, Some(42.0), 300, 1800, 40.0));
    r.record(360, true);
    assert_eq!(r.fail_at(), None);
    // Subsequent due follows normal period (success not armed as failure).
    assert!(!r.due(360 + 299, true, Some(42.0), 300, 1800, 40.0));
    // Resume forces due immediately, clears backoff and pending after success.
    r.record(700, false);
    assert_eq!(r.fail_at(), Some(700));
    r.force_resume();
    assert!(r.pending_resume());
    assert_eq!(r.fail_at(), None);
    assert!(r.due(701, false, Some(30.0), 300, 1800, 40.0));
    r.record(701, true);
    assert!(!r.pending_resume());
    assert!(!r.due(702, false, Some(30.0), 300, 1800, 40.0));
}

#[test]
fn gap_reset_30_strict_and_short_suspend_boottime_monotonic() {
    // Old resume_trigger exact cases.
    assert_eq!(resume_trigger(5, Some(5), 30), None);
    assert_eq!(resume_trigger(6, Some(4), 30), None);
    assert_eq!(resume_trigger(30, Some(30), 30), None, "strict > 30");
    assert_eq!(
        resume_trigger(30, Some(0), 30),
        Some(ResumeGap::Suspended { boot: 30, mono: 0 }),
        "30 is not Long but is a short suspend when MONOTONIC did not move"
    );
    assert_eq!(resume_trigger(31, Some(31), 30), Some(ResumeGap::Long));
    assert_eq!(resume_trigger(31, None, 30), Some(ResumeGap::Long));
    assert_eq!(
        resume_trigger(22, Some(0), 30),
        Some(ResumeGap::Suspended { boot: 22, mono: 0 })
    );
    assert_eq!(resume_trigger(22, Some(19), 30), None);
    assert_eq!(
        resume_trigger(22, None, 30),
        None,
        "no mono under gap_reset"
    );
    assert_eq!(
        resume_trigger(4, Some(0), 30),
        Some(ResumeGap::Suspended { boot: 4, mono: 0 })
    );

    // GapTracker: first tick never triggers; slow tick never; 22 s s2idle does.
    let mut g = GapTracker::new();
    assert_eq!(g.observe(100, Some(10), 30), None, "first tick");
    assert_eq!(g.observe(105, Some(15), 30), None, "normal 5 s tick");
    assert_eq!(
        g.observe(125, Some(35), 30),
        None,
        "ordinary slow tick equal clocks"
    );
}

#[test]
fn gap_tracker_short_suspend_and_long_gap() {
    let mut g = GapTracker::new();
    assert_eq!(g.observe(100, Some(10), 30), None);
    assert_eq!(g.observe(105, Some(15), 30), None);
    assert_eq!(
        g.observe(127, Some(15), 30),
        Some(ResumeGap::Suspended { boot: 22, mono: 0 })
    );
    assert_eq!(g.observe(132, Some(20), 30), None);
    assert_eq!(g.observe(162, Some(50), 30), None, "gap=30 strict");
    assert_eq!(
        g.observe(194, Some(82), 30),
        Some(ResumeGap::Long),
        "gap=32"
    );
    // Reset makes next observation first tick again.
    g.reset();
    assert_eq!(g.observe(500, Some(500), 30), None);
    let _ = ();
}
