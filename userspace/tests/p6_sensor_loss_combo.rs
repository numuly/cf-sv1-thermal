mod common;
use common::*;
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::FanMode;
use sv::sysfs::{RAPL_ENERGY, RAPL_MAX, THERMAL_ROOT};

fn duty_writes(state: &std::rc::Rc<std::cell::RefCell<MockState>>) -> Vec<u8> {
    state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p.ends_with("/pwm1"))
        .filter_map(|(_, v)| v.trim().parse::<u8>().ok())
        .collect()
}

#[test]
fn rapl_unknown_and_vr_missing_triggers_sensor_loss_fail_safe() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-combo-vr-missing", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "30000\n".into());
        s.files.insert(hw("temp3_input"), "30000\n".into());
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/temp"),
            "45000\n".into(),
        );
        s.files.insert(RAPL_ENERGY.into(), "1000000\n".into());
        s.files.insert(RAPL_MAX.into(), "262143328850\n".into());
    }
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let mut now = 0u64;
    for _ in 0..20 {
        now += 5;
        d.tick_at(now).expect("tick");
    }

    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into()); // unknown power
        s.fail_reads.insert(hw("temp4_input")); // VR missing => sensor_loss=true
        s.clear_writes();
    }
    now += 5;
    d.tick_at(now).expect("tick after faults");
    let st = state_json(&paths);
    // sensor_loss forces cool curve + release override (EC-managed), not managed PI/VR-floor.
    let curve = match get(&st, "curve") {
        sv::json::Json::Str(s) => s.clone(),
        _ => String::new(),
    };
    assert_eq!(curve, "cool");
    // No managed duty drive: either no pwm1 write or only release-to-0.
    let duties = duty_writes(&state);
    assert!(
        duties.iter().all(|&d| d == 0),
        "expected no managed duty (only release 0 allowed), got {duties:?}"
    );
    // Explicit control mode marker (gate value itself may be stale when gate_step is not run).
    let mode = match get(&st, "fan_control_mode") {
        sv::json::Json::Str(s) => s.as_str(),
        _ => "",
    };
    assert_eq!(mode, "sensor_loss_cool");
    // RAPL error surfaced.
    let rapl_err = get(&st, "rapl_read_error");
    assert!(!matches!(rapl_err, sv::json::Json::Null));
}

fn mode_of(st: &sv::json::Json) -> String {
    match get(st, "fan_control_mode") {
        sv::json::Json::Str(s) => s.clone(),
        _ => String::new(),
    }
}

#[test]
fn each_missing_sensor_triggers_sensor_loss_cool_and_recovers() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let cases = ["skin", "vr", "die"];
    for name in cases {
        let (_dir, paths, backend, state) = daemon_fixture(&format!("p6-combo-{name}"), &cfg);
        {
            let mut s = state.borrow_mut();
            s.files.insert(hw("temp2_input"), "30000\n".into());
            s.files.insert(hw("temp3_input"), "30000\n".into());
            s.files.insert(hw("temp4_input"), "40000\n".into());
            s.files.insert(
                format!("{THERMAL_ROOT}/thermal_zone0/temp"),
                "45000\n".into(),
            );
            s.files.insert(RAPL_ENERGY.into(), "1000000\n".into());
            s.files.insert(RAPL_MAX.into(), "262143328850\n".into());
        }
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
        let mut now = 0u64;
        for _ in 0..20 {
            now += 5;
            d.tick_at(now).expect("tick");
        }
        let st = state_json(&paths);
        assert_eq!(mode_of(&st), "pi", "{name}: precondition should be pi");

        match name {
            "skin" => {
                let mut s = state.borrow_mut();
                s.fail_reads.insert(hw("temp2_input"));
                s.fail_reads.insert(hw("temp3_input"));
            }
            "vr" => {
                let mut s = state.borrow_mut();
                s.fail_reads.insert(hw("temp4_input"));
            }
            "die" => {
                let mut s = state.borrow_mut();
                s.fail_reads
                    .insert(format!("{THERMAL_ROOT}/thermal_zone0/temp"));
            }
            _ => unreachable!(),
        }
        now += 5;
        d.tick_at(now).expect("fault tick");
        let st = state_json(&paths);
        let curve = match get(&st, "curve") {
            sv::json::Json::Str(s) => s.clone(),
            _ => String::new(),
        };
        assert_eq!(curve, "cool", "{name}: should force cool");
        assert_eq!(mode_of(&st), "sensor_loss_cool", "{name}: control mode");

        match name {
            "skin" => {
                let mut s = state.borrow_mut();
                s.fail_reads.remove(&hw("temp2_input"));
                s.fail_reads.remove(&hw("temp3_input"));
            }
            "vr" => {
                let mut s = state.borrow_mut();
                s.fail_reads.remove(&hw("temp4_input"));
            }
            "die" => {
                let mut s = state.borrow_mut();
                s.fail_reads
                    .remove(&format!("{THERMAL_ROOT}/thermal_zone0/temp"));
            }
            _ => unreachable!(),
        }
        for _ in 0..5 {
            now += 5;
            d.tick_at(now).expect("recover tick");
        }
        let st = state_json(&paths);
        assert_eq!(mode_of(&st), "pi", "{name}: should recover to pi");
    }
}

#[test]
fn combined_missing_sensors_trigger_sensor_loss_cool() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    // (name, missing_skin, missing_vr, missing_die)
    let cases: &[(&str, bool, bool, bool)] = &[
        ("skin+vr", true, true, false),
        ("vr+die", false, true, true),
        ("skin+die", true, false, true),
        ("skin+die+vr", true, true, true),
    ];
    for (name, miss_skin, miss_vr, miss_die) in cases {
        let (_dir, paths, backend, state) = daemon_fixture(&format!("p6-combo-{name}"), &cfg);
        {
            let mut s = state.borrow_mut();
            s.files.insert(hw("temp2_input"), "30000\n".into());
            s.files.insert(hw("temp3_input"), "30000\n".into());
            s.files.insert(hw("temp4_input"), "40000\n".into());
            s.files.insert(
                format!("{THERMAL_ROOT}/thermal_zone0/temp"),
                "45000\n".into(),
            );
            s.files.insert(RAPL_ENERGY.into(), "1000000\n".into());
            s.files.insert(RAPL_MAX.into(), "262143328850\n".into());
        }
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
        let mut now = 0u64;
        for _ in 0..20 {
            now += 5;
            d.tick_at(now).expect("tick");
        }
        let st = state_json(&paths);
        assert_eq!(mode_of(&st), "pi", "{name}: precondition should be pi");

        {
            let mut s = state.borrow_mut();
            if *miss_skin {
                s.fail_reads.insert(hw("temp2_input"));
                s.fail_reads.insert(hw("temp3_input"));
            }
            if *miss_vr {
                s.fail_reads.insert(hw("temp4_input"));
            }
            if *miss_die {
                s.fail_reads
                    .insert(format!("{THERMAL_ROOT}/thermal_zone0/temp"));
            }
            s.clear_writes();
        }
        now += 5;
        d.tick_at(now).expect("fault tick");
        let st = state_json(&paths);
        let curve = match get(&st, "curve") {
            sv::json::Json::Str(s) => s.clone(),
            _ => String::new(),
        };
        assert_eq!(curve, "cool", "{name}: should force cool");
        assert_eq!(mode_of(&st), "sensor_loss_cool", "{name}: control mode");
        let duties = duty_writes(&state);
        assert!(
            duties.iter().all(|&d| d == 0),
            "{name}: expected no managed duty (only release 0 allowed), got {duties:?}"
        );
    }
}

#[test]
fn rapl_unknown_plus_skin_missing_triggers_sensor_loss_cool() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-combo-rapl-skin", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "30000\n".into());
        s.files.insert(hw("temp3_input"), "30000\n".into());
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/temp"),
            "45000\n".into(),
        );
        s.files.insert(RAPL_ENERGY.into(), "1000000\n".into());
        s.files.insert(RAPL_MAX.into(), "262143328850\n".into());
    }
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let mut now = 0u64;
    for _ in 0..20 {
        now += 5;
        d.tick_at(now).expect("tick");
    }

    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into()); // unknown power
        s.fail_reads.insert(hw("temp2_input"));
        s.fail_reads.insert(hw("temp3_input")); // skin missing => sensor_loss=true
        s.clear_writes();
    }
    now += 5;
    d.tick_at(now).expect("tick after faults");
    let st = state_json(&paths);
    let curve = match get(&st, "curve") {
        sv::json::Json::Str(s) => s.clone(),
        _ => String::new(),
    };
    assert_eq!(curve, "cool");
    let duties = duty_writes(&state);
    assert!(
        duties.iter().all(|&d| d == 0),
        "expected no managed duty (only release 0 allowed), got {duties:?}"
    );
    assert_eq!(mode_of(&st), "sensor_loss_cool");
    let rapl_err = get(&st, "rapl_read_error");
    assert!(!matches!(rapl_err, sv::json::Json::Null));
}

#[test]
fn rapl_unknown_plus_die_missing_triggers_sensor_loss_cool() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-combo-rapl-die", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "30000\n".into());
        s.files.insert(hw("temp3_input"), "30000\n".into());
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/temp"),
            "45000\n".into(),
        );
        s.files.insert(RAPL_ENERGY.into(), "1000000\n".into());
        s.files.insert(RAPL_MAX.into(), "262143328850\n".into());
    }
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let mut now = 0u64;
    for _ in 0..20 {
        now += 5;
        d.tick_at(now).expect("tick");
    }

    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into()); // unknown power
        s.fail_reads
            .insert(format!("{THERMAL_ROOT}/thermal_zone0/temp")); // die missing => sensor_loss=true
        s.clear_writes();
    }
    now += 5;
    d.tick_at(now).expect("tick after faults");
    let st = state_json(&paths);
    let curve = match get(&st, "curve") {
        sv::json::Json::Str(s) => s.clone(),
        _ => String::new(),
    };
    assert_eq!(curve, "cool");
    let duties = duty_writes(&state);
    assert!(
        duties.iter().all(|&d| d == 0),
        "expected no managed duty (only release 0 allowed), got {duties:?}"
    );
    assert_eq!(mode_of(&st), "sensor_loss_cool");
    let rapl_err = get(&st, "rapl_read_error");
    assert!(!matches!(rapl_err, sv::json::Json::Null));
}
