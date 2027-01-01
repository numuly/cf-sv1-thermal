mod common;
use common::*;
use std::collections::HashMap;
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use sv::backend::{
    Backend, BoundedRead, FsBackend, MAX_INTENT_BYTES, MAX_MARKER_BYTES, Paths, bounded_reason,
    invalid_value_message, read_bounded_regular,
};
use sv::cli::{daemon_precheck, execute};
use sv::config::Config;
use sv::daemon::Daemon;
use sv::intent::{
    ControlMode, ManualFan, PolicyRead, PolicySource, classify_manual_fan, classify_mode,
    classify_tier, classify_turbo,
};
use sv::json::Json;
use sv::menu::read_view;
use sv::model::{Tier, TierIntent, TurboMode};

unsafe extern "C" {
    fn mkfifo(pathname: *const std::ffi::c_char, mode: u32) -> i32;
}

fn make_fifo(path: &Path) {
    let c = CString::new(path.as_os_str().as_bytes()).expect("nul-free path");
    let rc = unsafe { mkfifo(c.as_ptr(), 0o600) };
    assert_eq!(rc, 0, "mkfifo failed for {}", path.display());
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}

/// Test backend: real temp-directory safe reads for intent/marker paths under
/// `real_prefix`, in-memory fixtures for sysfs/config/state/proc. No system paths.
struct EntryBackend {
    files: HashMap<String, String>,
    dirs: HashMap<String, Vec<String>>,
    real_prefix: String,
    log: Arc<Mutex<Vec<(String, String)>>>,
}

impl EntryBackend {
    fn new(real_prefix: &str) -> Self {
        let (_, state) = mock_base();
        let s = state.borrow();
        Self {
            files: s.files.clone(),
            dirs: s.dirs.clone(),
            real_prefix: real_prefix.to_string(),
            log: Arc::new(Mutex::new(Vec::new())),
        }
    }
    fn set_file(&mut self, path: &str, value: &str) {
        self.files.insert(path.to_string(), value.to_string());
    }
}

impl Backend for EntryBackend {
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
        if path.starts_with(&self.real_prefix) {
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
        if path.starts_with(&self.real_prefix) {
            return read_bounded_regular(Path::new(path), max_bytes);
        }
        if !self.exists(path) {
            return BoundedRead::Missing;
        }
        match self.files.get(path) {
            None => BoundedRead::Invalid(bounded_reason(&format!("{path}: not a regular file"))),
            Some(text) if text.len() > max_bytes => BoundedRead::Invalid(bounded_reason(&format!(
                "{path}: too large (> {max_bytes} bytes)"
            ))),
            Some(text) => BoundedRead::Value(text.clone()),
        }
    }
    fn exists_no_follow(&self, path: &str) -> bool {
        if path.starts_with(&self.real_prefix) {
            fs::symlink_metadata(path).is_ok()
        } else {
            self.exists(path)
        }
    }
}

fn setup_entry(tag: &str) -> (PathBuf, Paths, EntryBackend) {
    let (dir, paths) = tmp_paths(tag);
    let mut backend = EntryBackend::new(&dir.to_string_lossy());
    backend.set_file(&paths.config, &Config::default().to_toml());
    let state_text = "{\"schema_version\":1,\"phase\":\"managed\"}\n";
    fs::write(&paths.state, state_text).expect("write state");
    backend.set_file(&paths.state, state_text);
    backend.set_file("/proc/uptime", "5.0 0.0\n");
    backend.set_file("/proc/sys/kernel/random/boot_id", "boot-test\n");
    (dir, paths, backend)
}

fn assert_bounded_ascii(text: &str, max: usize) {
    assert!(
        text.len() <= max,
        "expected <= {max} chars, got {}: {text}",
        text.len()
    );
    assert!(text.is_ascii(), "expected ASCII reason, got: {text}");
}

fn read_fifo_with_deadline(path: &Path, max_bytes: usize) -> BoundedRead {
    let (tx, rx) = mpsc::channel();
    let owned = path.to_path_buf();
    let handle = std::thread::spawn(move || {
        let result = read_bounded_regular(&owned, max_bytes);
        let _ = tx.send(result);
    });
    let result = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("FIFO read must not block");
    let _ = handle.join();
    result
}

#[test]
fn f002_safe_read_rejects_symlinks_without_following() {
    let (dir, paths) = tmp_paths("f002-symlink");
    let secret = dir.join("secret-intent");
    fs::write(&secret, "performance\nSECRET-INTENT-BODY\n").expect("secret target");
    let link = dir.join("tier-symlink");
    symlink(&secret, &link).expect("symlink to regular");
    let mut backend = FsBackend::new();

    match backend.read_bounded(link.to_str().unwrap(), MAX_INTENT_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("symlink"), "{reason}");
            assert!(!reason.contains("SECRET-INTENT-BODY"), "{reason}");
            assert!(!reason.contains("performance"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("symlink must be Invalid, got {other:?}"),
    }
    assert!(matches!(
        read_bounded_regular(&link, MAX_INTENT_BYTES),
        BoundedRead::Invalid(_)
    ));
    let parsed = PolicyRead::from_path(&link);
    match parsed {
        PolicyRead::Invalid(reason) => {
            assert!(!reason.contains("SECRET-INTENT-BODY"));
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("from_path symlink must be Invalid, got {other:?}"),
    }
    assert!(backend.exists_no_follow(link.to_str().unwrap()));

    // Symlink to /dev/zero must be rejected before opening the target.
    let zero_link = dir.join("zero-link");
    symlink("/dev/zero", &zero_link).expect("symlink to zero");
    match read_bounded_regular(&zero_link, MAX_INTENT_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("symlink"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("symlink to /dev/zero must be Invalid, got {other:?}"),
    }

    // Dangling symlink is Invalid, not Missing.
    let dangling = dir.join("dangling");
    symlink(dir.join("missing-target"), &dangling).expect("dangling symlink");
    match read_bounded_regular(&dangling, MAX_INTENT_BYTES) {
        BoundedRead::Invalid(_) => {}
        other => panic!("dangling symlink must be Invalid, got {other:?}"),
    }

    // Symlink loop is Invalid and error is bounded.
    let loop_a = dir.join("loop-a");
    let loop_b = dir.join("loop-b");
    symlink(&loop_b, &loop_a).expect("loop a");
    symlink(&loop_a, &loop_b).expect("loop b");
    match read_bounded_regular(&loop_a, MAX_INTENT_BYTES) {
        BoundedRead::Invalid(reason) => assert_bounded_ascii(&reason, 200),
        other => panic!("symlink loop must be Invalid, got {other:?}"),
    }

    // Target content is untouched and never exposed by errors.
    assert_eq!(
        fs::read_to_string(&secret).expect("secret"),
        "performance\nSECRET-INTENT-BODY\n"
    );
    let _ = paths;
    cleanup(&dir);
}

#[test]
fn f002_safe_read_fifo_nonblocking_and_non_regular() {
    let (dir, _paths) = tmp_paths("f002-fifo");
    let fifo = dir.join("manual-fan");
    make_fifo(&fifo);
    let backend = FsBackend::new();
    assert!(backend.exists_no_follow(fifo.to_str().unwrap()));

    match read_fifo_with_deadline(&fifo, MAX_MARKER_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("not a regular file"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("FIFO must be Invalid, got {other:?}"),
    }
    // PolicyRead::from_path must also return promptly for a FIFO.
    let (tx, rx) = mpsc::channel();
    let fifo_clone = fifo.clone();
    let handle = std::thread::spawn(move || {
        let _ = tx.send(PolicyRead::from_path(&fifo_clone));
    });
    let parsed = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("from_path FIFO must not block");
    let _ = handle.join();
    assert!(matches!(parsed, PolicyRead::Invalid(_)));

    // Directories are rejected even though open(O_RDONLY) succeeds.
    match read_bounded_regular(&dir, MAX_INTENT_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("directory"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("directory must be Invalid, got {other:?}"),
    }
    assert!(matches!(
        PolicyRead::from_path(&dir),
        PolicyRead::Invalid(_)
    ));

    // Character device is not a regular file.
    match read_bounded_regular(Path::new("/dev/null"), MAX_INTENT_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("not a regular file"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("/dev/null must be Invalid, got {other:?}"),
    }

    // Missing regular file keeps Missing semantics.
    assert_eq!(
        read_bounded_regular(&dir.join("does-not-exist"), MAX_INTENT_BYTES),
        BoundedRead::Missing
    );
    cleanup(&dir);
}

#[test]
fn f002_safe_read_bounds_utf8_and_error_size() {
    let (dir, _paths) = tmp_paths("f002-bounds");
    let intent_max = dir.join("intent-max");
    fs::write(&intent_max, vec![b'a'; MAX_INTENT_BYTES]).expect("max intent");
    match read_bounded_regular(&intent_max, MAX_INTENT_BYTES) {
        BoundedRead::Value(text) => assert_eq!(text.len(), MAX_INTENT_BYTES),
        other => panic!("size == max must be accepted, got {other:?}"),
    }
    let intent_over = dir.join("intent-over");
    fs::write(&intent_over, vec![b'Z'; MAX_INTENT_BYTES + 1]).expect("over intent");
    match read_bounded_regular(&intent_over, MAX_INTENT_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("too large"), "{reason}");
            assert!(!reason.contains("ZZZZ"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("65-byte intent must be Invalid, got {other:?}"),
    }
    assert!(matches!(
        PolicyRead::from_path(&intent_over),
        PolicyRead::Invalid(_)
    ));

    let marker_max = dir.join("marker-max");
    fs::write(&marker_max, vec![b'm'; MAX_MARKER_BYTES]).expect("max marker");
    match read_bounded_regular(&marker_max, MAX_MARKER_BYTES) {
        BoundedRead::Value(text) => assert_eq!(text.len(), MAX_MARKER_BYTES),
        other => panic!("size == marker max must be accepted, got {other:?}"),
    }
    let marker_over = dir.join("marker-over");
    fs::write(&marker_over, vec![b'M'; MAX_MARKER_BYTES + 1]).expect("over marker");
    match read_bounded_regular(&marker_over, MAX_MARKER_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("too large"), "{reason}");
            assert!(!reason.contains("MMMM"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("257-byte marker must be Invalid, got {other:?}"),
    }

    let huge = dir.join("huge-marker");
    fs::write(&huge, vec![b'Q'; 10 * 1024]).expect("huge");
    match read_bounded_regular(&huge, MAX_MARKER_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("too large"), "{reason}");
            assert!(!reason.contains("QQQQQQ"), "{reason}");
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("oversized input must be Invalid, got {other:?}"),
    }

    let non_utf8 = dir.join("non-utf8");
    fs::write(&non_utf8, [0xff, 0xfe, 0x00]).expect("non-utf8");
    match read_bounded_regular(&non_utf8, MAX_INTENT_BYTES) {
        BoundedRead::Invalid(reason) => {
            assert!(reason.contains("UTF-8"), "{reason}");
            assert!(!reason.contains('\u{fffd}'));
            assert_bounded_ascii(&reason, 200);
        }
        other => panic!("non-UTF-8 must be Invalid, got {other:?}"),
    }
    assert!(matches!(
        PolicyRead::from_path(&non_utf8),
        PolicyRead::Invalid(_)
    ));

    // Legal intent with whitespace/newline still parses as Value.
    let legal = dir.join("tier-legal");
    fs::write(&legal, "  performance \n").expect("legal intent");
    assert_eq!(
        PolicyRead::from_path(&legal),
        PolicyRead::Value("performance".into())
    );
    cleanup(&dir);
}

#[test]
fn f002_intent_classify_and_policy_read_errors_bounded() {
    let esc = "\u{1b}".repeat(60);
    let tier = classify_tier(PolicyRead::Value(esc.clone()));
    assert_eq!(tier.value, TierIntent::Fixed(Tier::Balanced));
    assert_eq!(tier.source, PolicySource::Invalid);
    let err = tier.error.expect("tier error");
    assert!(err.starts_with("intent file invalid"));
    assert_bounded_ascii(&err, 200);
    assert!(!err.contains('\u{1b}'));
    assert!(!err.contains(&"?".repeat(30)), "{err}");

    let mode = classify_mode(PolicyRead::Value("A".repeat(4096)), false);
    assert_eq!(mode.value, ControlMode::System);
    assert_eq!(mode.source, PolicySource::Invalid);
    let err = mode.error.expect("mode error");
    assert!(err.starts_with("mode file invalid"));
    assert_bounded_ascii(&err, 200);
    assert!(!err.contains(&"A".repeat(25)), "{err}");

    let raw_turbo = format!("{}\u{7f}{}", "q".repeat(3000), "\u{0}".repeat(30));
    let turbo = classify_turbo(PolicyRead::Value(raw_turbo), TurboMode::On);
    assert_eq!(turbo.value, TurboMode::Off);
    assert_eq!(turbo.source, PolicySource::Invalid);
    let err = turbo.error.expect("turbo error");
    assert!(err.starts_with("turbo file invalid"));
    assert_bounded_ascii(&err, 200);
    assert!(!err.contains(&"q".repeat(25)), "{err}");

    for (read, prefix, want_mode) in [
        (
            PolicyRead::Invalid("r".repeat(5000)),
            "mode file invalid",
            Some(ControlMode::System),
        ),
        (
            PolicyRead::Invalid("t".repeat(5000)),
            "intent file invalid",
            None,
        ),
    ] {
        if let Some(want) = want_mode {
            let r = classify_mode(read, false);
            assert_eq!(r.value, want);
            let e = r.error.expect("err");
            assert!(e.starts_with(prefix));
            assert_bounded_ascii(&e, 200);
            assert!(!e.contains(&"r".repeat(161)));
        } else {
            let r = classify_tier(read);
            assert_eq!(r.value, TierIntent::Fixed(Tier::Balanced));
            let e = r.error.expect("err");
            assert!(e.starts_with(prefix));
            assert_bounded_ascii(&e, 200);
            assert!(!e.contains(&"t".repeat(161)));
        }
    }

    let huge_message = invalid_value_message(
        "intent file invalid",
        &format!("{}\n{}", "x".repeat(5000), esc),
    );
    assert_bounded_ascii(&huge_message, 200);
    assert!(!huge_message.contains(&"x".repeat(25)));

    let warning = ManualFan::Invalid("w".repeat(5000))
        .warning()
        .expect("warning");
    assert!(warning.starts_with("manual-fan marker invalid"));
    assert_bounded_ascii(&warning, 200);
    assert!(!warning.contains(&"w".repeat(161)));

    // Valid marker truth table unchanged.
    let now = 100;
    assert_eq!(
        classify_manual_fan(None, Some("boot"), now),
        ManualFan::Inactive
    );
    assert_eq!(
        classify_manual_fan(
            Some("boottime=99\nboot_id=boot\nspeed=42\n"),
            Some("boot"),
            now
        ),
        ManualFan::Active(42)
    );
}

#[test]
fn f002_cli_policy_marker_symlink_fifo_oversize_non_utf8_bounded() {
    let (dir, paths, mut backend) = setup_entry("f002-cli-marker");
    let marker = PathBuf::from(&paths.manual_fan_file);
    let target = dir.join("marker-target");
    let active = "boottime=1\nboot_id=boot-test\nspeed=73\n";
    fs::write(&target, active).expect("target marker");
    symlink(&target, &marker).expect("marker symlink");
    let mut reload = || Ok::<(), String>(());

    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("policy json");
    let mf = get(get(&out, "data"), "manual_fan");
    assert_eq!(as_str(get(mf, "state")), "invalid");
    let warning = as_str(get(mf, "warning"));
    assert!(warning.starts_with("manual-fan marker invalid"));
    assert_bounded_ascii(warning, 200);
    assert!(!warning.contains("speed=73"));
    assert!(!r.stdout.contains("speed=73"));

    let r = execute(
        &args(&["fan-profile", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("fan-profile json");
    let mf = get(get(&out, "data"), "manual_fan");
    assert_eq!(as_str(get(mf, "state")), "invalid");
    assert_bounded_ascii(as_str(get(mf, "warning")), 200);

    // Symlink existence is reported without following; dry-run never removes.
    let r = execute(
        &args(&["pl", "--clear", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("pl dry json");
    assert!(as_bool(get(get(&out, "data"), "marker_present")));
    assert!(!as_bool(get(get(&out, "data"), "marker_cleared")));
    assert!(fs::symlink_metadata(&marker).is_ok());
    assert_eq!(fs::read_to_string(&target).unwrap(), active);

    // Real clear removes the symlink itself, never the target file.
    let r = execute(
        &args(&["pl", "--clear", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("pl clear json");
    assert!(as_bool(get(get(&out, "data"), "marker_present")));
    assert!(as_bool(get(get(&out, "data"), "marker_cleared")));
    assert!(fs::symlink_metadata(&marker).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), active);

    // Oversized marker contents are rejected without echoing payload.
    let mut big = active.to_string();
    big.push_str(&"#".repeat(MAX_MARKER_BYTES));
    fs::write(&marker, big).expect("big marker");
    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("policy big json");
    let mf = get(get(&out, "data"), "manual_fan");
    assert_eq!(as_str(get(mf, "state")), "invalid");
    let warning = as_str(get(mf, "warning"));
    assert!(warning.contains("too large"), "{warning}");
    assert_bounded_ascii(warning, 200);
    assert!(!r.stdout.contains("speed=73"));

    // Non-UTF-8 marker bytes are rejected with a bounded ASCII error.
    fs::write(&marker, [0xff, 0xfe, 0x00]).expect("non-utf8 marker");
    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("policy nonutf8 json");
    let mf = get(get(&out, "data"), "manual_fan");
    assert_eq!(as_str(get(mf, "state")), "invalid");
    let warning = as_str(get(mf, "warning"));
    assert!(warning.contains("UTF-8"), "{warning}");
    assert_bounded_ascii(warning, 200);

    // Missing marker remains inactive.
    fs::remove_file(&marker).expect("remove nonutf8");
    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("policy missing json");
    let mf = get(get(&out, "data"), "manual_fan");
    assert_eq!(as_str(get(mf, "state")), "inactive");

    // FIFO marker must return promptly as invalid, bounded, never active.
    make_fifo(&marker);
    let paths_moved = paths.clone();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let mut reload = || Ok::<(), String>(());
        let r = execute(
            &args(&["policy", "--json"]),
            &mut backend,
            &paths_moved,
            &mut reload,
        );
        let _ = tx.send(r);
    });
    let r = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("CLI policy must not block on FIFO marker");
    let _ = handle.join();
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    let out = Json::parse(&r.stdout).expect("policy fifo json");
    let mf = get(get(&out, "data"), "manual_fan");
    assert_eq!(as_str(get(mf, "state")), "invalid");
    let warning = as_str(get(mf, "warning"));
    assert!(warning.contains("not a regular file"), "{warning}");
    assert_bounded_ascii(warning, 200);
    cleanup(&dir);
}

#[test]
fn f002_cli_tier_symlink_fifo_oversize_non_utf8_fail_closed_bounded() {
    let (dir, paths, mut backend) = setup_entry("f002-cli-tier");
    let tier = PathBuf::from(&paths.tier_file);
    let target = dir.join("tier-target");
    fs::write(&target, "performance\n").expect("tier target");
    symlink(&target, &tier).expect("tier symlink");
    let mut reload = || Ok::<(), String>(());

    let r = execute(&args(&["tier"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);
    assert!(r.stdout.is_empty());
    let msg = r.stderr.trim();
    assert!(msg.starts_with("error: invalid tier intent"), "{msg}");
    assert_bounded_ascii(msg, 200);
    assert!(!msg.contains("performance"), "{msg}");

    fs::remove_file(&tier).expect("remove symlink");
    fs::write(&tier, vec![b'a'; MAX_INTENT_BYTES + 1]).expect("oversize tier");
    let r = execute(&args(&["tier"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("too large"), "{}", r.stderr);
    assert_bounded_ascii(r.stderr.trim(), 200);
    assert!(!r.stderr.contains("aaaa"));

    fs::remove_file(&tier).expect("remove oversize");
    fs::write(&tier, [0xff, 0xfe]).expect("non-utf8 tier");
    let r = execute(&args(&["tier"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("UTF-8"), "{}", r.stderr);
    assert_bounded_ascii(r.stderr.trim(), 200);

    // FIFO tier file must fail closed promptly without blocking.
    fs::remove_file(&tier).expect("remove nonutf8");
    make_fifo(&tier);
    let paths_moved = paths.clone();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let mut reload = || Ok::<(), String>(());
        let r = execute(&args(&["tier"]), &mut backend, &paths_moved, &mut reload);
        let _ = tx.send(r);
    });
    let r = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("CLI tier must not block on FIFO intent");
    let _ = handle.join();
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("not a regular file"), "{}", r.stderr);
    assert_bounded_ascii(r.stderr.trim(), 200);
    cleanup(&dir);
}

#[test]
fn f002_cli_doctor_and_precheck_intent_safety() {
    let (dir, paths, mut backend) = setup_entry("f002-cli-doctor");
    let mut reload = || Ok::<(), String>(());

    let r = execute(
        &args(&["doctor", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stdout);
    let out = Json::parse(&r.stdout).expect("doctor json");
    assert!(as_bool(get(get(&out, "data"), "healthy")));
    assert!(daemon_precheck(&mut backend, &paths).is_ok());

    let tier = PathBuf::from(&paths.tier_file);
    let target = dir.join("doctor-tier-target");
    fs::write(&target, "performance\n").expect("doctor target");
    symlink(&target, &tier).expect("doctor tier symlink");
    let r = execute(
        &args(&["doctor", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 1);
    let out = Json::parse(&r.stdout).expect("doctor symlink json");
    assert!(!as_bool(get(get(&out, "data"), "healthy")));
    assert!(!as_bool(get(get(get(&out, "data"), "checks"), "intent")));
    assert!(!r.stdout.contains("performance"));
    // Unit precheck keeps its module/hwmon-only pass semantics, but must not
    // block or echo symlink target content while evaluating intent health.
    match daemon_precheck(&mut backend, &paths) {
        Ok(msg) => {
            assert!(!msg.contains("performance"), "{msg}");
            assert!(msg.len() <= 200, "{msg}");
        }
        Err((code, msg)) => panic!("unit precheck should stay ok: code={code} msg={msg}"),
    }

    fs::remove_file(&tier).expect("remove symlink");
    fs::write(&tier, vec![b'z'; MAX_INTENT_BYTES + 1]).expect("doctor oversize");
    let r = execute(
        &args(&["doctor", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 1);
    let out = Json::parse(&r.stdout).expect("doctor oversize json");
    assert!(!as_bool(get(get(get(&out, "data"), "checks"), "intent")));

    fs::remove_file(&tier).expect("remove oversize");
    fs::write(&tier, [0xff, 0xfe, 0x00]).expect("doctor non-utf8");
    let r = execute(
        &args(&["doctor", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 1);
    let out = Json::parse(&r.stdout).expect("doctor nonutf8 json");
    assert!(!as_bool(get(get(get(&out, "data"), "checks"), "intent")));

    // Missing intent files remain healthy; FIFO intent fails promptly.
    fs::remove_file(&tier).expect("remove nonutf8");
    let r = execute(
        &args(&["doctor", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stdout);
    make_fifo(&tier);
    let paths_moved = paths.clone();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let mut reload = || Ok::<(), String>(());
        let doctor = execute(
            &args(&["doctor", "--json"]),
            &mut backend,
            &paths_moved,
            &mut reload,
        );
        let precheck = daemon_precheck(&mut backend, &paths_moved);
        let _ = tx.send((doctor, precheck));
    });
    let (doctor, result) = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("doctor/daemon_precheck must not block on FIFO intent");
    let _ = handle.join();
    assert_eq!(doctor.exit_code, 1);
    let out = Json::parse(&doctor.stdout).expect("doctor fifo json");
    assert!(!as_bool(get(get(get(&out, "data"), "checks"), "intent")));
    assert!(!doctor.stdout.contains("zzzz"));
    match result {
        Ok(msg) => {
            assert!(!msg.contains("zzzz"), "{msg}");
            assert!(msg.len() <= 200, "{msg}");
        }
        Err((code, msg)) => panic!("unit precheck should stay ok: code={code} msg={msg}"),
    }
    cleanup(&dir);
}

#[test]
fn f002_menu_read_view_safe_marker_and_intents_bounded() {
    let (dir, paths, mut backend) = setup_entry("f002-menu");
    let marker = PathBuf::from(&paths.manual_fan_file);
    let target = dir.join("menu-marker-target");
    let active = "boottime=4\nboot_id=boot-test\nspeed=61\n";
    fs::write(&marker, active).expect("legal marker");
    let view = read_view(&mut backend, &paths);
    assert_eq!(view.manual_fan, "active:61");

    // Symlink marker points at active content but must never be active.
    fs::remove_file(&marker).expect("remove legal");
    fs::write(&target, active).expect("target marker");
    symlink(&target, &marker).expect("marker symlink");
    let view = read_view(&mut backend, &paths);
    assert!(
        view.manual_fan.starts_with("invalid:"),
        "{}",
        view.manual_fan
    );
    assert_bounded_ascii(&view.manual_fan, 200);
    // Reject marker payload/state without matching short substrings such as
    // "61", which can occur in random temp-dir paths (pid/nanos).
    assert!(!view.manual_fan.contains("speed=61"));
    assert!(!view.manual_fan.contains("boot-test"));
    assert!(!view.manual_fan.contains("active:"));
    assert_eq!(fs::read_to_string(&target).unwrap(), active);

    // Symlink intent yields bounded policy errors with no payload echo.
    let tier = PathBuf::from(&paths.tier_file);
    let tier_target = dir.join("menu-tier-target");
    fs::write(&tier_target, "performance\n").expect("tier target");
    symlink(&tier_target, &tier).expect("tier symlink");
    let view = read_view(&mut backend, &paths);
    assert!(!view.policy_errors.is_empty());
    for err in &view.policy_errors {
        assert_bounded_ascii(err, 200);
        assert!(!err.contains("performance"), "{err}");
    }
    assert!(
        view.policy_errors
            .iter()
            .any(|e| e.starts_with("intent file invalid"))
    );

    fs::remove_file(&tier).expect("remove tier symlink");
    fs::remove_file(&marker).expect("remove marker symlink");
    let mut big = active.to_string();
    big.push_str(&"#".repeat(MAX_MARKER_BYTES));
    fs::write(&marker, big).expect("oversize marker");
    let view = read_view(&mut backend, &paths);
    assert!(
        view.manual_fan.starts_with("invalid:"),
        "{}",
        view.manual_fan
    );
    assert!(view.manual_fan.contains("too large"), "{}", view.manual_fan);
    assert_bounded_ascii(&view.manual_fan, 200);

    fs::write(&marker, [0xff, 0xfe, 0x00]).expect("non-utf8 marker");
    let view = read_view(&mut backend, &paths);
    assert!(
        view.manual_fan.starts_with("invalid:"),
        "{}",
        view.manual_fan
    );
    assert!(view.manual_fan.contains("UTF-8"), "{}", view.manual_fan);
    assert_bounded_ascii(&view.manual_fan, 200);

    fs::remove_file(&marker).expect("remove nonutf8");
    let view = read_view(&mut backend, &paths);
    assert_eq!(view.manual_fan, "inactive");

    // FIFO marker must not block read_view.
    make_fifo(&marker);
    let paths_moved = paths.clone();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let view = read_view(&mut backend, &paths_moved);
        let _ = tx.send(view.manual_fan);
    });
    let manual_fan = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("menu read_view must not block on FIFO marker");
    let _ = handle.join();
    assert!(manual_fan.starts_with("invalid:"), "{manual_fan}");
    assert_bounded_ascii(&manual_fan, 200);
    cleanup(&dir);
}

#[test]
fn f002_daemon_marker_symlink_fifo_oversize_non_utf8_not_active() {
    // Symlink marker to active content: invalid, not active, no 73% write.
    let (dir, paths, backend) = setup_entry("f002-daemon-marker-symlink");
    let marker = PathBuf::from(&paths.manual_fan_file);
    let target = dir.join("d-target");
    let active = "boottime=1\nboot_id=boot-test\nspeed=73\n";
    fs::write(&target, active).expect("target");
    symlink(&target, &marker).expect("marker symlink");
    let log = backend.log.clone();
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("daemon symlink start");
    d.tick_at(1).expect("daemon symlink tick");
    let st = state_json(&paths);
    assert_ne!(as_str(get(&st, "fan")), "manual:73");
    let err = as_str(get(&st, "last_error"));
    assert!(err.starts_with("manual-fan marker invalid"), "{err}");
    assert_bounded_ascii(err, 200);
    assert!(!err.contains("speed=73"));
    let writes = log.lock().expect("log").clone();
    assert!(
        !writes
            .iter()
            .any(|(p, v)| p.ends_with("/pwm1") && v == "73\n"),
        "symlink marker must not drive manual speed: {writes:?}"
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), active);
    cleanup(&dir);

    // Oversize and non-UTF-8 markers are invalid and bounded.
    for (case, bytes, needle) in [
        (
            "oversize",
            {
                let mut big = active.as_bytes().to_vec();
                big.extend(vec![b'#'; MAX_MARKER_BYTES]);
                big
            },
            "too large",
        ),
        ("nonutf8", vec![0xff, 0xfe, 0x00], "UTF-8"),
    ] {
        let (dir2, paths2, backend2) = setup_entry(&format!("f002-daemon-marker-{case}"));
        let marker2 = PathBuf::from(&paths2.manual_fan_file);
        fs::write(&marker2, bytes).expect("marker bytes");
        let log2 = backend2.log.clone();
        let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("daemon marker start");
        d2.tick_at(1).expect("daemon marker tick");
        let st2 = state_json(&paths2);
        assert_ne!(as_str(get(&st2, "fan")), "manual:73", "{case}");
        let err2 = as_str(get(&st2, "last_error"));
        assert!(
            err2.starts_with("manual-fan marker invalid"),
            "{case}: {err2}"
        );
        assert!(err2.contains(needle), "{case}: {err2}");
        assert_bounded_ascii(err2, 200);
        let writes2 = log2.lock().expect("log").clone();
        assert!(
            !writes2
                .iter()
                .any(|(p, v)| p.ends_with("/pwm1") && v == "73\n"),
            "{case} marker must not drive manual speed: {writes2:?}"
        );
        cleanup(&dir2);
    }

    // FIFO marker: daemon start+tick must finish within 2 s, marker invalid.
    let (dir3, paths3, backend3) = setup_entry("f002-daemon-marker-fifo");
    let marker3 = PathBuf::from(&paths3.manual_fan_file);
    make_fifo(&marker3);
    let log3 = backend3.log.clone();
    let paths3_moved = paths3.clone();
    let (tx, rx) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        let result = Daemon::start(backend3, paths3_moved, 0)
            .map_err(|e| e.to_string())
            .and_then(|mut d| d.tick_at(1).map(|_| d).map_err(|e| e.to_string()));
        let _ = tx.send(result);
    });
    let result = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("daemon must not block on FIFO marker");
    let _ = handle.join();
    if let Err(err) = result {
        panic!("daemon FIFO marker start failed: {err}");
    }
    let st3 = state_json(&paths3);
    assert_ne!(as_str(get(&st3, "fan")), "manual:73");
    let err3 = as_str(get(&st3, "last_error"));
    assert!(err3.starts_with("manual-fan marker invalid"), "{err3}");
    assert!(err3.contains("not a regular file"), "{err3}");
    assert_bounded_ascii(err3, 200);
    let writes3 = log3.lock().expect("log").clone();
    assert!(
        !writes3
            .iter()
            .any(|(p, v)| p.ends_with("/pwm1") && v == "73\n"),
        "FIFO marker must not drive manual speed: {writes3:?}"
    );
    cleanup(&dir3);
}

#[test]
fn f002_daemon_policy_symlinks_conservative_and_bounded() {
    let (dir, paths, backend) = setup_entry("f002-daemon-policy");
    let tier = PathBuf::from(&paths.tier_file);
    let tier_target = dir.join("tier-target");
    fs::write(&tier_target, "performance\n").expect("tier target");
    symlink(&tier_target, &tier).expect("tier symlink");
    let turbo = PathBuf::from(&paths.turbo_file);
    let turbo_target = dir.join("turbo-target");
    fs::write(&turbo_target, "on\n").expect("turbo target");
    symlink(&turbo_target, &turbo).expect("turbo symlink");
    let log = backend.log.clone();
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("daemon policy start");
    d.tick_at(1).expect("daemon policy tick");
    let st = state_json(&paths);
    assert_eq!(as_str(get(&st, "effective_tier")), "balanced");
    let errs = match get(&st, "policy_errors") {
        Json::Arr(items) => items.clone(),
        other => panic!("policy_errors not array: {other}"),
    };
    assert_eq!(errs.len(), 2);
    for err in &errs {
        let text = as_str(err);
        assert_bounded_ascii(text, 200);
        assert!(!text.contains("performance"));
        assert!(text.contains("symlink rejected"), "{text}");
    }
    assert!(
        errs.iter()
            .any(|e| as_str(e).starts_with("intent file invalid"))
    );
    assert!(
        errs.iter()
            .any(|e| as_str(e).starts_with("turbo file invalid"))
    );
    let writes = log.lock().expect("log").clone();
    assert!(
        !writes
            .iter()
            .any(|(p, v)| p == "/sys/devices/system/cpu/intel_pstate/no_turbo" && v == "0\n"),
        "invalid turbo must not allow turbo: {writes:?}"
    );
    assert_eq!(as_i64(get(&st, "no_turbo")), 1);
    cleanup(&dir);

    // Symlink mode -> "sv" must be invalid (conservative system) and hand back.
    let (dir2, paths2, backend2) = setup_entry("f002-daemon-mode");
    let mut d2 = Daemon::start(backend2, paths2.clone(), 0).expect("daemon mode start");
    assert_eq!(d2.phase().as_str(), "managed");
    let mode = PathBuf::from(&paths2.mode_file);
    let mode_target = dir2.join("mode-target");
    fs::write(&mode_target, "sv\n").expect("mode target");
    symlink(&mode_target, &mode).expect("mode symlink");
    d2.tick_at(1).expect("daemon mode tick");
    let st2 = state_json(&paths2);
    assert_eq!(as_str(get(&st2, "phase")), "firmware");
    assert_eq!(as_str(get(&st2, "ownership")), "firmware");
    let errs2 = match get(&st2, "policy_errors") {
        Json::Arr(items) => items.clone(),
        other => panic!("policy_errors not array: {other}"),
    };
    assert!(
        errs2
            .iter()
            .any(|e| as_str(e).starts_with("mode file invalid"))
    );
    for err in &errs2 {
        let text = as_str(err);
        assert_bounded_ascii(text, 200);
        assert!(!text.contains("sv\n"));
    }
    cleanup(&dir2);

    // Sanity: valid files still parse as File values on the daemon path.
    let (dir3, paths3, backend3) = setup_entry("f002-daemon-valid");
    fs::write(&paths3.tier_file, "balanced\n").expect("valid tier");
    fs::write(&paths3.mode_file, "sv\n").expect("valid mode");
    fs::write(&paths3.turbo_file, "auto\n").expect("valid turbo");
    let mut d3 = Daemon::start(backend3, paths3.clone(), 0).expect("daemon valid start");
    d3.tick_at(1).expect("daemon valid tick");
    let st3 = state_json(&paths3);
    assert_eq!(as_str(get(&st3, "phase")), "managed");
    cleanup(&dir3);
}
