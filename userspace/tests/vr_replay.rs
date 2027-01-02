//! Synthetic inputs characterize daemon commands only. The mock has no EC, kernel
//! thermal worker, fan RPM or thermal feedback. The 51.5 C onsite stop line is
//! crossed only in memory and is distinct from the daemon's 52 C handback.
mod common;
use common::*;
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::json::Json;
use sv::model::{FanMode, Tier, TierIntent};
use sv::sysfs::RAPL_ENERGY;

fn cold_skin(state: &Rc<RefCell<MockState>>) {
    for name in ["temp2_input", "temp3_input"] {
        state.borrow_mut().files.insert(hw(name), "26000\n".into());
    }
}

// Match main.rs: on each fifth second the control tick sends its own heartbeat.
fn interval(
    d: &mut Daemon<MockBackend>,
    state: &Rc<RefCell<MockState>>,
    end: u64,
    watts: u64,
    vr_mc: i32,
) -> Json {
    state.borrow_mut().clear_writes();
    for t in end - 4..=end {
        let energy = 123_456_789_012 + t * watts * 1_000_000;
        state
            .borrow_mut()
            .files
            .insert(RAPL_ENERGY.into(), format!("{energy}\n"));
        d.sample_power_at(t);
        if t < end {
            d.heartbeat_at(t).unwrap();
        }
    }
    let mut s = state.borrow_mut();
    assert_eq!(s.writes, vec![(hw("panasonic_heartbeat"), "1\n".into()); 4]);
    s.clear_writes();
    s.files.insert(hw("temp4_input"), format!("{vr_mc}\n"));
    drop(s);
    d.tick_at(end).unwrap()
}

#[test]
fn vr_ramp_under_load_compares_auto_and_pi_through_handback() {
    for fan in [FanMode::Auto, FanMode::Pi] {
        let cfg = Config {
            fan,
            tier: TierIntent::Fixed(Tier::Performance),
            ..Config::default()
        };
        let (dir, paths, backend, state) = daemon_fixture("vr-load", &cfg);
        cold_skin(&state);
        let mut d = Daemon::start(backend, paths.clone(), 0).unwrap();
        for t in (5..=80).step_by(5) {
            let (vr, floor) = match t {
                5 => (44_990, 30),
                10 => (45_000, 45),
                15 => (48_000, 70),
                20..=55 => (50_000, 70),
                60..=75 => (51_500, 70),
                _ => (51_990, 70),
            };
            let st = interval(&mut d, &state, t, 12, vr);
            let s = state.borrow();
            assert_eq!(d.phase(), Phase::Managed, "t={t}");
            assert_eq!(get(&st, "power_w"), &Json::Float(12.0));
            assert_eq!(as_str(get(&st, "effective_tier")), "performance");
            assert_eq!(s.files[&hw("panasonic_curve")], "quiet\n");
            if fan == FanMode::Pi {
                assert_eq!(as_str(get(&st, "fan_gate")), "load");
                assert_eq!(d.fan_duty(), floor);
                assert_eq!(s.files[&hw("pwm1")], format!("{floor}\n"));
            } else {
                assert!(!s.files.contains_key(&hw("pwm1")));
                assert!(!s.files.contains_key(&hw("pwm1_enable")));
            }
            // Four 20 s steps: 17/20 -> 17/19 -> 17/18 -> 17/17 -> 16/16.
            let pl2 = 20 - (t / 20) as i64;
            let pl1 = pl2.min(17);
            assert_eq!(as_i64(get(&st, "pl1_w")), pl1);
            assert_eq!(as_i64(get(&st, "pl2_w")), pl2);
            assert_eq!(s.files[&hw("panasonic_pl1_w")], format!("{pl1}\n"));
            assert_eq!(s.files[&hw("panasonic_pl2_w")], format!("{pl2}\n"));
            if matches!(t, 20 | 40 | 60 | 80) {
                let pair = [
                    (hw("panasonic_pl1_w"), format!("{pl1}\n")),
                    (hw("panasonic_pl2_w"), format!("{pl2}\n")),
                ];
                assert!(s.writes.windows(2).any(|w| w == pair), "t={t}");
            }
        }
        let st = interval(&mut d, &state, 85, 12, 52_000);
        assert_eq!(d.phase(), Phase::Firmware);
        assert!(!as_bool(get(&st, "heartbeat_ok")));
        assert_eq!(
            state.borrow().writes,
            [
                (hw("panasonic_heartbeat"), "1\n".into()),
                (hw("panasonic_ownership"), "firmware\n".into()),
            ]
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn pi_idle_has_no_vr_floor_until_rapl_becomes_unknown() {
    let (dir, paths, backend, state) = daemon_fixture("vr-idle", &Config::default());
    cold_skin(&state);
    let mut d = Daemon::start(backend, paths, 0).unwrap();
    // Allow the startup Load floor to decay before raising VR alone.
    for t in (5..=50).step_by(5) {
        interval(&mut d, &state, t, 0, 40_000);
    }
    let idle = interval(&mut d, &state, 55, 0, 48_000);
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(get(&idle, "power_w"), &Json::Float(0.0));
    assert_eq!(as_str(get(&idle, "fan_gate")), "idle");
    assert_eq!(state.borrow().files[&hw("pwm1")], "0\n");

    state.borrow_mut().fail_reads.insert(RAPL_ENERGY.into());
    let unknown = interval(&mut d, &state, 60, 0, 48_000);
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(get(&unknown, "power_w"), &Json::Null);
    assert_eq!(as_str(get(&unknown, "fan_gate")), "load");
    assert_eq!(state.borrow().files[&hw("pwm1")], "70\n");
    fs::remove_dir_all(dir).unwrap();
}
