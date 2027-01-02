//! Exercise the daemon's load decisions across broken /proc/stat intervals.
mod common;
use common::*;
use std::fs;
use sv::backend::{Backend, BoundedRead};
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::{FanMode, Tier, TierIntent};
use sv::policy::AutoTier;
use sv::sysfs::{PROC_STAT, cpu_busy_delta, parse_proc_stat};
use sv::vendor::PlModeInternal;

fn busy(n: u64) -> String {
    format!("cpu0 {} 0 0 {} 0 0 0 0\n", n * 80, n * 20)
}

#[test]
fn default_bounded_read_preserves_reason_with_long_path() {
    let (mut backend, state) = MockBackend::new();
    let path = format!("/{}", "a".repeat(300));
    state.borrow_mut().files.insert(path.clone(), "abcd".into());
    let BoundedRead::Invalid(reason) = backend.read_bounded(&path, 3) else {
        panic!("oversize accepted")
    };
    assert!(reason.contains("too large"));
    assert!(reason.len() <= 160);
}

#[test]
fn missing_cpu_at_high_vr_cannot_raise_pl_and_recovery_needs_fresh_load() {
    let cfg = Config {
        fan: FanMode::Auto,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("cpu-thermal", &cfg);
    state
        .borrow_mut()
        .files
        .insert(hw("temp4_input"), "51000\n".into());
    state.borrow_mut().files.insert(PROC_STAT.into(), busy(1));
    let mut d = Daemon::start(backend, paths, 0).unwrap();
    state.borrow_mut().files.insert(PROC_STAT.into(), busy(2));
    d.tick_at(5).unwrap();
    state.borrow_mut().fail_reads.insert(PROC_STAT.into());
    // t=20 is the new baseline. Busy deltas at 25, 30 and 35 prove 10 s of load.
    for (t, pl) in [(10, 17), (15, 17), (20, 16), (25, 16), (30, 16), (35, 20)] {
        if t >= 20 {
            let mut s = state.borrow_mut();
            s.fail_reads.remove(PROC_STAT);
            s.files.insert(PROC_STAT.into(), busy(t));
        }
        let snap = d.tick_at(t).unwrap();
        assert_eq!(as_i64(get(&snap, "pl2_w")), pl, "t={t}");
        assert_eq!(
            state.borrow().files[&hw("panasonic_pl2_w")],
            format!("{pl}\n")
        );
        assert_eq!(
            as_str(get(&snap, "effective_tier")),
            if t < 35 { "balanced" } else { "performance" }
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn malformed_cpu_cannot_complete_vendor_busy_gate() {
    let cfg = Config {
        tier: TierIntent::Fixed(Tier::Performance),
        vendor_perf: true,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("cpu-staging", &cfg);
    state.borrow_mut().files.insert(PROC_STAT.into(), busy(1));
    let mut d = Daemon::start(backend, paths, 0).unwrap();
    for t in [5, 10, 15, 20, 25] {
        let input = if t == 10 {
            "cpu0 bad\n".into()
        } else {
            busy(t)
        };
        state.borrow_mut().files.insert(PROC_STAT.into(), input);
        d.tick_at(t).unwrap();
        let expected = if t < 25 {
            PlModeInternal::TierEnvelope
        } else {
            PlModeInternal::Staging
        };
        assert_eq!(d.vendor_mode(), expected, "t={t}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn resume_gap_and_reload_interrupt_a_busy_streak() {
    for reload in [false, true] {
        let (dir, paths, backend, state) = daemon_fixture("cpu-gap", &Config::default());
        state.borrow_mut().files.insert(PROC_STAT.into(), busy(1));
        let mut d = Daemon::start(backend, paths, 0).unwrap();
        state.borrow_mut().files.insert(PROC_STAT.into(), busy(2));
        d.tick_at(5).unwrap();
        state.borrow_mut().files.insert(PROC_STAT.into(), busy(3));
        let snap = if reload {
            d.reload_at(60)
        } else {
            d.tick_at(60)
        }
        .unwrap();
        assert_eq!(
            as_str(get(&snap, "effective_tier")),
            "balanced",
            "reload={reload}"
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn holds_break_entry_and_exit_timers_without_changing_auto_tier() {
    for (ac, manual, system, lost, cores, busy) in [
        (None, None, false, false, Some(1), Some(1)),
        (Some(true), None, false, false, Some(1), Some(1)),
        (
            Some(false),
            Some(Tier::Balanced),
            false,
            false,
            Some(1),
            Some(1),
        ),
        (Some(false), None, true, false, Some(1), Some(1)),
        (Some(false), None, false, true, Some(1), Some(1)),
        (Some(false), None, false, false, None, None),
        (Some(false), None, false, false, Some(1), None),
    ] {
        let mut a = AutoTier::new();
        let tick =
            |a: &mut AutoTier, t, n| a.tick(t, Some(n), Some(1), Some(false), None, false, false);
        tick(&mut a, 5, 1);
        a.tick(10, busy, cores, ac, manual, system, lost);
        assert_eq!(tick(&mut a, 15, 1).tier, Tier::Balanced);
        assert_eq!(tick(&mut a, 25, 1).tier, Tier::Performance);
        tick(&mut a, 30, 0);
        a.tick(35, busy, cores, ac, manual, system, lost);
        assert_eq!(tick(&mut a, 90, 0).tier, Tier::Performance);
        assert_eq!(a.since, 25);
        assert_eq!(tick(&mut a, 150, 0).tier, Tier::Balanced);
    }
}

#[test]
fn incomparable_cpu_samples_report_unknown_load() {
    let prev = parse_proc_stat(&busy(1)).unwrap();
    for text in [
        busy(1),
        busy(2).replace("cpu0", "cpu2"),
        "cpu0 79 0 0 50 0 0 0 0".into(),
        "cpu0 100 0 0 10 0 0 0 0".into(),
    ] {
        let curr = parse_proc_stat(&text).unwrap();
        assert_eq!(cpu_busy_delta(&prev, &curr), None, "{text}");
    }
}

#[test]
fn cpu_sampling_validates_hotplug_half_load_and_limits() {
    let parse = |s: &str| parse_proc_stat(s).unwrap();
    let a = parse("cpu0 10 0 0 10 0 0 0 0\ncpu3 10 0 0 10 0 0 0 0\n");
    let b = parse("cpu0 11 0 0 11 0 0 0 0\ncpu3 12 0 0 10 0 0 0 0\n");
    let delta = cpu_busy_delta(&a, &b).unwrap();
    assert_eq!((delta.ncpu, delta.busy_cores), (2, 1));
    let changed = parse("cpu0 11 0 0 11 0 0 0 0\ncpu4 12 0 0 10 0 0 0 0\n");
    assert_eq!(cpu_busy_delta(&a, &changed), None);
    assert!(parse_proc_stat("cpu0 18446744073709551615 1 0 0 0 0 0 0\n").is_none());
    for n in [255, 256] {
        let lines = |v| {
            (0..n)
                .map(|i| format!("cpu{i} {v} 0 0 0 0 0 0 0\n"))
                .collect::<String>()
        };
        let result = cpu_busy_delta(&parse(&lines(1)), &parse(&lines(2)));
        assert_eq!(
            result.map(|r| r.ncpu),
            if n == 255 { Some(255) } else { None }
        );
    }
}
