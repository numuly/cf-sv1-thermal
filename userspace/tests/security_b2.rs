mod common;
use common::*;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use sv::backend::{
    Backend, BoundedRead, FsBackend, INTENT_FILE_MODE, MAX_INTENT_BYTES, Paths,
    ROOT_ONLY_MODE_FILE_MODE, read_bounded_regular,
};
use sv::cli::{execute, execute_with_runner};
use sv::config::Config;
use sv::daemon::Daemon;
use sv::json::Json;
use sv::service::UnavailableRunner;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}
fn parse_out(stdout: &str) -> Json {
    Json::parse(stdout).unwrap_or_else(|e| panic!("bad json output: {e}: {stdout}"))
}

/// Backend that performs real safe bounded reads for intent/marker paths under
/// `real_prefix` and keeps sysfs/config fixtures in memory. No system paths.
struct RealModeBackend {
    files: HashMap<String, String>,
    dirs: HashMap<String, Vec<String>>,
    real_prefix: String,
    deny_bounded: bool,
    log: Arc<Mutex<Vec<(String, String)>>>,
}
impl RealModeBackend {
    fn new(real_prefix: &str) -> Self {
        let (_, state) = mock_base();
        let s = state.borrow();
        Self {
            files: s.files.clone(),
            dirs: s.dirs.clone(),
            real_prefix: real_prefix.to_string(),
            deny_bounded: false,
            log: Arc::new(Mutex::new(Vec::new())),
        }
    }
    fn set_file(&mut self, path: &str, value: &str) {
        self.files.insert(path.to_string(), value.to_string());
    }
    fn under_real(&self, path: &str) -> bool {
        path.starts_with(&self.real_prefix)
    }
}
impl Backend for RealModeBackend {
    fn read(&mut self, path: &str) -> Result<String, String> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| format!("not found: {path}"))
    }
    fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
        self.files.insert(path.to_string(), value.to_string());
        if let Ok(mut log) = self.log.lock() {
            log.push((path.to_string(), value.to_string()));
        }
        Ok(())
    }
    fn exists(&self, path: &str) -> bool {
        self.files.contains_key(path) || self.dirs.contains_key(path)
    }
    fn list(&mut self, dir: &str) -> Vec<String> {
        let mut names = self.dirs.get(dir).cloned().unwrap_or_default();
        names.sort();
        names
    }
    fn remove(&mut self, path: &str) -> Result<(), String> {
        if self.under_real(path) {
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{path}: {e}")),
            }
        }
        self.files.remove(path);
        Ok(())
    }
    fn read_bounded(&mut self, path: &str, max_bytes: usize) -> BoundedRead {
        if self.under_real(path) {
            if self.deny_bounded && path.ends_with("/mode") {
                return BoundedRead::Invalid(format!(
                    "{path}: open failed (PermissionDenied, os error 13)"
                ));
            }
            return read_bounded_regular(Path::new(path), max_bytes);
        }
        if !self.exists(path) {
            return BoundedRead::Missing;
        }
        match self.files.get(path) {
            None => BoundedRead::Invalid(format!("{path}: not a regular file")),
            Some(text) if text.len() > max_bytes => {
                BoundedRead::Invalid(format!("{path}: too large (> {max_bytes} bytes)"))
            }
            Some(text) => BoundedRead::Value(text.clone()),
        }
    }
    fn exists_no_follow(&self, path: &str) -> bool {
        if self.under_real(path) {
            fs::symlink_metadata(path).is_ok()
        } else {
            self.exists(path)
        }
    }
}

fn setup_real(tag: &str) -> (PathBuf, Paths, RealModeBackend) {
    let (dir, paths) = tmp_paths(tag);
    let mut backend = RealModeBackend::new(&dir.to_string_lossy());
    backend.set_file(&paths.config, &Config::default().to_toml());
    backend.set_file("/proc/uptime", "5.0 0.0\n");
    backend.set_file("/proc/sys/kernel/random/boot_id", "boot-test\n");
    (dir, paths, backend)
}

#[test]
fn paths_default_and_new_use_root_only_etc_mode() {
    let d = Paths::default();
    assert_eq!(d.mode_file, "/etc/sv/mode");
    assert_eq!(d.tier_file, "/var/lib/sv/tier");
    assert_eq!(d.turbo_file, "/var/lib/sv/turbo");
    assert_eq!(d.manual_fan_file, "/run/sv-sentinel/manual-fan");
    let n = Paths::new("/tmp/config.toml", "/tmp/state.json");
    assert_eq!(n.mode_file, "/etc/sv/mode");
    assert_eq!(n.tier_file, "/var/lib/sv/tier");
    assert_eq!(n.turbo_file, "/var/lib/sv/turbo");
    assert_eq!(n.manual_fan_file, "/run/sv-sentinel/manual-fan");
}

#[test]
fn fs_backend_writes_root_only_mode_0644_and_keeps_group_intents_0664() {
    let (dir, paths) = tmp_paths("security-b2-perm");
    let mut backend = FsBackend::new();
    Backend::write_atomic_with_mode(
        &mut backend,
        &paths.mode_file,
        "sv\n",
        ROOT_ONLY_MODE_FILE_MODE,
    )
    .expect("mode write");
    assert_eq!(fs::read_to_string(&paths.mode_file).unwrap(), "sv\n");
    let meta = fs::metadata(&paths.mode_file).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o644);
    assert_eq!(meta.uid(), fs::metadata("/proc/self").unwrap().uid());
    assert_eq!(meta.permissions().mode() & 0o022, 0);
    for path in [&paths.tier_file, &paths.turbo_file] {
        Backend::write_atomic_with_mode(&mut backend, path, "auto\n", INTENT_FILE_MODE)
            .expect("intent write");
        let meta = fs::metadata(path).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o664);
    }
    Backend::write_atomic_with_mode(
        &mut backend,
        &paths.manual_fan_file,
        "boottime=1\nboot_id=b\nspeed=40\n",
        INTENT_FILE_MODE,
    )
    .expect("marker write");
    assert_eq!(
        fs::metadata(&paths.manual_fan_file)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o664
    );
    let names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert!(
        names.iter().all(|n| !n.contains(".tmp.")),
        "temp residue: {names:?}"
    );
    cleanup(&dir);
}

#[test]
fn legacy_var_lib_mode_is_ignored_for_reads_and_never_written() {
    let (dir, mut paths) = tmp_paths("security-b2-legacy");
    paths.mode_file = "/etc/sv/mode".to_string();
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let legacy = "/var/lib/sv/mode";
    // Canonical sv wins even when legacy says system; legacy is never read.
    state
        .borrow_mut()
        .files
        .insert(legacy.into(), "system\n".into());
    state.borrow_mut().fail_reads.insert(legacy.into());
    state
        .borrow_mut()
        .files
        .insert("/etc/sv/mode".into(), "sv\n".into());
    let mut reload = || Ok(());
    let r = execute(
        &args(&["firmware", "status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = parse_out(&r.stdout);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "mode")), "sv");
    assert_eq!(as_str(get(data, "firmware")), "off");
    assert_eq!(as_str(get(data, "source")), "file");
    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = parse_out(&r.stdout);
    assert_eq!(as_str(get(get(&out, "data"), "control")), "sv");
    assert_eq!(as_str(get(get(&out, "data"), "control_source")), "file");
    assert!(matches!(get(get(&out, "data"), "errors"), Json::Arr(v) if v.is_empty()));

    // Canonical missing + legacy system + config firmware_handback=false => sv.
    state.borrow_mut().files.remove("/etc/sv/mode");
    let r = execute(
        &args(&["firmware", "status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = parse_out(&r.stdout);
    assert_eq!(as_str(get(get(&out, "data"), "mode")), "sv");
    assert_eq!(as_str(get(get(&out, "data"), "source")), "missing");

    // Canonical system + legacy sv => system.
    state
        .borrow_mut()
        .files
        .insert("/etc/sv/mode".into(), "system\n".into());
    state
        .borrow_mut()
        .files
        .insert(legacy.into(), "sv\n".into());
    state.borrow_mut().fail_reads.remove(legacy);
    let r = execute(
        &args(&["firmware", "status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = parse_out(&r.stdout);
    assert_eq!(as_str(get(get(&out, "data"), "mode")), "system");
    assert_eq!(as_str(get(get(&out, "data"), "firmware")), "on");
    cleanup(&dir);
}

#[test]
fn cli_firmware_writes_only_new_root_mode_path_and_dry_run_is_zero_write() {
    let (dir, mut paths) = tmp_paths("security-b2-cli");
    paths.mode_file = "/etc/sv/mode".to_string();
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let reloads = std::cell::Cell::new(0u32);
    let mut reload = || {
        reloads.set(reloads.get() + 1);
        Ok(())
    };
    let r = execute(
        &args(&["firmware", "on", "--dry-run"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert_eq!(reloads.get(), 0);
    assert!(state.borrow().writes.is_empty());
    let r = execute(
        &args(&["firmware", "on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert_eq!(reloads.get(), 1);
    let writes = state.borrow().writes.clone();
    assert_eq!(
        writes,
        vec![("/etc/sv/mode".to_string(), "system\n".to_string())]
    );
    assert!(
        writes.iter().all(|(p, _)| p != "/var/lib/sv/mode"),
        "legacy mode path written: {writes:?}"
    );
    assert_eq!(
        state.borrow().files.get("/etc/sv/mode").map(String::as_str),
        Some("system\n")
    );

    // Config write failure (missing parent): strict config-first => rc3, no intent write.
    state.borrow_mut().clear_writes();
    let old_cfg = paths.config.clone();
    paths.config = dir
        .join("missing-parent/config.toml")
        .to_string_lossy()
        .into_owned();
    let mut reload = || Ok(());
    let r = execute(
        &args(&["firmware", "off", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 3, "stderr={}", r.stderr);
    assert!(r.stdout.contains("io_error"));
    assert!(state.borrow().writes.is_empty());
    assert_eq!(
        state.borrow().files.get("/etc/sv/mode").map(String::as_str),
        Some("system\n")
    );
    assert!(!state.borrow().files.contains_key("/var/lib/sv/mode"));
    paths.config = old_cfg;
    cleanup(&dir);

    // Real FsBackend CLI write lands on paths.mode_file with 0644 root/current owner.
    let (dir, paths) = tmp_paths("security-b2-cli-fs");
    Config::default()
        .write_atomic(&paths.config)
        .expect("config write");
    let mut backend = FsBackend::new();
    let mut reload = || Ok(());
    let r = execute(
        &args(&["firmware", "off", "--dry-run"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert!(!Path::new(&paths.mode_file).exists());
    let r = execute(
        &args(&["firmware", "off", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert_eq!(fs::read_to_string(&paths.mode_file).unwrap(), "sv\n");
    let meta = fs::metadata(&paths.mode_file).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o644);
    assert_eq!(meta.permissions().mode() & 0o022, 0);
    assert_eq!(meta.uid(), fs::metadata("/proc/self").unwrap().uid());
    let names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert!(
        names.iter().all(|n| !n.contains(".tmp.")),
        "temp residue: {names:?}"
    );
    cleanup(&dir);
}

#[test]
fn canonical_mode_invalid_symlink_nonregular_oversize_unreadable_is_conservative_system() {
    let cases = ["invalid", "symlink", "dir", "oversize", "unreadable"];
    for case in cases {
        let (dir, paths, mut backend) = setup_real(&format!("security-b2-mode-{case}"));
        let mode_path = PathBuf::from(&paths.mode_file);
        match case {
            "invalid" => fs::write(&mode_path, "bogus\n").unwrap(),
            "symlink" => {
                let target = dir.join("mode-secret");
                fs::write(&target, "sv\n").unwrap();
                symlink(&target, &mode_path).unwrap();
            }
            "dir" => fs::create_dir(&mode_path).unwrap(),
            "oversize" => fs::write(&mode_path, vec![b's'; MAX_INTENT_BYTES + 1]).unwrap(),
            "unreadable" => {
                fs::write(&mode_path, "sv\n").unwrap();
                backend.deny_bounded = true;
            }
            _ => unreachable!(),
        }
        // CLI policy is read-only and reports conservative System + bounded error.
        let mut reload = || Ok(());
        let r = execute(
            &args(&["policy", "--json"]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 0, "{case}: stderr={}", r.stderr);
        let out = parse_out(&r.stdout);
        let data = get(&out, "data");
        assert_eq!(as_str(get(data, "control")), "system", "{case}");
        assert_eq!(as_str(get(data, "control_source")), "invalid", "{case}");
        let errs = match get(data, "errors") {
            Json::Arr(v) => v.clone(),
            other => panic!("{case}: errors not array: {other}"),
        };
        assert!(!errs.is_empty(), "{case}: missing bounded error");
        for err in errs {
            let text = as_str(&err);
            assert!(text.len() <= 200 && text.is_ascii(), "{case}: {text}");
            assert!(text.contains("mode file invalid"), "{case}: {text}");
            assert!(!text.contains("sv\n"), "{case}: leaked content: {text}");
        }
        // Daemon start must conservatively hand back to firmware (phase firmware).
        let d = Daemon::start(backend, paths.clone(), 0).expect("daemon start");
        assert_eq!(d.phase().as_str(), "firmware", "{case}");
        let st = state_json(&paths);
        assert_eq!(as_str(get(&st, "phase")), "firmware", "{case}");
        assert_eq!(as_str(get(&st, "ownership")), "firmware", "{case}");
        if case == "symlink" {
            assert_eq!(
                fs::read_to_string(dir.join("mode-secret")).unwrap(),
                "sv\n",
                "symlink target content must stay unchanged"
            );
        }
        cleanup(&dir);
    }
}

#[test]
fn cli_unavailable_runner_path_is_unchanged_for_firmware_reads() {
    // Sanity: read-only firmware status via execute_with_runner does not need a runner.
    let (dir, mut paths) = tmp_paths("security-b2-runner");
    paths.mode_file = "/etc/sv/mode".to_string();
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let mut r = UnavailableRunner;
    let mut reload = || Ok(());
    let res = execute_with_runner(
        &args(&["firmware", "status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
        &mut r,
    );
    assert_eq!(res.exit_code, 0, "stderr={}", res.stderr);
    cleanup(&dir);
}
