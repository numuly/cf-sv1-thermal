mod common;
use common::*;
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use sv::backend::Paths;
use sv::cli::{COMMANDS, execute};
use sv::completions::SHELL_NAMES;
use sv::config::Config;
use sv::intent::{LEVER_CHECK_NAME, ManualFan, classify_manual_fan};
use sv::json::Json;
use sv::model::{FanMode, PlMode};
use sv::sysfs::HWMON_ROOT;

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
fn counting_reload(
    state: Rc<RefCell<MockState>>,
    paths: Paths,
) -> (Rc<Cell<usize>>, impl FnMut() -> Result<(), String>) {
    let count = Rc::new(Cell::new(0));
    let c = count.clone();
    let reload = move || -> Result<(), String> {
        c.set(c.get() + 1);
        let text = fs::read_to_string(&paths.config).map_err(|e| e.to_string())?;
        state.borrow_mut().files.insert(paths.config.clone(), text);
        Ok(())
    };
    (count, reload)
}

#[test]
fn help_version_completions_and_unknown_suggestions() {
    let (dir, paths) = tmp_paths("p3-help");
    let (mut backend, _state) = mock_base();
    let mut reload = || Ok::<(), String>(());
    let r = execute(&args(&["help"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    for spec in COMMANDS {
        assert!(
            r.stdout.contains(spec.name),
            "help missing command {}",
            spec.name
        );
    }
    assert!(r.stdout.contains("overview"));
    assert!(r.stdout.contains("fan-speed"));
    assert!(r.stdout.contains("--kv"));
    let r = execute(&args(&["--help"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("usage: sv"));
    let r = execute(&args(&["-h"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    let r = execute(&args(&["help", "pl"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("sv pl"));
    let r = execute(&args(&["pl", "--help"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("sv pl"));
    let r = execute(&args(&["intent", "-h"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("sv tier"));
    for flag in ["--version", "-V"] {
        let r = execute(&args(&[flag]), &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 0);
        assert_eq!(r.stdout, "sv 2.2.1\n");
    }
    let r = execute(&args(&["help", "bogus"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("unknown command"));

    let r = execute(
        &args(&["statsu", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let out = Json::parse(&r.stdout).expect("unknown json");
    assert!(!as_bool(get(&out, "ok")));
    let err = get(&out, "error");
    assert_eq!(as_str(get(err, "code")), "invalid_argument");
    assert!(as_str(get(err, "message")).contains("did you mean 'status'"));

    let r = execute(
        &args(&["status", "--bogus", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let out = Json::parse(&r.stdout).expect("flag json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_argument");

    let r = execute(
        &args(&["status", "--json", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let out = Json::parse(&r.stdout).expect("conflict json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_argument");
    assert!(as_str(get(get(&out, "error"), "message")).contains("--json"));
    let r = execute(
        &args(&["status", "--kv", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);

    let names = SHELL_NAMES;
    for shell in names {
        let r = execute(
            &args(&["completions", shell]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 0, "shell {shell}: {}", r.stderr);
        for spec in COMMANDS {
            assert!(
                r.stdout.contains(spec.name),
                "completion {shell} missing {}",
                spec.name
            );
            for alias in spec.aliases {
                assert!(
                    r.stdout.contains(alias),
                    "completion {shell} missing alias {alias}"
                );
            }
        }
        let rj = execute(
            &args(&["completions", shell, "--json"]),
            &mut backend,
            &paths,
            &mut reload,
        );
        let out = ok_json(&rj);
        assert_eq!(as_str(get(get(&out, "data"), "shell")), shell);
    }
    let r = execute(
        &args(&["completions", "tcsh"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert!(r.stderr.contains("unknown shell"));
    let r = execute(&args(&["completions"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);
    let _ = SHELL_NAMES;
    cleanup(&dir);
}

#[test]
fn status_sensors_overview_policy_config_read_and_kv() {
    let (dir, paths) = tmp_paths("p3-read");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let mut reload = || Ok::<(), String>(());

    let r = execute(
        &args(&["status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "status");
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "config"), "tier")), "auto");
    assert_eq!(as_i64(get(get(data, "telemetry"), "observed_pl1_w")), 0);
    assert!(!as_bool(get(
        get(data, "telemetry"),
        "observed_vendor_perf"
    )));
    assert!(matches!(get(data, "state"), Json::Null));
    let r = execute(
        &args(&["status", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("config.tier=auto"));
    assert!(r.stdout.contains("telemetry.ownership=firmware"));
    assert!(r.stdout.contains("telemetry.observed_pl1_w=0"));
    assert!(r.stdout.contains("state=null"));
    let r = execute(&args(&["status"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("=== sv"));

    let r = execute(
        &args(&["sensors", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "sensors");
    let data = get(&out, "data");
    assert!(!as_bool(get(data, "degraded")));
    assert_eq!(as_i64(get(data, "observed_pl1_w")), 0);
    assert_eq!(as_i64(get(data, "observed_pl2_w")), 0);
    assert!(!as_bool(get(data, "observed_vendor_perf")));
    assert!(!as_bool(get(data, "ppd_maybe")));
    assert_eq!(as_i64(get(data, "no_turbo")), 1);
    assert!(!get(data, "rapl_energy_uj").to_string().is_empty());
    let r = execute(
        &args(&["sensors", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("skin_c=41"));
    assert!(r.stdout.contains("degraded=false"));
    assert!(r.stdout.contains("observed_vendor_perf=false"));
    assert!(r.stdout.contains("no_turbo=1"));
    let r = execute(&args(&["sensors"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("  Skin        "));

    // Missing hwmon degrades with exit 3 while still returning data.
    let saved_dirs = state.borrow().dirs.get(HWMON_ROOT).cloned();
    state
        .borrow_mut()
        .dirs
        .insert(HWMON_ROOT.into(), Vec::new());
    let r = execute(
        &args(&["sensors", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 3);
    let out = Json::parse(&r.stdout).expect("degraded json");
    assert!(as_bool(get(&out, "ok")));
    let data = get(&out, "data");
    assert!(as_bool(get(data, "degraded")));
    assert!(matches!(get(data, "hwmon"), Json::Null));
    if let Some(dirs) = saved_dirs {
        state.borrow_mut().dirs.insert(HWMON_ROOT.into(), dirs);
    }

    let r = execute(
        &args(&["overview", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "overview");
    let data = get(&out, "data");
    let line = as_str(get(data, "line"));
    assert!(line.contains("control=sv"), "{line}");
    assert!(line.contains("tier=auto"), "{line}");
    assert!(line.contains("effective=balanced"), "{line}");
    let details = get(data, "details");
    assert!(!as_bool(get(get(details, "config"), "firmware_handback")));
    assert_eq!(
        as_str(get(get(details, "policy"), "desired_lever")),
        "balance_performance"
    );
    assert_eq!(
        as_str(get(get(details, "telemetry"), "ownership")),
        "firmware"
    );
    assert!(matches!(get(details, "state"), Json::Null));
    let r = execute(
        &args(&["overview", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("line=control=sv"));
    assert!(r.stdout.contains("details.config.tier=auto"));
    assert!(
        r.stdout
            .contains("details.policy.desired_lever=balance_performance")
    );
    let r = execute(&args(&["overview"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("details:"));
    assert!(r.stdout.contains("manual_fan="));

    for bad in [
        args(&["overview", "--follow", "--json"]),
        args(&["overview", "--follow", "--kv"]),
        args(&["overview", "--watch", "--json"]),
        args(&["overview", "--follow", "--interval", "0"]),
        args(&["overview", "--follow", "--interval", "3601"]),
        args(&["overview", "--follow", "--interval", "abc"]),
    ] {
        let r = execute(&bad, &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 2, "{bad:?}: {}", r.stdout);
    }

    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "control")), "sv");
    assert_eq!(as_str(get(data, "control_source")), "missing");
    assert_eq!(as_str(get(data, "tier")), "auto");
    assert_eq!(as_str(get(data, "tier_source")), "missing");
    assert_eq!(as_str(get(data, "turbo")), "auto");
    assert_eq!(as_str(get(data, "effective_tier")), "balanced");
    assert!(as_bool(get(data, "on_ac")));
    assert_eq!(as_str(get(data, "desired_lever")), "balance_performance");
    assert_eq!(as_i64(get(data, "desired_no_turbo")), 0);
    assert_eq!(as_str(get(get(data, "manual_fan"), "state")), "inactive");
    assert!(matches!(get(data, "ppd_maybe"), Json::Bool(false)));
    assert_eq!(as_i64(get(data, "no_turbo")), 1);
    assert_eq!(as_str(get(get(data, "sources"), "mode")), "missing");
    assert!(matches!(get(data, "errors"), Json::Arr(v) if v.is_empty()));
    let r = execute(
        &args(&["policy", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("control=sv"));
    assert!(r.stdout.contains("desired_lever=balance_performance"));
    assert!(r.stdout.contains("manual_fan.state=inactive"));
    let r = execute(&args(&["policy"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("control=sv"));

    // Invalid intent files stay exit 0 with conservative values and errors.
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "garbage\n".into());
    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    let out = Json::parse(&r.stdout).expect("bad intent policy");
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "tier")), "balanced");
    assert_eq!(as_str(get(data, "tier_source")), "invalid");
    assert!(matches!(get(data, "errors"), Json::Arr(v) if !v.is_empty()));
    state.borrow_mut().files.remove(&paths.tier_file);
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "weird\n".into());
    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    let data_holder = Json::parse(&r.stdout).expect("bad mode policy");
    let data = get(&data_holder, "data");
    assert_eq!(as_str(get(data, "control")), "system");
    assert_eq!(as_str(get(data, "control_source")), "invalid");
    state.borrow_mut().files.remove(&paths.mode_file);

    // Active manual marker with /proc uptime + boot_id on the backend.
    state
        .borrow_mut()
        .files
        .insert("/proc/uptime".into(), "100.7 0.0\n".into());
    state
        .borrow_mut()
        .files
        .insert("/proc/sys/kernel/random/boot_id".into(), "boot-A\n".into());
    state.borrow_mut().files.insert(
        paths.manual_fan_file.clone(),
        "boottime=100\nboot_id=boot-A\nspeed=42\n".into(),
    );
    let r = execute(
        &args(&["policy", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "manual_fan"), "state")), "active");
    assert_eq!(as_i64(get(get(data, "manual_fan"), "speed")), 42);
    state.borrow_mut().files.remove(&paths.manual_fan_file);

    let r = execute(
        &args(&["config", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "config"), "tier")), "auto");
    assert_eq!(as_str(get(data, "path")), paths.config.as_str());
    assert!(as_str(get(data, "toml")).contains("[sv]"));
    let r = execute(
        &args(&["config", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("config.tier=auto"));
    assert!(r.stdout.contains("config.fan.mode=pi"));
    let r = execute(&args(&["config"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("[sv]"));
    let r = execute(
        &args(&["config", "bogus"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let _ = LEVER_CHECK_NAME;
    cleanup(&dir);
}

#[test]
fn pl_read_reset_clear_dual_arg_dry_run_and_kv() {
    let (dir, paths) = tmp_paths("p3-pl");
    let (mut backend, state) = mock_base();
    let cfg = Config {
        vendor_perf: false,
        ..Config::default()
    };
    install_config(&state, &paths, &cfg);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());

    let r = execute(&args(&["pl", "--json"]), &mut backend, &paths, &mut reload);
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(get(data, "config"), "pl"), "mode")), "auto");
    let eff = get(data, "effective");
    assert_eq!(as_i64(get(eff, "watts")), 17);
    assert_eq!(as_i64(get(eff, "pl1_w")), 17);
    assert_eq!(as_i64(get(eff, "pl2_w")), 17);
    let obs = get(data, "observed");
    assert_eq!(as_i64(get(obs, "pl1_w")), 0);
    assert_eq!(as_i64(get(obs, "power1_cap_uw")), 0);
    // Additive top-level legacy read fields (observed 0/0 vendor off -> none).
    assert_eq!(as_str(get(&out, "mode")), "none");
    assert!(matches!(get(&out, "pl1"), Json::Null));
    assert!(matches!(get(&out, "pl2"), Json::Null));
    assert!(as_bool(get(&out, "known")));
    let r = execute(&args(&["pl", "--kv"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("effective.watts=17"));
    assert!(r.stdout.contains("effective.pl1_w=17"));
    assert!(r.stdout.contains("observed.pl1_w=0"));
    let r = execute(&args(&["pl"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("config: mode=auto"));
    assert_eq!(reloads.get(), 0);

    // Pair N M: equal values normalize to symmetric Manual(w) (watts in TOML).
    let r = execute(
        &args(&["pl", "12", "12", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(
        as_str(get(get(get(get(&out, "data"), "config"), "pl"), "mode")),
        "manual"
    );
    assert!(!as_bool(get(get(&out, "data"), "vendor_perf_disabled")));
    assert_eq!(reloads.get(), 1);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").pl,
        PlMode::Manual(12)
    );
    assert!(
        fs::read_to_string(&paths.config)
            .expect("read")
            .contains("watts = 12")
    );

    // Asymmetric pair 12 15 writes pl1/pl2 (no watts) and reads back.
    let r = execute(
        &args(&["pl", "12", "15", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "pl1")), 12);
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "pl2")), 15);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").pl,
        PlMode::ManualPair { pl1: 12, pl2: 15 }
    );
    assert!(
        fs::read_to_string(&paths.config)
            .expect("read")
            .contains("pl1 = 12")
    );
    assert_eq!(reloads.get(), 2);
    let r = execute(&args(&["pl", "--json"]), &mut backend, &paths, &mut reload);
    let out = ok_json(&r);
    let data = get(&out, "data");
    let eff = get(data, "effective");
    assert_eq!(as_i64(get(eff, "pl1_w")), 12);
    assert_eq!(as_i64(get(eff, "pl2_w")), 15);
    assert_eq!(as_i64(get(eff, "watts")), 15);
    assert_eq!(
        as_str(get(get(get(data, "config"), "pl"), "mode")),
        "manual"
    );
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "pl1")), 12);
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "pl2")), 15);
    // Observed positive pair maps to legacy envelope alias.
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "12\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl2_w"), "15\n".into());
    let r = execute(&args(&["pl", "--json"]), &mut backend, &paths, &mut reload);
    let out = ok_json(&r);
    assert_eq!(as_i64(get(&out, "pl1")), 12);
    assert_eq!(as_i64(get(&out, "pl2")), 15);
    assert_eq!(as_str(get(&out, "mode")), "envelope");
    assert!(as_bool(get(&out, "known")));

    let before = fs::read_to_string(&paths.config).expect("read");
    for bad in [
        args(&["pl", "2"]),
        args(&["pl", "21"]),
        args(&["pl", "0"]),
        args(&["pl", "255"]),
        args(&["pl", "2", "2"]),
        args(&["pl", "21", "21"]),
        args(&["pl", "12", "2"]),
        args(&["pl", "12", "21"]),
        args(&["pl", "12", "255"]),
        args(&["pl", "12", "x"]),
        args(&["pl", "auto", "auto"]),
        args(&["pl", "auto", "12"]),
        args(&["pl", "12", "15", "16"]),
        args(&["pl", "--reset", "9"]),
        args(&["pl", "--clear", "9"]),
        args(&["pl", "--reset", "--clear"]),
    ] {
        let r = execute(&bad, &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 2, "{bad:?} stderr={}", r.stderr);
        assert_eq!(reloads.get(), 2, "{bad:?}");
        assert_eq!(fs::read_to_string(&paths.config).expect("read"), before);
    }

    // Dry-run symmetric/asymmetric writes nothing and does not reload.
    let r = execute(
        &args(&["pl", "9", "9", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "watts")), 9);
    assert_eq!(reloads.get(), 2);
    assert_eq!(fs::read_to_string(&paths.config).expect("read"), before);
    let r = execute(
        &args(&["pl", "9", "11", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "pl1")), 9);
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "pl2")), 11);
    assert_eq!(reloads.get(), 2);

    // --reset writes mode=auto preserving vendor_perf and clears the marker.
    let r = execute(
        &args(&["pl", "--reset", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(
        as_str(get(get(get(get(&out, "data"), "config"), "pl"), "mode")),
        "auto"
    );
    assert_eq!(as_str(get(get(&out, "data"), "mode")), "reset");
    assert_eq!(as_str(get(get(&out, "data"), "pl_mode")), "auto");
    assert_eq!(reloads.get(), 3);
    assert_eq!(Config::load(&paths.config).expect("cfg").pl, PlMode::Auto);

    // --clear disables vendor_perf as well and clears marker; start manual again.
    let r = execute(
        &args(&["pl", "8", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    assert_eq!(reloads.get(), 4);
    fs::write(&paths.manual_fan_file, "marker").expect("marker");
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), "marker".into());
    let before = fs::read_to_string(&paths.config).expect("read");
    let r = execute(
        &args(&["pl", "--clear", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert!(as_bool(get(data, "marker_present")));
    assert!(!as_bool(get(data, "marker_cleared")));
    assert!(fs::write(&paths.manual_fan_file, "marker").is_ok());
    assert!(PathBuf::from(&paths.manual_fan_file).exists());
    assert_eq!(reloads.get(), 4);
    assert_eq!(fs::read_to_string(&paths.config).expect("read"), before);
    let r = execute(
        &args(&["pl", "--clear", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "mode")), "clear");
    assert!(as_bool(get(data, "marker_cleared")));
    assert_eq!(reloads.get(), 5);
    let cfg = Config::load(&paths.config).expect("cfg");
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(!cfg.vendor_perf);
    cleanup(&dir);
}

#[test]
fn fan_profile_and_fan_speed_marker_roundtrip() {
    let (dir, paths) = tmp_paths("p3-fan");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    state
        .borrow_mut()
        .files
        .insert("/proc/uptime".into(), "123.9 0.0\n".into());
    state
        .borrow_mut()
        .files
        .insert("/proc/sys/kernel/random/boot_id".into(), "boot-1\n".into());

    let r = execute(
        &args(&["fan-profile", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "profile")), "pi");
    assert_eq!(as_str(get(data, "observed_curve")), "cool");
    assert_eq!(as_str(get(get(data, "manual_fan"), "state")), "inactive");
    let r = execute(&args(&["fan-profile"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with(&format!(
            "=== sv fan-profile · {}\n",
            env!("CARGO_PKG_VERSION")
        )),
        "{}",
        r.stdout
    );
    let r = execute(
        &args(&["fan-profile", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("profile=pi"));
    assert!(r.stdout.contains("manual_fan.state=inactive"));
    let r = execute(
        &args(&["fan-profile", "list", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let profiles = match get(get(&out, "data"), "profiles") {
        Json::Arr(v) => v,
        other => panic!("profiles not array: {other}"),
    };
    assert_eq!(profiles.len(), 2);
    let r = execute(
        &args(&["fan-profile", "list"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("cool"));
    assert!(r.stdout.contains("quiet"));

    let r = execute(
        &args(&["fan-speed", "55", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_i64(get(data, "speed")), 55);
    let marker = state
        .borrow()
        .files
        .get(&paths.manual_fan_file)
        .cloned()
        .expect("marker written");
    assert_eq!(marker, "boottime=123\nboot_id=boot-1\nspeed=55\n");
    assert_eq!(
        classify_manual_fan(Some(&marker), Some("boot-1"), 123),
        ManualFan::Active(55)
    );
    assert_eq!(reloads.get(), 0);

    // Marker read through fan-profile shows active speed.
    let r = execute(
        &args(&["fan-profile", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(
        as_str(get(get(get(&out, "data"), "manual_fan"), "state")),
        "active"
    );
    assert_eq!(
        as_i64(get(get(get(&out, "data"), "manual_fan"), "speed")),
        55
    );

    // Dry-run leaves marker untouched and writes nothing.
    let r = execute(
        &args(&["fan-speed", "33", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(as_bool(get(get(&out, "data"), "dry_run")));
    assert_eq!(
        state.borrow().files.get(&paths.manual_fan_file).cloned(),
        Some("boottime=123\nboot_id=boot-1\nspeed=55\n".to_string())
    );
    for bad in ["101", "abc", "-1", ""] {
        let r = execute(
            &args(&["fan-speed", bad, "--json"]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 2, "speed {bad}");
    }
    let r = execute(&args(&["fan-speed"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);

    let r = execute(
        &args(&["fan-speed", "0", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(get(&out, "data"), "marker")), "removed");
    assert!(!state.borrow().files.contains_key(&paths.manual_fan_file));
    assert!(state.borrow().removed.contains(&paths.manual_fan_file));
    assert_eq!(reloads.get(), 0);
    let r = execute(
        &args(&["fan-speed", "0", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(get(&out, "data"), "marker")), "would_remove");

    // fan-profile quiet clears marker and writes config + reload.
    state.borrow_mut().files.insert(
        paths.manual_fan_file.clone(),
        "boottime=123\nboot_id=boot-1\nspeed=55\n".into(),
    );
    let r = execute(
        &args(&["fan-profile", "quiet", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(
        as_str(get(get(get(data, "config"), "fan"), "mode")),
        "quiet"
    );
    assert!(as_bool(get(data, "marker_cleared")));
    assert!(!state.borrow().files.contains_key(&paths.manual_fan_file));
    assert_eq!(reloads.get(), 1);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").fan,
        FanMode::Quiet
    );

    // dry-run cool: zero write, no marker removal, no reload.
    state.borrow_mut().files.insert(
        paths.manual_fan_file.clone(),
        "boottime=123\nboot_id=boot-1\nspeed=55\n".into(),
    );
    let before = fs::read_to_string(&paths.config).expect("read");
    let r = execute(
        &args(&["fan-profile", "cool", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(as_bool(get(get(&out, "data"), "dry_run")));
    assert!(!as_bool(get(get(&out, "data"), "marker_cleared")));
    assert_eq!(reloads.get(), 1);
    assert_eq!(fs::read_to_string(&paths.config).expect("read"), before);
    assert!(state.borrow().files.contains_key(&paths.manual_fan_file));
    let r = execute(
        &args(&["fan-profile", "loud"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);

    // Missing uptime => IO exit 3 (no marker write).
    state.borrow_mut().files.remove("/proc/uptime");
    let r = execute(
        &args(&["fan-speed", "20", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 3);
    let out = Json::parse(&r.stdout).expect("io json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "io_error");
    cleanup(&dir);
}

#[test]
fn config_migrate_temp_paths_dry_run_and_conflicts() {
    let (dir, paths) = tmp_paths("p3-migrate");
    let (mut backend, _state) = mock_base();
    let mut reload = || Ok::<(), String>(());
    let old = dir.join("sv.conf");
    let new = dir.join("sv").join("config.toml");
    fs::create_dir_all(new.parent().expect("parent")).expect("dir");
    let ini = "[governor]\nfan_continuous = true\npl_watts = 12\nskin_trust = false\n";
    fs::write(&old, ini).expect("old");
    let from = old.to_string_lossy().into_owned();
    let to = new.to_string_lossy().into_owned();

    let r = execute(
        &args(&[
            "config",
            "migrate",
            "--from",
            &from,
            "--to",
            &to,
            "--dry-run",
            "--json",
        ]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert!(!as_bool(get(data, "applied")));
    assert!(!new.exists());
    assert!(!dir.join("sv.conf.bak").exists());
    assert!(as_str(get(data, "toml")).contains("watts = 12"));
    assert_eq!(as_str(get(data, "backup_path")), format!("{from}.bak"));
    assert!(matches!(get(data, "errors"), Json::Arr(v) if v.is_empty()));

    let r = execute(
        &args(&["config", "migrate", "--from", &from, "--to", &to, "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "applied")));
    assert!(as_bool(get(data, "backup_written")));
    assert!(as_bool(get(data, "new_written")));
    assert!(!as_bool(get(data, "dry_run")));
    assert_eq!(fs::read_to_string(&old).expect("old preserved"), ini);
    assert_eq!(
        fs::read_to_string(dir.join("sv.conf.bak")).expect("bak"),
        ini
    );
    let parsed = Config::parse(&fs::read_to_string(&new).expect("new")).expect("parse new");
    assert_eq!(parsed.pl, PlMode::Manual(12));
    assert_eq!(parsed.fan, FanMode::Pi);
    assert!(!parsed.skin_trust);

    // Existing target conflict fail-closed exit 2, files untouched.
    let target_before = fs::read_to_string(&new).expect("before");
    let r = execute(
        &args(&["config", "migrate", "--from", &from, "--to", &to, "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let out = Json::parse(&r.stdout).expect("conflict json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_config");
    assert_eq!(fs::read_to_string(&new).expect("after"), target_before);

    // Backup conflict with different content fails closed.
    let old2 = dir.join("sv2.conf");
    let new2 = dir.join("new2.toml");
    fs::write(&old2, "[governor]\npl_watts = 8\n").expect("old2");
    fs::write(dir.join("sv2.conf.bak"), "different\n").expect("bak2");
    let r = execute(
        &args(&[
            "config",
            "migrate",
            "--from",
            &old2.to_string_lossy(),
            "--to",
            &new2.to_string_lossy(),
            "--json",
        ]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert!(!new2.exists());

    // Plan error (mutually exclusive PL keys) fails closed.
    let old3 = dir.join("sv3.conf");
    let new3 = dir.join("new3.toml");
    fs::write(&old3, "[governor]\npl_per_tier = true\npl_watts = 12\n").expect("old3");
    let r = execute(
        &args(&[
            "config",
            "migrate",
            "--from",
            &old3.to_string_lossy(),
            "--to",
            &new3.to_string_lossy(),
            "--json",
        ]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert!(!new3.exists());

    // Missing old config is a no-op success.
    let missing = dir.join("missing.conf");
    let new4 = dir.join("new4.toml");
    let r = execute(
        &args(&[
            "config",
            "migrate",
            "--from",
            &missing.to_string_lossy(),
            "--to",
            &new4.to_string_lossy(),
            "--json",
        ]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(as_bool(get(get(&out, "data"), "noop")));
    assert!(!new4.exists());

    // IO failure (from is a directory) exits 3.
    let dir_old = dir.join("dir.conf");
    fs::create_dir_all(&dir_old).expect("dir old");
    let r = execute(
        &args(&[
            "config",
            "migrate",
            "--from",
            &dir_old.to_string_lossy(),
            "--to",
            &dir.join("new5.toml").to_string_lossy(),
            "--json",
        ]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 3);
    let out = Json::parse(&r.stdout).expect("io json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "io_error");
    let _ = SHELL_NAMES;
    cleanup(&dir);
}

#[test]
fn probe_readonly_healthy_ec_and_missing_paths() {
    let (dir, paths) = tmp_paths("p3-probe");
    let (mut backend, state) = mock_base();
    let mut reload = || Ok::<(), String>(());
    let r = execute(&args(&["probe"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert!(
        r.stdout.is_empty(),
        "default probe must be silent: {}",
        r.stdout
    );
    assert!(r.stderr.is_empty());
    let r = execute(&args(&["probe", "--ec"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    let out = Json::parse(&r.stdout).expect("probe ec json");
    assert_eq!(as_i64(get(&out, "schema_version")), 1);
    assert!(as_bool(get(&out, "ok")));
    assert_eq!(as_str(get(&out, "command")), "probe");
    let data = get(&out, "data");
    assert!(as_bool(get(data, "healthy")));
    assert!(as_str(get(data, "hwmon")).contains("hwmon0"));
    assert_eq!(as_str(get(get(data, "telemetry"), "ownership")), "firmware");
    assert!(matches!(get(data, "state"), Json::Null));
    let r = execute(
        &args(&["probe", "--ec", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    let out = Json::parse(&r.stdout).expect("probe ec json flag");
    assert_eq!(as_str(get(&out, "command")), "probe");
    let r = execute(
        &args(&["probe", "extra"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);

    // Missing hwmon exits 3.
    let saved_dirs = state.borrow().dirs.get(HWMON_ROOT).cloned();
    state
        .borrow_mut()
        .dirs
        .insert(HWMON_ROOT.into(), Vec::new());
    let r = execute(&args(&["probe"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 3);
    assert!(r.stderr.contains("error:"));
    let r = execute(&args(&["probe", "--ec"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 3);
    if let Some(dirs) = saved_dirs {
        state.borrow_mut().dirs.insert(HWMON_ROOT.into(), dirs);
    }
    // Present hwmon but no readable telemetry exits 3.
    let mut s = state.borrow_mut();
    for name in [
        "temp1_input",
        "temp2_input",
        "temp3_input",
        "temp4_input",
        "temp5_input",
        "panasonic_ownership",
    ] {
        s.files.remove(&hw(name));
    }
    s.dirs.insert(sv::sysfs::THERMAL_ROOT.into(), Vec::new());
    drop(s);
    let r = execute(&args(&["probe"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 3);
    cleanup(&dir);
}
