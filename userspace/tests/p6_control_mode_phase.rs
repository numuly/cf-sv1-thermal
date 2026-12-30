mod common;

use common::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::rc::Rc;
use sv::backend::{Backend, Paths};
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::FanMode;

/// Mock backend that injects EPERM for selected write paths.
struct EpermBackend {
    inner: MockBackend,
    eperm_writes: Rc<RefCell<HashSet<String>>>,
}
impl EpermBackend {
    fn new(state: Rc<RefCell<MockState>>, eperm_writes: Rc<RefCell<HashSet<String>>>) -> Self {
        Self {
            inner: MockBackend { state },
            eperm_writes,
        }
    }
}
impl Backend for EpermBackend {
    fn read(&mut self, path: &str) -> Result<String, String> {
        self.inner.read(path)
    }
    fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
        if self.eperm_writes.borrow().contains(path) {
            return Err(format!("Operation not permitted (os error 1): {path}"));
        }
        self.inner.write(path, value)
    }
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }
    fn list(&mut self, dir: &str) -> Vec<String> {
        self.inner.list(dir)
    }
    fn remove(&mut self, path: &str) -> Result<(), String> {
        self.inner.remove(path)
    }
}

#[allow(clippy::type_complexity)]
fn eperm_fixture(
    tag: &str,
    cfg: &Config,
) -> (
    std::path::PathBuf,
    Paths,
    EpermBackend,
    Rc<RefCell<MockState>>,
    Rc<RefCell<HashSet<String>>>,
) {
    let (dir, paths) = tmp_paths(tag);
    let (_base, state) = MockBackend::new();
    base_sysfs(&state);
    install_config(&state, &paths, cfg);
    let eperm = Rc::new(RefCell::new(HashSet::new()));
    let backend = EpermBackend::new(state.clone(), eperm.clone());
    (dir, paths, backend, state, eperm)
}

fn assert_gate_invariant(st: &sv::json::Json) {
    let gate = as_bool(get(st, "fan_gate_active"));
    let mode = as_str(get(st, "fan_control_mode"));
    if gate {
        assert_eq!(
            mode, "pi",
            "invariant: fan_gate_active implies fan_control_mode==pi"
        );
    }
}

#[test]
fn error_phase_reports_error_and_gate_false() {
    let cfg = Config {
        fan: FanMode::Auto, // non-PI so curve write is on the control path
        ..Config::default()
    };
    let (dir, paths, backend, state, eperm) = eperm_fixture("p6-phase-error", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    // Force a deterministic non-resume EPERM on curve write via sensor-loss path.
    // Make observed curve mismatch so the sensor-loss branch must write curve.
    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(hw("temp4_input")); // VR missing => sensor_loss => curve write
        s.files.insert(hw("panasonic_curve"), "quiet\n".into());
    }
    eperm.borrow_mut().insert(hw("panasonic_curve"));

    let r = d.tick_at(5);
    assert!(r.is_err(), "non-resume EPERM should abort: {r:?}");

    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert_eq!(as_str(get(&st, "fan_control_mode")), "error");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_gate_invariant(&st);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn firmware_handback_reports_firmware_mode() {
    let cfg = Config {
        firmware_handback: true,
        ..Config::default()
    };
    let (dir, paths, backend, _state) = daemon_fixture("p6-phase-firmware", &cfg);
    let d = Daemon::start(backend, paths.clone(), 0).expect("start firmware handback");
    assert_eq!(d.phase(), sv::daemon::Phase::Firmware);

    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "fan_control_mode")), "firmware");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_gate_invariant(&st);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn managed_pi_reports_pi_and_gate_active_after_warmup() {
    let cfg = Config::default(); // Pi is default
    assert_eq!(cfg.fan, FanMode::Pi);
    let (dir, paths, backend, _state) = daemon_fixture("p6-phase-pi", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start pi");

    // Warm up a few ticks.
    let mut now = 0u64;
    for _ in 0..3 {
        now += 5;
        d.tick_at(now).expect("tick");
    }

    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "fan_control_mode")), "pi");
    assert!(as_bool(get(&st, "fan_gate_active")));
    assert_eq!(as_str(get(&st, "ownership")), "managed");
    assert_gate_invariant(&st);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn managed_auto_curve_reports_auto_curve_and_gate_false() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Auto).unwrap();
    let (dir, paths, backend, _state) = daemon_fixture("p6-phase-auto-curve", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start auto_curve");

    let mut now = 0u64;
    for _ in 0..3 {
        now += 5;
        d.tick_at(now).expect("tick");
    }

    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "fan_control_mode")), "auto_curve");
    assert!(!as_bool(get(&st, "fan_gate_active")));
    assert_gate_invariant(&st);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn stopped_after_shutdown_reports_stopped_mode() {
    let cfg = Config {
        fan: FanMode::Pi,
        ..Config::default()
    };
    let (_dir, paths, backend, _state) = daemon_fixture("p6-phase-stopped", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let mut now = 0u64;
    for _ in 0..5 {
        now += 5;
        d.tick_at(now).expect("tick");
    }
    d.shutdown(now + 5).expect("shutdown");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "stopped");
    assert_eq!(as_str(get(&st, "fan_control_mode")), "stopped");
    assert!(
        !as_bool(get(&st, "fan_gate_active")),
        "gate must be inactive when stopped"
    );
}
