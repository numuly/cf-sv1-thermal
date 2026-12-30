mod common;
use common::*;
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::FanMode;
use sv::sysfs::{RAPL_ENERGY, RAPL_MAX};

fn writes_containing(
    state: &std::rc::Rc<std::cell::RefCell<MockState>>,
    needle: &str,
) -> Vec<(String, String)> {
    state
        .borrow()
        .writes
        .iter()
        .filter(|(p, _)| p.contains(needle))
        .cloned()
        .collect()
}

#[test]
fn rapl_read_failure_forces_load_gate_and_vr_floor_duty() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-rapl-gate", &cfg);

    // Cool skin, VR moderate, low power (constant energy => 0W).
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "30000\n".into()); // skin1 30C
        s.files.insert(hw("temp3_input"), "30000\n".into()); // skin2 30C
        s.files.insert(hw("temp4_input"), "40000\n".into()); // VR 40C
        s.files.insert(
            format!("{}/thermal_zone0/temp", sv::sysfs::THERMAL_ROOT),
            "45000\n".into(),
        );
        s.files.insert(RAPL_ENERGY.into(), "1000000\n".into());
        s.files.insert(RAPL_MAX.into(), "262143328850\n".into());
    }

    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    // Establish idle: several ticks with constant energy (0W) and cool temps.
    let mut now = 0u64;
    for _ in 0..20 {
        now += 5;
        d.tick_at(now).expect("tick");
    }
    // Confirm gate is idle before fault (state snapshot).
    let st = state_json(&paths);
    let gate = match get(&st, "fan_gate") {
        sv::json::Json::Str(s) => Some(s.as_str()),
        _ => None,
    };
    assert_eq!(gate, Some("idle"), "precondition: gate should be idle");

    // Inject RAPL read failure + VR rises to 48C.
    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into());
        s.files.insert(hw("temp4_input"), "48000\n".into()); // VR 48C
        s.clear_writes();
    }
    now += 5;
    d.tick_at(now).expect("tick after rapl fail");

    let st = state_json(&paths);
    let gate = match get(&st, "fan_gate") {
        sv::json::Json::Str(s) => Some(s.as_str()),
        _ => None,
    };
    assert_eq!(
        gate,
        Some("load"),
        "unknown power must force Load immediately"
    );

    // Fan duty should be >= 70% (VR floor). Check actual pwm1 write.
    let fan_writes = writes_containing(&state, "/pwm1");
    let duty_writes: Vec<_> = fan_writes
        .into_iter()
        .filter(|(p, _)| p.ends_with("/pwm1"))
        .collect();
    assert!(
        !duty_writes.is_empty(),
        "expected pwm1 duty write, got writes={:?}",
        state.borrow().writes
    );
    let last = duty_writes.last().unwrap();
    let duty: u8 = last.1.trim().parse().expect("duty num");
    assert!(
        duty >= 70,
        "expected VR>=48C floor >=70%, got duty={duty} write={:?}",
        last
    );
}

#[test]
fn rapl_read_failure_forces_load_gate_and_vr_floor_45c() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, state) = daemon_fixture("p6-rapl-gate45", &cfg);
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "30000\n".into());
        s.files.insert(hw("temp3_input"), "30000\n".into());
        s.files.insert(hw("temp4_input"), "40000\n".into());
        s.files.insert(
            format!("{}/thermal_zone0/temp", sv::sysfs::THERMAL_ROOT),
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
    let gate = match get(&st, "fan_gate") {
        sv::json::Json::Str(s) => Some(s.as_str()),
        _ => None,
    };
    assert_eq!(gate, Some("idle"), "precondition: gate should be idle");

    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(RAPL_ENERGY.into());
        s.files.insert(hw("temp4_input"), "45000\n".into()); // VR 45C
        s.clear_writes();
    }
    now += 5;
    d.tick_at(now).expect("tick after rapl fail");

    let st = state_json(&paths);
    let gate = match get(&st, "fan_gate") {
        sv::json::Json::Str(s) => Some(s.as_str()),
        _ => None,
    };
    assert_eq!(gate, Some("load"));
    let fan_writes = writes_containing(&state, "/pwm1");
    let duty_writes: Vec<_> = fan_writes
        .into_iter()
        .filter(|(p, _)| p.ends_with("/pwm1"))
        .collect();
    assert!(
        !duty_writes.is_empty(),
        "expected pwm1 duty write, got writes={:?}",
        state.borrow().writes
    );
    let last = duty_writes.last().unwrap();
    let duty: u8 = last.1.trim().parse().expect("duty num");
    assert!(
        duty >= 45,
        "expected VR>=45C floor >=45%, got duty={duty} write={:?}",
        last
    );
}
