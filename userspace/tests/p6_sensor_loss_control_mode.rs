mod common;
use common::*;
use std::fs;
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::FanMode;

fn temp_mc(state: &std::rc::Rc<std::cell::RefCell<MockState>>, name: &str, mc: i32) {
    state.borrow_mut().files.insert(hw(name), format!("{mc}\n"));
}

fn marker_text(boottime: u64, speed: u8) -> String {
    format!("boottime={boottime}\nboot_id=boot\nspeed={speed}\n")
}

fn assert_sensor_loss_mode(paths: &sv::backend::Paths, expected_curve: &str) {
    let st = state_json(paths);
    assert_eq!(
        as_str(get(&st, "fan_control_mode")),
        "sensor_loss_cool",
        "mode must report sensor_loss_cool (actual fail-safe path)"
    );
    assert!(
        !as_bool(get(&st, "fan_gate_active")),
        "fan_gate_active must be false on sensor loss"
    );
    assert_eq!(
        as_str(get(&st, "curve")),
        expected_curve,
        "curve must be cool on sensor loss"
    );
}

#[test]
fn non_pi_auto_curve_vr_missing_reports_sensor_loss_cool() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI (auto_curve)
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-auto-curve-vr", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start auto_curve");

    // VR missing => sensor_loss (skin/die still present).
    state.borrow_mut().files.remove(&hw("temp4_input"));
    d.tick_at(1).expect("tick with VR missing");

    assert_sensor_loss_mode(&paths, "cool");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn manual_active_skin_missing_reports_sensor_loss_cool_over_manual() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI config; manual marker drives manual intent
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-manual-skin", &cfg);

    // Manual fan marker present (valid current-boot marker).
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), marker_text(0, 55));

    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start with manual marker");

    // Skin missing (temp2/temp3 are skin sources) => sensor loss.
    state.borrow_mut().files.remove(&hw("temp2_input"));
    state.borrow_mut().files.remove(&hw("temp3_input"));
    d.tick_at(1)
        .expect("tick with skin missing + manual marker");

    // Sensor loss overrides manual.
    assert_sensor_loss_mode(&paths, "cool");
    // Manual marker must be preserved (fail-safe must not delete user intent).
    assert!(
        state.borrow().files.contains_key(&paths.manual_fan_file),
        "manual marker preserved on sensor loss"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vendor_observed_on_externally_sensor_loss_off_write_fails_reports_vendor_exit_pending() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI; keep daemon in TierEnvelope
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-vendor-exit-pending", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start tier-envelope");

    // External vendor observed on (daemon is in TierEnvelope).
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "on\n".into());
    // Sensor loss present (skin missing) => want_vendor forced false by daemon.
    state.borrow_mut().files.remove(&hw("temp2_input"));
    state.borrow_mut().files.remove(&hw("temp3_input"));
    // Off write fails => off_pending retry path (must not abort tick).
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_vendor_perf"), 1);

    let res = d.tick_at(1);
    assert!(
        res.is_ok(),
        "off_pending retry must not abort tick: {:?}",
        res.err()
    );

    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "fan_control_mode")),
        "vendor_exit_pending",
        "must report vendor_exit_pending while off-pending, not sensor_loss_cool"
    );
    assert!(
        !as_bool(get(&st, "fan_gate_active")),
        "fan_gate_active must be false while vendor_exit_pending"
    );
    // Warning is recorded but tick did not abort.
    let last_error = get(&st, "last_error");
    assert!(
        as_str(last_error).contains("vendor perf"),
        "off-pending retry should record vendor perf warning"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sensor_loss_recovers_to_auto_curve_when_vr_returns() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap(); // non-PI (auto_curve)
    let (dir, paths, backend, state) = daemon_fixture("p6-loss-recovery-auto", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start auto_curve");

    // Case 1 condition: VR missing.
    state.borrow_mut().files.remove(&hw("temp4_input"));
    d.tick_at(1).expect("tick with VR missing");
    let st_loss = state_json(&paths);
    assert_eq!(
        as_str(get(&st_loss, "fan_control_mode")),
        "sensor_loss_cool"
    );
    assert!(!as_bool(get(&st_loss, "fan_gate_active")));

    // Recovery: restore VR.
    temp_mc(&state, "temp4_input", 40000);
    d.tick_at(2).expect("tick after VR recovery");

    let st_ok = state_json(&paths);
    assert_eq!(
        as_str(get(&st_ok, "fan_control_mode")),
        "auto_curve",
        "mode must return to auto_curve after sensor loss clears"
    );
    assert!(
        !as_bool(get(&st_ok, "fan_gate_active")),
        "auto_curve config must not activate PI gate"
    );

    let _ = fs::remove_dir_all(&dir);
}
