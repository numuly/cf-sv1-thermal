mod common;
use common::*;
use sv::config::Config;
use sv::model::{BootTime, Tier, TurboMode};
use sv::policy::desired_no_turbo;
use sv::sysfs::parse_aml_hex_u64 as parse_aml_hex;
use sv::vendor::{
    PlModeInternal, ResetProfile, STAGING_BUSY_TICKS, STAGING_READY_DUTY_PCT, STAGING_READY_TICKS,
    STAGING_RETRY_BLOCK_S, STAGING_TIMEOUT_S, VENDOR_VR_EXIT_C, VENDOR_VR_REENTRY_BLOCK_S,
    VENDOR_VR_SHIFT_MAX_C, VENDOR_VR_SOFT_C, VendorController, VendorDecision, VendorInput,
    VendorTruth, decide_vendor, reset_profile, vendor_vr_exit_c, vendor_vr_target,
    wants_vendor_perf,
};

fn input(c: &VendorController, now: u64, want: bool) -> VendorInput {
    let _ = c;
    VendorInput {
        now,
        want,
        busy_pct: Some(60.0),
        duty: None,
        vr: Some(45.0),
        die: Some(60.0),
        skin: Some(32.0),
        manual: None,
        observed: None,
        eple: None,
        min_busy_pct: 50,
        vr_fallback_c: 55,
    }
}
fn drive_gate(
    c: &mut VendorController,
    b: &mut MockBackend,
    state: &std::rc::Rc<std::cell::RefCell<MockState>>,
    start: u64,
    to_staging: bool,
) {
    let mut t = start;
    let mut saw_staging = false;
    for _ in 0..8 {
        let out = c.step(&input(c, t, true), b, HW).expect("step");
        if out.fan_floor == Some(100) && out.mode == PlModeInternal::Staging {
            saw_staging = true;
            break;
        }
        t += 5;
    }
    assert_eq!(saw_staging, to_staging);
    let _ = state;
}
fn enter_vendor(c: &mut VendorController, b: &mut MockBackend, start: u64) -> u64 {
    // Start staging at `start`.
    let mut t = start;
    let mut entered = false;
    for _ in 0..20 {
        let mut i = input(c, t, true);
        i.busy_pct = Some(60.0);
        i.vr = Some(45.0);
        i.duty = Some(100);
        let out = c.step(&i, b, HW).expect("step");
        if out.entered_vendor {
            entered = true;
            break;
        }
        t += 5;
    }
    assert!(entered, "expected vendor entry");
    t
}

#[test]
fn vendor_constants_and_wants_rule() {
    assert_eq!(STAGING_BUSY_TICKS, 2);
    assert_eq!(STAGING_READY_DUTY_PCT, 90);
    assert_eq!(STAGING_READY_TICKS, 5);
    assert_eq!(STAGING_TIMEOUT_S, 90);
    assert_eq!(STAGING_RETRY_BLOCK_S, 300);
    assert_eq!(VENDOR_VR_REENTRY_BLOCK_S, 120);
    assert_eq!(VENDOR_VR_EXIT_C, 48.0);
    assert_eq!(VENDOR_VR_SOFT_C, 48.0);
    assert_eq!(VENDOR_VR_SHIFT_MAX_C, 6);
    assert_eq!(vendor_vr_exit_c(55), 48.0);
    assert_eq!(vendor_vr_exit_c(45), 45.0);
    assert_eq!(vendor_vr_exit_c(49), 48.0);
    assert!(wants_vendor_perf(true, Some(false), Tier::Performance));
    assert!(!wants_vendor_perf(true, Some(true), Tier::Performance));
    assert!(!wants_vendor_perf(true, None, Tier::Performance));
    assert!(!wants_vendor_perf(true, Some(false), Tier::Balanced));
    assert!(!wants_vendor_perf(false, Some(false), Tier::Performance));

    assert_eq!(vendor_vr_target(28, None), 28);
    assert_eq!(vendor_vr_target(28, Some(47.0)), 28);
    assert_eq!(vendor_vr_target(28, Some(48.0)), 28);
    assert_eq!(vendor_vr_target(28, Some(49.0)), 27);
    assert_eq!(vendor_vr_target(28, Some(54.0)), 22);
    assert_eq!(vendor_vr_target(28, Some(70.0)), 22);
}

#[test]
fn default_config_vendor_off_and_explicit_true_gate_and_turbo_auto() {
    let cfg = Config::default();
    assert!(!cfg.vendor_perf, "stage A default is vendor_perf=false");
    assert_eq!(cfg.turbo, TurboMode::Auto);
    let ac = Some(false);
    // Default off never wants vendor; explicit true uses the existing AC+performance gate.
    assert!(!wants_vendor_perf(cfg.vendor_perf, ac, Tier::Performance));
    let enabled = Config {
        vendor_perf: true,
        ..Config::default()
    };
    assert!(enabled.vendor_perf);
    assert!(!wants_vendor_perf(enabled.vendor_perf, ac, Tier::Balanced));
    assert!(wants_vendor_perf(
        enabled.vendor_perf,
        ac,
        Tier::Performance
    ));
    assert!(!wants_vendor_perf(
        enabled.vendor_perf,
        Some(true),
        Tier::Performance
    ));
    assert!(!wants_vendor_perf(
        enabled.vendor_perf,
        None,
        Tier::Performance
    ));
    // Default turbo=auto keeps no_turbo=0 on AC balanced/performance only when guard allows.
    assert_eq!(desired_no_turbo(cfg.turbo, Tier::Balanced, ac, true), 0);
    assert_eq!(desired_no_turbo(cfg.turbo, Tier::Performance, ac, true), 0);
    assert_eq!(
        desired_no_turbo(cfg.turbo, Tier::Performance, ac, false),
        1,
        "over-temperature guard must never be bypassed"
    );
    assert_eq!(
        desired_no_turbo(cfg.turbo, Tier::Performance, Some(true), true),
        1
    );
    // Explicit vendor_perf=true reaches staging under AC performance when busy gate holds.
    let (mut b, _state) = mock_base();
    let mut c = VendorController::new();
    let want = wants_vendor_perf(enabled.vendor_perf, ac, Tier::Performance);
    for t in [0u64, 5] {
        let mut i = input(&c, t, want);
        i.busy_pct = Some(50.0);
        i.min_busy_pct = cfg.vendor_min_busy_pct;
        i.vr_fallback_c = cfg.vendor_vr_fallback_c;
        let out = c.step(&i, &mut b, HW).expect("default staging");
        if t == 5 {
            assert_eq!(out.mode, PlModeInternal::Staging);
            assert_eq!(out.fan_floor, Some(100));
        }
    }
}

#[test]
fn staging_busy_gate_needs_two_ticks_and_zero_disables_gate() {
    let (mut b, state) = mock_base();
    let mut c = VendorController::new();
    // 49% never counts; unknown never counts.
    for (t, busy) in [(0u64, Some(49.0)), (5, None), (10, Some(100.0))] {
        let mut i = input(&c, t, true);
        i.busy_pct = busy;
        let out = c.step(&i, &mut b, HW).expect("step");
        assert_eq!(out.mode, PlModeInternal::TierEnvelope, "t={t}");
    }
    // The 100% tick above counted 1; one more satisfied tick (default 60%) starts staging.
    let mut i = input(&c, 15, true);
    i.busy_pct = Some(50.0);
    let out = c.step(&i, &mut b, HW).expect("stage start");
    assert_eq!(out.mode, PlModeInternal::Staging);
    assert_eq!(out.fan_floor, Some(100));
    assert_eq!(c.mode(), PlModeInternal::Staging);
    let _ = state;

    // min_busy_pct=0 stages on the first tick even with unknown busy.
    let (mut b2, _) = mock_base();
    let mut z = VendorController::new();
    let mut i = input(&z, 0, true);
    i.busy_pct = None;
    i.min_busy_pct = 0;
    let out = z.step(&i, &mut b2, HW).expect("stage zero gate");
    assert_eq!(out.mode, PlModeInternal::Staging);
}

#[test]
fn staging_ready_needs_90_duty_x5_and_vr_le_48_then_enters_vendor() {
    let (mut b, state) = mock_base();
    state.borrow_mut().clear_writes();
    let mut c = VendorController::new();
    // Stage.
    for t in [0u64, 5] {
        let out = c.step(&input(&c, t, true), &mut b, HW).expect("gate");
        if t == 5 {
            assert_eq!(out.mode, PlModeInternal::Staging);
        }
    }
    // VR 49 resets ready count even at duty 100.
    for t in [10u64, 15, 20, 25, 30] {
        let mut i = input(&c, t, true);
        i.vr = Some(49.0);
        i.duty = Some(100);
        let out = c.step(&i, &mut b, HW).expect("not ready");
        assert_eq!(out.mode, PlModeInternal::Staging);
        assert!(!out.entered_vendor);
    }
    // 4 ticks ready, 5th enters.
    for (idx, t) in [35u64, 40, 45, 50].into_iter().enumerate() {
        let mut i = input(&c, t, true);
        i.vr = Some(48.0);
        i.duty = Some(100);
        let out = c.step(&i, &mut b, HW).expect("ready");
        assert_eq!(out.mode, PlModeInternal::Staging, "tick {idx}");
        assert!(!out.entered_vendor);
        assert_eq!(out.fan_floor, Some(100));
    }
    let mut i = input(&c, 55, true);
    i.vr = Some(48.0);
    i.duty = Some(100);
    let out = c.step(&i, &mut b, HW).expect("enter vendor");
    assert!(out.entered_vendor);
    assert_eq!(out.mode, PlModeInternal::VendorPerf);
    assert!(out.vendor_on);
    assert_eq!(out.fan_floor, None);
    assert_eq!(
        state.borrow().writes,
        vec![(hw("panasonic_vendor_perf"), "on\n".to_string())]
    );
    assert!(c.vendor_on());
    // Vendor on suppresses subsequent control writes (only vendor state reported).
    state.borrow_mut().clear_writes();
    let mut i = input(&c, 60, true);
    i.observed = Some(true);
    let out = c.step(&i, &mut b, HW).expect("keep vendor");
    assert!(out.vendor_on);
    assert!(state.borrow().writes.is_empty());
}

#[test]
fn vendor_vr_exit_48_blocks_restage_but_other_reasons_do_not() {
    // VR trip at effective 48.0 leaves and blocks re-stage for 120s.
    let (mut b, state) = mock_base();
    let mut c = VendorController::new();
    enter_vendor(&mut c, &mut b, 0);
    state.borrow_mut().clear_writes();
    // 47.9: no trip.
    let mut i = input(&c, 70, true);
    i.observed = Some(true);
    i.vr = Some(47.9);
    i.die = Some(60.0);
    i.skin = Some(32.0);
    let out = c.step(&i, &mut b, HW).expect("47.9 no trip");
    assert!(out.vendor_on);
    assert!(!c.staging_blocked(70));

    // 48.0: VR trip, leave, 120s reentry block.
    let mut i = input(&c, 75, true);
    i.observed = Some(true);
    i.vr = Some(48.0);
    i.die = Some(60.0);
    i.skin = Some(32.0);
    let out = c.step(&i, &mut b, HW).expect("48.0 trip");
    assert!(out.left_vendor);
    assert!(!out.vendor_on);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert!(out.events.iter().any(|e| e.contains("leaving (VR)")));
    assert!(c.staging_blocked(75));
    assert!(c.staging_blocked(194));
    assert!(!c.staging_blocked(195));
    // No re-stage during VR reentry block.
    for t in [80u64, 85, 100, 150, 194] {
        let mut i = input(&c, t, true);
        i.busy_pct = Some(100.0);
        i.vr = Some(40.0);
        i.duty = Some(100);
        let out = c.step(&i, &mut b, HW).expect("blocked");
        assert_ne!(out.mode, PlModeInternal::Staging, "t={t}");
        assert!(!out.entered_vendor, "t={t}");
    }
    // After block, staging can start again.
    let out = c
        .step(&input(&c, 195, true), &mut b, HW)
        .expect("post block 1");
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    let out = c
        .step(&input(&c, 200, true), &mut b, HW)
        .expect("post block 2");
    assert_eq!(out.mode, PlModeInternal::Staging);

    // die/skin/!want/manual leave do NOT set VR reentry block.
    for (name, mutator) in [
        (
            "die",
            Box::new(|i: &mut VendorInput| {
                i.vr = Some(40.0);
                i.die = Some(92.0);
                i.skin = Some(32.0);
                i.want = true;
            }) as Box<dyn Fn(&mut VendorInput)>,
        ),
        (
            "skin",
            Box::new(|i: &mut VendorInput| {
                i.vr = Some(40.0);
                i.die = Some(60.0);
                i.skin = Some(43.0);
                i.want = true;
            }),
        ),
        (
            "want",
            Box::new(|i: &mut VendorInput| {
                i.vr = Some(40.0);
                i.die = Some(60.0);
                i.skin = Some(32.0);
                i.want = false;
            }),
        ),
    ] {
        let (mut b2, _s2) = mock_base();
        let mut c2 = VendorController::new();
        enter_vendor(&mut c2, &mut b2, 0);
        let mut i = input(&c2, 70, true);
        i.observed = Some(true);
        mutator(&mut i);
        let out = c2.step(&i, &mut b2, HW).expect(name);
        assert!(out.left_vendor, "{name}");
        assert!(
            !c2.staging_blocked(71),
            "{name} must not set VR reentry block"
        );
    }
    // manual leave also does not set VR reentry block.
    let (mut b3, _s3) = mock_base();
    let mut c3 = VendorController::new();
    enter_vendor(&mut c3, &mut b3, 0);
    let mut i = input(&c3, 70, true);
    i.observed = Some(true);
    i.manual = Some(40);
    i.vr = Some(40.0);
    let out = c3.step(&i, &mut b3, HW).expect("manual");
    assert!(out.left_vendor || out.off_pending);
    assert!(
        !c3.staging_blocked(71),
        "manual must not set VR reentry block"
    );

    // Lower config fallback is respected (more conservative than 48).
    let (mut b4, _s4) = mock_base();
    let mut c4 = VendorController::new();
    // enter with default
    enter_vendor(&mut c4, &mut b4, 0);
    let mut i = input(&c4, 70, true);
    i.observed = Some(true);
    i.vr = Some(45.0);
    i.vr_fallback_c = 45;
    let out = c4.step(&i, &mut b4, HW).expect("fallback 45");
    assert!(out.left_vendor);
    assert!(c4.staging_blocked(71));
}

#[test]
fn staging_timeout_90s_blocks_retry_300s_and_survives_reset() {
    let (mut b, state) = mock_base();
    state.borrow_mut().clear_writes();
    let mut c = VendorController::new();
    for t in [0u64, 5] {
        c.step(&input(&c, t, true), &mut b, HW).expect("gate");
    }
    assert_eq!(c.mode(), PlModeInternal::Staging);
    // Never ready: VR 50 blocks ready. Timeout at 90 s after staging began (t=5+90=95).
    let mut i = input(&c, 90, true);
    i.vr = Some(50.0);
    let out = c.step(&i, &mut b, HW).expect("before timeout");
    assert_eq!(out.mode, PlModeInternal::Staging);
    let mut i = input(&c, 95, true);
    i.vr = Some(50.0);
    let out = c.step(&i, &mut b, HW).expect("timeout");
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert!(out.warnings.iter().any(|w| w.contains("timed out")));
    assert!(c.staging_blocked(95));
    assert!(c.staging_blocked(394));
    assert!(!c.staging_blocked(395));
    assert!(c.staging_blocked(200));
    // Within block want=true does not stage even with busy.
    let mut saw_stage = false;
    for t in [100u64, 105, 110, 115] {
        let out = c.step(&input(&c, t, true), &mut b, HW).expect("blocked");
        if out.mode == PlModeInternal::Staging {
            saw_stage = true;
        }
    }
    assert!(!saw_stage);
    // After block, busy gate 2 ticks stages again.
    let out1 = c
        .step(&input(&c, 395, true), &mut b, HW)
        .expect("post block 1");
    assert_eq!(out1.mode, PlModeInternal::TierEnvelope);
    let out2 = c
        .step(&input(&c, 400, true), &mut b, HW)
        .expect("post block 2");
    assert_eq!(out2.mode, PlModeInternal::Staging);
    assert!(
        state.borrow().writes.is_empty(),
        "no vendor write without staging ready"
    );
}

#[test]
fn staging_ready_uses_actual_duty_and_resets_on_low_or_unknown_duty() {
    let (mut b, _) = mock_base();
    let mut c = VendorController::new();
    for t in [0u64, 5] {
        c.step(&input(&c, t, true), &mut b, HW).expect("gate");
    }
    assert_eq!(c.mode(), PlModeInternal::Staging);
    // Planned floor 100 is not proof: unknown/low duty never counts.
    for t in [10u64, 15, 20, 25, 30] {
        let mut i = input(&c, t, true);
        i.vr = Some(45.0);
        i.duty = None;
        let out = c.step(&i, &mut b, HW).expect("unknown duty");
        assert_eq!(out.mode, PlModeInternal::Staging);
        assert!(!out.entered_vendor);
    }
    // Four ready ticks at 100, then 89 resets the counter.
    for t in [35u64, 40, 45, 50] {
        let mut i = input(&c, t, true);
        i.vr = Some(45.0);
        i.duty = Some(100);
        let out = c.step(&i, &mut b, HW).expect("ready");
        assert!(!out.entered_vendor);
    }
    let mut low = input(&c, 55, true);
    low.vr = Some(45.0);
    low.duty = Some(89);
    let out = c.step(&low, &mut b, HW).expect("low duty reset");
    assert_eq!(out.mode, PlModeInternal::Staging);
    assert!(!out.entered_vendor);
    // Needs a fresh five ticks; the fifth enters.
    for t in [60u64, 65, 70, 75] {
        let mut i = input(&c, t, true);
        i.vr = Some(45.0);
        i.duty = Some(90);
        let out = c.step(&i, &mut b, HW).expect("fresh ready");
        assert!(!out.entered_vendor, "t={t}");
    }
    let mut i = input(&c, 80, true);
    i.vr = Some(45.0);
    i.duty = Some(90);
    let out = c.step(&i, &mut b, HW).expect("enter after fresh five");
    assert!(out.entered_vendor);
    assert_eq!(out.mode, PlModeInternal::VendorPerf);
}

#[test]
fn vendor_trip_boundaries_and_off_failure_pending_backoff() {
    let (mut b, state) = mock_base();
    let mut c = VendorController::new();
    enter_vendor(&mut c, &mut b, 0);
    state.borrow_mut().clear_writes();
    // Below all trip lines (VR 47.9, die 91.9, skin 42.9) keeps vendor on.
    for (vr, die, skin) in [
        (Some(47.9), Some(91.9), Some(42.9)),
        (None, Some(91.0), Some(42.0)),
    ] {
        let mut i = input(&c, 70, true);
        i.observed = Some(true);
        i.vr = vr;
        i.die = die;
        i.skin = skin;
        let out = c.step(&i, &mut b, HW).expect("no trip");
        assert!(out.vendor_on, "vr={vr:?} die={die:?} skin={skin:?}");
    }
    // Fail the off write: pending preserved, retried on 60 s bound only.
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    let mut i = input(&c, 80, true);
    i.observed = Some(true);
    i.vr = Some(48.0);
    let out = c.step(&i, &mut b, HW).expect("trip");
    assert!(out.off_pending);
    assert!(!out.vendor_on);
    assert!(out.warnings.iter().any(|w| w.contains("off failed")));
    assert!(state.borrow().writes.is_empty());
    // Next ticks within 60 s do not retry and suppress controls.
    for t in [85u64, 90, 139] {
        let mut i = input(&c, t, true);
        i.observed = Some(true);
        i.vr = Some(48.0);
        let out = c.step(&i, &mut b, HW).expect("backoff");
        assert!(out.off_pending);
        assert!(state.borrow().writes.is_empty(), "t={t}");
    }
    // At 140 (60 s after attempt) off lands and mode returns Envelope.
    let mut i = input(&c, 140, true);
    i.observed = Some(true);
    i.vr = Some(48.0);
    let out = c.step(&i, &mut b, HW).expect("retry off");
    assert!(!out.off_pending);
    assert!(out.left_vendor);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert_eq!(
        state.borrow().writes.last(),
        Some(&(hw("panasonic_vendor_perf"), "off\n".to_string()))
    );
    // Die >= 92 and skin >= 43 also trip.
    for (die, skin) in [(92.0, 30.0), (60.0, 43.0)] {
        let (mut b2, state2) = mock_base();
        let mut c2 = VendorController::new();
        enter_vendor(&mut c2, &mut b2, 0);
        state2.borrow_mut().clear_writes();
        let mut i = input(&c2, 70, true);
        i.observed = Some(true);
        i.die = Some(die);
        i.skin = Some(skin);
        let out = c2.step(&i, &mut b2, HW).expect("trip");
        assert!(out.left_vendor, "die={die} skin={skin}");
        assert_eq!(
            state2.borrow().writes.last(),
            Some(&(hw("panasonic_vendor_perf"), "off\n".to_string()))
        );
    }
}

#[test]
fn vendor_refused_on_write_backs_off_60s() {
    let (mut b, state) = mock_base();
    let mut c = VendorController::new();
    for t in [0u64, 5] {
        c.step(&input(&c, t, true), &mut b, HW).expect("gate");
    }
    // 5 ready ticks at floor 100 VR<=48; first attempt at t=30 fails.
    let mut attempts = 0;
    let mut fail = true;
    let mut t = 10u64;
    let mut entered_at = None;
    while t < 120 {
        if fail {
            state
                .borrow_mut()
                .fail_writes
                .insert(hw("panasonic_vendor_perf"), 1);
        }
        let mut i = input(&c, t, true);
        i.vr = Some(45.0);
        i.duty = Some(100);
        let out = c.step(&i, &mut b, HW).expect("step");
        if out.mode == PlModeInternal::Staging
            && out.warnings.iter().any(|w| w.contains("on failed"))
        {
            attempts += 1;
            fail = false;
        }
        if out.entered_vendor {
            entered_at = Some(t);
            break;
        }
        t += 5;
    }
    assert_eq!(attempts, 1, "failed on warns once");
    let entered = entered_at.expect("eventually entered");
    assert!(entered >= 85, "retry on 60 s bound, got {entered}");
}

#[test]
fn startup_external_vendor_on_leaves_and_external_off_reconciles() {
    let (mut b, state) = mock_base();
    let mut c = VendorController::new();
    state.borrow_mut().clear_writes();
    // Startup observed on and not wanted -> off first, never inherit.
    let mut i = input(&c, 0, false);
    i.observed = Some(true);
    let out = c.step(&i, &mut b, HW).expect("startup off");
    assert!(out.left_vendor);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert_eq!(
        state.borrow().writes,
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())]
    );
    // Observed on while wanted still leaves first (no staging while unknown 0xFF).
    let (mut b2, state2) = mock_base();
    state2.borrow_mut().clear_writes();
    let mut c2 = VendorController::new();
    let mut i = input(&c2, 0, true);
    i.observed = Some(true);
    let out = c2.step(&i, &mut b2, HW).expect("startup off wanted");
    assert!(out.left_vendor);
    assert_eq!(
        state2.borrow().writes,
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())]
    );
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    // External off while internal Vendor reconciles without write.
    let (mut b3, state3) = mock_base();
    let mut c3 = VendorController::new();
    enter_vendor(&mut c3, &mut b3, 0);
    state3.borrow_mut().clear_writes();
    let mut i = input(&c3, 70, true);
    i.observed = Some(false);
    let out = c3.step(&i, &mut b3, HW).expect("reconcile");
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert!(state3.borrow().writes.is_empty());
}

#[test]
fn manual_priority_leave_order_and_off_failure_never_writes_manual() {
    // Enter vendor, then manual marker arrives: strict off -> pwm1_enable=1 -> pwm1=N.
    let (mut b, state) = mock_base();
    let mut c = VendorController::new();
    enter_vendor(&mut c, &mut b, 0);
    state.borrow_mut().clear_writes();
    let mut i = input(&c, 70, true);
    i.observed = Some(true);
    i.manual = Some(60);
    let out = c.step(&i, &mut b, HW).expect("leave manual");
    assert!(out.left_vendor);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert_eq!(
        state.borrow().writes,
        vec![
            (hw("panasonic_vendor_perf"), "off\n".to_string()),
            (hw("pwm1_enable"), "1\n".to_string()),
            (hw("pwm1"), "60\n".to_string()),
        ]
    );

    // Off failure: no manual PWM writes; retry only after 60 s, then off+manual.
    let (mut b2, state2) = mock_base();
    let mut c2 = VendorController::new();
    enter_vendor(&mut c2, &mut b2, 0);
    state2.borrow_mut().clear_writes();
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    let mut i = input(&c2, 70, true);
    i.observed = Some(true);
    i.manual = Some(60);
    let out = c2.step(&i, &mut b2, HW).expect("off fail manual");
    assert!(out.off_pending);
    assert!(
        state2.borrow().writes.is_empty(),
        "off fail must not write manual PWM"
    );
    for t in [75u64, 100, 129] {
        let mut i = input(&c2, t, true);
        i.observed = Some(true);
        i.manual = Some(60);
        let out = c2.step(&i, &mut b2, HW).expect("backoff manual");
        assert!(out.off_pending);
        assert!(state2.borrow().writes.is_empty(), "t={t}");
    }
    let mut i = input(&c2, 130, true);
    i.observed = Some(true);
    i.manual = Some(60);
    let out = c2.step(&i, &mut b2, HW).expect("retry leaf manual");
    assert!(out.left_vendor);
    assert_eq!(
        state2.borrow().writes,
        vec![
            (hw("panasonic_vendor_perf"), "off\n".to_string()),
            (hw("pwm1_enable"), "1\n".to_string()),
            (hw("pwm1"), "60\n".to_string()),
        ]
    );

    // Manual blocks staging outside 0xFF.
    let (mut b3, state3) = mock_base();
    let mut c3 = VendorController::new();
    let mut i = input(&c3, 0, true);
    i.manual = Some(40);
    let out = c3.step(&i, &mut b3, HW).expect("manual block");
    assert!(out.manual_block);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert!(state3.borrow().writes.is_empty());
    // Manual arriving during staging abandons staging.
    let mut c4 = VendorController::new();
    let (mut b4, _) = mock_base();
    for t in [0u64, 5] {
        c4.step(&input(&c4, t, true), &mut b4, HW).expect("gate");
    }
    assert_eq!(c4.mode(), PlModeInternal::Staging);
    let mut i = input(&c4, 10, true);
    i.manual = Some(40);
    let out = c4.step(&i, &mut b4, HW).expect("manual in staging");
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
}

#[test]
fn vendor_off_event_distinguishes_eple_confirmed_left_and_unavailable() {
    // EPLE unavailable (None): accept off via legacy path but never claim confirmed left.
    let (mut b, state) = mock_base();
    let mut c = VendorController::new();
    state.borrow_mut().clear_writes();
    let mut i = input(&c, 0, false);
    i.observed = Some(true);
    i.eple = None;
    let out = c.step(&i, &mut b, HW).expect("legacy off");
    assert!(out.left_vendor);
    assert!(!out.off_pending);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert!(
        out.events
            .iter()
            .any(|e| e.contains("EPLE unavailable") && e.contains("legacy accept")),
        "off event must mark EPLE unavailable/legacy: {:?}",
        out.events
    );
    assert!(
        !out.events.iter().any(|e| e.contains("EPLE confirmed left")),
        "must not claim EPLE confirmed left when unavailable: {:?}",
        out.events
    );
    assert_eq!(
        state.borrow().writes,
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())],
        "off write must happen exactly once"
    );

    // EPLE non-zero (Left): keep the existing confirmed-left wording.
    let (mut b2, state2) = mock_base();
    let mut c2 = VendorController::new();
    state2.borrow_mut().clear_writes();
    let mut i = input(&c2, 0, false);
    i.observed = Some(true);
    i.eple = Some(1);
    let out = c2.step(&i, &mut b2, HW).expect("eple left off");
    assert!(out.left_vendor);
    assert!(!out.off_pending);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert!(
        out.events.iter().any(|e| e.contains("EPLE confirmed left")),
        "Left EPLE keeps confirmed-left wording: {:?}",
        out.events
    );
    assert_eq!(
        state2.borrow().writes,
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())]
    );

    // EPLE zero (Inside) with kernel mirror explicitly on (normal vendor_on
    // exit): ordinary off write, succeeds but must stay pending/warning, not left.
    let (mut b3, state3) = mock_base();
    let mut c3 = VendorController::new();
    state3.borrow_mut().clear_writes();
    let mut i = input(&c3, 0, false);
    i.observed = Some(true);
    i.eple = Some(0);
    let out = c3.step(&i, &mut b3, HW).expect("eple inside off");
    assert!(out.off_pending);
    assert!(c3.off_pending());
    assert!(!out.left_vendor);
    assert!(!out.vendor_on);
    assert_eq!(out.mode, PlModeInternal::TierEnvelope);
    assert!(
        out.warnings.iter().any(|w| w.contains("EPLE still inside")),
        "inside EPLE keeps pending warning: {:?}",
        out.warnings
    );
    assert!(
        !out.events.iter().any(|e| e.contains("left 0xFF")),
        "must not report left when EPLE still inside: {:?}",
        out.events
    );
    assert_eq!(
        state3.borrow().writes,
        vec![(hw("panasonic_vendor_perf"), "off\n".to_string())]
    );
}

#[test]
fn vendor_truth_decision_table_helpers() {
    assert!(VendorTruth::Inside.must_leave());
    assert!(VendorTruth::Unknown.must_leave());
    assert!(!VendorTruth::Left("EPLE").must_leave());
    assert_eq!(parse_aml_hex("0x0"), Some(0));
    assert_eq!(parse_aml_hex("0X1"), Some(1));
    assert_eq!(parse_aml_hex("1"), Some(1));
    assert_eq!(parse_aml_hex("garbage"), None);
    assert_eq!(
        VendorTruth::from_ec(Some(0), Some("none"), true),
        VendorTruth::Inside
    );
    assert_eq!(
        VendorTruth::from_ec(Some(1), Some("vendor"), true),
        VendorTruth::Left("EPLE")
    );
    assert_eq!(
        VendorTruth::from_ec(None, Some("none"), true),
        VendorTruth::Left("claim")
    );
    assert_eq!(
        VendorTruth::from_ec(None, Some("vendor"), false),
        VendorTruth::Unknown
    );
    assert_eq!(
        reset_profile(VendorTruth::Inside, None),
        ResetProfile::Apply(Tier::Performance)
    );
    assert_eq!(
        reset_profile(VendorTruth::Left("EPLE"), None),
        ResetProfile::Apply(Tier::Balanced)
    );
    assert_eq!(
        reset_profile(VendorTruth::Unknown, None),
        ResetProfile::CurveOnly
    );
    // Decision table order.
    assert_eq!(
        decide_vendor(
            true,
            Some(50),
            PlModeInternal::VendorPerf,
            true,
            VendorTruth::Inside,
            false
        ),
        VendorDecision::LeaveManual(50)
    );
    assert_eq!(
        decide_vendor(
            true,
            None,
            PlModeInternal::VendorPerf,
            true,
            VendorTruth::Inside,
            false
        ),
        VendorDecision::RetryExit
    );
    assert_eq!(
        decide_vendor(
            true,
            Some(50),
            PlModeInternal::TierEnvelope,
            false,
            VendorTruth::Inside,
            true
        ),
        VendorDecision::ManualBlock
    );
    assert_eq!(
        decide_vendor(
            true,
            None,
            PlModeInternal::VendorPerf,
            false,
            VendorTruth::Left("EPLE"),
            false
        ),
        VendorDecision::ReconcileLeft("EPLE")
    );
    assert_eq!(
        decide_vendor(
            true,
            None,
            PlModeInternal::TierEnvelope,
            false,
            VendorTruth::Inside,
            true
        ),
        VendorDecision::BeginStaging
    );
    assert_eq!(
        decide_vendor(
            false,
            None,
            PlModeInternal::Staging,
            false,
            VendorTruth::Inside,
            false
        ),
        VendorDecision::Leave
    );
    assert_eq!(
        decide_vendor(
            false,
            None,
            PlModeInternal::TierEnvelope,
            false,
            VendorTruth::Inside,
            false
        ),
        VendorDecision::Keep
    );
    let _ = BootTime(0);
    let _ = drive_gate;
}
