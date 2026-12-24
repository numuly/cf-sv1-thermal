mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::model::PlMode;
use sv::sysfs::POWER_SUPPLY_ROOT;

fn pair_writes(state: &std::rc::Rc<std::cell::RefCell<MockState>>) -> Vec<(String, String)> {
    state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w"))
        .cloned()
        .collect()
}

#[test]
fn a3_daemon_asymmetric_pair_battery_restore_resend_and_write_failure() {
    let cfg = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 12, pl2: 18 },
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p6-a3-pair", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pair");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "12\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "18\n"
    );
    let st = state_json(&paths);
    assert_eq!(as_i64(get(&st, "pl1_w")), 12);
    assert_eq!(as_i64(get(&st, "pl2_w")), 18);
    assert_eq!(as_i64(get(&st, "pl_w")), 18);

    // Battery/unknown fail-safe caps each value to 10 W (each still >= 3).
    let ac_online = format!("{POWER_SUPPLY_ROOT}/AC/online");
    state
        .borrow_mut()
        .files
        .insert(ac_online.clone(), "0\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(5).expect("battery tick");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "10\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "10\n"
    );
    let st = state_json(&paths);
    assert_eq!(as_i64(get(&st, "pl1_w")), 10);
    assert_eq!(as_i64(get(&st, "pl2_w")), 10);

    // Back on AC the asymmetric pair is restored.
    state
        .borrow_mut()
        .files
        .insert(ac_online.clone(), "1\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(10).expect("ac tick");
    assert_eq!(
        pair_writes(&state),
        vec![
            (hw("panasonic_pl1_w"), "12\n".to_string()),
            (hw("panasonic_pl2_w"), "18\n".to_string()),
        ]
    );
    let st = state_json(&paths);
    assert_eq!(as_i64(get(&st, "pl1_w")), 12);
    assert_eq!(as_i64(get(&st, "pl2_w")), 18);

    // Manual resend timer (pl_reassert=60) resends the same asymmetric pair once.
    state.borrow_mut().clear_writes();
    d.tick_at(30).expect("pre resend 30");
    d.tick_at(59).expect("pre resend 59");
    d.tick_at(69).expect("pre resend 69");
    assert!(
        pair_writes(&state).is_empty(),
        "no early pair resend: {:?}",
        pair_writes(&state)
    );
    d.tick_at(70).expect("pair resend");
    assert_eq!(
        pair_writes(&state),
        vec![
            (hw("panasonic_pl1_w"), "12\n".to_string()),
            (hw("panasonic_pl2_w"), "18\n".to_string()),
        ]
    );
    let _ = fs::remove_dir_all(&dir);

    // Write failure on the second pair member fails safe (abort + firmware ownership).
    let cfg2 = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 12, pl2: 18 },
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p6-a3-pair-fail", &cfg2);
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start pair fail");
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_pl2_w"), 1);
    let err = d2.tick_at(60).expect_err("resend failure");
    assert!(err.to_string().contains("panasonic_pl2_w"), "{err}");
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
}

#[test]
fn a3_daemon_legacy_module_fallback_writes_min_pair_with_battery_floor() {
    // Module without panasonic_pl1_w/pl2_w falls back to power1_cap = min(pl1, pl2).
    let cfg = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 12, pl2: 18 },
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("p6-a3-fallback", &cfg);
    state.borrow_mut().files.remove(&hw("panasonic_pl1_w"));
    state.borrow_mut().files.remove(&hw("panasonic_pl2_w"));
    state.borrow_mut().clear_writes();
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start fallback");
    assert_eq!(
        state.borrow().files.get(&hw("power1_cap")).unwrap(),
        "12000000\n",
        "fallback writes safe min(12,18) = 12 W"
    );
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w")),
        "legacy fallback must not touch missing pair attrs"
    );

    // Battery caps each value to 10 W first; min stays 10 W.
    let ac_online = format!("{POWER_SUPPLY_ROOT}/AC/online");
    state
        .borrow_mut()
        .files
        .insert(ac_online.clone(), "0\n".into());
    state.borrow_mut().clear_writes();
    d.tick_at(5).expect("fallback battery");
    assert_eq!(
        state.borrow().files.get(&hw("power1_cap")).unwrap(),
        "10000000\n"
    );
    let _ = fs::remove_dir_all(&dir);

    // PL1 below PL2: min stays PL1 and battery clamp keeps each >= 3 W.
    let cfg2 = Config {
        bootstrap_at: vec![],
        vendor_perf: false,
        pl: PlMode::ManualPair { pl1: 3, pl2: 20 },
        ..Config::default()
    };
    let (dir2, paths2, backend2, state2) = daemon_fixture("p6-a3-fallback-low", &cfg2);
    state2.borrow_mut().files.remove(&hw("panasonic_pl1_w"));
    state2.borrow_mut().files.remove(&hw("panasonic_pl2_w"));
    state2.borrow_mut().clear_writes();
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("start fallback low");
    assert_eq!(
        state2.borrow().files.get(&hw("power1_cap")).unwrap(),
        "3000000\n",
        "fallback min(3,20) = 3 W"
    );
    state2.borrow_mut().files.insert(ac_online, "0\n".into());
    state2.borrow_mut().clear_writes();
    d2.tick_at(5).expect("fallback low battery");
    assert_eq!(
        state2.borrow().files.get(&hw("power1_cap")).unwrap(),
        "3000000\n",
        "battery clamp preserves the 3 W floor"
    );
    let _ = fs::remove_dir_all(&dir2);
}
