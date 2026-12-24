mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::model::{
    Limits1P2, PlMode, Tier, PL_DUTY_STABLE_PCT, PL_FAR_VR_C, PL_ROOM_C, PL_ROOM_HYST_C,
};
use sv::policy::{applied_pl_fallback_w, applied_pl_limits, manual_pl_limits, pl_duty_stable};
use sv::sysfs::{write_pl_pair, write_pl_watts, NO_TURBO, POWER_SUPPLY_ROOT};

#[test]
fn applied_pl_limits_examples_and_battery_cap() {
    assert_eq!(applied_pl_limits(10, Some(false)), Limits1P2::new(10, 10));
    assert_eq!(applied_pl_limits(17, Some(false)), Limits1P2::new(17, 17));
    assert_eq!(applied_pl_limits(20, Some(false)), Limits1P2::new(17, 20));
    assert_eq!(applied_pl_limits(12, Some(false)), Limits1P2::new(12, 12));
    assert_eq!(applied_pl_limits(3, Some(false)), Limits1P2::new(3, 3));
    assert_eq!(applied_pl_limits(20, Some(true)), Limits1P2::new(10, 10));
    assert_eq!(applied_pl_limits(20, None), Limits1P2::new(10, 10));
    assert_eq!(applied_pl_limits(8, Some(true)), Limits1P2::new(8, 8));
    assert_eq!(applied_pl_limits(255, Some(false)), Limits1P2::new(17, 20));
    assert_eq!(applied_pl_limits(0, Some(false)), Limits1P2::new(3, 3));

    assert_eq!(manual_pl_limits(20, Some(false)), Limits1P2::new(20, 20));
    assert_eq!(manual_pl_limits(20, Some(true)), Limits1P2::new(10, 10));
    assert_eq!(manual_pl_limits(17, Some(true)), Limits1P2::new(10, 10));
    assert_eq!(manual_pl_limits(12, None), Limits1P2::new(10, 10));
    assert_eq!(manual_pl_limits(3, Some(false)), Limits1P2::new(3, 3));
    assert_eq!(manual_pl_limits(1, Some(false)), Limits1P2::new(3, 3));
    assert_eq!(manual_pl_limits(255, Some(false)), Limits1P2::new(20, 20));
    assert_eq!(applied_pl_fallback_w(Limits1P2::new(17, 20)), 17);
    assert_eq!(applied_pl_fallback_w(Limits1P2::new(10, 10)), 10);
}

#[test]
fn write_pair_order_validation_and_legacy_writer() {
    let (mut b, state) = mock_base();
    state.borrow_mut().clear_writes();
    write_pl_pair(&mut b, HW, Limits1P2::new(17, 20)).expect("pair");
    assert_eq!(
        state.borrow().writes,
        vec![
            (hw("panasonic_pl1_w"), "17\n".to_string()),
            (hw("panasonic_pl2_w"), "20\n".to_string()),
        ]
    );
    state.borrow_mut().clear_writes();
    for bad in [
        Limits1P2::new(0, 10),
        Limits1P2::new(10, 0),
        Limits1P2::new(255, 10),
        Limits1P2::new(10, 255),
        Limits1P2::new(2, 10),
        Limits1P2::new(10, 21),
    ] {
        assert!(write_pl_pair(&mut b, HW, bad).is_err(), "{bad:?}");
    }
    assert!(
        state.borrow().writes.is_empty(),
        "refused pair writes nothing"
    );
    write_pl_watts(&mut b, HW, 3).expect("legacy 3");
    write_pl_watts(&mut b, HW, 20).expect("legacy 20");
    assert_eq!(
        state.borrow().writes,
        vec![
            (hw("power1_cap"), "3000000\n".to_string()),
            (hw("power1_cap"), "20000000\n".to_string()),
        ]
    );
    state.borrow_mut().clear_writes();
    for bad in [0u8, 2, 21, 255] {
        assert!(write_pl_watts(&mut b, HW, bad).is_err());
    }
    assert!(state.borrow().writes.is_empty());
}

fn proc_text(g: u64) -> String {
    (0..4)
        .map(|i| format!("cpu{i} {} 0 0 {} 0 0 0 0\n", g * 80, g * 20))
        .collect()
}

#[test]
fn daemon_dual_pl_17_20_battery_and_drift() {
    let cfg = Config::default();
    let (dir, paths, backend, state) = daemon_fixture("p2-pl-dual", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    {
        let s = state.borrow();
        let p1 = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("panasonic_pl1_w") && v == "17\n")
            .expect("pl1");
        let p2 = s
            .writes
            .iter()
            .position(|(p, v)| p == &hw("panasonic_pl2_w") && v == "17\n")
            .expect("pl2");
        assert!(p1 < p2, "write order PL1 then PL2");
        assert!(!s.writes.iter().any(|(p, _)| p == &hw("power1_cap")));
    }
    let st = state_json(&paths);
    assert_eq!(as_i64(get(&st, "pl_w")), 17);
    assert_eq!(as_i64(get(&st, "pl1_w")), 17);
    assert_eq!(as_i64(get(&st, "pl2_w")), 17);

    // Drive to performance tier via 8 busy cores? mock has 4 cpu lines; fill full 4 busy.
    state
        .borrow_mut()
        .files
        .insert(sv::sysfs::PROC_STAT.into(), proc_text(1));
    d.tick_at(0).expect("prime stat");
    state
        .borrow_mut()
        .files
        .insert(sv::sysfs::PROC_STAT.into(), proc_text(2));
    d.tick_at(1).expect("busy 1");
    state
        .borrow_mut()
        .files
        .insert(sv::sysfs::PROC_STAT.into(), proc_text(3));
    d.tick_at(11).expect("performance");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "effective_tier")), "performance");
    assert_eq!(as_i64(get(&st, "pl_w")), 20);
    assert_eq!(as_i64(get(&st, "pl1_w")), 17);
    assert_eq!(as_i64(get(&st, "pl2_w")), 20);
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "20\n"
    );

    // Battery forces symmetric 10/10.
    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-pl-batt", &cfg);
    state2.borrow_mut().files.insert(
        format!("{}/AC/online", sv::sysfs::POWER_SUPPLY_ROOT),
        "0\n".into(),
    );
    let _d2 = Daemon::start(backend2, paths2.clone(), 0).expect("battery start");
    assert_eq!(
        state2.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "10\n"
    );
    assert_eq!(
        state2.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "10\n"
    );
    assert_eq!(as_i64(get(&state_json(&paths2), "pl_w")), 10);

    // Drift on the pair triggers re-write and drift_count.
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "5\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl2_w"), "5\n".into());
    let before = d.drift_count();
    d.tick_at(12).expect("drift tick");
    assert_eq!(d.drift_count(), before + 1);
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "20\n"
    );
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn daemon_legacy_fallback_uses_power1_cap_17_for_17_20() {
    let cfg = Config::default();
    let (dir, paths, backend, state) = daemon_fixture("p2-pl-legacy", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.remove(&hw("panasonic_pl1_w"));
        s.files.remove(&hw("panasonic_pl2_w"));
    }
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start legacy");
    assert_eq!(
        state.borrow().files.get(&hw("power1_cap")).unwrap(),
        "17000000\n"
    );
    assert!(!state.borrow().files.contains_key(&hw("panasonic_pl1_w")));
    state
        .borrow_mut()
        .files
        .insert(sv::sysfs::PROC_STAT.into(), proc_text(1));
    d.tick_at(0).expect("prime");
    state
        .borrow_mut()
        .files
        .insert(sv::sysfs::PROC_STAT.into(), proc_text(2));
    d.tick_at(1).expect("busy1");
    state
        .borrow_mut()
        .files
        .insert(sv::sysfs::PROC_STAT.into(), proc_text(3));
    d.tick_at(11).expect("perf legacy");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "effective_tier")), "performance");
    assert_eq!(as_i64(get(&st, "pl1_w")), 17);
    assert_eq!(as_i64(get(&st, "pl2_w")), 20);
    assert_eq!(
        state.borrow().files.get(&hw("power1_cap")).unwrap(),
        "17000000\n",
        "legacy fallback safety direction writes continuous 17 W, not 20 W"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn manual_pl_keeps_symmetric_pair_and_failure_failsafe() {
    let mut cfg = Config {
        vendor_perf: false,
        ..Config::default()
    };
    cfg.set_pl(PlMode::Manual(15)).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-pl-manual", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("manual start");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "15\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "15\n"
    );
    state.borrow_mut().files.insert(
        format!("{}/AC/online", sv::sysfs::POWER_SUPPLY_ROOT),
        "0\n".into(),
    );
    state.borrow_mut().clear_writes();
    d.tick_at(1).expect("battery manual");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "10\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "10\n"
    );
    let _ = fs::remove_dir_all(&dir);

    let (dir2, paths2, backend2, state2) = daemon_fixture("p2-pl-fail", &Config::default());
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start");
    state2
        .borrow_mut()
        .files
        .insert(hw("temp4_input"), "52000\n".into());
    state2.borrow_mut().clear_writes();
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_pl1_w"), 1);
    let err = d2.tick_at(20).expect_err("pl write fail");
    assert!(err.to_string().contains("panasonic_pl1_w"));
    assert_eq!(d2.phase(), Phase::Error);
    assert_eq!(
        state2
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let _ = fs::remove_dir_all(&dir2);
    let _ = Tier::Balanced;
}

#[test]
fn pl_duty_stability_constants_and_helper_boundaries() {
    assert_eq!(PL_DUTY_STABLE_PCT, 2);
    assert_eq!(PL_ROOM_HYST_C, 2.0);
    assert_eq!(PL_ROOM_C, 47.0);
    assert_eq!(PL_FAR_VR_C, PL_ROOM_C - 2.0 * PL_ROOM_HYST_C);
    assert_eq!(PL_FAR_VR_C, 43.0);
    assert!(pl_duty_stable(Some(10), Some(11)), "diff 1 < 2");
    assert!(pl_duty_stable(Some(10), Some(10)));
    assert!(pl_duty_stable(Some(11), Some(10)));
    assert!(!pl_duty_stable(Some(10), Some(12)), "diff 2 is unstable");
    assert!(!pl_duty_stable(Some(12), Some(10)));
    assert!(
        !pl_duty_stable(Some(10), None),
        "one-sided unknown unstable"
    );
    assert!(!pl_duty_stable(None, Some(10)));
    assert!(
        pl_duty_stable(None, None),
        "curve/no-fan stays non-blocking"
    );
}

#[test]
fn daemon_bootstrap_config_empty_custom_and_reload_points() {
    // Empty bootstrap_at disables bootstrap writes entirely.
    let cfg = Config {
        bootstrap_at: vec![],
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-boot-empty", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start empty boot");
    state.borrow_mut().clear_writes();
    for t in [15u64, 30, 44, 45, 46, 60, 90, 120, 150, 170, 179, 180, 181] {
        d.tick_at(t).expect("empty boot tick");
    }
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_curve")
                || p == &hw("panasonic_pl1_w")
                || p.as_str() == NO_TURBO),
        "disabled bootstrap never force-writes controls at 45/180"
    );
    let _ = fs::remove_dir_all(&dir);

    // Custom points 10,40 re-assert exactly once each.
    let cfg = Config {
        bootstrap_at: vec![10, 40],
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-boot-custom", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start custom boot");
    state.borrow_mut().clear_writes();
    for t in [5u64, 9] {
        d.tick_at(t).expect("pre custom");
    }
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve")));
    d.tick_at(10).expect("custom 10");
    let at10 = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_curve"))
        .count();
    assert_eq!(at10, 1, "bootstrap point 10 writes once");
    state.borrow_mut().clear_writes();
    for t in [11u64, 20, 30, 39] {
        d.tick_at(t).expect("between custom");
    }
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve") || p == &hw("panasonic_pl1_w")));
    d.tick_at(40).expect("custom 40");
    let at40 = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_curve"))
        .count();
    assert_eq!(at40, 1, "bootstrap point 40 writes once");
    state.borrow_mut().clear_writes();
    d.tick_at(41).expect("after custom");
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve") || p == &hw("panasonic_pl1_w")));
    let _ = fs::remove_dir_all(&dir);

    // reload_at rebuilds bootstrap from the new config points with origin=now.
    let (dir, paths, backend, state) = daemon_fixture("p2-boot-reload", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start reload boot");
    let new_cfg = Config {
        bootstrap_at: vec![10],
        ..Config::default()
    };
    install_config(&state, &paths, &new_cfg);
    d.reload_at(5).expect("reload boot config");
    state.borrow_mut().clear_writes();
    for t in [10u64, 14] {
        d.tick_at(t).expect("pre new point");
    }
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve")));
    d.tick_at(15).expect("reloaded point due at 5+10");
    assert!(state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_curve")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn daemon_pl_step_interval_and_manual_pl_reassert_timers() {
    // pl_step_interval=40 blocks the VR50 step at 20 s and steps at 40 s.
    let cfg = Config {
        pl_step_interval: 40,
        bootstrap_at: vec![],
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p2-pl-step40", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start step40");
    state
        .borrow_mut()
        .files
        .insert(hw("temp4_input"), "50000\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(20).expect("step interval blocked");
    assert_eq!(as_i64(get(&state_json(&paths), "pl_w")), 17);
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_pl1_w")));
    d.tick_at(40).expect("step interval due");
    assert_eq!(as_i64(get(&state_json(&paths), "pl_w")), 16);
    assert!(state
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("panasonic_pl1_w") && v == "16\n"));
    let _ = fs::remove_dir_all(&dir);

    // Manual PL default pl_reassert=60 resends the same pair once at +60.
    let mut cfg = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        ..Config::default()
    };
    cfg.set_pl(PlMode::Manual(15)).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-pl-manual-60", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual60");
    state.borrow_mut().clear_writes();
    for t in [30u64, 59] {
        d.tick_at(t).expect("manual pre resend");
    }
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w")));
    d.tick_at(60).expect("manual default resend");
    let resend: Vec<_> = state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w"))
        .cloned()
        .collect();
    assert_eq!(
        resend,
        vec![
            (hw("panasonic_pl1_w"), "15\n".to_string()),
            (hw("panasonic_pl2_w"), "15\n".to_string()),
        ]
    );
    let _ = fs::remove_dir_all(&dir);

    // Custom pl_reassert=30 resends at +30; write failure still fails safe.
    let mut cfg = Config {
        pl_reassert: 30,
        bootstrap_at: vec![],
        vendor_perf: false,
        ..Config::default()
    };
    cfg.set_pl(PlMode::Manual(15)).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("p2-pl-manual-30", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual30");
    state.borrow_mut().clear_writes();
    d.tick_at(15).expect("manual30 pre");
    assert!(!state
        .borrow()
        .writes
        .iter()
        .any(|(p, _)| p == &hw("panasonic_pl1_w")));
    d.tick_at(30).expect("manual30 resend");
    assert!(state
        .borrow()
        .writes
        .iter()
        .any(|(p, v)| p == &hw("panasonic_pl1_w") && v == "15\n"));
    let _ = fs::remove_dir_all(&dir);

    let (dir, paths, backend, state) = daemon_fixture("p2-pl-manual-30-fail", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual30 fail");
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_pl1_w"), 1);
    let err = d.tick_at(30).expect_err("manual resend fail");
    assert!(err.to_string().contains("panasonic_pl1_w"));
    assert_eq!(d.phase(), Phase::Error);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let _ = fs::remove_dir_all(&dir);
    let _ = POWER_SUPPLY_ROOT;
}
