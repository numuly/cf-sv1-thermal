mod common;
use common::*;
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use sv::backend::Paths;
use sv::cli::execute;
use sv::config::Config;
use sv::intent::{CPU_ROOT, LEVER_CHECK_NAME, LEVER_REL};
use sv::json::Json;
use sv::sysfs::PPD_PID;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}
fn fresh(tag: &str) -> (PathBuf, Paths, MockBackend, Rc<RefCell<MockState>>) {
    let (dir, paths) = tmp_paths(tag);
    let (backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    fs::write(
        &paths.state,
        "{\"schema_version\":1,\"phase\":\"managed\"}\n",
    )
    .expect("write state");
    (dir, paths, backend, state)
}
fn doctor(backend: &mut MockBackend, paths: &Paths) -> (i32, Json, String) {
    let mut reload = || Ok::<(), String>(());
    let r = execute(&args(&["doctor", "--json"]), backend, paths, &mut reload);
    let parsed = Json::parse(&r.stdout).expect("doctor json");
    (r.exit_code, parsed, r.stdout)
}
fn check_ok(out: &Json, name: &str) -> bool {
    as_bool(get(get(get(out, "data"), "checks"), name))
}
fn healthy(out: &Json) -> bool {
    as_bool(get(get(out, "data"), "healthy"))
}

#[test]
fn doctor_state_check_fails_when_state_file_missing() {
    let (dir, paths, mut backend, _state) = fresh("p3-doctor-state-missing");
    fs::remove_file(&paths.state).expect("remove state");
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!healthy(&out));
    assert!(!check_ok(&out, "state"));
    cleanup(&dir);
}

#[test]
fn doctor_has_25_checks_healthy_base_all_and_kv() {
    let (dir, paths, mut backend, _state) = fresh("p3-doctor-base");
    let (exit, out, raw) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0, "{raw}");
    assert!(healthy(&out));
    let checks = get(get(&out, "data"), "checks");
    let entries = match checks {
        Json::Obj(entries) => entries,
        other => panic!("checks not object: {other}"),
    };
    assert_eq!(entries.len(), 25);
    for name in [
        "config",
        "hwmon",
        "ownership",
        "errors",
        "watchdog_timeouts",
        "thermal_trips",
        "die_source",
        "last_reason",
        "state",
        "rapl",
        "no_turbo",
        "heartbeat",
        "temps",
        "curve",
        "pl",
        "vendor_perf",
        "intent",
        LEVER_CHECK_NAME,
        "module_loaded",
        "module_file",
        "kernel_headers",
        "dkms",
        "postinst_hook",
        "dkms_stale",
        "secure_boot",
    ] {
        assert!(
            entries
                .iter()
                .any(|(k, v)| k == name && matches!(v, Json::Bool(true))),
            "check {name} missing or false: {checks}"
        );
    }
    assert!(!as_bool(get(get(&out, "data"), "ppd_maybe")));

    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["doctor", "--all", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    let out_all = Json::parse(&r.stdout).expect("doctor all json");
    assert!(healthy(&out_all));

    let r = execute(
        &args(&["doctor", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("healthy=true"));
    assert!(r.stdout.contains("checks.config=true"));
    assert!(r.stdout.contains("checks.heartbeat=true"));
    assert!(
        r.stdout
            .contains(&format!("checks.{LEVER_CHECK_NAME}=true"))
    );
    assert!(r.stdout.contains("ppd_maybe=false"));

    let r = execute(&args(&["doctor"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.starts_with("healthy: true\n"));
    assert!(r.stdout.contains("check heartbeat: ok\n"));
    assert!(r.stdout.contains("check temps: ok\n"));
    assert!(r.stdout.contains("check curve: ok\n"));
    assert!(r.stdout.contains("check pl: ok\n"));
    assert!(r.stdout.contains("check vendor_perf: ok\n"));
    assert!(r.stdout.contains("check intent: ok\n"));
    assert!(
        r.stdout
            .contains(&format!("check {LEVER_CHECK_NAME}: ok\n"))
    );
    assert!(r.stdout.contains("ppd_maybe: false"));
    cleanup(&dir);
}

#[test]
fn doctor_new_checks_failures_and_missing_paths() {
    // heartbeat: managed requires heartbeat==1 or state heartbeat_ok.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-hb");
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "managed\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_heartbeat"), "0\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!healthy(&out));
    assert!(!check_ok(&out, "heartbeat"));
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_heartbeat"), "1\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(healthy(&out));
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_heartbeat"), "0\n".into());
    fs::write(
        &paths.state,
        "{\"schema_version\":1,\"heartbeat_ok\":true}\n",
    )
    .expect("state");
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(healthy(&out));
    assert!(check_ok(&out, "heartbeat"));
    fs::remove_file(&paths.state).ok();
    cleanup(&dir);

    // temps: all three temp domains must be present/parseable.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-temps");
    state.borrow_mut().files.remove(&hw("temp4_input"));
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "temps"));
    cleanup(&dir);

    // curve: invalid value fails; missing acceptable for firmware/missing owner.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-curve");
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_curve"), "weird\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "curve"));
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_curve"), "quiet\n".into());
    let (exit, _, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    state.borrow_mut().files.remove(&hw("panasonic_curve"));
    // Ownership firmware => missing curve acceptable.
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(check_ok(&out, "curve"));
    // Ownership managed + curve missing => unhealthy.
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "managed\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_heartbeat"), "1\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "curve"));
    cleanup(&dir);

    // pl: out-of-range or unparsable values fail; missing attrs acceptable.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-pl");
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "21\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "pl"));
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "junk\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "pl"));
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "17\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("power1_cap"), "2500000\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "pl"));
    state
        .borrow_mut()
        .files
        .insert(hw("power1_cap"), "17000000\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(check_ok(&out, "pl"));
    for attr in ["panasonic_pl1_w", "panasonic_pl2_w", "power1_cap"] {
        state.borrow_mut().files.remove(&hw(attr));
    }
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(check_ok(&out, "pl"));
    cleanup(&dir);

    // vendor_perf: invalid attr fails; missing attr acceptable.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-vendor");
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "0xff\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "vendor_perf"));
    state
        .borrow_mut()
        .files
        .remove(&hw("panasonic_vendor_perf"));
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(check_ok(&out, "vendor_perf"));
    cleanup(&dir);

    // intent: missing ok; invalid/empty content unhealthy.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-intent");
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "badtier\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "intent"));
    state.borrow_mut().files.remove(&paths.tier_file);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "intent"));
    state.borrow_mut().files.remove(&paths.mode_file);
    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "on\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(check_ok(&out, "intent"));
    cleanup(&dir);

    // lever nodes: present values must be valid and consistent; no nodes ok.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-lever");
    state
        .borrow_mut()
        .dirs
        .insert(CPU_ROOT.into(), vec!["cpu0".into(), "cpu1".into()]);
    let p0 = format!("{CPU_ROOT}/cpu0/{LEVER_REL}");
    let p1 = format!("{CPU_ROOT}/cpu1/{LEVER_REL}");
    state
        .borrow_mut()
        .files
        .insert(p0.clone(), "performance\n".into());
    state
        .borrow_mut()
        .files
        .insert(p1.clone(), "performance\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(check_ok(&out, LEVER_CHECK_NAME));
    state
        .borrow_mut()
        .files
        .insert(p1.clone(), "power\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, LEVER_CHECK_NAME));
    state.borrow_mut().files.insert(p1, "bogus\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, LEVER_CHECK_NAME));
    state.borrow_mut().dirs.remove(CPU_ROOT);
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(check_ok(&out, LEVER_CHECK_NAME));
    cleanup(&dir);

    // Missing optional attributes remain healthy; ppd_maybe is read-only info.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-missing");
    for attr in [
        "panasonic_pl1_w",
        "panasonic_pl2_w",
        "power1_cap",
        "panasonic_vendor_perf",
        "panasonic_curve",
    ] {
        state.borrow_mut().files.remove(&hw(attr));
    }
    state
        .borrow_mut()
        .files
        .insert(PPD_PID.into(), "999\n".into());
    let (exit, out, _) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0);
    assert!(healthy(&out));
    assert!(as_bool(get(get(&out, "data"), "ppd_maybe")));
    for name in ["pl", "vendor_perf", "curve"] {
        assert!(check_ok(&out, name), "{name} should accept missing attr");
    }
    cleanup(&dir);
}

#[test]
fn doctor_pl_and_vendor_read_errors_are_unhealthy() {
    // Existing-but-unreadable PL attrs must not be treated as missing.
    for attr in ["panasonic_pl1_w", "panasonic_pl2_w", "power1_cap"] {
        let (dir, paths, mut backend, state) = fresh("p3-doctor-pl-readerr");
        state.borrow_mut().fail_reads.insert(hw(attr));
        let (exit, out, raw) = doctor(&mut backend, &paths);
        assert_eq!(exit, 1, "{attr}: {raw}");
        assert!(!healthy(&out), "{attr}");
        assert!(!check_ok(&out, "pl"), "{attr}");
        state.borrow_mut().fail_reads.remove(&hw(attr));
        let (exit, out, raw) = doctor(&mut backend, &paths);
        assert_eq!(exit, 0, "{attr}: {raw}");
        assert!(check_ok(&out, "pl"), "{attr}");
        cleanup(&dir);
    }

    // Existing-but-unreadable vendor attr is unhealthy; missing stays ok.
    let (dir, paths, mut backend, state) = fresh("p3-doctor-vendor-readerr");
    state
        .borrow_mut()
        .fail_reads
        .insert(hw("panasonic_vendor_perf"));
    let (exit, out, raw) = doctor(&mut backend, &paths);
    assert_eq!(exit, 1, "{raw}");
    assert!(!healthy(&out));
    assert!(!check_ok(&out, "vendor_perf"));
    state
        .borrow_mut()
        .fail_reads
        .remove(&hw("panasonic_vendor_perf"));
    let (exit, out, raw) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0, "{raw}");
    assert!(check_ok(&out, "vendor_perf"));
    state
        .borrow_mut()
        .files
        .remove(&hw("panasonic_vendor_perf"));
    let (exit, out, raw) = doctor(&mut backend, &paths);
    assert_eq!(exit, 0, "{raw}");
    assert!(check_ok(&out, "vendor_perf"));
    cleanup(&dir);
}
