mod common;
use common::*;
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use sv::backend::Paths;
use sv::cli::execute;
use sv::config::Config;
use sv::json::Json;
use sv::menu::run_menu_with_as;
use sv::model::{FanMode, PlMode, Tier, TierIntent, TurboMode};
use sv::policy::{effective_pl_w, manual_mode_limits};
use sv::service::ServiceRunner;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn opt_get<'a>(j: &'a Json, key: &str) -> Option<&'a Json> {
    match j {
        Json::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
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
fn seed_proc(state: &Rc<RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.files.insert("/proc/uptime".into(), "123.9 0.0\n".into());
    s.files
        .insert("/proc/sys/kernel/random/boot_id".into(), "boot-p6\n".into());
}

struct RecordingRunner {
    calls: Vec<Vec<String>>,
}
impl RecordingRunner {
    fn new() -> Self {
        Self { calls: Vec::new() }
    }
}
impl ServiceRunner for RecordingRunner {
    fn systemctl(&mut self, args: &[&str]) -> Result<String, String> {
        self.calls
            .push(args.iter().map(|s| s.to_string()).collect());
        if args.first() == Some(&"is-enabled") {
            Ok("enabled".to_string())
        } else {
            Ok(String::new())
        }
    }
}

#[test]
fn a1_tier_turbo_firmware_status_reads_config_intent_json_kv_and_invalid() {
    let (dir, paths) = tmp_paths("p6-a1");
    let (mut backend, state) = mock_base();
    let cfg = Config {
        tier: TierIntent::Fixed(Tier::PowerSaver),
        turbo: TurboMode::Off,
        ..Config::default()
    };
    install_config(&state, &paths, &cfg);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());

    // tier read: missing file falls back to config.
    let r = execute(&args(&["tier"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    assert_eq!(r.stdout, "power-saver\n");
    let r = execute(
        &args(&["tier", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "intent")), "power-saver");
    assert_eq!(as_str(get(&out, "tier")), "power-saver");
    assert_eq!(as_str(get(&out, "command")), "tier");
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "tier")), "power-saver");
    assert_eq!(as_str(get(data, "source")), "missing");
    let r = execute(&args(&["tier", "--kv"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("tier=power-saver"), "{}", r.stdout);
    assert!(r.stdout.contains("intent=power-saver"), "{}", r.stdout);
    assert!(r.stdout.contains("source=missing"), "{}", r.stdout);

    // valid intent file overrides config.
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "balanced\n".into());
    let r = execute(
        &args(&["intent", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "intent")), "balanced");
    assert_eq!(as_str(get(&out, "tier")), "balanced");
    assert_eq!(as_str(get(&out, "command")), "tier");
    assert_eq!(as_str(get(get(&out, "data"), "source")), "file");

    // invalid intent file fails closed (exit 2 invalid_config) with no writes/reload.
    for bad in ["bogus\n", "\n"] {
        state
            .borrow_mut()
            .files
            .insert(paths.tier_file.clone(), bad.into());
        let r = execute(
            &args(&["tier", "--json"]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 2, "bad tier file {bad:?}");
        let out = Json::parse(&r.stdout).expect("err json");
        assert!(!as_bool(get(&out, "ok")));
        assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_config");
        assert_eq!(reloads.get(), 0);
    }
    state.borrow_mut().files.remove(&paths.tier_file);

    // firmware read / status: missing file uses config default (false -> sv/off).
    let r = execute(&args(&["firmware"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert_eq!(r.stdout, "off\n");
    let r = execute(
        &args(&["firmware", "status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "firmware")), "off");
    assert_eq!(as_str(get(&out, "mode")), "sv");
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "firmware")), "off");
    assert_eq!(as_str(get(data, "mode")), "sv");
    assert_eq!(as_str(get(data, "source")), "missing");
    let r = execute(
        &args(&["firmware", "status", "--kv"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("firmware=off"));
    assert!(r.stdout.contains("mode=sv"));

    // mode read text is system/sv; file overrides config.
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    let r = execute(&args(&["mode"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.stdout, "system\n");
    let r = execute(
        &args(&["firmware", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "firmware")), "on");
    assert_eq!(as_str(get(&out, "mode")), "system");
    let r = execute(
        &args(&["firmware", "status"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.stdout, "on\n");
    let r = execute(
        &args(&["mode", "status"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.stdout, "system\n");
    for bad in ["maybe\n", "\n"] {
        state
            .borrow_mut()
            .files
            .insert(paths.mode_file.clone(), bad.into());
        for cmd in [vec!["firmware"], vec!["firmware", "status"], vec!["mode"]] {
            let r = execute(&args(&cmd), &mut backend, &paths, &mut reload);
            assert_eq!(r.exit_code, 2, "{cmd:?} bad mode {bad:?}");
            assert!(
                r.stderr.contains("invalid") || r.stdout.contains("invalid_config"),
                "stderr={} stdout={}",
                r.stderr,
                r.stdout
            );
        }
    }
    state.borrow_mut().files.remove(&paths.mode_file);

    // config firmware_handback=true default read when the intent file is missing.
    let cfg_hand = Config {
        firmware_handback: true,
        ..cfg.clone()
    };
    install_config(&state, &paths, &cfg_hand);
    let r = execute(&args(&["firmware"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.stdout, "on\n");
    let r = execute(&args(&["mode"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.stdout, "system\n");

    // turbo read: missing file falls back to config (Off).
    let r = execute(&args(&["turbo"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert_eq!(r.stdout, "off\n");
    let r = execute(
        &args(&["turbo", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "turbo")), "off");
    assert_eq!(as_str(get(&out, "effective")), "off");
    assert_eq!(as_str(get(&out, "source")), "missing");
    assert!(matches!(get(&out, "error"), Json::Null));
    let r = execute(&args(&["turbo", "--kv"]), &mut backend, &paths, &mut reload);
    assert!(r.stdout.contains("turbo=off"));
    assert!(r.stdout.contains("source=missing"));
    assert!(r.stdout.contains("error=null"));

    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "on\n".into());
    let r = execute(
        &args(&["turbo", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "turbo")), "on");
    assert_eq!(as_str(get(&out, "source")), "file");
    // Legacy effective mapping: sv + tier auto -> "auto", otherwise stored value.
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "auto\n".into());
    let r = execute(
        &args(&["turbo", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "effective")), "auto");
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "balanced\n".into());
    let r = execute(
        &args(&["turbo", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "effective")), "on");

    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "nope\n".into());
    let r = execute(
        &args(&["turbo", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let out = Json::parse(&r.stdout).expect("err json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_config");
    assert_eq!(reloads.get(), 0);

    // Writes still work after read forms were added.
    state.borrow_mut().files.remove(&paths.turbo_file);
    install_config(&state, &paths, &Config::default());
    let r = execute(
        &args(&["tier", "performance", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(get(&out, "data"), "action")), "tier");
    assert_eq!(reloads.get(), 1);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").tier,
        TierIntent::Fixed(Tier::Performance)
    );
    cleanup(&dir);
}

#[test]
fn a2_mode_firmware_four_aliases_status_dryrun_and_fallback() {
    let (dir, paths) = tmp_paths("p6-a2");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());

    let r = execute(
        &args(&["mode", "system", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "firmware");
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "firmware")), "on");
    assert_eq!(as_str(get(data, "mode")), "system");
    assert_eq!(reloads.get(), 1);
    assert!(Config::load(&paths.config).expect("cfg").firmware_handback);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.mode_file)
            .cloned()
            .as_deref(),
        Some("system\n")
    );

    let r = execute(
        &args(&["mode", "sv", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "firmware")), "off");
    assert_eq!(as_str(get(data, "mode")), "sv");
    assert_eq!(reloads.get(), 2);
    assert!(!Config::load(&paths.config).expect("cfg").firmware_handback);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.mode_file)
            .cloned()
            .as_deref(),
        Some("sv\n")
    );

    // on/off alias on mode and system/sv on firmware map both config + intent.
    let r = execute(
        &args(&["mode", "on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(get(&out, "data"), "firmware")), "on");
    assert_eq!(as_str(get(get(&out, "data"), "mode")), "system");
    assert_eq!(reloads.get(), 3);
    assert!(Config::load(&paths.config).expect("cfg").firmware_handback);
    let r = execute(
        &args(&["firmware", "off", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(get(&out, "data"), "firmware")), "off");
    assert_eq!(as_str(get(get(&out, "data"), "mode")), "sv");
    assert_eq!(reloads.get(), 4);
    assert!(!Config::load(&paths.config).expect("cfg").firmware_handback);
    let r = execute(
        &args(&["firmware", "system", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    assert_eq!(reloads.get(), 5);
    let r = execute(
        &args(&["firmware", "sv", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    assert_eq!(reloads.get(), 6);

    // Read forms: text style differs by command, JSON data/top-level always both.
    let r = execute(&args(&["firmware"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.stdout, "off\n");
    let r = execute(&args(&["mode"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.stdout, "sv\n");
    let r = execute(
        &args(&["mode", "on", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    let r = execute(&args(&["firmware"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.stdout, "on\n");
    let r = execute(&args(&["mode"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.stdout, "system\n");
    let r = execute(
        &args(&["mode", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "firmware")), "on");
    assert_eq!(as_str(get(&out, "mode")), "system");
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "firmware")), "on");
    assert_eq!(as_str(get(data, "mode")), "system");
    assert_eq!(as_str(get(data, "source")), "file");

    // Dry-run: zero writes, no intent file change, no reload.
    let before_cfg = fs::read_to_string(&paths.config).expect("cfg");
    let before_mode = state.borrow().files.get(&paths.mode_file).cloned();
    let r = execute(
        &args(&["mode", "sv", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert!(!as_bool(get(data, "intent_written")));
    assert!(!as_bool(get(data, "config_updated")));
    assert_eq!(as_str(get(data, "firmware")), "off");
    assert_eq!(as_str(get(data, "mode")), "sv");
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before_cfg);
    assert_eq!(
        state.borrow().files.get(&paths.mode_file).cloned(),
        before_mode
    );
    assert_eq!(reloads.get(), 7);

    // Invalid values/arguments fail with exit 2 and zero writes.
    for bad in [
        vec!["mode", "maybe"],
        vec!["mode", "system", "extra"],
        vec!["firmware", "status", "extra"],
        vec!["firmware", "on", "extra"],
        vec!["firmware", "maybe"],
    ] {
        let r = execute(&args(&bad), &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 2, "{bad:?}");
        assert_eq!(reloads.get(), 7, "{bad:?}");
        assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before_cfg);
    }
    cleanup(&dir);

    // Config write failure (item 3): firmware/mode is safety-critical, so config write
    // failure returns error and must not write intent / reload.
    let (dir2, paths2) = tmp_paths("p6-a2-fb");
    let (mut backend2, state2) = mock_base();
    let cfg = Config::default();
    state2
        .borrow_mut()
        .files
        .insert(paths2.config.clone(), cfg.to_toml());
    fs::create_dir(&paths2.config).expect("dir config");
    let (reloads2, mut reload2) = counting_reload(state2.clone(), paths2.clone());
    let r = execute(
        &args(&["mode", "on", "--json"]),
        &mut backend2,
        &paths2,
        &mut reload2,
    );
    assert_eq!(r.exit_code, 3, "stderr={} stdout={}", r.stderr, r.stdout);
    let out = Json::parse(&r.stdout).expect("json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "io_error");
    assert!(as_str(get(get(&out, "error"), "message")).contains("config write failed"));
    assert_eq!(reloads2.get(), 0);
    assert_eq!(
        state2.borrow().files.get(&paths2.mode_file),
        None,
        "intent must not be written on config failure"
    );
    cleanup(&dir2);
}

#[test]
fn a3_config_parse_validation_policy_and_cli_manual_vendor_perf() {
    // Valid manual symmetric/asymmetric parse, normalization and TOML shape.
    let pair = Config::parse("[pl]\nmode = \"manual\"\npl1 = 12\npl2 = 15\n").expect("pair config");
    assert_eq!(pair.pl, PlMode::ManualPair { pl1: 12, pl2: 15 });
    assert!(!pair.vendor_perf, "implicit vendor_perf false for manual");
    let pair_toml = pair.to_toml();
    assert!(pair_toml.contains("mode = \"manual\""));
    assert!(pair_toml.contains("pl1 = 12"));
    assert!(pair_toml.contains("pl2 = 15"));
    assert!(!pair_toml.contains("watts ="));
    assert_eq!(Config::parse(&pair_toml).expect("roundtrip"), pair);
    let sym = Config::parse("[pl]\nmode = \"manual\"\npl1 = 7\npl2 = 7\n")
        .expect("equal pair normalizes");
    assert_eq!(sym.pl, PlMode::Manual(7));
    assert!(sym.to_toml().contains("watts = 7"));
    assert!(!sym.to_toml().contains("pl1 ="));
    let watts = Config::parse("[pl]\nmode = \"manual\"\nwatts = 9\n").expect("watts config");
    assert_eq!(watts.pl, PlMode::Manual(9));
    assert_eq!(Config::parse(&watts.to_toml()).expect("roundtrip"), watts);

    // Fail-closed parse matrix.
    for bad in [
        "[pl]\nmode = \"manual\"\npl1 = 12\n",
        "[pl]\nmode = \"manual\"\npl2 = 12\n",
        "[pl]\nmode = \"manual\"\nwatts = 12\npl1 = 12\npl2 = 12\n",
        "[pl]\nmode = \"manual\"\nwatts = 12\npl1 = 12\n",
        "[pl]\nmode = \"manual\"\nwatts = 12\npl2 = 12\n",
        "[pl]\nmode = \"manual\"\n",
        "[pl]\nmode = \"manual\"\npl1 = 0\npl2 = 12\n",
        "[pl]\nmode = \"manual\"\npl1 = 12\npl2 = 255\n",
        "[pl]\nmode = \"manual\"\npl1 = 2\npl2 = 12\n",
        "[pl]\nmode = \"manual\"\npl1 = 12\npl2 = 21\n",
        "[pl]\nmode = \"manual\"\nwatts = 2\n",
        "[pl]\nmode = \"manual\"\nwatts = 21\n",
        "[pl]\nmode = \"manual\"\nwatts = 0\n",
        "[pl]\nmode = \"manual\"\nwatts = 255\n",
        "[pl]\nmode = \"manual\"\nwatts = \"12\"\n",
        "[pl]\nmode = \"manual\"\npl1 = 12.0\npl2 = 15\n",
        "[pl]\nmode = \"manual\"\npl1 = -3\npl2 = 15\n",
        "[pl]\nmode = \"auto\"\npl1 = 12\n",
        "[pl]\nmode = \"auto\"\npl2 = 12\n",
        "[pl]\nmode = \"auto\"\npl1 = 12\npl2 = 12\n",
        "[pl]\nmode = \"manual\"\npl1 = 12\npl2 = 15\nvendor_perf = true\n",
        "[pl]\nmode = \"manual\"\nwatts = 12\nvendor_perf = true\n",
        "[pl]\nmode = \"manual\"\npl1 = 12\npl2 = 15\nwatts = 12\n",
    ] {
        assert!(Config::parse(bad).is_err(), "must reject {bad:?}");
    }

    // Policy helpers: pair limits, battery/unknown caps and fallback min.
    assert_eq!(manual_mode_limits(PlMode::Auto, Some(false)), None);
    assert_eq!(
        manual_mode_limits(PlMode::ManualPair { pl1: 12, pl2: 17 }, Some(false)),
        Some(sv::model::Limits1P2::new(12, 17))
    );
    assert_eq!(
        manual_mode_limits(PlMode::ManualPair { pl1: 12, pl2: 17 }, Some(true)),
        Some(sv::model::Limits1P2::new(10, 10))
    );
    assert_eq!(
        manual_mode_limits(PlMode::ManualPair { pl1: 12, pl2: 17 }, None),
        Some(sv::model::Limits1P2::new(10, 10))
    );
    assert_eq!(
        manual_mode_limits(PlMode::ManualPair { pl1: 3, pl2: 20 }, Some(true)),
        Some(sv::model::Limits1P2::new(3, 10))
    );
    assert_eq!(
        effective_pl_w(
            PlMode::ManualPair { pl1: 12, pl2: 17 },
            Tier::Balanced,
            Some(false)
        ),
        17
    );
    assert_eq!(
        effective_pl_w(
            PlMode::ManualPair { pl1: 12, pl2: 17 },
            Tier::Balanced,
            Some(true)
        ),
        10
    );
    assert_eq!(
        effective_pl_w(
            PlMode::ManualPair { pl1: 12, pl2: 17 },
            Tier::Balanced,
            None
        ),
        10
    );
    assert_eq!(
        sv::policy::applied_pl_fallback_w(sv::model::Limits1P2::new(12, 17)),
        12
    );

    // CLI with explicit vendor_perf=true: manual pair disables vendor_perf and reports it.
    let (dir, paths) = tmp_paths("p6-a3-cli");
    let (mut backend, state) = mock_base();
    let vendor_on = Config {
        vendor_perf: true,
        ..Config::default()
    };
    install_config(&state, &paths, &vendor_on);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    // Dry-run (JSON + text) previews the vendor_perf safety change with zero writes.
    let before_default = fs::read_to_string(&paths.config).expect("cfg");
    let r = execute(
        &args(&["pl", "12", "15", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert!(as_bool(get(data, "vendor_perf_disabled")));
    let jpl = get(get(data, "config"), "pl");
    assert_eq!(as_str(get(jpl, "mode")), "manual");
    assert_eq!(as_i64(get(jpl, "pl1")), 12);
    assert_eq!(as_i64(get(jpl, "pl2")), 15);
    assert!(!as_bool(get(jpl, "vendor_perf")));
    assert_eq!(reloads.get(), 0);
    assert_eq!(
        fs::read_to_string(&paths.config).expect("cfg"),
        before_default
    );
    let r = execute(
        &args(&["pl", "12", "15", "--dry-run"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    assert!(
        r.stdout.contains("vendor_perf disabled for manual PL"),
        "{}",
        r.stdout
    );
    assert_eq!(reloads.get(), 0);

    let r = execute(
        &args(&["pl", "12", "15", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "vendor_perf_disabled")));
    let jcfg = get(data, "config");
    let jpl = get(jcfg, "pl");
    assert_eq!(as_str(get(jpl, "mode")), "manual");
    assert_eq!(as_i64(get(jpl, "pl1")), 12);
    assert_eq!(as_i64(get(jpl, "pl2")), 15);
    assert!(!as_bool(get(jpl, "vendor_perf")));
    assert!(opt_get(jpl, "watts").is_none(), "pair omits watts");
    assert_eq!(reloads.get(), 1);
    let written = Config::load(&paths.config).expect("cfg");
    assert_eq!(written.pl, PlMode::ManualPair { pl1: 12, pl2: 15 });
    assert!(!written.vendor_perf);
    let toml = fs::read_to_string(&paths.config).expect("cfg");
    assert!(toml.contains("pl1 = 12"));
    assert!(toml.contains("pl2 = 15"));
    assert!(toml.contains("vendor_perf = false"));
    assert!(!toml.contains("watts ="));

    // Symmetric single N with vendor_perf already false keeps it false.
    let r = execute(
        &args(&["pl", "12", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(!as_bool(get(data, "vendor_perf_disabled")));
    assert_eq!(as_i64(get(get(get(data, "config"), "pl"), "watts")), 12);
    assert_eq!(reloads.get(), 2);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").pl,
        PlMode::Manual(12)
    );

    // Back to auto preserves vendor_perf=false; hand TOML vendor_perf=true+manual fails closed.
    let r = execute(
        &args(&["pl", "auto", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0);
    let cfg = Config::load(&paths.config).expect("cfg");
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(!cfg.vendor_perf);
    let invalid = "[pl]\nmode = \"manual\"\npl1 = 12\npl2 = 15\nvendor_perf = true\n";
    install_config_text(&state, &paths, invalid);
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let before_reloads = reloads.get();
    for cmd in [
        vec!["pl", "--json"],
        vec!["pl", "12", "--json"],
        vec!["pl", "12", "15", "--json"],
        vec!["pl", "--reset", "--json"],
        vec!["pl", "--clear", "--json"],
    ] {
        let r = execute(&args(&cmd), &mut backend, &paths, &mut reload);
        assert_eq!(r.exit_code, 2, "{cmd:?}");
        let out = Json::parse(&r.stdout).expect("err json");
        assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_config");
        assert_eq!(reloads.get(), before_reloads);
        assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    }
    cleanup(&dir);
}

#[test]
fn a4_pl_reset_vs_clear_marker_dryrun_reload_and_invalid() {
    let (dir, paths) = tmp_paths("p6-a4");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    // Manual pair via CLI disables vendor_perf and sets up the manual marker.
    let r = execute(
        &args(&["pl", "8", "14", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "{}", r.stderr);
    assert_eq!(reloads.get(), 1);
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), "marker".into());

    // --reset dry-run: zero write/marker removal/reload; shows planned auto.
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let r = execute(
        &args(&["pl", "--reset", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert_eq!(as_str(get(data, "mode")), "reset");
    assert_eq!(as_str(get(data, "pl_mode")), "auto");
    assert!(as_bool(get(data, "marker_present")));
    assert!(!as_bool(get(data, "marker_cleared")));
    assert!(!as_bool(get(data, "vendor_perf_cleared")));
    assert_eq!(as_str(get(get(get(data, "config"), "pl"), "mode")), "auto");
    assert!(!as_bool(get(get(get(data, "config"), "pl"), "vendor_perf")));
    assert_eq!(reloads.get(), 1);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    assert!(state.borrow().files.contains_key(&paths.manual_fan_file));
    assert!(!state.borrow().removed.contains(&paths.manual_fan_file));

    // --reset actual: auto mode, vendor_perf preserved false, marker cleared, reload.
    let r = execute(
        &args(&["pl", "--reset", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "mode")), "reset");
    assert!(as_bool(get(data, "marker_cleared")));
    assert!(as_bool(get(data, "marker_present")));
    assert!(!as_bool(get(data, "vendor_perf_cleared")));
    assert_eq!(reloads.get(), 2);
    let cfg = Config::load(&paths.config).expect("cfg");
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(!cfg.vendor_perf);
    assert!(!state.borrow().files.contains_key(&paths.manual_fan_file));
    assert!(state.borrow().removed.contains(&paths.manual_fan_file));

    // --clear on auto + vendor_perf=false: records clear, keeps false, clears marker.
    state
        .borrow_mut()
        .files
        .insert(paths.manual_fan_file.clone(), "marker".into());
    let r = execute(
        &args(&["pl", "--clear", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "mode")), "clear");
    assert_eq!(as_str(get(data, "pl_mode")), "auto");
    assert!(as_bool(get(data, "marker_cleared")));
    assert!(!as_bool(get(data, "vendor_perf_before")));
    assert!(!as_bool(get(data, "vendor_perf_cleared")));
    assert_eq!(reloads.get(), 3);
    let cfg = Config::load(&paths.config).expect("cfg");
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(!cfg.vendor_perf);
    let r = execute(&args(&["pl", "--clear"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 0);
    assert!(r.stdout.contains("sv firmware on"), "{}", r.stdout);
    assert_eq!(reloads.get(), 4);
    cleanup(&dir);

    // --reset preserves vendor_perf=true; --clear disables it (with dry-run checks).
    let (dir2, paths2) = tmp_paths("p6-a4-vendor");
    let (mut backend2, state2) = mock_base();
    let vendor_on = Config {
        vendor_perf: true,
        ..Config::default()
    };
    install_config(&state2, &paths2, &vendor_on);
    let (reloads2, mut reload2) = counting_reload(state2.clone(), paths2.clone());
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), "marker".into());
    let r = execute(
        &args(&["pl", "--reset", "--json"]),
        &mut backend2,
        &paths2,
        &mut reload2,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "marker_cleared")));
    assert!(as_bool(get(data, "vendor_perf_before")));
    assert!(!as_bool(get(data, "vendor_perf_cleared")));
    assert_eq!(reloads2.get(), 1);
    let cfg = Config::load(&paths2.config).expect("cfg");
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(cfg.vendor_perf, "--reset preserves vendor_perf");
    assert!(!state2.borrow().files.contains_key(&paths2.manual_fan_file));

    // --clear dry-run: zero write/reload/marker removal, config preview vendor off.
    install_config(&state2, &paths2, &vendor_on);
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), "marker".into());
    let before2 = fs::read_to_string(&paths2.config).expect("cfg");
    let r = execute(
        &args(&["pl", "--clear", "--dry-run", "--json"]),
        &mut backend2,
        &paths2,
        &mut reload2,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert!(as_bool(get(data, "dry_run")));
    assert!(as_bool(get(data, "marker_present")));
    assert!(!as_bool(get(data, "marker_cleared")));
    assert!(as_bool(get(data, "vendor_perf_before")));
    assert!(!as_bool(get(data, "vendor_perf_cleared")));
    assert!(!as_bool(get(get(get(data, "config"), "pl"), "vendor_perf")));
    assert_eq!(reloads2.get(), 1);
    assert_eq!(fs::read_to_string(&paths2.config).expect("cfg"), before2);
    assert!(state2.borrow().files.contains_key(&paths2.manual_fan_file));

    // --clear actual: disables vendor_perf, marks vendor_perf_cleared, clears marker.
    let r = execute(
        &args(&["pl", "--clear", "--json"]),
        &mut backend2,
        &paths2,
        &mut reload2,
    );
    let out = ok_json(&r);
    let data = get(&out, "data");
    assert_eq!(as_str(get(data, "mode")), "clear");
    assert!(as_bool(get(data, "vendor_perf_cleared")));
    assert!(as_bool(get(data, "marker_cleared")));
    assert_eq!(reloads2.get(), 2);
    let cfg = Config::load(&paths2.config).expect("cfg");
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(!cfg.vendor_perf);
    assert!(!state2.borrow().files.contains_key(&paths2.manual_fan_file));

    // Invalid parameter combinations: exit 2, zero write/reload/marker change.
    state2
        .borrow_mut()
        .files
        .insert(paths2.manual_fan_file.clone(), "marker".into());
    let before3 = fs::read_to_string(&paths2.config).expect("cfg");
    for bad in [
        vec!["pl", "--reset", "9"],
        vec!["pl", "--clear", "9"],
        vec!["pl", "--reset", "--clear"],
        vec!["pl", "--clear", "--reset"],
    ] {
        let r = execute(&args(&bad), &mut backend2, &paths2, &mut reload2);
        assert_eq!(r.exit_code, 2, "{bad:?}");
        assert_eq!(reloads2.get(), 2, "{bad:?}");
        assert_eq!(fs::read_to_string(&paths2.config).expect("cfg"), before3);
        assert!(state2.borrow().files.contains_key(&paths2.manual_fan_file));
    }
    cleanup(&dir2);
}

#[test]
fn a5_menu_new_entries_reads_writes_and_autostart_status() {
    let (dir, paths) = tmp_paths("p6-a5-new");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    seed_proc(&state);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = RecordingRunner::new();
    let script = "\
policy
sensors
config
tier
tier balanced
turbo
turbo off
firmware
firmware status
mode
mode status
firmware system
mode sv
pl
pl 6 9
pl reset
pl clear
fan-profile
fan-profile cool
fan-speed 40
autostart
autostart status
quit
";
    let mut output: Vec<u8> = Vec::new();
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        script.as_bytes(),
        &mut output,
    )
    .expect("menu");
    let text = String::from_utf8(output).expect("utf8");
    assert!(text.contains("commands:"), "{text}");
    assert!(text.contains("policy"), "{text}");
    assert!(text.contains("pl config:"), "{text}");
    assert!(text.contains("updated fan-profile cool"), "{text}");
    assert!(
        text.contains("manual-fan marker written speed=40"),
        "{text}"
    );
    assert!(text.contains("sv.service: enabled"), "{text}");
    assert!(text.contains("updated pl --clear"), "{text}");
    assert!(text.contains("vendor_perf=false"), "{text}");
    assert!(text.contains("sv firmware on"), "{text}");
    assert_eq!(
        runner.calls,
        vec![
            vec!["is-enabled".to_string(), "sv.service".to_string()],
            vec!["is-enabled".to_string(), "sv.service".to_string()],
        ]
    );
    assert_eq!(reloads.get(), 8, "{text}");
    let cfg = Config::load(&paths.config).expect("cfg");
    assert_eq!(cfg.fan, FanMode::Cool);
    assert_eq!(cfg.tier, TierIntent::Fixed(Tier::Balanced));
    assert_eq!(cfg.turbo, TurboMode::Off);
    assert!(!cfg.firmware_handback);
    assert_eq!(cfg.pl, PlMode::Auto);
    assert!(!cfg.vendor_perf);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.tier_file)
            .cloned()
            .as_deref(),
        Some("balanced\n")
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.mode_file)
            .cloned()
            .as_deref(),
        Some("sv\n")
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.turbo_file)
            .cloned()
            .as_deref(),
        Some("off\n")
    );
    assert_eq!(
        state
            .borrow()
            .files
            .get(&paths.manual_fan_file)
            .cloned()
            .as_deref(),
        Some("boottime=123\nboot_id=boot-p6\nspeed=40\n")
    );
    cleanup(&dir);
}

#[test]
fn a5_menu_confirmation_gate_blocks_bare_service_commands() {
    let (dir, paths) = tmp_paths("p6-a5-confirm");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = RecordingRunner::new();
    let script = "\
off
on
autostart on
autostart off
off nope
on nope
autostart on nope
off confirm
on confirm
autostart on confirm
autostart off confirm
quit
";
    let mut output: Vec<u8> = Vec::new();
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        false,
        true,
        script.as_bytes(),
        &mut output,
    )
    .expect("menu confirm");
    let text = String::from_utf8(output).expect("utf8");
    assert!(text.matches("confirmation required").count() >= 4, "{text}");
    assert!(
        text.matches("unknown or invalid input").count() >= 3,
        "{text}"
    );
    assert_eq!(reloads.get(), 0);
    assert_eq!(
        runner.calls,
        vec![
            vec!["stop".to_string(), "sv.service".to_string()],
            vec!["reset-failed".to_string(), "sv.service".to_string()],
            vec!["start".to_string(), "sv.service".to_string()],
            vec!["enable".to_string(), "sv.service".to_string()],
            vec!["disable".to_string(), "sv.service".to_string()],
        ]
    );
    cleanup(&dir);
}

#[test]
fn a5_menu_dry_run_zero_service_calls_zero_writes_and_eof() {
    let (dir, paths) = tmp_paths("p6-a5-dry");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    seed_proc(&state);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    let mut runner = RecordingRunner::new();
    let before = fs::read_to_string(&paths.config).expect("cfg");
    let script = "\
off
on
off confirm
on confirm
autostart
autostart status
autostart on
autostart off
autostart on confirm
autostart off confirm
tier balanced
pl 7 11
fan-profile quiet
fan-speed 40
quit
";
    let mut output: Vec<u8> = Vec::new();
    run_menu_with_as(
        &mut backend,
        &paths,
        &mut reload,
        &mut runner,
        true,
        true,
        script.as_bytes(),
        &mut output,
    )
    .expect("menu dry");
    let text = String::from_utf8(output).expect("utf8");
    assert!(text.contains("dry-run"), "{text}");
    assert!(text.matches("confirmation required").count() >= 4, "{text}");
    assert!(runner.calls.is_empty(), "{:?}", runner.calls);
    assert_eq!(reloads.get(), 0);
    assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    let s = state.borrow();
    assert!(!s.files.contains_key(&paths.tier_file));
    assert!(!s.files.contains_key(&paths.mode_file));
    assert!(!s.files.contains_key(&paths.turbo_file));
    assert!(!s.files.contains_key(&paths.manual_fan_file));
    assert!(s.removed.is_empty());
    drop(s);

    // EOF/blank/unknown lines perform no writes and no service calls.
    for script in ["", "\n   \nunknown command\n\n"] {
        let mut output: Vec<u8> = Vec::new();
        run_menu_with_as(
            &mut backend,
            &paths,
            &mut reload,
            &mut runner,
            false,
            true,
            script.as_bytes(),
            &mut output,
        )
        .expect("menu eof");
        assert!(runner.calls.is_empty());
        assert_eq!(reloads.get(), 0);
        assert_eq!(fs::read_to_string(&paths.config).expect("cfg"), before);
    }
    cleanup(&dir);
}

#[test]
fn a6_ctl_prefix_and_legacy_read_json_top_level_aliases() {
    let (dir, paths) = tmp_paths("p6-a6");
    let (mut backend, state) = mock_base();
    let cfg = Config {
        tier: TierIntent::Fixed(Tier::Balanced),
        turbo: TurboMode::Off,
        ..Config::default()
    };
    install_config(&state, &paths, &cfg);
    let (reloads, mut reload) = counting_reload(state.clone(), paths.clone());
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "performance\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "system\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.turbo_file.clone(), "on\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl1_w"), "12\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_pl2_w"), "15\n".into());
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_vendor_perf"), "off\n".into());

    // sv ctl <cmd> prefix alias behaves like sv <cmd> (including --json).
    let r = execute(
        &args(&["ctl", "--json", "tier"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "tier");
    assert_eq!(as_str(get(&out, "intent")), "performance");
    assert_eq!(as_str(get(&out, "tier")), "performance");
    assert_eq!(as_i64(get(&out, "schema_version")), 1);
    assert!(as_bool(get(&out, "ok")));
    assert_eq!(as_str(get(get(&out, "data"), "tier")), "performance");
    let r = execute(
        &args(&["ctl", "status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "command")), "status");
    let r = execute(&args(&["ctl"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);
    let r = execute(&args(&["ctl", "bogus"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);

    // Tier read has additive top-level intent/tier aliases (JSON + KV).
    let r = execute(
        &args(&["tier", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "intent")), "performance");
    assert_eq!(as_str(get(&out, "tier")), "performance");
    let r = execute(&args(&["tier", "--kv"]), &mut backend, &paths, &mut reload);
    assert!(r.stdout.contains("tier=performance"));
    assert!(r.stdout.contains("intent=performance"));
    assert!(r.stdout.contains("source=file"));

    // Firmware/mode read has top-level firmware + mode aliases.
    for cmd in [
        vec!["firmware", "--json"],
        vec!["firmware", "status", "--json"],
        vec!["mode", "--json"],
        vec!["mode", "status", "--json"],
    ] {
        let r = execute(&args(&cmd), &mut backend, &paths, &mut reload);
        let out = ok_json(&r);
        assert_eq!(as_str(get(&out, "firmware")), "on", "{cmd:?}");
        assert_eq!(as_str(get(&out, "mode")), "system", "{cmd:?}");
        assert_eq!(as_str(get(&out, "command")), "firmware", "{cmd:?}");
        assert_eq!(as_str(get(get(&out, "data"), "firmware")), "on", "{cmd:?}");
        assert_eq!(as_str(get(get(&out, "data"), "mode")), "system", "{cmd:?}");
    }

    // Turbo read has top-level turbo/effective/source/error aliases.
    let r = execute(
        &args(&["turbo", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "turbo")), "on");
    assert_eq!(as_str(get(&out, "effective")), "on");
    assert_eq!(as_str(get(&out, "source")), "file");
    assert!(matches!(get(&out, "error"), Json::Null));
    state
        .borrow_mut()
        .files
        .insert(paths.tier_file.clone(), "auto\n".into());
    state
        .borrow_mut()
        .files
        .insert(paths.mode_file.clone(), "sv\n".into());
    let r = execute(
        &args(&["turbo", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert_eq!(as_str(get(&out, "turbo")), "on");
    assert_eq!(as_str(get(&out, "effective")), "auto");
    assert_eq!(as_str(get(&out, "source")), "file");
    assert!(matches!(get(&out, "error"), Json::Null));

    // Pl read has top-level pl1/pl2/known/mode aliases from observed/effective.
    let r = execute(&args(&["pl", "--json"]), &mut backend, &paths, &mut reload);
    let out = ok_json(&r);
    assert_eq!(as_i64(get(&out, "pl1")), 12);
    assert_eq!(as_i64(get(&out, "pl2")), 15);
    assert!(as_bool(get(&out, "known")));
    assert_eq!(as_str(get(&out, "mode")), "envelope");
    assert_eq!(as_str(get(&out, "command")), "pl");
    assert!(opt_get(&out, "data").is_some());

    // Write commands keep the new shape (no legacy top-level aliases).
    let r = execute(
        &args(&["tier", "balanced", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(opt_get(&out, "intent").is_none(), "write keeps new shape");
    assert!(opt_get(&out, "tier").is_none(), "write keeps new shape");
    assert_eq!(as_str(get(get(&out, "data"), "action")), "tier");
    assert_eq!(reloads.get(), 1);
    let r = execute(
        &args(&["firmware", "off", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(opt_get(&out, "firmware").is_none());
    assert!(opt_get(&out, "mode").is_none());
    assert!(opt_get(&out, "data").is_some());
    let r = execute(
        &args(&["pl", "12", "15", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    let out = ok_json(&r);
    assert!(opt_get(&out, "pl1").is_none());
    assert!(opt_get(&out, "pl2").is_none());
    assert!(opt_get(&out, "known").is_none());
    assert!(opt_get(&out, "mode").is_none());
    assert_eq!(as_str(get(get(&out, "data"), "action")), "pl");
    cleanup(&dir);
}
