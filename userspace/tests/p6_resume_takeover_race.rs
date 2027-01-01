mod common;

use common::*;
use std::cell::RefCell;
use std::fs;
use std::rc::Rc;
use sv::backend::{Backend, Paths};
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::json::Json;
use sv::model::FanMode;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RacePoint {
    None,
    FirstCurve,
    FirstPl1,
    AlwaysCurve,
    AlwaysPl1,
    NonResumeCurve,
}

struct RaceScenario {
    point: RacePoint,
    armed: bool,
    kernel_reset_before_error: bool,
    heartbeat_failures: usize,
    curve_attempts: usize,
    pl1_attempts: usize,
}

impl Default for RaceScenario {
    fn default() -> Self {
        Self {
            point: RacePoint::None,
            armed: false,
            kernel_reset_before_error: false,
            heartbeat_failures: 0,
            curve_attempts: 0,
            pl1_attempts: 0,
        }
    }
}

/// Mock kernel semantics needed for the PM_POST_SUSPEND/daemon takeover race:
/// - heartbeat and managed-only hwmon writes require ownership=managed;
/// - one selected write can simulate the kernel `resume_state()` resetting
///   ownership to firmware and failing the in-flight write with EPERM.
struct RaceBackend {
    inner: MockBackend,
    scenario: Rc<RefCell<RaceScenario>>,
}

impl RaceBackend {
    fn new(state: Rc<RefCell<MockState>>, scenario: Rc<RefCell<RaceScenario>>) -> Self {
        Self {
            inner: MockBackend { state },
            scenario,
        }
    }
}

fn eperm(path: &str) -> String {
    format!("Operation not permitted (os error 1): {path}")
}

fn ownership(state: &Rc<RefCell<MockState>>) -> String {
    state
        .borrow()
        .files
        .get(&hw("panasonic_ownership"))
        .cloned()
        .unwrap_or_default()
}

fn kernel_resume_reset(state: &Rc<RefCell<MockState>>, reason: &str) {
    let mut s = state.borrow_mut();
    s.files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    s.files.insert(hw("panasonic_curve"), "cool\n".into());
    s.files.insert(hw("panasonic_pl1_w"), "0\n".into());
    s.files.insert(hw("panasonic_pl2_w"), "0\n".into());
    s.files.insert(
        hw("panasonic_errors"),
        format!(
            "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason={reason}\n"
        ),
    );
}

impl Backend for RaceBackend {
    fn read(&mut self, path: &str) -> Result<String, String> {
        self.inner.read(path)
    }

    fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
        let managed = ownership(&self.inner.state) == "managed\n";
        if path == hw("panasonic_heartbeat") {
            if !managed {
                return Err(eperm(path));
            }
            let mut sc = self.scenario.borrow_mut();
            if sc.heartbeat_failures > 0 {
                sc.heartbeat_failures -= 1;
                drop(sc);
                return Err(eperm(path));
            }
            drop(sc);
            return self.inner.write(path, value);
        }
        let managed_only = path == hw("panasonic_curve")
            || path == hw("panasonic_pl1_w")
            || path == hw("panasonic_pl2_w")
            || path == hw("panasonic_vendor_perf")
            || path == hw("pwm1")
            || path == hw("pwm1_enable")
            || path == hw("power1_cap");
        if path != hw("panasonic_ownership") && managed_only && !managed {
            return Err(eperm(path));
        }

        let mut sc = self.scenario.borrow_mut();
        if sc.armed && path == hw("panasonic_curve") {
            match sc.point {
                RacePoint::FirstCurve | RacePoint::AlwaysCurve => {
                    sc.curve_attempts += 1;
                    if sc.point == RacePoint::FirstCurve {
                        sc.armed = false;
                    }
                    let reset = sc.kernel_reset_before_error;
                    drop(sc);
                    if reset {
                        kernel_resume_reset(&self.inner.state, "resume");
                    }
                    return Err(eperm(path));
                }
                RacePoint::NonResumeCurve => {
                    sc.curve_attempts += 1;
                    return Err(eperm(path));
                }
                _ => {}
            }
        }
        if sc.armed
            && path == hw("panasonic_pl1_w")
            && matches!(sc.point, RacePoint::FirstPl1 | RacePoint::AlwaysPl1)
        {
            sc.pl1_attempts += 1;
            if sc.point == RacePoint::FirstPl1 {
                sc.armed = false;
            }
            let reset = sc.kernel_reset_before_error;
            drop(sc);
            if reset {
                kernel_resume_reset(&self.inner.state, "resume");
            }
            return Err(eperm(path));
        }
        drop(sc);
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

fn fixture(
    tag: &str,
    cfg: &Config,
) -> (
    std::path::PathBuf,
    Paths,
    RaceBackend,
    Rc<RefCell<MockState>>,
    Rc<RefCell<RaceScenario>>,
) {
    let (dir, paths) = tmp_paths(tag);
    let (_base, state) = MockBackend::new();
    base_sysfs(&state);
    install_config(&state, &paths, cfg);
    let scenario = Rc::new(RefCell::new(RaceScenario::default()));
    let backend = RaceBackend::new(state.clone(), scenario.clone());
    (dir, paths, backend, state, scenario)
}

fn quiet_cfg() -> Config {
    Config {
        fan: FanMode::Auto,
        skin_trust: false,
        ..Config::default()
    }
}

fn seed_low_temps(state: &Rc<RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.files.insert(hw("temp2_input"), "30000\n".into());
    s.files.insert(hw("temp3_input"), "30000\n".into());
    s.files.insert(hw("temp4_input"), "35000\n".into());
    s.files.insert(
        format!("{}/thermal_zone0/temp", sv::sysfs::THERMAL_ROOT),
        "35000\n".into(),
    );
}

fn seed_temps(state: &Rc<RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.files.insert(hw("temp2_input"), "30000\n".into());
    s.files.insert(hw("temp3_input"), "30000\n".into());
    s.files.insert(hw("temp4_input"), "40000\n".into());
    s.files.insert(
        format!("{}/thermal_zone0/temp", sv::sysfs::THERMAL_ROOT),
        "45000\n".into(),
    );
    s.files
        .insert(sv::sysfs::RAPL_ENERGY.into(), "1000000\n".into());
    s.files
        .insert(sv::sysfs::RAPL_MAX.into(), "262143328850\n".into());
}

fn set_resume_entry_state(state: &Rc<RefCell<MockState>>, reason: &str) {
    let mut s = state.borrow_mut();
    s.files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    s.files.insert(hw("panasonic_curve"), "cool\n".into());
    s.files.insert(hw("panasonic_pl1_w"), "0\n".into());
    s.files.insert(hw("panasonic_pl2_w"), "0\n".into());
    s.files.insert(
        hw("panasonic_errors"),
        format!(
            "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason={reason}\n"
        ),
    );
}

fn count_successful_writes(state: &Rc<RefCell<MockState>>, path: &str, value: &str) -> usize {
    state
        .borrow()
        .writes
        .iter()
        .filter(|(p, v)| p.as_str() == path && v == value)
        .count()
}

fn assert_no_error(snapshot: &Json, label: &str) {
    if let Json::Obj(entries) = snapshot
        && let Some((_, error)) = entries.iter().find(|(k, _)| k == "last_error")
    {
        match error {
            Json::Null => {}
            other => panic!("{label}: unexpected last_error: {other:?}"),
        }
    }
}

fn assert_final_managed_quiet(paths: &Paths, state: &Rc<RefCell<MockState>>, snapshot: &Json) {
    let st = state_json(paths);
    for state in [snapshot, &st] {
        assert_eq!(as_str(get(state, "phase")), "managed");
        assert_eq!(as_str(get(state, "ownership")), "managed");
        assert_eq!(as_str(get(state, "curve")), "quiet");
        assert_eq!(as_str(get(state, "fan")), "auto:quiet");
        assert!(as_bool(get(state, "heartbeat_ok")));
        assert_no_error(state, "final state");
    }
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_curve")).unwrap(),
        "quiet\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "17\n"
    );
}

/// Trace shape A: first batch only ownership succeeds; kernel PM_POST_SUSPEND
/// reset makes the following curve write fail with EPERM. Recovery must happen
/// immediately inside the same tick, not on the next 5 s tick.
#[test]
fn resume_race_ownership_only_then_curve_eperm_recovers_in_same_tick() {
    let (dir, paths, backend, state, scenario) = fixture("resume-race-shape-a", &quiet_cfg());
    seed_low_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();

    set_resume_entry_state(&state, "suspend");
    {
        let mut sc = scenario.borrow_mut();
        sc.point = RacePoint::FirstCurve;
        sc.armed = true;
        sc.kernel_reset_before_error = true;
    }

    let snap = d
        .tick_at(5)
        .expect("resume race must recover without aborting");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(scenario.borrow().curve_attempts, 1);
    assert_final_managed_quiet(&paths, &state, &snap);

    // First ownership was undone by the simulated kernel reset; exactly one
    // successful recovery ownership + one curve + one PL pair remain.
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        2,
        "ownership writes after reset: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        1,
        "curve quiet writes: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        1,
        "PL1 writes: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        1,
        "PL2 writes: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "firmware\n"),
        0,
        "recovery must not bounce ownership back to firmware: {:?}",
        state.borrow().writes
    );

    let _ = fs::remove_dir_all(dir);
}

/// Trace shape B: first batch ownership + curve succeed; kernel reset makes
/// the following PL1 write fail with EPERM. Full recovery must complete in the
/// same tick without duplicating successful PL writes or looping ownership.
#[test]
fn resume_race_curve_success_then_pl_eperm_recovers_in_same_tick() {
    let (dir, paths, backend, state, scenario) = fixture("resume-race-shape-b", &quiet_cfg());
    seed_low_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();

    set_resume_entry_state(&state, "suspend");
    {
        let mut sc = scenario.borrow_mut();
        sc.point = RacePoint::FirstPl1;
        sc.armed = true;
        sc.kernel_reset_before_error = true;
    }

    let snap = d
        .tick_at(5)
        .expect("resume race on PL write must recover without aborting");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(scenario.borrow().pl1_attempts, 1);
    assert_final_managed_quiet(&paths, &state, &snap);

    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        2,
        "one ownership before the reset and one recovery ownership: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        2,
        "curve is rewritten only because the simulated reset made it cool: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        1,
        "failed PL1 must not be recorded as a successful write: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        1,
        "PL2 must be written exactly once: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "firmware\n"),
        0,
        "recovery must not bounce ownership back to firmware: {:?}",
        state.borrow().writes
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn resume_heartbeat_recovery_eperm_once_recovers_in_same_tick_without_extra_ownership() {
    let (dir, paths, backend, state, scenario) =
        fixture("resume-race-heartbeat-once", &quiet_cfg());
    seed_low_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();

    set_resume_entry_state(&state, "resume");
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "0\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl2_w"), "0\n".into());
    scenario.borrow_mut().heartbeat_failures = 1;

    let snap = d
        .tick_at(5)
        .expect("one transient heartbeat EPERM after ownership must not wait 5 s");
    assert_eq!(d.phase(), Phase::Managed);
    assert_final_managed_quiet(&paths, &state, &snap);
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        1,
        "recovery already set managed; immediate heartbeat retry must not rewrite ownership: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "firmware\n"),
        0,
        "no ownership bounce: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        1,
        "curve restored once after kernel reset: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        1,
        "PL1 restored once: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        1,
        "PL2 restored once: {:?}",
        state.borrow().writes
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn resume_race_curve_persistent_exhausts_retries_and_recovers_next_tick() {
    let (dir, paths, backend, state, scenario) =
        fixture("resume-race-persistent-curve", &quiet_cfg());
    seed_low_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();

    set_resume_entry_state(&state, "suspend");
    {
        let mut sc = scenario.borrow_mut();
        sc.point = RacePoint::AlwaysCurve;
        sc.armed = true;
        sc.kernel_reset_before_error = true;
    }

    let snap = d
        .tick_at(5)
        .expect("persistent resume race must converge to error state, not abort");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(
        scenario.borrow().curve_attempts,
        3,
        "initial attempt plus two bounded retries"
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        3,
        "each attempt recovered ownership before the reset: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        0,
        "no curve write succeeded while every attempt reset ownership"
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        0
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        0
    );
    assert!(!as_bool(get(&snap, "heartbeat_ok")));
    let err = error_text(&snap).unwrap_or("");
    assert!(
        err.contains("resume race") && err.contains("Operation not permitted"),
        "exhausted retry must persist resume-race error: {err:?}"
    );

    // Clear the simulated race: the next normal tick recovers and clears the transient error.
    scenario.borrow_mut().armed = false;
    let snap2 = d
        .tick_at(10)
        .expect("next tick must recover after race clears");
    assert_eq!(d.phase(), Phase::Managed);
    assert_final_managed_quiet(&paths, &state, &snap2);
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        4,
        "next-tick recovery adds one ownership write: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        1
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        1
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        1
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn resume_race_pl_persistent_exhausts_retries_and_recovers_next_tick() {
    let (dir, paths, backend, state, scenario) = fixture("resume-race-persistent-pl", &quiet_cfg());
    seed_low_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();

    set_resume_entry_state(&state, "suspend");
    {
        let mut sc = scenario.borrow_mut();
        sc.point = RacePoint::AlwaysPl1;
        sc.armed = true;
        sc.kernel_reset_before_error = true;
    }

    let snap = d
        .tick_at(5)
        .expect("persistent PL resume race must converge to error state, not abort");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(
        scenario.borrow().pl1_attempts,
        3,
        "initial PL attempt plus two bounded retries"
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        3
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        3,
        "each reset makes the next attempt restore quiet before PL fails again"
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        0,
        "failed PL1 attempts must not be recorded as success"
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        0
    );
    assert!(!as_bool(get(&snap, "heartbeat_ok")));
    let err = error_text(&snap).unwrap_or("");
    assert!(
        err.contains("resume race") && err.contains("Operation not permitted"),
        "exhausted PL retry must persist resume-race error: {err:?}"
    );

    scenario.borrow_mut().armed = false;
    let snap2 = d
        .tick_at(10)
        .expect("next tick must recover after PL race clears");
    assert_eq!(d.phase(), Phase::Managed);
    assert_final_managed_quiet(&paths, &state, &snap2);
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        4
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        4
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        1
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        1
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn resume_heartbeat_persistent_exhausts_retries_and_recovers_next_tick() {
    let (dir, paths, backend, state, scenario) =
        fixture("resume-race-persistent-heartbeat", &quiet_cfg());
    seed_low_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state.borrow_mut().clear_writes();

    set_resume_entry_state(&state, "resume");
    scenario.borrow_mut().heartbeat_failures = 10;

    let snap = d
        .tick_at(5)
        .expect("persistent resume heartbeat EPERM must converge, not abort");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(
        scenario.borrow().heartbeat_failures,
        7,
        "three heartbeat attempts (first recovery + two retries) must be consumed"
    );
    assert!(!as_bool(get(&snap, "heartbeat_ok")));
    let err = error_text(&snap).unwrap_or("");
    assert!(
        err.contains("heartbeat failed") && err.contains("Operation not permitted"),
        "exhausted heartbeat retry must persist the EPERM error: {err:?}"
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        1,
        "failed tick must not loop ownership writes: {:?}",
        state.borrow().writes
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        0
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        0
    );

    scenario.borrow_mut().heartbeat_failures = 0;
    let snap2 = d
        .tick_at(10)
        .expect("next tick must recover after heartbeat fault clears");
    assert_eq!(d.phase(), Phase::Managed);
    assert_final_managed_quiet(&paths, &state, &snap2);
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_ownership"), "managed\n"),
        1,
        "recovery heartbeat succeeds without another ownership write"
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_curve"), "quiet\n"),
        1
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl1_w"), "17\n"),
        1
    );
    assert_eq!(
        count_successful_writes(&state, &hw("panasonic_pl2_w"), "17\n"),
        1
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn non_resume_curve_eperm_still_aborts_without_immediate_retry() {
    let cfg = Config {
        fan: FanMode::Auto,
        ..Config::default()
    };
    let (dir, paths, backend, state, scenario) = fixture("resume-race-nonresume-eperm", &cfg);
    seed_temps(&state);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    d.tick_at(5).expect("warmup tick");

    // Safe temperatures; force a curve write via observed-good curve mismatch.
    state
        .borrow_mut()
        .files
        .insert(hw("temp4_input"), "40000\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_curve"), "cool\n".into());
    state.borrow_mut().files.insert(
        hw("panasonic_errors"),
        "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason=none\n"
            .into(),
    );
    {
        let mut sc = scenario.borrow_mut();
        sc.point = RacePoint::NonResumeCurve;
        sc.armed = true;
    }

    let err = d
        .tick_at(10)
        .expect_err("non-resume EPERM must still fail-safe/abort");
    assert!(
        err.to_string().contains("Operation not permitted"),
        "error should surface EPERM: {err}"
    );
    assert_eq!(d.phase(), Phase::Error);
    assert_eq!(
        scenario.borrow().curve_attempts,
        1,
        "non-resume EPERM must not use the resume immediate retry path"
    );

    let _ = fs::remove_dir_all(dir);
}
