mod common;
use common::*;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::model::FanMode;
use sv::sysfs::{RAPL_ENERGY, RAPL_MAX, THERMAL_ROOT};

fn mode_of(st: &sv::json::Json) -> String {
    match get(st, "fan_control_mode") {
        sv::json::Json::Str(s) => s.clone(),
        _ => String::new(),
    }
}

fn assert_safety_hold(
    paths: &sv::backend::Paths,
    state: &std::rc::Rc<std::cell::RefCell<MockState>>,
    name: &str,
) {
    let st = state_json(paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware", "{name}: phase");
    assert_eq!(
        as_str(get(&st, "ownership")),
        "firmware",
        "{name}: ownership"
    );
    assert!(
        !as_bool(get(&st, "heartbeat_ok")),
        "{name}: heartbeat must be false"
    );
    assert_eq!(mode_of(&st), "firmware", "{name}: control mode");
    assert!(
        as_str(get(&st, "last_error")).contains("safety hold: temperatures"),
        "{name}: last_error={}",
        as_str(get(&st, "last_error"))
    );
    let w = state.borrow().writes.clone();
    assert!(
        w.iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n"),
        "{name}: handback write required; writes={w:?}"
    );
    for (p, v) in &w {
        let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
            || (p == &hw("panasonic_ownership") && v == "firmware\n");
        assert!(allowed, "{name}: unexpected control write {p}={v:?}");
    }
}

fn baseline_fixture(
    tag: &str,
) -> (
    std::path::PathBuf,
    sv::backend::Paths,
    Daemon<MockBackend>,
    std::rc::Rc<std::cell::RefCell<MockState>>,
) {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture(tag, &cfg);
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
    assert_eq!(mode_of(&st), "pi");
    (dir, paths, d, state)
}

#[test]
fn rapl_unknown_and_vr_missing_holds_firmware() {
    let (_dir, paths, mut d, state) = baseline_fixture("p6-combo-vr-missing");
    let now = 105u64;
    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into()); // unknown power
        s.fail_reads.insert(hw("temp4_input")); // VR missing
        s.clear_writes();
    }
    d.tick_at(now).expect("tick after faults");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state, "vr missing");
    let st = state_json(&paths);
    assert!(matches!(get(&st, "vr_c"), sv::json::Json::Null));
    let rapl_err = get(&st, "rapl_read_error");
    assert!(!matches!(rapl_err, sv::json::Json::Null));
}

#[test]
fn each_missing_sensor_holds_firmware_and_recovers() {
    let cases = ["skin", "vr", "die"];
    for name in cases {
        let (_dir, paths, mut d, state) = baseline_fixture(&format!("p6-combo-{name}"));
        let mut now = 100u64;
        state.borrow_mut().clear_writes();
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
        assert_safety_hold(&paths, &state, name);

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
        d.reload_at(now + 5).expect("reload after recovery");
        for _ in 0..3 {
            now += 5;
            d.tick_at(now).expect("recovery tick");
        }
        let st = state_json(&paths);
        assert_eq!(mode_of(&st), "pi", "{name}: should recover to pi");
        assert_eq!(as_str(get(&st, "phase")), "managed", "{name}");
    }
}

#[test]
fn combined_missing_sensors_hold_firmware() {
    let cases: &[(&str, bool, bool, bool)] = &[
        ("skin+vr", true, true, false),
        ("vr+die", false, true, true),
        ("skin+die", true, false, true),
        ("skin+die+vr", true, true, true),
    ];
    for (name, miss_skin, miss_vr, miss_die) in cases {
        let (_dir, paths, mut d, state) = baseline_fixture(&format!("p6-combo-{name}"));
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
        d.tick_at(105).expect("fault tick");
        assert_safety_hold(&paths, &state, name);
    }
}

#[test]
fn rapl_unknown_plus_skin_missing_holds_firmware() {
    let (_dir, paths, mut d, state) = baseline_fixture("p6-combo-rapl-skin");
    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into()); // unknown power
        s.fail_reads.insert(hw("temp2_input"));
        s.fail_reads.insert(hw("temp3_input")); // skin missing
        s.clear_writes();
    }
    d.tick_at(105).expect("tick after faults");
    assert_safety_hold(&paths, &state, "rapl+skin");
    let st = state_json(&paths);
    let rapl_err = get(&st, "rapl_read_error");
    assert!(!matches!(rapl_err, sv::json::Json::Null));
}

#[test]
fn rapl_unknown_plus_die_missing_holds_firmware() {
    let (_dir, paths, mut d, state) = baseline_fixture("p6-combo-rapl-die");
    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into()); // unknown power
        s.fail_reads
            .insert(format!("{THERMAL_ROOT}/thermal_zone0/temp")); // die missing
        s.clear_writes();
    }
    d.tick_at(105).expect("tick after faults");
    assert_safety_hold(&paths, &state, "rapl+die");
    let st = state_json(&paths);
    let rapl_err = get(&st, "rapl_read_error");
    assert!(!matches!(rapl_err, sv::json::Json::Null));
}
