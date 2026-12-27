mod common;
use common::*;
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use sv::backend::{FsBackend, Paths};
use sv::cli::execute;
use sv::config::Config;
use sv::json::Json;
use sv::model::{FanMode, PlMode, Tier, TierIntent, TurboMode};

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn ok_json(r: &sv::cli::CliResult) -> Json {
    assert_eq!(
        r.exit_code, 0,
        "exit stderr={} stdout={}",
        r.stderr, r.stdout
    );
    Json::parse(&r.stdout).expect("json")
}
fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}
fn install_fs_config(paths: &Paths, cfg: &Config) {
    fs::write(&paths.config, cfg.to_toml()).expect("write config");
}

#[test]
fn tier_mode_turbo_dual_write_aliases_dry_run_and_invalid_config() {
    let (dir, paths) = tmp_paths("p3-dual");
    let mut backend = FsBackend::new();
    install_fs_config(&paths, &Config::default());
    let count = Rc::new(Cell::new(0usize));
    let c = count.clone();
    let mut reload = move || -> Result<(), String> {
        c.set(c.get() + 1);
        Ok(())
    };

    let r = execute(
        &args(&["tier", "performance", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "tier");
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "action")), "tier");
    assert!(!as_bool(get(data, "dry_run")));
    assert!(as_bool(get(data, "intent_written")));
    assert!(as_bool(get(data, "config_updated")));
    assert_eq!(as_str(get(get(data, "config"), "tier")), "performance");
    assert_eq!(count.get(), 1);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").tier,
        TierIntent::Fixed(Tier::Performance)
    );
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier file"),
        "performance\n"
    );

    let r = execute(
        &args(&["intent", "balanced", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "tier");
    assert_eq!(
        as_str(get(get(get(&out, "data"), "config"), "tier")),
        "balanced"
    );
    assert_eq!(count.get(), 2);
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier file"),
        "balanced\n"
    );
    assert_eq!(
        Config::load(&paths.config).expect("cfg").tier,
        TierIntent::Fixed(Tier::Balanced)
    );

    // Dry-run writes neither config nor intent and does not reload.
    let cfg_before = fs::read_to_string(&paths.config).expect("cfg");
    let r = execute(
        &args(&["tier", "power-saver", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert!(!as_bool(get(data, "intent_written")));
    assert!(!as_bool(get(data, "config_updated")));
    assert_eq!(count.get(), 2);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), cfg_before);
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier file"),
        "balanced\n"
    );

    let r = execute(
        &args(&["firmware", "on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "firmware");
    assert_eq!(count.get(), 3);
    assert!(Config::load(&paths.config).expect("cfg").firmware_handback);
    assert_eq!(
        fs::read_to_string(&paths.mode_file).expect("mode file"),
        "system\n"
    );
    let r = execute(
        &args(&["mode", "off", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "firmware");
    assert_eq!(count.get(), 4);
    assert!(!Config::load(&paths.config).expect("cfg").firmware_handback);
    assert_eq!(
        fs::read_to_string(&paths.mode_file).expect("mode file"),
        "sv\n"
    );

    let r = execute(
        &args(&["turbo", "on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    assert_eq!(count.get(), 5);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").turbo,
        TurboMode::On
    );
    assert_eq!(
        fs::read_to_string(&paths.turbo_file).expect("turbo file"),
        "on\n"
    );
    let r = execute(
        &args(&["turbo", "off", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(!as_bool(get(get(&out, "data"), "intent_written")));
    assert_eq!(count.get(), 5);
    assert_eq!(
        fs::read_to_string(&paths.turbo_file).expect("turbo file"),
        "on\n"
    );

    // Invalid existing config still exits 2 before any intent write.
    fs::write(&paths.config, "[pl]\nmode = \"manual\"\nwatts = 0\n").expect("bad cfg");
    let bad_before = fs::read_to_string(&paths.config).expect("bad");
    let r = execute(
        &args(&["tier", "balanced", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let out = Json::parse(&r.stdout).expect("bad cfg json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_config");
    assert_eq!(count.get(), 5);
    assert_eq!(fs::read_to_string(&paths.config).expect("bad"), bad_before);
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier file"),
        "balanced\n"
    );
    cleanup(&dir);
}

#[test]
fn tier_config_write_failure_falls_back_to_intent_success() {
    let (dir, paths) = tmp_paths("p3-fallback");
    // Config path is a real directory so Config::write_atomic fails, while the
    // mock backend still serves a valid config and records intent writes.
    fs::create_dir(&paths.config).expect("dir at config path");
    let (mut backend, state) = MockBackend::new();
    let cfg = Config::default();
    state
        .borrow_mut()
        .files
        .insert(paths.config.clone(), cfg.to_toml());
    let count = Rc::new(Cell::new(0usize));
    let c = count.clone();
    let mut reload = move || -> Result<(), String> {
        c.set(c.get() + 1);
        Ok(())
    };
    let r = execute(
        &args(&["tier", "balanced", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "intent_written")));
    assert!(!as_bool(get(data, "config_updated")));
    assert_eq!(as_str(get(get(data, "config"), "tier")), "balanced");
    assert_eq!(count.get(), 0);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.tier_file)
            .cloned()
            .as_deref(),
        Some("balanced\n")
    );
    assert!(paths.config.ends_with("config.toml"));
    cleanup(&dir);
}

#[test]
fn preset_and_restore_dry_run_and_reload() {
    let (dir, paths) = tmp_paths("p3-preset");
    let mut backend = FsBackend::new();
    let base = Config {
        firmware_handback: true,
        vendor_perf: true,
        pl: PlMode::Auto,
        ..Config::default()
    };
    install_fs_config(&paths, &base);
    let count = Rc::new(Cell::new(0usize));
    let c = count.clone();
    let mut reload = move || -> Result<(), String> {
        c.set(c.get() + 1);
        Ok(())
    };

    let r = execute(
        &args(&["preset", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(matches!(get(data, "presets"), Json::Arr(v) if v.len() == 3));
    assert_eq!(as_str(get(get(data, "current"), "tier")), "auto");
    let r = execute(&args(&["preset"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("quiet"));
    assert!(r.stdout.contains("max"));

    let r = execute(
        &args(&["preset", "quiet", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "preset")), "quiet");
    let cfg = Config::load(&paths.config).expect("cfg");
    assert_eq!(cfg.tier, TierIntent::Fixed(Tier::Balanced));
    assert_eq!(cfg.fan, FanMode::Quiet);
    assert!(cfg.firmware_handback);
    assert!(cfg.vendor_perf);
    assert_eq!(cfg.pl, PlMode::Auto);
    assert_eq!(count.get(), 1);
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier intent"),
        "balanced\n"
    );
    assert!(!PathBuf::from(&paths.manual_fan_file).exists());

    let before = fs::read_to_string(&paths.config).expect("cfg");
    let r = execute(
        &args(&["preset", "max", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(as_bool(get(get(&out, "data"), "dry_run")));
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "config"), "tier")), "performance");
    assert_eq!(count.get(), 1);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier intent unchanged"),
        "balanced\n"
    );
    let r = execute(
        &args(&["preset", "loud"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);

    // Restore dry-run zero writes and no reload.
    fs::write(&paths.manual_fan_file, "boottime=1\nboot_id=x\nspeed=10\n").expect("marker");
    let r = execute(
        &args(&["restore", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert!(matches!(get(data, "steps"), Json::Arr(v) if !v.is_empty()));
    assert_eq!(count.get(), 1);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    assert!(!paths.tier_file.is_empty());
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier unchanged by dry-run"),
        "balanced\n"
    );
    assert!(PathBuf::from(&paths.manual_fan_file).exists());

    let r = execute(
        &args(&["restore", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(!as_bool(get(data, "dry_run")));
    assert_eq!(as_str(get(data, "action")), "restore");
    assert_eq!(count.get(), 2);
    let cfg = Config::load(&paths.config).expect("cfg");
    assert!(cfg.firmware_handback);
    assert_eq!(cfg.tier, TierIntent::Auto);
    assert_eq!(cfg.fan, FanMode::Pi);
    assert_eq!(cfg.pl, PlMode::Auto);
    assert_eq!(cfg.turbo, TurboMode::Auto);
    assert_eq!(
        fs::read_to_string(&paths.tier_file).expect("tier"),
        "auto\n"
    );
    assert_eq!(
        fs::read_to_string(&paths.mode_file).expect("mode"),
        "system\n"
    );
    assert_eq!(
        fs::read_to_string(&paths.turbo_file).expect("turbo"),
        "auto\n"
    );
    assert!(!PathBuf::from(&paths.manual_fan_file).exists());
    let r = execute(
        &args(&["restore", "extra"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    cleanup(&dir);
}

#[test]
fn firmware_mode_config_write_failure_is_error_and_leaves_intent() {
    let (dir, paths) = tmp_paths("p3-fw-fail");
    let (mut backend, state) = MockBackend::new();
    install_config(&state, &paths, &Config::default());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    // Make real config path unwritable so Config::write_atomic fails (config-first strict path).
    fs::remove_file(&paths.config).ok();
    fs::create_dir(&paths.config).expect("config dir blocks atomic write");
    let count = Rc::new(Cell::new(0usize));
    let c = count.clone();
    let mut reload = move || -> Result<(), String> {
        c.set(c.get() + 1);
        Ok(())
    };

    let r = execute(
        &args(&["firmware", "on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 3, "stderr={} stdout={}", r.stderr, r.stdout);
    let out = Json::parse(&r.stdout).expect("json");
    let err = get(&out, "error");
    assert_eq!(as_str(get(err, "code")), "io_error");
    assert!(
        as_str(get(err, "message")).contains("root"),
        "stderr={} stdout={}",
        r.stderr,
        r.stdout
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.mode_file)
            .map(String::as_str),
        Some("sv\n")
    );
    assert_eq!(count.get(), 0);

    let r = execute(
        &args(&["mode", "system", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 3, "stderr={} stdout={}", r.stderr, r.stdout);
    let out = Json::parse(&r.stdout).expect("json");
    let err = get(&out, "error");
    assert_eq!(as_str(get(err, "code")), "io_error");
    assert!(
        as_str(get(err, "message")).contains("root"),
        "stderr={} stdout={}",
        r.stderr,
        r.stdout
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.mode_file)
            .map(String::as_str),
        Some("sv\n")
    );
    assert_eq!(count.get(), 0);
    cleanup(&dir);
}

#[test]
fn config_write_failure_preserves_manual_fan_marker() {
    let (dir, paths) = tmp_paths("p3-marker-order");
    let (mut backend, state) = mock_base();
    let cfg = Config::default();
    install_config(&state, &paths, &cfg);
    let cfg_text = cfg.to_toml();
    state.borrow_mut().files.insert(
        paths.manual_fan_file.clone(),
        "boottime=1\nboot_id=x\nspeed=42\n".into(),
    );
    // Real config write uses atomic_write_file; a directory blocks rename.
    fs::remove_file(&paths.config).expect("remove file");
    fs::create_dir(&paths.config).expect("dir blocks config write");
    let count = Rc::new(Cell::new(0usize));
    let c = count.clone();
    let mut reload = move || -> Result<(), String> {
        c.set(c.get() + 1);
        Ok(())
    };

    for cmd in [
        vec!["fan-profile", "quiet", "--json"],
        vec!["pl", "--reset", "--json"],
        vec!["pl", "--clear", "--json"],
    ] {
        let r = execute(&args(&cmd), &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 3, "{cmd:?}: {}", r.stderr);
        assert!(
            state.borrow().files.contains_key(&paths.manual_fan_file),
            "{cmd:?}: marker must survive failed config write"
        );
        assert_eq!(
            state.borrow().files.get(&paths.config).map(String::as_str),
            Some(cfg_text.as_str())
        );
    }
    assert_eq!(count.get(), 0);
    cleanup(&dir);
}
