mod common;
use common::*;
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use sv::backend::Paths;
use sv::cli::execute;
use sv::config::Config;
use sv::json::Json;
use sv::sysfs::HWMON_ROOT;

const KVER: &str = "7.0.0-56-generic";
const SECURE_BOOT: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const SETUP_MODE: &str = "/sys/firmware/efi/efivars/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c";

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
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
fn doctor_json(backend: &mut MockBackend, paths: &Paths, tag: &[&str]) -> (i32, Json, String) {
    let mut a = vec!["doctor"];
    a.extend_from_slice(tag);
    a.push("--json");
    let mut reload = || Ok::<(), String>(());
    let r = execute(&args(&a), backend, paths, &mut reload);
    let parsed = Json::parse(&r.stdout).expect("doctor json");
    (r.exit_code, parsed, r.stderr)
}
fn check_ok(out: &Json, name: &str) -> bool {
    as_bool(get(get(get(out, "data"), "checks"), name))
}
fn hint(out: &Json, name: &str) -> String {
    match get(get(get(out, "data"), "hints"), name) {
        Json::Str(s) => s.clone(),
        other => panic!("hint {name} not string: {other}"),
    }
}
fn assert_writes_empty(state: &Rc<RefCell<MockState>>) {
    assert!(
        state.borrow().writes.is_empty(),
        "doctor must be read-only: {:?}",
        state.borrow().writes
    );
}

#[test]
fn doctor_new_checks_json_kv_text_and_unit_precheck_healthy() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-base");
    let (exit, out, err) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 0, "stderr={err}");
    assert!(as_bool(get(get(&out, "data"), "healthy")));
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "kernel")), KVER);
    assert_eq!(as_str(get(data, "secure_boot")), "disabled");
    let hints = get(data, "hints");
    match hints {
        Json::Obj(entries) => assert!(entries.is_empty(), "healthy hints not empty: {hints}"),
        other => panic!("hints not object: {other}"),
    }
    for name in [
        "module_loaded",
        "module_file",
        "kernel_headers",
        "dkms",
        "postinst_hook",
        "dkms_stale",
        "secure_boot",
    ] {
        assert!(check_ok(&out, name), "check {name} should pass");
    }
    assert_writes_empty(&state);

    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["doctor", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    for line in [
        "healthy=true",
        "checks.module_loaded=true",
        "checks.module_file=true",
        "checks.kernel_headers=true",
        "checks.dkms=true",
        "checks.postinst_hook=true",
        "checks.dkms_stale=true",
        "checks.secure_boot=true",
        "secure_boot=disabled",
        &format!("kernel={KVER}"),
    ] {
        assert!(r.stdout.contains(line), "kv missing {line}: {}", r.stdout);
    }
    let r = execute(&args(&["doctor"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    for line in [
        "healthy: true\n",
        "check module_loaded: ok\n",
        "check module_file: ok\n",
        "check kernel_headers: ok\n",
        "check dkms: ok\n",
        "check postinst_hook: ok\n",
        "check dkms_stale: ok\n",
        "check secure_boot: ok\n",
        &format!("kernel: {KVER}\n"),
        "secure_boot: disabled\n",
    ] {
        assert!(r.stdout.contains(line), "text missing {line}: {}", r.stdout);
    }
    assert!(
        !r.stdout.contains("hint "),
        "healthy text has hints: {}",
        r.stdout
    );

    let r = execute(
        &args(&["doctor", "--unit-precheck"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert!(r.stdout.contains("ok"), "{}", r.stdout);
    assert!(r.stdout.contains(KVER));
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn doctor_module_loaded_and_unit_precheck_exit2_with_hints() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-module");
    state.borrow_mut().dirs.remove("/sys/module/panasonic_ec");
    state
        .borrow_mut()
        .files
        .remove("/sys/module/panasonic_ec/srcversion");
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "module_loaded"));
    let h = hint(&out, "module_loaded");
    assert!(h.contains("modprobe panasonic_ec"), "{h}");
    assert!(h.contains("mokutil --import"), "{h}");
    assert!(h.contains("linux-headers"), "{h}");
    // module/hwmon precheck fails visibly with exit 2 and repair hints.
    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["doctor", "--unit-precheck"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert!(r.stdout.is_empty());
    assert!(r.stderr.contains("module precheck failed"), "{}", r.stderr);
    assert!(r.stderr.contains("module_loaded=false"), "{}", r.stderr);
    assert!(r.stderr.contains("modprobe panasonic_ec"), "{}", r.stderr);
    assert!(r.stderr.contains("mokutil"), "{}", r.stderr);
    assert!(r.stderr.contains("hint module_loaded:"), "{}", r.stderr);

    // --json unit-precheck failure yields structured error envelope exit 2.
    let r = execute(
        &args(&["doctor", "--unit-precheck", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let env = Json::parse(&r.stdout).expect("json");
    assert_eq!(
        as_str(get(get(&env, "error"), "code")),
        "module_unavailable"
    );
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn doctor_hwmon_missing_unit_precheck_exit2_and_doctor_hint() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-hwmon");
    state.borrow_mut().dirs.remove(HWMON_ROOT);
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "hwmon"));
    assert!(hint(&out, "hwmon").contains("modprobe panasonic_ec"));
    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["doctor", "--unit-precheck"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("hwmon=false"), "{}", r.stderr);
    assert!(r.stderr.contains("hint hwmon:"), "{}", r.stderr);
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn doctor_new_module_metadata_checks_fail_with_repair_hints() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-meta");
    // module file missing
    state.borrow_mut().files.remove(&format!(
        "/lib/modules/{KVER}/updates/dkms/panasonic-ec.ko.zst"
    ));
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "module_file"));
    assert!(hint(&out, "module_file").contains("linux-headers"));
    assert!(hint(&out, "module_file").contains("dkms autoinstall"));
    // headers missing
    state
        .borrow_mut()
        .files
        .remove(&format!("/lib/modules/{KVER}/build/Makefile"));
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "kernel_headers"));
    assert!(hint(&out, "kernel_headers").contains("linux-headers-$(uname -r)"));
    // DKMS current module missing
    state.borrow_mut().files.remove(&format!(
        "/var/lib/dkms/panasonic-ec/2.1.4/{KVER}/x86_64/module/panasonic-ec.ko.zst"
    ));
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "dkms"));
    assert!(hint(&out, "dkms").contains("dkms autoinstall"));
    // postinst hook missing
    state
        .borrow_mut()
        .files
        .remove("/etc/kernel/postinst.d/dkms");
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "postinst_hook"));
    assert!(hint(&out, "postinst_hook").contains("dkms"));
    // KV and text expose failure hints.
    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["doctor", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 1);
    assert!(r.stdout.contains("checks.module_file=false"));
    assert!(r.stdout.contains("hints.module_file="));
    assert!(r.stdout.contains("hints.postinst_hook="));
    let r = execute(&args(&["doctor"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 1);
    assert!(r.stdout.contains("check module_file: FAIL\n"));
    assert!(r.stdout.contains("hint module_file: "));
    // Module still loaded + hwmon present => unit precheck still ok.
    let r = execute(
        &args(&["doctor", "--unit-precheck"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn doctor_stale_dkms_detection_ignores_other_packages_and_kernel_links() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-stale");
    state
        .borrow_mut()
        .dirs
        .get_mut("/usr/src")
        .unwrap()
        .extend([
            "panasonic-ec-extra".to_string(),
            "linux-headers-7.0.0-56-generic".to_string(),
        ]);
    state
        .borrow_mut()
        .dirs
        .get_mut("/var/lib/dkms/panasonic-ec")
        .unwrap()
        .extend([
            "kernel-6.0.0-1-generic-x86_64".to_string(),
            "not-a-version".to_string(),
        ]);
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 0, "non-version/other entries must not fail");
    assert!(check_ok(&out, "dkms_stale"));
    // Old numeric version in /usr/src is stale.
    state
        .borrow_mut()
        .dirs
        .get_mut("/usr/src")
        .unwrap()
        .push("panasonic-ec-0.1.0".to_string());
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "dkms_stale"));
    assert!(hint(&out, "dkms_stale").contains("dkms remove"));
    assert!(hint(&out, "dkms_stale").contains("2.1.4"));
    // Remove that and add stale DKMS tree version instead.
    state
        .borrow_mut()
        .dirs
        .get_mut("/usr/src")
        .unwrap()
        .retain(|n| n != "panasonic-ec-0.1.0");
    state
        .borrow_mut()
        .dirs
        .get_mut("/var/lib/dkms/panasonic-ec")
        .unwrap()
        .push("0.0.9".to_string());
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "dkms_stale"));
    // Current version must be preserved in hint guidance and never flagged.
    assert!(
        state
            .borrow()
            .dirs
            .get("/var/lib/dkms/panasonic-ec")
            .unwrap()
            .contains(&"2.1.4".to_string())
    );
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn doctor_detects_kernel_install_dkms_hook_and_other_module_compression() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-alt-hook");
    state
        .borrow_mut()
        .files
        .remove("/etc/kernel/postinst.d/dkms");
    state.borrow_mut().dirs.insert(
        "/usr/lib/kernel/install.d".into(),
        vec!["50-dkms.install".into()],
    );
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 0, "{out}");
    assert!(check_ok(&out, "postinst_hook"));
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();

    let (dir, paths, mut backend, state) = fresh("p6-dr-alt-hook-ignore");
    state
        .borrow_mut()
        .files
        .remove("/etc/kernel/postinst.d/dkms");
    state.borrow_mut().dirs.insert(
        "/usr/lib/kernel/install.d".into(),
        vec!["50-dkms.install.rpmsave".into(), "dkms.bak".into()],
    );
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1, "{out}");
    assert!(!check_ok(&out, "postinst_hook"));
    assert!(hint(&out, "postinst_hook").contains("dkms"));
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();

    let (dir, paths, mut backend, state) = fresh("p6-dr-xz-module");
    state.borrow_mut().files.remove(&format!(
        "/lib/modules/{KVER}/updates/dkms/panasonic-ec.ko.zst"
    ));
    state.borrow_mut().files.insert(
        format!("/lib/modules/{KVER}/updates/dkms/panasonic-ec.ko.xz"),
        "mock\n".into(),
    );
    state.borrow_mut().files.remove(&format!(
        "/var/lib/dkms/panasonic-ec/2.1.4/{KVER}/x86_64/module/panasonic-ec.ko.zst"
    ));
    state.borrow_mut().files.insert(
        format!("/var/lib/dkms/panasonic-ec/2.1.4/{KVER}/x86_64/module/panasonic-ec.ko.xz"),
        "mock\n".into(),
    );
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 0, "{out}");
    assert!(check_ok(&out, "module_file"));
    assert!(check_ok(&out, "dkms"));
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn doctor_secure_boot_states_and_mok_guidance() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-sb");
    // Secure Boot enabled while module is loaded passes.
    state
        .borrow_mut()
        .files
        .insert(SECURE_BOOT.into(), "\u{6}\0\0\0\u{1}".into());
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 0);
    assert_eq!(as_str(get(get(&out, "data"), "secure_boot")), "enabled");
    assert!(check_ok(&out, "secure_boot"));
    // Secure Boot enabled with module not loaded fails and gives MOK hints.
    state.borrow_mut().dirs.remove("/sys/module/panasonic_ec");
    state
        .borrow_mut()
        .files
        .remove("/sys/module/panasonic_ec/srcversion");
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 1);
    assert!(!check_ok(&out, "secure_boot"));
    let h = hint(&out, "secure_boot");
    assert!(h.contains("mokutil --sb-state"), "{h}");
    assert!(h.contains("mokutil --import"), "{h}");
    assert!(h.contains("mok.pub"), "{h}");
    // Missing efivars => unknown, safe (not unhealthy by itself).
    state.borrow_mut().files.remove(SECURE_BOOT);
    state.borrow_mut().files.remove(SETUP_MODE);
    state
        .borrow_mut()
        .dirs
        .insert("/sys/module/panasonic_ec".into(), Vec::new());
    state.borrow_mut().files.insert(
        "/sys/module/panasonic_ec/srcversion".into(),
        "7B7E06B9BE1E882C9734FB3\n".into(),
    );
    let (exit, out, _) = doctor_json(&mut backend, &paths, &[]);
    assert_eq!(exit, 0);
    assert_eq!(as_str(get(get(&out, "data"), "secure_boot")), "unknown");
    assert!(check_ok(&out, "secure_boot"));
    assert_writes_empty(&state);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn unit_precheck_flag_is_doctor_only() {
    let (dir, paths, mut backend, _state) = fresh("p6-dr-flag");
    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["status", "--unit-precheck"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("--unit-precheck"));
    let r = execute(
        &args(&["doctor", "--unit-precheck", "extra"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn daemon_precheck_healthy_and_missing_module_or_hwmon_exit2_with_hints() {
    let (dir, paths, mut backend, state) = fresh("p6-dr-daemon-precheck");
    let ok = sv::cli::daemon_precheck(&mut backend, &paths).expect("healthy daemon precheck");
    assert!(ok.contains("ok"), "{ok}");
    assert_writes_empty(&state);

    // Missing module: Err((2, msg)) with headers/DKMS/module/MOK repair hints.
    state.borrow_mut().dirs.remove("/sys/module/panasonic_ec");
    state
        .borrow_mut()
        .files
        .remove("/sys/module/panasonic_ec/srcversion");
    let (code, msg) =
        sv::cli::daemon_precheck(&mut backend, &paths).expect_err("missing module must fail");
    assert_eq!(code, 2);
    assert!(msg.contains("module precheck failed"), "{msg}");
    assert!(msg.contains("module_loaded=false"), "{msg}");
    assert!(msg.contains("modprobe panasonic_ec"), "{msg}");
    assert!(msg.contains("linux-headers"), "{msg}");
    assert!(msg.contains("dkms autoinstall"), "{msg}");
    assert!(msg.contains("mokutil"), "{msg}");
    assert_writes_empty(&state);

    // Missing hwmon: Err((2, msg)) with hwmon hint.
    let (dir2, paths2, mut backend2, state2) = fresh("p6-dr-daemon-precheck-hwmon");
    state2.borrow_mut().dirs.remove(HWMON_ROOT);
    let (code, msg) =
        sv::cli::daemon_precheck(&mut backend2, &paths2).expect_err("missing hwmon must fail");
    assert_eq!(code, 2);
    assert!(msg.contains("hwmon=false"), "{msg}");
    assert!(msg.contains("hint hwmon:"), "{msg}");
    assert_writes_empty(&state2);
    fs::remove_dir_all(&dir).ok();
    fs::remove_dir_all(&dir2).ok();
}

#[test]
fn unit_has_no_execstartpre_and_daemon_precheck_runs_before_daemon_start() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let unit = fs::read_to_string(repo.join("systemd/sv.service")).expect("read unit");
    assert!(
        !unit
            .lines()
            .any(|l| l.trim_start().starts_with("ExecStartPre=")),
        "sv.service must not use ExecStartPre: RestartPreventExitStatus only applies to the main process"
    );
    let lines: Vec<&str> = unit.lines().map(str::trim).collect();
    for want in [
        "ExecStart=/usr/bin/sv daemon",
        "Restart=on-failure",
        "RestartPreventExitStatus=2",
        "ExecReload=/bin/kill -HUP $MAINPID",
    ] {
        assert!(lines.contains(&want), "unit missing directive: {want}");
    }
    assert!(
        !unit
            .lines()
            .any(|l| l.trim_start().starts_with("ConditionPathExists=")),
        "unit must not silently skip with ConditionPathExists"
    );
    assert!(
        unit.contains("precheck runs inside the main process"),
        "unit comment must document main-process precheck semantics"
    );
    let main_src = fs::read_to_string(repo.join("userspace/src/main.rs")).expect("read main.rs");
    let precheck = main_src
        .find("cli::daemon_precheck")
        .expect("main.rs must call cli::daemon_precheck in the daemon path");
    let start = main_src
        .find("Daemon::start(")
        .expect("main.rs must start the daemon");
    assert!(
        precheck < start,
        "daemon precheck must run before Daemon::start (no EC/state write before precheck)"
    );
}
