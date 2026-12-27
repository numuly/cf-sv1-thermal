use std::cell::{Cell, RefCell};
use std::rc::Rc;
use sv::fan::{
    BOOT_GRACE_IDLE_DWELL_S, BOOT_GRACE_S, DIE_TARGET_C, DUTY_MAX, DUTY_MIN, FanController,
    FanDutyCfg, FanInput, FanStep, Gate, IDLE_DWELL_S, INTEGRAL_ERR_CLAMP_C, IdleGateCfg,
    KI_CENTI_PCT_C, KP_PCT_C, LOAD_DWELL_S, LOAD_KICK_PCT, RATE_PCT, RELEASE_BLEED_CENTI_PCT,
    TARGET_C, fan_duty, first_gate,
};
use sv::model::{BootTime, FanTuning};

fn cfg() -> FanDutyCfg {
    FanDutyCfg {
        duty_min: 0,
        duty_max: 100,
        target_c: 34,
        deadband_c: 1,
        kp_pct_c: 6,
        rate_pct: 5,
        die_target_c: 88,
        die_scale: 5,
        ki_centi_pct_c: 20,
        release_bleed_centi_pct: 500,
        die_hard_wind_integral: false,
    }
}
fn input<'a>(c: &'a FanDutyCfg, now: u64) -> FanInput<'a> {
    FanInput {
        fan_continuous: true,
        skin: Some(30.0),
        die: 40,
        envelope: false,
        trusted: true,
        applied: false,
        manual: false,
        now: BootTime(now),
        untrusted_for: None,
        reassert_cool: 300,
        dry_run: false,
        kick: None,
        duty_floor: None,
        cfg: c,
    }
}

#[test]
fn pi_constants_and_formula_basics() {
    assert_eq!(KP_PCT_C, 6);
    assert_eq!(KI_CENTI_PCT_C, 20);
    assert_eq!(RELEASE_BLEED_CENTI_PCT, 500);
    assert_eq!(RATE_PCT, 5);
    assert_eq!(DIE_TARGET_C, 88);
    assert_eq!(DUTY_MIN, 0);
    assert_eq!(DUTY_MAX, 100);
    assert_eq!(INTEGRAL_ERR_CLAMP_C, 8);
    assert_eq!(TARGET_C, 34);
    assert_eq!(BOOT_GRACE_S, 60);
    assert_eq!(BOOT_GRACE_IDLE_DWELL_S, 5);
    assert_eq!(IDLE_DWELL_S, 30);
    assert_eq!(LOAD_DWELL_S, 5);
    assert_eq!(LOAD_KICK_PCT, 30);

    let c = cfg();
    // Missing skin -> duty_max; hot skin/die hard lines -> 100.
    let o = fan_duty(None, Some(40), 10, 0, &c);
    assert_eq!(o.duty, 100);
    let o = fan_duty(Some(43.0), Some(40), 10, 0, &c);
    assert_eq!((o.duty, o.integral_centi), (100, 100 * 100));
    let o = fan_duty(Some(34.0), Some(92), 10, 55, &c);
    assert_eq!((o.duty, o.integral_centi), (100, 55));
    let mut wind = cfg();
    wind.die_hard_wind_integral = true;
    let o = fan_duty(Some(34.0), Some(92), 10, 55, &wind);
    assert_eq!(o.integral_centi, 100 * 100);
    // In-band hot holds; cold side bleeds by 5% and unwinds integral.
    let o = fan_duty(Some(34.5), Some(60), 40, 300, &c);
    assert_eq!(o.duty, 40);
    assert_eq!(o.integral_centi, 300);
    let o = fan_duty(Some(33.0), Some(60), 40, 300, &c);
    assert_eq!(o.duty, 35);
    assert_eq!(o.integral_centi, 0);
    // Slew limited to 5 and clamped 0..100; integral clamped to cap and error clamp 8C.
    let o = fan_duty(Some(40.0), Some(60), 10, 0, &c);
    assert_eq!(o.duty, 15);
    let o = fan_duty(Some(20.0), Some(60), 10, 0, &c);
    assert_eq!(o.duty, 5);
    let o = fan_duty(Some(90.0), Some(40), 100, 0, &c);
    assert_eq!((o.duty, o.integral_centi), (100, 100 * 100));
    // die term alone blocked by 80 centi cap under deadband at shipped 88/5.
    let o = fan_duty(Some(34.5), Some(91), 20, 0, &c);
    assert_eq!(o.duty, 20);
}

#[test]
fn pi_tuning_defaults_and_targets() {
    let t = FanTuning::default();
    assert_eq!(t.duty_min, 0);
    assert_eq!(t.duty_max, 100);
    assert_eq!(t.target_c, 34);
    assert_eq!(t.target_c_balanced, 28);
    assert_eq!(t.target_c_performance, 28);
    assert_eq!(t.target_idle_c, 34);
    assert_eq!(t.idle_power_w, 7.0);
    assert_eq!(t.load_power_w, 10.0);
    assert_eq!(t.idle_dwell_s, 30);
    assert_eq!(t.load_dwell_s, 5);
    assert_eq!(t.load_kick_pct, 30);
    assert_eq!(t.deadband_c, 1);
    assert_eq!(t.kp_pct_c, 6);
    assert_eq!(t.ki_centi_pct_c, 20);
    assert_eq!(t.release_bleed_centi_pct, 500);
    assert_eq!(t.rate_pct, 5);
    assert_eq!(t.die_target_c, 88);
    assert_eq!(t.die_scale, 5);
    assert_eq!(first_gate(Some(3.0), Some(33), 42, 34, 1, 7.0), Gate::Idle);
    assert_eq!(first_gate(Some(7.0), Some(33), 42, 34, 1, 7.0), Gate::Load);
    let g = IdleGateCfg::shipped(28);
    assert_eq!((g.idle_target_c, g.load_target_c), (34, 28));
    assert_eq!(
        (g.idle_power_w, g.load_power_w, g.kick_pct, g.deadband_c),
        (7.0, 10.0, 30, 1)
    );
    assert!(!g.boot_grace);
}

#[test]
fn pi_rejection_rolls_back_integral_and_backs_off_60s() {
    let c = FanDutyCfg {
        target_c: 28,
        ..cfg()
    };
    let mut fan = FanController::default();
    let writes = Rc::new(RefCell::new(Vec::<u8>::new()));
    let fail = Rc::new(RefCell::new(true));
    let w2 = writes.clone();
    let f2 = fail.clone();
    let mut sink = move |duty: u8| -> Result<(), String> {
        if *f2.borrow() {
            Err("refused".into())
        } else {
            w2.borrow_mut().push(duty);
            Ok(())
        }
    };
    // First tick hot skin wants duty; refused write must not commit new duty/integral.
    let mut fi = input(&c, 5);
    fi.skin = Some(36.0);
    fi.die = 60;
    let out = fan.step(fi, &mut sink);
    assert_eq!(out.step, FanStep::Done);
    assert_eq!(fan.duty(), 0);
    assert_eq!(fan.refused(), 1);
    assert_eq!(fan.integral(), 0);
    assert_eq!(out.warnings.len(), 1, "first refusal warns once");
    // A retry 5 s later is suppressed by the 60 s backoff.
    let mut fi2 = input(&c, 10);
    fi2.skin = Some(36.0);
    fi2.die = 60;
    let out2 = fan.step(fi2, &mut sink);
    assert_eq!(out2.warnings.len(), 0);
    assert_eq!(fan.refused(), 1);
    // After 60 s the retry lands.
    *fail.borrow_mut() = false;
    let mut fi3 = input(&c, 65);
    fi3.skin = Some(36.0);
    fi3.die = 60;
    fan.step(fi3, &mut sink);
    assert_eq!(fan.refused(), 0);
    assert_eq!(fan.duty(), 5);
    assert_eq!(*writes.borrow(), vec![5]);
}

#[test]
fn pi_three_refusals_fall_back_cool_and_failed_fallback_pending() {
    let c = cfg();
    let mut fan = FanController::default();
    let mut sink = |_duty: u8| -> Result<(), String> { Err("refused".into()) };
    let now = 100u64;
    for i in 0..3u64 {
        let mut fi = input(&c, now + i * 65);
        fi.skin = Some(40.0);
        fi.die = 60;
        let out = fan.step(fi, &mut sink);
        assert_eq!(fan.duty(), 0);
        if i == 2 {
            assert_eq!(out.step, FanStep::FallbackCool);
            assert_eq!(fan.fallback_until(), Some(BootTime(now + 2 * 65 + 300)));
        } else {
            assert_eq!(out.step, FanStep::Done);
        }
    }
    assert_eq!(fan.refused(), 0);
    // During fallback window no write is attempted.
    let writes = Cell::new(0usize);
    let mut counting = |_duty: u8| -> Result<(), String> {
        writes.set(writes.get() + 1);
        Ok(())
    };
    let mut fi = input(&c, now + 2 * 65 + 100);
    fi.skin = Some(40.0);
    fi.die = 60;
    fan.step(fi, &mut counting);
    assert_eq!(writes.get(), 0);
    // note_fallback failure keeps release_pending; success clears it.
    let warn = fan.note_fallback(false);
    assert!(!warn.is_empty());
    assert!(fan.release_pending());
    assert!(fan.note_fallback(true).is_empty());
    assert!(!fan.release_pending());
    assert_eq!(fan.duty(), 0);
    // After window and a release already confirmed, a cold tick only releases once (no churn).
    let mut fi = input(&c, now + 2 * 65 + 301);
    fi.skin = Some(30.0);
    fi.die = 40;
    fan.step(fi, &mut counting);
    assert_eq!(
        writes.get(),
        0,
        "release_pending false and duty 0 -> no repeated release"
    );
    let _ = now;
}

#[test]
fn pi_duty_zero_release_only_once_and_integral_cleared() {
    let c = FanDutyCfg {
        target_c: 28,
        ..cfg()
    };
    let mut fan = FanController::default();
    let writes = Rc::new(RefCell::new(Vec::<u8>::new()));
    let w2 = writes.clone();
    let mut sink = move |duty: u8| -> Result<(), String> {
        w2.borrow_mut().push(duty);
        Ok(())
    };
    // Fresh process releases once (unknown previous _FSL).
    let mut fi = input(&c, 0);
    fi.skin = Some(25.0);
    fan.step(fi, &mut sink);
    assert_eq!(*writes.borrow(), vec![0]);
    // Next cold tick does not release again.
    let mut fi = input(&c, 5);
    fi.skin = Some(25.0);
    fan.step(fi, &mut sink);
    assert_eq!(*writes.borrow(), vec![0]);
    // Acquire (duty > 0), then cold bleed to 0 releases once and clears integral.
    for i in 0..5 {
        let mut fi = input(&c, 10 + i * 5);
        fi.skin = Some(36.0);
        fi.die = 60;
        fan.step(fi, &mut sink);
    }
    assert!(fan.duty() > 0);
    let before = writes.borrow().len();
    for i in 0..40 {
        let mut fi = input(&c, 40 + i * 5);
        fi.skin = Some(25.0);
        fi.die = 31;
        fan.step(fi, &mut sink);
        if fan.duty() == 0 {
            break;
        }
    }
    assert_eq!(fan.duty(), 0);
    assert_eq!(fan.integral(), 0);
    let releases = writes.borrow()[before..]
        .iter()
        .filter(|d| **d == 0)
        .count();
    assert_eq!(releases, 1, "duty 0 release must happen once");
    for i in 0..3 {
        let mut fi = input(&c, 300 + i * 5);
        fi.skin = Some(25.0);
        fan.step(fi, &mut sink);
    }
    let releases2 = writes.borrow()[before..]
        .iter()
        .filter(|d| **d == 0)
        .count();
    assert_eq!(releases2, 1);
}

#[test]
fn pi_hard_until_floor_latch_and_applied_reassert() {
    let c = cfg();
    let mut fan = FanController::default();
    let writes = Rc::new(RefCell::new(Vec::<u8>::new()));
    let w2 = writes.clone();
    let mut sink = move |duty: u8| -> Result<(), String> {
        w2.borrow_mut().push(duty);
        Ok(())
    };
    let mut fi = input(&c, 10);
    fi.die = 92;
    fan.step(fi, &mut sink);
    assert_eq!(fan.duty(), 100);
    assert_eq!(fan.hard_until(), Some(BootTime(70)));
    // At 69 s still pinned 100 even with cold skin; at 70 hard hold releases.
    let mut fi = input(&c, 69);
    fi.skin = Some(25.0);
    fi.die = 40;
    fan.step(fi, &mut sink);
    assert_eq!(fan.duty(), 100);
    let mut fi = input(&c, 70);
    fi.skin = Some(25.0);
    fi.die = 40;
    fan.step(fi, &mut sink);
    assert!(fan.duty() < 100);
    // duty_floor clamps; unlatch envelope only during <60 s untrusted.
    let mut fi = input(&c, 80);
    fi.skin = Some(25.0);
    fi.die = 40;
    fi.duty_floor = Some(60);
    fan.step(fi, &mut sink);
    assert!(fan.duty() >= 60);
    // Untrusted envelope with a lower duty would hold current duty for <60 s.
    let mut latched = FanController::default();
    let mut lw = Vec::new();
    let mut lsink = |d: u8| {
        lw.push(d);
        Ok(())
    };
    let mut fi = input(&c, 0);
    fi.skin = Some(30.0);
    latched.step(fi, &mut lsink);
    let mut fi = input(&c, 5);
    fi.skin = Some(36.0);
    latched.step(fi, &mut lsink);
    let held = latched.duty();
    assert!(held > 0);
    let mut fi = input(&c, 10);
    fi.skin = Some(25.0);
    fi.envelope = true;
    fi.untrusted_for = Some(10);
    latched.step(fi, &mut lsink);
    assert_eq!(latched.duty(), held, "latch holds peak for <60 s");
    let mut fi = input(&c, 15);
    fi.skin = Some(25.0);
    fi.envelope = true;
    fi.untrusted_for = Some(60);
    latched.step(fi, &mut lsink);
    assert!(latched.duty() <= held);
    // applied flag forces one re-write at same duty.
    let mut fan2 = FanController::default();
    let count = Rc::new(Cell::new(0usize));
    let c2 = count.clone();
    let mut sink2 = move |_d: u8| -> Result<(), String> {
        c2.set(c2.get() + 1);
        Ok(())
    };
    let mut fi = input(&c, 0);
    fi.skin = Some(36.0);
    fan2.step(fi, &mut sink2);
    let first = count.get();
    let mut fi = input(&c, 5);
    fi.skin = Some(34.5);
    fan2.step(fi, &mut sink2);
    assert_eq!(count.get(), first, "unchanged in-band duty no write");
    let mut fi = input(&c, 10);
    fi.skin = Some(34.5);
    fi.applied = true;
    fan2.step(fi, &mut sink2);
    assert_eq!(count.get(), first + 1, "applied re-asserts one write");
    // Manual mode disables PI.
    let mut fan3 = FanController::default();
    let mut fi = input(&c, 0);
    fi.manual = true;
    let out = fan3.step(fi, &mut sink2);
    assert_eq!(out.step, FanStep::Done);
    assert_eq!(fan3.duty(), 0);
    assert!(writes.borrow().iter().all(|d| *d <= 100));
}

#[test]
fn hard_lines_and_duty_floor_ignore_duty_max() {
    let c = FanDutyCfg {
        duty_max: 80,
        ..cfg()
    };
    let mut writes = Vec::new();
    let mut sink = |duty: u8| -> Result<(), String> {
        writes.push(duty);
        Ok(())
    };
    // Skin hard line wins even on a load kick tick.
    let mut skin = FanController::default();
    let mut fi = input(&c, 0);
    fi.skin = Some(43.0);
    fi.die = 60;
    fi.kick = Some(30);
    skin.step(fi, &mut sink);
    assert_eq!(skin.duty(), 100);

    // Die hard line wins on the trigger tick and stays at 100 for hard-until.
    let mut die = FanController::default();
    let mut fi = input(&c, 0);
    fi.skin = Some(35.0);
    fi.die = 92;
    fi.kick = Some(30);
    die.step(fi, &mut sink);
    assert_eq!(die.duty(), 100);
    let mut fi = input(&c, 5);
    fi.skin = Some(30.0);
    fi.die = 40;
    die.step(fi, &mut sink);
    assert_eq!(die.duty(), 100);
    // The hold ends after 60 s.
    let mut fi = input(&c, 60);
    fi.skin = Some(30.0);
    fi.die = 40;
    die.step(fi, &mut sink);
    assert_eq!(die.duty(), 80);

    // Normal load/VR floors still respect duty_max.
    let low = FanDutyCfg {
        duty_max: 20,
        ..cfg()
    };
    let mut capped = FanController::default();
    let mut fi = input(&low, 0);
    fi.skin = Some(30.0);
    fi.die = 40;
    fi.kick = Some(30);
    fi.duty_floor = Some(30);
    capped.step(fi, &mut sink);
    assert_eq!(capped.duty(), 20);
    let mid = FanDutyCfg {
        duty_max: 60,
        ..cfg()
    };
    let mut mid_capped = FanController::default();
    let mut fi = input(&mid, 0);
    fi.skin = Some(30.0);
    fi.die = 40;
    fi.duty_floor = Some(70);
    mid_capped.step(fi, &mut sink);
    assert_eq!(mid_capped.duty(), 60);

    // Staging floor 100 is not clamped to duty_max.
    let mut floor = FanController::default();
    let mut fi = input(&c, 0);
    fi.skin = Some(30.0);
    fi.die = 40;
    fi.duty_floor = Some(100);
    floor.step(fi, &mut sink);
    assert_eq!(floor.duty(), 100);
    let _ = writes;
}
