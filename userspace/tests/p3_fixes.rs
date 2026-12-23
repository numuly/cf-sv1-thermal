mod common;
use common::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use sv::backend::{Backend, FsBackend};
use sv::cli::execute;
use sv::config::Config;
use sv::json::Json;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}
fn fresh(
    tag: &str,
) -> (
    PathBuf,
    sv::backend::Paths,
    MockBackend,
    std::rc::Rc<std::cell::RefCell<MockState>>,
) {
    let (dir, paths) = tmp_paths(tag);
    let (backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    (dir, paths, backend, state)
}

#[test]
fn fs_backend_atomic_write_intent_and_marker() {
    let (dir, paths) = tmp_paths("p3-atomic");
    let mut backend = FsBackend::new();
    for (path, value) in [
        (&paths.tier_file, "performance\n"),
        (&paths.manual_fan_file, "boottime=1\nboot_id=x\nspeed=42\n"),
    ] {
        Backend::write_atomic(&mut backend, path, value).expect("atomic write");
        assert_eq!(fs::read_to_string(path).expect("content"), value);
        let mode = fs::metadata(path).expect("meta").permissions().mode() & 0o7777;
        assert_eq!(mode, 0o664, "{path} mode {mode:o}");
    }
    let names: Vec<String> = fs::read_dir(&dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    assert!(
        names.iter().all(|n| !n.contains(".tmp.")),
        "temp residue: {names:?}"
    );
    assert_eq!(names.len(), 2, "{names:?}");
    cleanup(&dir);

    // Failure path: rename over a directory fails and the temp file is cleaned.
    let (dir, paths) = tmp_paths("p3-atomic-fail");
    fs::create_dir(&paths.mode_file).expect("dir target");
    let mut backend = FsBackend::new();
    let err = Backend::write_atomic(&mut backend, &paths.mode_file, "sv\n");
    assert!(err.is_err(), "expected failure: {err:?}");
    let leftovers: Vec<String> = fs::read_dir(&dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.contains(".tmp."))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temp residue after failure: {leftovers:?}"
    );
    cleanup(&dir);

    // MockBackend fallback still routes through write() and records writes.
    let (mut mock, state) = MockBackend::new();
    Backend::write_atomic(&mut mock, "/tmp/intent", "auto\n").expect("mock atomic");
    assert_eq!(
        state.borrow().files.get("/tmp/intent").map(String::as_str),
        Some("auto\n")
    );
    assert_eq!(state.borrow().writes.len(), 1);
}

#[test]
fn command_scoped_flags_rejected_when_misplaced() {
    let (dir, paths, mut backend, _state) = fresh("p3-flags");
    let mut reload = || Ok::<(), String>(());
    let invalid = [
        vec!["status", "--reset"],
        vec!["status", "--clear"],
        vec!["doctor", "--follow"],
        vec!["doctor", "--watch"],
        vec!["doctor", "--interval", "5"],
        vec!["pl", "--ec"],
        vec!["sensors", "--all"],
        vec!["overview", "--all"],
        vec!["probe", "--reset"],
        vec!["restore", "--reset"],
        vec!["fan", "--ec"],
        vec!["config", "--from", "/tmp/sv-from.conf"],
        vec!["config", "--to", "/tmp/sv-to.toml"],
        vec!["config", "--from=/tmp/sv-from.conf"],
        vec!["off", "--all"],
        vec!["tier", "auto", "--from", "/tmp/x"],
    ];
    for case in &invalid {
        let r = execute(&args(case), &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 2, "{case:?}: {}", r.stdout);
        assert!(r.stderr.starts_with("error: "), "{case:?}: {}", r.stderr);
        let mut json_case = case.clone();
        json_case.push("--json");
        let r = execute(&args(&json_case), &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 2, "{json_case:?}: {}", r.stdout);
        let out = Json::parse(&r.stdout).expect("json error envelope");
        assert!(!as_bool(get(&out, "ok")));
        assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_argument");
        assert!(as_str(get(get(&out, "error"), "message")).contains("not valid"));
    }

    // Valid scoped/global usages still work.
    let ok_cases: [&[&str]; 7] = [
        &["doctor", "--all", "--json"],
        &["doctor", "--all", "--dry-run", "--json"],
        &["status", "--dry-run", "--json"],
        &["pl", "--reset", "--dry-run", "--json"],
        &["pl", "--clear", "--dry-run", "--json"],
        &["probe", "--ec", "--json"],
        &[
            "config",
            "migrate",
            "--from",
            "/tmp/sv-nonexistent.conf",
            "--to",
            "/tmp/sv-nonexistent-target.toml",
            "--dry-run",
            "--json",
        ],
    ];
    for case in ok_cases {
        let r = execute(&args(case), &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 0, "{case:?}: {}", r.stdout);
    }
    let r = execute(&args(&["--version"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    let r = execute(
        &args(&["status", "--help"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("usage: sv status"));
    cleanup(&dir);
}
