mod common;

use common::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use sv::backend::{Backend, Paths};
use sv::config::Config;
use sv::daemon::Daemon;
use sv::model::FanMode;
use sv::sysfs::{RAPL_ENERGY, RAPL_MAX, THERMAL_ROOT};

/// Mock backend that injects "Operation not permitted (os error 1)" for selected
/// write paths, matching daemon chk() EPERM detection.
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
fn fixture(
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

fn seed_temps(state: &Rc<RefCell<MockState>>) {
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

const ERR_RESUME: &str = "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason=resume\n";
const ERR_NONE: &str = "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason=none\n";

#[test]
fn resume_like_eperm_on_curve_write_recovers_next_tick() {
    let cfg = Config {
        fan: FanMode::Auto,
        ..Config::default()
    };
    let (_dir, paths, backend, state, eperm) = fixture("p6-eperm-curve-resume", &cfg);
    seed_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let mut now = 0u64;
    for _ in 0..3 {
        now += 5;
        d.tick_at(now).expect("warmup tick");
    }

    // Trigger sensor-loss branch (forces curve write via chk) + resume-like EPERM.
    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(hw("temp4_input")); // VR missing => sensor_loss
        s.files.insert(hw("panasonic_errors"), ERR_RESUME.into());
    }
    eperm.borrow_mut().insert(hw("panasonic_curve"));

    now += 5;
    let r = d.tick_at(now);
    assert!(
        r.is_ok(),
        "resume-like EPERM on curve write should not abort: {r:?}"
    );
    let st = state_json(&paths);
    let phase = match get(&st, "phase") {
        sv::json::Json::Str(s) => s.as_str(),
        _ => "",
    };
    assert_eq!(phase, "managed");
    let err = match get(&st, "last_error") {
        sv::json::Json::Str(s) => s.as_str(),
        _ => "",
    };
    assert!(
        err.contains("resume race"),
        "expected resume race error, got: {err}"
    );

    // Clear fault and let daemon recover.
    eperm.borrow_mut().clear();
    {
        let mut s = state.borrow_mut();
        s.fail_reads.remove(&hw("temp4_input"));
        s.files.insert(hw("panasonic_errors"), ERR_NONE.into());
    }
    now += 5;
    d.tick_at(now).expect("recovery tick");
    let st = state_json(&paths);
    let phase = match get(&st, "phase") {
        sv::json::Json::Str(s) => s.as_str(),
        _ => "",
    };
    assert_eq!(phase, "managed");
}

#[test]
fn non_resume_eperm_on_curve_write_aborts() {
    let cfg = Config {
        fan: FanMode::Auto,
        ..Config::default()
    };
    let (_dir, paths, backend, state, eperm) = fixture("p6-eperm-curve-nonresume", &cfg);
    seed_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    let mut now = 0u64;
    for _ in 0..3 {
        now += 5;
        d.tick_at(now).expect("warmup tick");
    }

    {
        let mut s = state.borrow_mut();
        s.fail_reads.insert(hw("temp4_input")); // sensor_loss => curve write via chk
        s.files.insert(hw("panasonic_errors"), ERR_NONE.into());
    }
    eperm.borrow_mut().insert(hw("panasonic_curve"));

    now += 5;
    let r = d.tick_at(now);
    assert!(r.is_err(), "non-resume EPERM should abort");
    let st = state_json(&paths);
    let phase = match get(&st, "phase") {
        sv::json::Json::Str(s) => s.as_str(),
        _ => "",
    };
    assert_eq!(phase, "error");

    eperm.borrow_mut().clear();
    now += 5;
    let r = d.tick_at(now);
    assert!(r.is_err(), "daemon must stay in error");
}

#[test]
fn drift_reassert_resume_race_persists_fresh_telemetry() {
    let cfg = Config::default();
    let (_dir, paths, backend, state, eperm) = fixture("p6-eperm-drift-reassert-telemetry", &cfg);
    seed_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(5).expect("warmup tick");

    // Ownership drift with last_reason=resume; reassert write hits EPERM.
    {
        let mut s = state.borrow_mut();
        s.files
            .insert(hw("panasonic_ownership"), "firmware\n".into());
        s.files.insert(hw("panasonic_errors"), ERR_RESUME.into());
        s.files.insert(hw("panasonic_eple"), "0x0\n".into());
    }
    eperm.borrow_mut().insert(hw("panasonic_ownership"));

    d.tick_at(10).expect("resume race must not abort");
    let st = state_json(&paths);
    assert_eq!(
        as_str(get(&st, "vendor_truth")),
        "inside",
        "resume-race snapshot must report fresh EPLE telemetry"
    );
    assert!(
        as_str(get(&st, "last_error")).contains("resume race"),
        "transient EPERM must be recorded"
    );
}
