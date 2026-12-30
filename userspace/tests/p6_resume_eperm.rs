mod common;

use common::*;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::rc::Rc;
use sv::backend::{Backend, Paths};
use sv::config::Config;
use sv::daemon::{Daemon, Phase};

/// Mock backend that can inject EPERM ("Operation not permitted") on selected write paths.
/// Shares the same MockState as MockBackend so the common fixtures/helpers work.
#[derive(Clone)]
struct EpermBackend {
    state: Rc<RefCell<MockState>>,
    eperm_writes: Rc<RefCell<HashSet<String>>>,
}

impl EpermBackend {
    fn new(state: Rc<RefCell<MockState>>) -> (Self, Rc<RefCell<HashSet<String>>>) {
        let eperm = Rc::new(RefCell::new(HashSet::new()));
        (
            EpermBackend {
                state,
                eperm_writes: eperm.clone(),
            },
            eperm,
        )
    }
}

impl Backend for EpermBackend {
    fn read(&mut self, path: &str) -> Result<String, String> {
        let state = self.state.borrow();
        if state.fail_reads.contains(path) {
            return Err(format!("injected read failure: {path}"));
        }
        state
            .files
            .get(path)
            .cloned()
            .ok_or_else(|| format!("not found: {path}"))
    }
    fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
        if self.eperm_writes.borrow().contains(path) {
            return Err(format!("Operation not permitted (os error 1): {path}"));
        }
        let mut state = self.state.borrow_mut();
        if let Some(remaining) = state.fail_writes.get_mut(path)
            && *remaining > 0
        {
            if *remaining != usize::MAX {
                *remaining -= 1;
            }
            return Err(format!("injected write failure: {path}"));
        }
        state.files.insert(path.to_string(), value.to_string());
        state.writes.push((path.to_string(), value.to_string()));
        Ok(())
    }
    fn exists(&self, path: &str) -> bool {
        let state = self.state.borrow();
        state.files.contains_key(path) || state.dirs.contains_key(path)
    }
    fn list(&mut self, dir: &str) -> Vec<String> {
        let mut names = self
            .state
            .borrow()
            .dirs
            .get(dir)
            .cloned()
            .unwrap_or_default();
        names.sort();
        names
    }
    fn remove(&mut self, path: &str) -> Result<(), String> {
        let mut state = self.state.borrow_mut();
        state.files.remove(path);
        state.removed.push(path.to_string());
        Ok(())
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
    let (base, state) = MockBackend::new();
    drop(base);
    base_sysfs(&state);
    install_config(&state, &paths, cfg);
    let (backend, eperm) = EpermBackend::new(state.clone());
    (dir, paths, backend, state, eperm)
}

fn set_last_reason(state: &Rc<RefCell<MockState>>, reason: &str) {
    state.borrow_mut().files.insert(
        hw("panasonic_errors"),
        format!(
            "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason={reason}\n"
        ),
    );
}

#[test]
fn resume_like_eperm_on_heartbeat_path_recovers_next_tick() {
    let cfg = Config::default();
    let (dir, paths, backend, state, eperm) = eperm_fixture("p6-resume-eperm", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    // Simulate resume race: kernel flipped ownership to firmware and last_reason is resume.
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    set_last_reason(&state, "resume");
    // Heartbeat/reassert writes hit EPERM during the race window; EPLE flips to inside.
    eperm.borrow_mut().insert(hw("panasonic_heartbeat"));
    eperm.borrow_mut().insert(hw("panasonic_ownership"));
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_eple"), "0x0\n".into());

    // Tick should NOT abort: daemon recovers (degraded) and persists state.
    let snap = d
        .tick_at(5)
        .expect("resume-like EPERM must not abort daemon");
    assert_eq!(
        d.phase(),
        Phase::Managed,
        "daemon stays managed after resume race"
    );
    assert!(
        !as_bool(get(&snap, "heartbeat_ok")),
        "heartbeat marked not ok during race"
    );
    let last_err = as_str(get(&snap, "last_error"));
    assert!(
        last_err.contains("heartbeat failed:") && last_err.contains("Operation not permitted"),
        "last_error records the EPERM: {last_err}"
    );
    assert_eq!(
        as_str(get(&snap, "vendor_truth")),
        "inside",
        "degraded race snapshot must report fresh EPLE telemetry, not the previous tick"
    );

    // Next tick: race window over, writes succeed again -> daemon reasserts and recovers.
    eperm.borrow_mut().clear();
    // Keep last_reason=resume but ownership still firmware in sysfs (as left by race) so
    // the normal reassert path runs and succeeds.
    let snap2 = d.tick_at(10).expect("daemon recovers on next tick");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(as_bool(get(&snap2, "heartbeat_ok")), "heartbeat recovered");
    assert_eq!(as_str(get(&snap2, "ownership")), "managed");
    // Recovery clears the transient heartbeat error.
    let err2 = if let sv::json::Json::Obj(entries) = &snap2 {
        entries
            .iter()
            .find(|(k, _)| k == "last_error")
            .map(|(_, v)| v.clone())
    } else {
        None
    };
    assert!(
        err2.is_none()
            || matches!(err2, Some(sv::json::Json::Null))
            || !as_str(err2.as_ref().unwrap()).starts_with("heartbeat failed:"),
        "transient resume-race error cleared after recovery: {err2:?}"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn non_resume_eperm_on_heartbeat_path_aborts_fail_safe() {
    let cfg = Config::default();
    let (dir, paths, backend, state, eperm) = eperm_fixture("p6-nonresume-eperm", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");

    // Non-resume failure: last_reason is normal, ownership still managed, heartbeat write EPERMs.
    set_last_reason(&state, "none");
    eperm.borrow_mut().insert(hw("panasonic_heartbeat"));

    let err = d
        .tick_at(5)
        .expect_err("non-resume EPERM must fail-safe/abort");
    let msg = err.to_string();
    assert!(
        msg.contains("heartbeat failed:") && msg.contains("Operation not permitted"),
        "error surfaces heartbeat EPERM: {msg}"
    );
    assert_eq!(
        d.phase(),
        Phase::Error,
        "daemon aborts to error phase (fail-safe)"
    );

    // No infinite silent loop: once aborted, further ticks are refused (not silently retried).
    let err2 = d
        .tick_at(10)
        .expect_err("aborted daemon must not keep running");
    assert!(
        err2.to_string().contains("daemon not managed"),
        "subsequent tick refused after abort: {err2}"
    );

    let _ = fs::remove_dir_all(dir);
}
