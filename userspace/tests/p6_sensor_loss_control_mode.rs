mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::model::FanMode;

fn temp_mc(state: &std::rc::Rc<std::cell::RefCell<MockState>>, name: &str, mc: i32) {
    state.borrow_mut().files.insert(hw(name), format!("{mc}\n"));
}

fn marker_text(boottime: u64, speed: u8) -> String {
    format!("boottime={boottime}\nboot_id=boot\nspeed={speed}\n")
}

fn assert_safety_hold(
    paths: &sv::backend::Paths,
    state: &std::rc::Rc<std::cell::RefCell<MockState>>,
) {
    let st = state_json(paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "ownership")), "firmware");
    assert_eq!(as_str(get(&st, "fan_control_mode")), "firmware");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert!(
        as_str(get(&st, "last_error")).contains("safety hold: temperatures"),
        "{}",
        as_str(get(&st, "last_error"))
    );
    let w = state.borrow().writes.clone();
    assert!(
        w.iter()
            .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "firmware\n" })
    );
    for (p, v) in &w {
        let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
            || (p == &hw("panasonic_ownership") && v == "firmware\n");
        assert!(allowed, "unexpected control write during hold: {p}={v:?}");
    }
}

#[test]
fn non_pi_auto_curve_vr_missing_holds_firmware_then_recovers() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI (auto_curve)
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-auto-curve-vr", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start auto_curve");

    // VR missing => F-001 safety hold with no curve/PL/turbo control writes.
    state.borrow_mut().files.remove(&hw("temp4_input"));
    state.borrow_mut().clear_writes();
    d.tick_at(1).expect("tick with VR missing");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state);

    // Restore VR and explicitly reload: only then may managed control resume.
    temp_mc(&state, "temp4_input", 40000);
    state.borrow_mut().clear_writes();
    d.reload_at(2).expect("reload with VR restored");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "fan_control_mode")), "auto_curve");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn manual_active_skin_missing_holds_firmware_and_preserves_marker() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI config; manual marker drives manual intent
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-manual-skin", &cfg);

    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 55));

    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start with manual marker");

    // Skin missing (temp2/temp3 are skin sources) => safety hold FIRMWARE.
    state.borrow_mut().files.remove(&hw("temp2_input"));
    state.borrow_mut().files.remove(&hw("temp3_input"));
    state.borrow_mut().clear_writes();
    d.tick_at(1)
        .expect("tick with skin missing + manual marker");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state);
    // Manual marker must be preserved (fail-safe must not delete user intent).
    assert!(
        state.borrow().files.contains_key(&paths.manual_fan_file),
        "manual marker preserved on sensor loss"
    );
    assert!(
        !state.borrow().writes.iter().any(|(p, _)| p == &hw("pwm1")),
        "no manual duty write during hold"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vendor_observed_on_with_missing_sensor_holds_firmware_before_vendor_off() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI; keep daemon in TierEnvelope
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-vendor-exit-pending", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start tier-envelope");

    // External vendor observed on (daemon is in TierEnvelope).
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    // Missing skin => safety hold must happen before vendor control writes.
    state.borrow_mut().files.remove(&hw("temp2_input"));
    state.borrow_mut().files.remove(&hw("temp3_input"));
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);
    state.borrow_mut().clear_writes();

    let res = d.tick_at(1);
    assert!(
        res.is_ok(),
        "safety hold tick must not abort: {:?}",
        res.err()
    );
    assert_eq!(d.phase(), Phase::Firmware);
    assert_safety_hold(&paths, &state);
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_vendor_perf")),
        "safety hold emits no vendor control write"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sensor_loss_recovers_to_auto_curve_when_vr_returns() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI (auto_curve)
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-recovery-auto", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start auto_curve");

    // VR missing => safety hold FIRMWARE.
    state.borrow_mut().files.remove(&hw("temp4_input"));
    state.borrow_mut().clear_writes();
    d.tick_at(1).expect("tick with VR missing");
    assert_safety_hold(&paths, &state);

    // Recovery: restore VR and explicitly reload.
    temp_mc(&state, "temp4_input", 40000);
    d.reload_at(2).expect("reload after VR recovery");

    let st_ok = state_json(&paths);
    assert_eq!(as_str(get(&st_ok, "phase")), "managed");
    assert_eq!(
        as_str(get(&st_ok, "fan_control_mode")),
        "auto_curve",
        "mode must return to auto_curve after VR recovery"
    );
    assert!(
        !as_bool(get(&st_ok, "fan_gate_active")),
        "auto_curve config must not activate PI gate"
    );

    let _ = fs::remove_dir_all(&dir);
}
