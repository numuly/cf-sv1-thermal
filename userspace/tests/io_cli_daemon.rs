use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use sv::backend::{Backend, FsBackend, Paths};
use sv::cli::{CliResult, execute};
use sv::config::Config;
use sv::daemon::{Daemon, Phase};
use sv::json::Json;
use sv::model::{Curve, FanMode, PlMode, Tier, TierIntent, TurboMode};
use sv::state::{read_state, write_state_atomic};
use sv::sysfs::{
    HWMON_ROOT, NO_TURBO, POWER_SUPPLY_ROOT, PPD_PID, PROC_STAT, RAPL_ENERGY, RAPL_MAX,
    THERMAL_ROOT, cpu_busy_delta, discover_hwmon, parse_proc_stat, read_telemetry, release_fan,
    write_curve, write_heartbeat, write_manual_fan, write_no_turbo, write_ownership,
    write_pl_watts,
};
const HW: &str = "/sys/devices/panasonic_ec/hwmon/hwmon0";
fn hw(name: &str) -> String {
    format!("{HW}/{name}")
}
#[derive(Default)]
struct MockState {
    files: HashMap<String, String>,
    dirs: HashMap<String, Vec<String>>,
    writes: Vec<(String, String)>,
    fail_writes: HashMap<String, usize>,
}
impl MockState {
    fn clear_writes(&mut self) {
        self.writes.clear();
    }
    fn write_paths(&self) -> Vec<&str> {
        self.writes.iter().map(|(p, _)| p.as_str()).collect()
    }
}
#[derive(Clone)]
struct MockBackend {
    state: Rc<RefCell<MockState>>,
}
impl MockBackend {
    fn new() -> (Self, Rc<RefCell<MockState>>) {
        let state = Rc::new(RefCell::new(MockState::default()));
        (
            MockBackend {
                state: state.clone(),
            },
            state,
        )
    }
}
impl Backend for MockBackend {
    fn read(&mut self, path: &str) -> Result<String, String> {
        self.state
            .borrow()
            .files
            .get(path)
            .cloned()
            .ok_or_else(|| format!("not found: {path}"))
    }
    fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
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
        self.state.borrow_mut().files.remove(path);
        Ok(())
    }
}
fn base_sysfs(state: &Rc<RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.dirs.insert(HWMON_ROOT.into(), vec!["hwmon0".into()]);
    s.files.insert(hw("name"), "panasonic_ec\n".into());
    for (i, val) in [
        ("temp1_input", "30000"),
        ("temp2_input", "40000"),
        ("temp3_input", "41000"),
        ("temp4_input", "40000"),
        ("temp5_input", "32000"),
    ] {
        s.files.insert(hw(i), format!("{val}\n"));
    }
    s.files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    s.files.insert(hw("panasonic_heartbeat"), "0\n".into());
    s.files.insert(hw("panasonic_curve"), "cool\n".into());
    s.files.insert(hw("power1_cap"), "0\n".into());
    s.files.insert(hw("panasonic_pl1_w"), "0\n".into());
    s.files.insert(hw("panasonic_pl2_w"), "0\n".into());
    s.files.insert(hw("panasonic_vendor_perf"), "off\n".into());
    s.files.insert(
        hw("panasonic_errors"),
        "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason=none\n".into(),
    );
    s.dirs
        .insert(THERMAL_ROOT.into(), vec!["thermal_zone0".into()]);
    s.files.insert(
        format!("{THERMAL_ROOT}/thermal_zone0/type"),
        "x86_pkg_temp\n".into(),
    );
    s.files.insert(
        format!("{THERMAL_ROOT}/thermal_zone0/temp"),
        "45000\n".into(),
    );
    s.dirs
        .insert(POWER_SUPPLY_ROOT.into(), vec!["AC".into(), "BAT0".into()]);
    s.files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/type"), "Mains\n".into());
    s.files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "1\n".into());
    s.files
        .insert(format!("{POWER_SUPPLY_ROOT}/BAT0/type"), "Battery\n".into());
    s.files.insert(RAPL_ENERGY.into(), "123456789012\n".into());
    s.files.insert(RAPL_MAX.into(), "262143328850\n".into());
    s.files.insert(NO_TURBO.into(), "1\n".into());
    let kver = "7.0.0-56-generic";
    s.files
        .insert("/proc/sys/kernel/osrelease".into(), format!("{kver}\n"));
    s.dirs.insert("/sys/module/panasonic_ec".into(), Vec::new());
    s.files.insert(
        "/sys/module/panasonic_ec/srcversion".into(),
        "7B7E06B9BE1E882C9734FB3\n".into(),
    );
    s.files.insert(
        format!("/lib/modules/{kver}/updates/dkms/panasonic-ec.ko.zst"),
        "mock-module\n".into(),
    );
    s.files.insert(
        format!("/lib/modules/{kver}/build/Makefile"),
        "# mock kernel build\n".into(),
    );
    s.files.insert(
        "/usr/src/panasonic-ec-2.1.4/dkms.conf".into(),
        "PACKAGE_NAME=\"panasonic-ec\"\nPACKAGE_VERSION=\"2.1.4\"\n".into(),
    );
    s.files.insert(
        format!("/var/lib/dkms/panasonic-ec/2.1.4/{kver}/x86_64/module/panasonic-ec.ko.zst"),
        "mock-module\n".into(),
    );
    s.dirs.insert(
        "/var/lib/dkms/panasonic-ec".into(),
        vec!["2.1.4".into(), format!("kernel-{kver}-x86_64")],
    );
    s.dirs
        .insert("/usr/src".into(), vec!["panasonic-ec-2.1.4".into()]);
    s.files.insert(
        "/etc/kernel/postinst.d/dkms".into(),
        "mock dkms hook\n".into(),
    );
    s.files.insert(
        "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c".into(),
        "\u{6}\0\0\0\0".into(),
    );
    s.files.insert(
        "/sys/firmware/efi/efivars/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c".into(),
        "\u{6}\0\0\0\u{1}".into(),
    );
}
fn mock_base() -> (MockBackend, Rc<RefCell<MockState>>) {
    let (backend, state) = MockBackend::new();
    base_sysfs(&state);
    (backend, state)
}
fn tmp_paths(tag: &str) -> (PathBuf, Paths) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("sv-io-test-{}-{tag}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("temp dir");
    let paths = Paths::new(
        dir.join("config.toml").to_string_lossy(),
        dir.join("state.json").to_string_lossy(),
    );
    (dir, paths)
}
fn install_config(state: &Rc<RefCell<MockState>>, paths: &Paths, cfg: &Config) {
    let text = cfg.to_toml();
    state
        .borrow_mut()
        .files
        .insert(paths.config.clone(), text.clone());
    fs::write(&paths.config, text).expect("write config");
}
fn install_config_text(state: &Rc<RefCell<MockState>>, paths: &Paths, text: &str) {
    state
        .borrow_mut()
        .files
        .insert(paths.config.clone(), text.to_string());
    fs::write(&paths.config, text).expect("write config");
}
fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}
fn get<'a>(j: &'a Json, key: &str) -> &'a Json {
    if let Json::Obj(entries) = j {
        for (k, v) in entries {
            if k == key {
                return v;
            }
        }
    }
    panic!("missing json key {key} in {j}");
}
fn as_str(j: &Json) -> &str {
    if let Json::Str(s) = j {
        s
    } else {
        panic!("not string: {j}")
    }
}
fn as_bool(j: &Json) -> bool {
    if let Json::Bool(b) = j {
        *b
    } else {
        panic!("not bool: {j}")
    }
}
fn as_i64(j: &Json) -> i64 {
    if let Json::Num(n) = j {
        *n
    } else {
        panic!("not num: {j}")
    }
}
fn state_file_json(paths: &Paths) -> Json {
    read_state(&paths.state)
        .expect("state read")
        .expect("state present")
}
#[test]
fn telemetry_parses_all_sources_and_missing_sensors() {
    let (mut backend, state) = mock_base();
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp1_input"), "26750\n".into());
        s.files.insert(hw("temp2_input"), "35000\n".into());
        s.files.insert(hw("temp3_input"), "36500\n".into());
        s.files.insert(hw("temp4_input"), "40500\n".into());
        s.files.insert(hw("temp5_input"), "31500\n".into());
        s.files
            .insert(hw("panasonic_ownership"), "managed\n".into());
        s.files.insert(hw("panasonic_heartbeat"), "1\n".into());
        s.files.insert(hw("panasonic_curve"), "quiet\n".into());
        s.files.insert(hw("power1_cap"), "15000000\n".into());
        s.files.insert(
            hw("panasonic_errors"),
            "acpi_errors=2\ninvalid_temp=1\nwatchdog_timeouts=3\nthermal_trips=4\ndie_source=degraded\nlast_reason=thermal\n".into(),
        );
        s.dirs.insert(
            THERMAL_ROOT.into(),
            vec!["thermal_zone0".into(), "thermal_zone1".into()],
        );
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/type"),
            "TCPU\n".into(),
        );
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone0/temp"),
            "41000\n".into(),
        );
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone1/type"),
            "x86_pkg_temp\n".into(),
        );
        s.files.insert(
            format!("{THERMAL_ROOT}/thermal_zone1/temp"),
            "43500\n".into(),
        );
        s.files
            .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "0\n".into());
        s.files.insert(NO_TURBO.into(), "1\n".into());
        s.files.insert(PPD_PID.into(), "123\n".into());
    }
    let hwmon = discover_hwmon(&mut backend).expect("hwmon");
    assert_eq!(hwmon, HW);
    let t = read_telemetry(&mut backend, Some(&hwmon));
    assert_eq!(
        t.temps_mc,
        [
            Some(26750),
            Some(35000),
            Some(36500),
            Some(40500),
            Some(31500)
        ]
    );
    assert_eq!(t.skin_c, Some(36.5));
    assert_eq!(t.vr_c, Some(40.5));
    assert_eq!(t.die_c, Some(43.5));
    assert_eq!(t.ownership.as_deref(), Some("managed"));
    assert_eq!(t.heartbeat, Some(1));
    assert_eq!(t.observed_curve, Some(Curve::Quiet));
    assert_eq!(t.observed_pl_uw, Some(15_000_000));
    assert_eq!(t.errors.acpi_errors, Some(2));
    assert_eq!(t.errors.invalid_temp, Some(1));
    assert_eq!(t.errors.watchdog_timeouts, Some(3));
    assert_eq!(t.errors.thermal_trips, Some(4));
    assert_eq!(t.errors.die_source.as_deref(), Some("degraded"));
    assert_eq!(t.errors.last_reason.as_deref(), Some("thermal"));
    assert_eq!(t.rapl_energy_uj, Some(123_456_789_012));
    assert_eq!(t.rapl_max_uj, Some(262_143_328_850));
    assert_eq!(t.on_battery, Some(true));
    assert!(t.battery_present);
    assert!(t.ppd_maybe);
    assert_eq!(t.no_turbo, Some(1));

    let t_none = read_telemetry(&mut backend, None);
    assert!(t_none.hwmon.is_none());
    assert!(t_none.temps_mc.iter().all(Option::is_none));
    assert_eq!(t_none.die_c, Some(43.5));
    assert_eq!(t_none.on_battery, Some(true));
    assert!(!t_none.all_temps_missing());

    let (mut backend2, state2) = MockBackend::new();
    state2
        .borrow_mut()
        .dirs
        .insert(THERMAL_ROOT.into(), Vec::new());
    let t_empty = read_telemetry(&mut backend2, Some(HW));
    assert!(t_empty.all_temps_missing());
    assert_eq!(t_empty.on_battery, None);
    assert_eq!(t_empty.errors.acpi_errors, None);
    let partial = sv::sysfs::parse_panasonic_errors("acpi_errors=5\ninvalid_temp=1\n");
    assert_eq!(partial.acpi_errors, Some(5));
    assert_eq!(partial.invalid_temp, Some(1));
    assert_eq!(partial.watchdog_timeouts, None);
    assert_eq!(partial.die_source, None);
}
#[test]
fn sysfs_writers_validate_and_manual_fan_order() {
    let (mut b, state) = MockBackend::new();
    write_manual_fan(&mut b, HW, 50).expect("manual fan");
    assert_eq!(
        state.borrow().writes,
        vec![
            (hw("pwm1_enable"), "1\n".to_string()),
            (hw("pwm1"), "50\n".to_string())
        ]
    );
    state.borrow_mut().clear_writes();
    assert!(write_manual_fan(&mut b, HW, 0).is_err());
    assert!(write_manual_fan(&mut b, HW, 101).is_err());
    assert!(state.borrow().writes.is_empty());
    release_fan(&mut b, HW).expect("release");
    assert_eq!(state.borrow().writes, vec![(hw("pwm1"), "0\n".to_string())]);
    state.borrow_mut().clear_writes();
    write_pl_watts(&mut b, HW, 3).expect("pl 3");
    write_pl_watts(&mut b, HW, 20).expect("pl 20");
    assert_eq!(
        state.borrow().writes,
        vec![
            (hw("power1_cap"), "3000000\n".to_string()),
            (hw("power1_cap"), "20000000\n".to_string())
        ]
    );
    state.borrow_mut().clear_writes();
    for bad in [0u8, 2, 21, 255] {
        assert!(write_pl_watts(&mut b, HW, bad).is_err());
    }
    assert!(state.borrow().writes.is_empty());
    write_no_turbo(&mut b, 0).expect("no_turbo 0");
    write_no_turbo(&mut b, 1).expect("no_turbo 1");
    assert_eq!(
        state.borrow().writes,
        vec![
            (NO_TURBO.to_string(), "0\n".to_string()),
            (NO_TURBO.to_string(), "1\n".to_string())
        ]
    );
    state.borrow_mut().clear_writes();
    assert!(write_no_turbo(&mut b, 2).is_err());
    assert!(write_ownership(&mut b, HW, "bogus").is_err());
    assert!(write_heartbeat(&mut b, HW, 2).is_err());
    assert!(state.borrow().writes.is_empty());
    write_ownership(&mut b, HW, "managed").expect("ownership");
    write_heartbeat(&mut b, HW, 1).expect("heartbeat");
    write_curve(&mut b, HW, Curve::Quiet).expect("curve");
    assert_eq!(
        state.borrow().writes,
        vec![
            (hw("panasonic_ownership"), "managed\n".to_string()),
            (hw("panasonic_heartbeat"), "1\n".to_string()),
            (hw("panasonic_curve"), "quiet\n".to_string())
        ]
    );
}
#[test]
fn cpu_proc_stat_delta_and_rapl_parse() {
    let prev = parse_proc_stat(
        "cpu 1 2 3 4 5 6 7 8\n\
         cpu0 100 0 100 800 0 0 0 0\n\
         cpu1 0 0 0 1000 0 0 0 0\n\
         cpu2 100 0 0 900 0 0 0 0\n",
    )
    .expect("sample");
    let curr = parse_proc_stat(
        "cpu 1 2 3 4 5 6 7 8\n\
         cpu0 300 0 300 1400 0 0 0 0\n\
         cpu1 1000 0 0 1000 0 0 0 0\n\
         cpu2 700 0 0 1300 0 0 0 0\n",
    )
    .expect("sample");
    let busy = cpu_busy_delta(&prev, &curr).expect("delta");
    assert_eq!(busy.ncpu, 3);
    assert_eq!(busy.busy_cores, 2);
    assert!((busy.avg_pct - (40.0 + 100.0 + 60.0) / 3.0).abs() < 0.01);
    assert!(parse_proc_stat("no cpu lines").is_none());
    assert!(parse_proc_stat("cpu0 1 2 3").is_none());
    let (mut b, state) = MockBackend::new();
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), "cpu0 100 0 100 800 0 0 0 0\n".into());
    let sample = sv::sysfs::read_proc_stat(&mut b).expect("proc");
    assert_eq!(sample.per_cpu.len(), 1);
}
fn cli_reload(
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
fn cli_json_status_doctor_writes_dry_run_and_errors() {
    let (dir, paths) = tmp_paths("cli");
    let (mut backend, state) = mock_base();
    let cfg = Config {
        vendor_perf: false,
        ..Config::default()
    };
    install_config(&state, &paths, &cfg);
    let (reloads, mut reload) = cli_reload(state.clone(), paths.clone());

    let r: CliResult = execute(
        &args(&["status", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = Json::parse(&r.stdout).expect("status json");
    assert_eq!(as_i64(get(&out, "schema_version")), 1);
    assert!(as_bool(get(&out, "ok")));
    assert_eq!(as_str(get(&out, "command")), "status");
    let data = get(&out, "data");
    assert_eq!(as_str(get(get(data, "config"), "tier")), "auto");
    assert_eq!(as_str(get(get(data, "telemetry"), "ownership")), "firmware");
    assert_eq!(
        as_i64(get(get(data, "telemetry"), "rapl_energy_uj")),
        123_456_789_012
    );
    assert!(matches!(get(data, "state"), Json::Null));
    fs::write(
        &paths.state,
        "{\"schema_version\":1,\"phase\":\"managed\"}\n",
    )
    .expect("write state");

    let r = execute(
        &args(&["doctor", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    let out = Json::parse(&r.stdout).expect("doctor json");
    let data = get(&out, "data");
    assert!(as_bool(get(data, "healthy")));
    assert!(as_bool(get(get(data, "checks"), "rapl")));
    assert!(!as_bool(get(data, "ppd_maybe")));

    let r = execute(
        &args(&["tier", "performance", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert_eq!(reloads.get(), 1);
    let out = Json::parse(&r.stdout).expect("tier json");
    assert_eq!(as_str(get(get(&out, "data"), "action")), "tier");
    assert!(!as_bool(get(get(&out, "data"), "dry_run")));
    assert_eq!(
        as_str(get(get(get(&out, "data"), "config"), "tier")),
        "performance"
    );
    assert_eq!(
        Config::load(&paths.config).expect("cfg").tier,
        TierIntent::Fixed(Tier::Performance)
    );

    let r = execute(
        &args(&["--json", "fan", "percent", "55"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert_eq!(reloads.get(), 2);
    assert_eq!(
        Config::load(&paths.config).expect("cfg").fan,
        FanMode::Percent(55)
    );
    let out = Json::parse(&r.stdout).expect("fan json");
    let fan = get(get(get(&out, "data"), "config"), "fan");
    assert_eq!(as_str(get(fan, "mode")), "percent");
    assert_eq!(as_i64(get(fan, "percent")), 55);

    for (cmd, arg) in [("pl", "12"), ("turbo", "on"), ("firmware", "on")] {
        let r = execute(
            &args(&[cmd, arg, "--json"]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 0, "{cmd} stderr={}", r.stderr);
    }
    assert_eq!(reloads.get(), 5);
    let cfg = Config::load(&paths.config).expect("cfg");
    assert_eq!(cfg.pl, PlMode::Manual(12));
    assert_eq!(cfg.turbo, TurboMode::On);
    assert!(cfg.firmware_handback);

    let before = fs::read_to_string(&paths.config).expect("read");
    let r = execute(
        &args(&["pl", "9", "--dry-run", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 0, "stderr={}", r.stderr);
    assert_eq!(reloads.get(), 5);
    assert_eq!(fs::read_to_string(&paths.config).expect("read"), before);
    let out = Json::parse(&r.stdout).expect("dry json");
    assert!(as_bool(get(get(&out, "data"), "dry_run")));
    let dry_pl = get(get(get(&out, "data"), "config"), "pl");
    assert_eq!(as_i64(get(dry_pl, "watts")), 9);

    for bad in ["0", "255", "21", "abc"] {
        let r = execute(
            &args(&["pl", bad, "--json"]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 2, "pl {bad}");
        let out = Json::parse(&r.stdout).expect("err json");
        assert!(!as_bool(get(&out, "ok")));
        assert_eq!(as_str(get(&out, "command")), "pl");
        assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_argument");
    }
    for bad in ["0", "101"] {
        let r = execute(
            &args(&["fan", "percent", bad, "--json"]),
            &mut backend,
            &paths,
            &mut reload,
        );
        assert_eq!(r.exit_code, 2);
        assert_eq!(
            as_str(get(&Json::parse(&r.stdout).expect("j"), "command")),
            "fan"
        );
    }
    let r = execute(
        &args(&["bogus", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    assert_eq!(
        as_str(get(get(&Json::parse(&r.stdout).unwrap(), "error"), "code")),
        "invalid_argument"
    );
    let r = execute(&args(&["pl", "0"]), &mut backend, &paths, &mut reload);
    assert_eq!(r.exit_code, 2);
    assert!(r.stdout.is_empty());
    assert!(r.stderr.contains("error:"));
    assert_eq!(reloads.get(), 5);
    assert_eq!(fs::read_to_string(&paths.config).expect("read"), before);

    let invalid = "[pl]\nmode = \"manual\"\nwatts = 0\n";
    install_config_text(&state, &paths, invalid);
    let r = execute(
        &args(&["pl", "10", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 2);
    let out = Json::parse(&r.stdout).expect("invalid cfg json");
    assert_eq!(as_str(get(get(&out, "error"), "code")), "invalid_config");
    assert_eq!(fs::read_to_string(&paths.config).expect("read"), invalid);
    assert_eq!(reloads.get(), 5);

    let manual_cfg = Config {
        vendor_perf: false,
        ..Config::default()
    };
    install_config(&state, &paths, &manual_cfg);
    let mut failing_reload = || Err::<(), String>("boom".to_string());
    let r = execute(
        &args(&["pl", "8", "--json"]),
        &mut backend,
        &paths,
        &mut failing_reload,
    );
    assert_eq!(r.exit_code, 3);
    assert_eq!(
        as_str(get(get(&Json::parse(&r.stdout).unwrap(), "error"), "code")),
        "reload_failed"
    );
    assert_eq!(
        Config::load(&paths.config).expect("written").pl,
        PlMode::Manual(8)
    );
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn cli_doctor_unhealthy_with_ppd_reported() {
    let (dir, paths) = tmp_paths("doctor");
    let (mut backend, state) = mock_base();
    let cfg = Config::default();
    install_config(&state, &paths, &cfg);
    let mut s = state.borrow_mut();
    s.files.remove(NO_TURBO);
    s.files.insert(PPD_PID.into(), "999\n".into());
    drop(s);
    let mut reload = || Ok::<(), String>(());
    let r = execute(
        &args(&["doctor", "--json"]),
        &mut backend,
        &paths,
        &mut reload,
    );
    assert_eq!(r.exit_code, 1);
    let out = Json::parse(&r.stdout).expect("doctor");
    assert!(as_bool(get(&out, "ok")));
    let data = get(&out, "data");
    assert!(!as_bool(get(data, "healthy")));
    assert!(as_bool(get(data, "ppd_maybe")));
    assert!(!as_bool(get(get(data, "checks"), "no_turbo")));
    assert!(as_bool(get(get(data, "checks"), "config")));
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn json_parser_roundtrip_escapes_and_errors() {
    let parsed = Json::parse(
        r#" { "s": "a\"b\\c\/\n\r\t\b\f\u0041", "n": -42, "f": 1.25, "t": true, "z": null, "a": [1, false, "x"] } "#,
    )
    .expect("parse");
    assert_eq!(as_str(get(&parsed, "s")), "a\"b\\c/\n\r\t\u{08}\u{0c}A");
    assert_eq!(as_i64(get(&parsed, "n")), -42);
    assert_eq!(get(&parsed, "f"), &Json::Float(1.25));
    assert!(as_bool(get(&parsed, "t")));
    assert!(matches!(get(&parsed, "z"), Json::Null));
    assert_eq!(
        get(&parsed, "a"),
        &Json::Arr(vec![Json::Num(1), Json::Bool(false), Json::Str("x".into())])
    );
    let text = parsed.to_string();
    assert_eq!(Json::parse(&text).expect("roundtrip"), parsed);
    let escaped = Json::Str("a\"b\\c\n\r\t\u{08}\u{0c}\u{01}".into()).to_string();
    assert_eq!(
        Json::parse(&escaped).expect("esc roundtrip"),
        Json::Str("a\"b\\c\n\r\t\u{08}\u{0c}\u{01}".into())
    );
    assert!(Json::parse("").is_err());
    assert!(Json::parse("{\"a\":1} trailing").is_err());
    assert!(Json::parse("\"unterminated").is_err());
    assert!(Json::parse("\"bad\\q\"").is_err());
    assert!(Json::parse("{\"a\" 1}").is_err());
    assert!(Json::parse("").is_err());
}
fn daemon_fixture(
    tag: &str,
    cfg: &Config,
) -> (PathBuf, Paths, MockBackend, Rc<RefCell<MockState>>) {
    let (dir, paths) = tmp_paths(tag);
    let (backend, state) = mock_base();
    install_config(&state, &paths, cfg);
    (dir, paths, backend, state)
}
#[test]
fn daemon_start_tick_reload_drift_and_sensor_loss() {
    let cfg = Config {
        fan: FanMode::Auto,
        vendor_perf: false,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("daemon-basic", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(d.phase(), Phase::Managed);
    assert_eq!(d.hwmon(), HW);
    {
        let s = state.borrow();
        let writes = &s.writes;
        assert_eq!(
            writes[0],
            (hw("panasonic_ownership"), "managed\n".to_string())
        );
        assert_eq!(writes[1], (hw("panasonic_heartbeat"), "1\n".to_string()));
        assert!(
            writes
                .iter()
                .any(|(p, v)| p == &hw("panasonic_curve") && v == "cool\n")
        );
        assert!(
            writes
                .iter()
                .any(|(p, v)| p == &hw("panasonic_pl1_w") && v == "17\n")
        );
        assert!(
            writes
                .iter()
                .any(|(p, v)| p == &hw("panasonic_pl2_w") && v == "17\n")
        );
        assert!(
            writes
                .iter()
                .any(|(p, v)| p.as_str() == NO_TURBO && v == "0\n")
        );
    }
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "managed");
    assert_eq!(as_str(get(&st, "effective_tier")), "balanced");
    assert_eq!(as_i64(get(&st, "pl_w")), 17);
    assert!(as_bool(get(&st, "heartbeat_ok")));
    state.borrow_mut().clear_writes();
    d.tick_at(1).expect("tick1");
    assert_eq!(
        state.borrow().write_paths(),
        vec![hw("panasonic_heartbeat").as_str()]
    );
    state.borrow_mut().clear_writes();
    d.tick_at(2).expect("tick2");
    assert_eq!(
        state.borrow().write_paths(),
        vec![hw("panasonic_heartbeat").as_str()]
    );
    assert_eq!(as_i64(get(&state_file_json(&paths), "timestamp")), 2);

    let mut next = Config {
        fan: FanMode::Auto,
        vendor_perf: false,
        ..Config::default()
    };
    next.set_fan(FanMode::Percent(55)).unwrap();
    next.set_pl(PlMode::Manual(12)).unwrap();
    install_config(&state, &paths, &next);
    state.borrow_mut().clear_writes();
    d.reload_at(10).expect("reload");
    {
        let borrowed = state.borrow();
        let paths_written = borrowed.write_paths();
        assert_eq!(paths_written[0], hw("panasonic_ownership"));
        assert!(paths_written.contains(&hw("panasonic_heartbeat").as_str()));
        assert!(paths_written.contains(&hw("pwm1_enable").as_str()));
        assert!(paths_written.contains(&hw("pwm1").as_str()));
        assert!(paths_written.contains(&hw("panasonic_pl1_w").as_str()));
        assert!(paths_written.contains(&hw("panasonic_pl2_w").as_str()));
    }
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "managed\n"
    );
    assert_eq!(d.config().fan, FanMode::Percent(55));
    assert_eq!(d.config().pl, PlMode::Manual(12));
    assert_eq!(d.phase(), Phase::Managed);
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "fan")), "manual:55");
    assert_eq!(as_i64(get(&st, "pl_w")), 12);

    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    d.tick_at(20).expect("drift tick");
    assert_eq!(d.drift_count(), 1);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "managed\n"
    );
    assert_eq!(as_i64(get(&state_file_json(&paths), "drift_count")), 1);

    let mut handback = next.clone();
    handback.set_firmware_handback(true).unwrap();
    install_config(&state, &paths, &handback);
    state.borrow_mut().clear_writes();
    d.reload_at(30).expect("reload handback");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_eq!(
        state.borrow().writes,
        vec![(hw("panasonic_ownership"), "firmware\n".to_string())]
    );
    assert_eq!(as_str(get(&state_file_json(&paths), "phase")), "firmware");

    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn daemon_handback_start_sensor_loss_failure_and_shutdown() {
    let mut cfg = Config::default();
    cfg.set_firmware_handback(true).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("daemon-handback", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start handback");
    assert_eq!(d.phase(), Phase::Firmware);
    assert!(state.borrow().writes.is_empty());
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_heartbeat"))
            .unwrap(),
        "0\n"
    );
    assert!(d.tick_at(1).is_err());
    d.shutdown(2).expect("shutdown");
    assert_eq!(d.phase(), Phase::Stopped);
    let _ = fs::remove_dir_all(&dir);

    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Percent(80)).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("daemon-sensor-loss", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start manual fan");
    assert!(state.borrow().files.get(&hw("pwm1")).map(|v| v.as_str()) == Some("80\n"));
    for i in 1..=5 {
        state
            .borrow_mut()
            .files
            .remove(&format!("{HW}/temp{i}_input"));
    }
    state
        .borrow_mut()
        .files
        .remove(&format!("{THERMAL_ROOT}/thermal_zone0/temp"));
    state.borrow_mut().clear_writes();
    d.tick_at(1).expect("lost tick");
    // F-001: missing sensors while Managed hold FIRMWARE immediately and emit no
    // curve/PL/manual/no_turbo control writes (only heartbeat + ownership handback).
    let writes = state.borrow().writes.clone();
    assert!(
        writes
            .iter()
            .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "firmware\n" })
    );
    for (p, v) in &writes {
        let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
            || (p == &hw("panasonic_ownership") && v == "firmware\n");
        assert!(
            allowed,
            "unexpected control write on lost sensors: {p}={v:?}"
        );
    }
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "ownership")), "firmware");
    assert!(!as_bool(get(&st, "heartbeat_ok")));
    assert!(
        as_str(get(&st, "last_error")).contains("safety hold: temperatures"),
        "{}",
        as_str(get(&st, "last_error"))
    );
    state.borrow_mut().clear_writes();
    d.shutdown(2).expect("shutdown");
    assert_eq!(d.phase(), Phase::Stopped);
    assert!(state.borrow().writes.is_empty());
    assert_eq!(as_str(get(&state_file_json(&paths), "phase")), "stopped");
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    let _ = fs::remove_dir_all(&dir);

    let cfg = Config::default();
    let (dir, paths, backend, state) = daemon_fixture("daemon-fail", &cfg);
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_curve"), 1);
    let err = match Daemon::start(backend, paths.clone(), 0) {
        Ok(_) => panic!("expected start failure"),
        Err(e) => e,
    };
    assert!(err.to_string().contains("panasonic_curve"));
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert!(as_str(get(&st, "last_error")).contains("panasonic_curve"));
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );

    state.borrow_mut().fail_writes.clear();
    let (dir2, paths2, backend2, state2) = daemon_fixture("daemon-tick-fail", &Config::default());
    let mut d = Daemon::start(backend2, paths2.clone(), 0).expect("start");
    state2.borrow_mut().clear_writes();
    state2
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_heartbeat"), usize::MAX);
    let err = d.tick_at(1).expect_err("tick failure");
    assert!(err.to_string().contains("heartbeat"));
    assert_eq!(d.phase(), Phase::Error);
    assert_eq!(
        state2.borrow().writes,
        vec![(hw("panasonic_ownership"), "firmware\n".to_string())]
    );
    let st = state_file_json(&paths2);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert!(as_str(get(&st, "last_error")).contains("heartbeat"));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&dir2);

    let (dir, paths, backend, state) = daemon_fixture("daemon-reload-invalid", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    install_config_text(&state, &paths, "[pl]\nmode = \"manual\"\nwatts = 0\n");
    state.borrow_mut().clear_writes();
    let err = d.reload_at(10).expect_err("reload invalid");
    assert!(err.to_string().contains("invalid config"));
    assert_eq!(
        state.borrow().writes,
        vec![(hw("panasonic_ownership"), "firmware\n".to_string())]
    );
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert!(as_str(get(&st, "last_error")).contains("invalid config"));
    install_config(&state, &paths, &Config::default());
    state.borrow_mut().clear_writes();
    d.reload_at(20).expect("recover reload");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n")
    );
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn daemon_start_errors_state_only_and_cpu_busy_auto_tier() {
    let (dir, paths) = tmp_paths("daemon-err");
    let (backend, state) = mock_base();
    install_config_text(&state, &paths, "[sv]\nversion = 2\n");
    assert!(Daemon::start(backend, paths.clone(), 5).is_err());
    assert!(state.borrow().writes.is_empty());
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "error");
    assert!(as_str(get(&st, "last_error")).contains("unsupported version"));
    assert_eq!(as_i64(get(&st, "timestamp")), 5);
    let _ = fs::remove_dir_all(&dir);

    let (dir, paths) = tmp_paths("daemon-nohwmon");
    let (backend, state) = MockBackend::new();
    install_config(&state, &paths, &Config::default());
    assert!(Daemon::start(backend, paths.clone(), 6).is_err());
    assert!(state.borrow().writes.is_empty());
    let _ = fs::remove_dir_all(&dir);

    let (dir, paths, backend, state) = daemon_fixture("daemon-cpu", &Config::default());
    let proc_text = |g: u64| -> String {
        (0..4)
            .map(|i| format!("cpu{i} {} 0 0 {} 0 0 0 0\n", g * 80, g * 20))
            .collect()
    };
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(2));
    d.tick_at(1).expect("tick 1");
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(3));
    d.tick_at(11).expect("tick 11");
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "effective_tier")), "performance");
    assert_eq!(as_i64(get(&st, "pl_w")), 20);
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "20\n"
    );
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn fs_backend_tempdir_and_state_read_missing() {
    let (dir, paths) = tmp_paths("fsbackend");
    let mut b = FsBackend::new();
    assert!(!b.exists(&paths.config));
    b.write(&paths.config, "hello").expect("write");
    assert!(b.exists(&paths.config));
    assert_eq!(b.read(&paths.config).expect("read"), "hello");
    b.write(&dir.join("b.txt").to_string_lossy(), "b")
        .expect("write b");
    b.write(&dir.join("a.txt").to_string_lossy(), "a")
        .expect("write a");
    let names = b.list(&dir.to_string_lossy());
    assert!(names.windows(2).all(|w| w[0] <= w[1]));
    assert!(names.contains(&"config.toml".to_string()));
    assert!(b.read(&dir.join("missing").to_string_lossy()).is_err());
    assert_eq!(read_state(&paths.state).expect("missing state ok"), None);
    fs::write(&paths.state, "{\"a\":1}").expect("write state");
    assert_eq!(
        read_state(&paths.state).expect("state").unwrap(),
        Json::parse("{\"a\":1}").unwrap()
    );
    fs::write(&paths.state, "{bad").expect("write bad");
    assert!(read_state(&paths.state).is_err());
    let _ = fs::remove_dir_all(&dir);
}

fn manual_fan_pl_config() -> Config {
    let mut cfg = Config {
        vendor_perf: false,
        ..Config::default()
    };
    cfg.set_fan(FanMode::Percent(80)).unwrap();
    cfg.set_pl(PlMode::Manual(12)).unwrap();
    cfg
}
fn simulate_takeover(state: &Rc<RefCell<MockState>>) {
    let mut s = state.borrow_mut();
    s.files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    s.files.insert(hw("panasonic_curve"), "cool\n".into());
    s.files.insert(hw("power1_cap"), "0\n".into());
    s.files.insert(hw("pwm1"), "0\n".into());
    s.files.insert(hw("pwm1_enable"), "2\n".into());
    s.files.insert(hw("panasonic_heartbeat"), "0\n".into());
    s.clear_writes();
}
#[test]
fn drift_reapplies_manual_fan_and_pl_with_single_drift() {
    let cfg = manual_fan_pl_config();
    let (dir, paths, backend, state) = daemon_fixture("drift-reapply", &cfg);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    simulate_takeover(&state);
    d.tick_at(1).expect("drift tick");
    assert_eq!(d.drift_count(), 1);
    {
        let s = state.borrow();
        let writes = &s.writes;
        assert_eq!(
            writes
                .iter()
                .filter(|(p, _)| p == &hw("panasonic_ownership"))
                .count(),
            1
        );
        assert!(writes.contains(&(hw("panasonic_ownership"), "managed\n".into())));
        assert!(
            writes
                .iter()
                .any(|(p, v)| p == &hw("panasonic_heartbeat") && v == "1\n")
        );
        let en = writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1_enable") && v == "1\n")
            .expect("pwm1_enable");
        let pwm = writes
            .iter()
            .position(|(p, v)| p == &hw("pwm1") && v == "80\n")
            .expect("pwm1");
        assert!(en < pwm);
        assert!(writes.contains(&(hw("panasonic_pl1_w"), "12\n".into())));
        assert!(writes.contains(&(hw("panasonic_pl2_w"), "12\n".into())));
        assert!(
            writes
                .iter()
                .any(|(p, v)| p.as_str() == NO_TURBO && v == "0\n")
        );
    }
    assert_eq!(as_i64(get(&state_file_json(&paths), "drift_count")), 1);
    assert_eq!(state.borrow().files.get(&hw("pwm1")).unwrap(), "80\n");
    let _ = fs::remove_dir_all(&dir);

    let cfg2 = manual_fan_pl_config();
    let (dir, paths, backend, state) = daemon_fixture("drift-reapply-hbfail", &cfg2);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    simulate_takeover(&state);
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_heartbeat"), 1);
    d.tick_at(2).expect("heartbeat drift tick");
    assert_eq!(d.drift_count(), 1);
    {
        let s = state.borrow();
        let writes = &s.writes;
        assert_eq!(
            writes
                .iter()
                .filter(|(p, _)| p == &hw("panasonic_ownership"))
                .count(),
            1
        );
        assert!(writes.contains(&(hw("panasonic_ownership"), "managed\n".into())));
        assert!(
            writes
                .iter()
                .any(|(p, v)| p == &hw("panasonic_heartbeat") && v == "1\n")
        );
        assert!(writes.contains(&(hw("pwm1_enable"), "1\n".into())));
        assert!(writes.contains(&(hw("pwm1"), "80\n".into())));
        assert!(writes.contains(&(hw("panasonic_pl1_w"), "12\n".into())));
        assert!(writes.contains(&(hw("panasonic_pl2_w"), "12\n".into())));
    }
    assert_eq!(as_i64(get(&state_file_json(&paths), "drift_count")), 1);
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn state_write_failure_triggers_handback() {
    let (dir, mut paths) = tmp_paths("state-fail");
    let (backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    paths.state = dir
        .join("missing-parent")
        .join("state.json")
        .to_string_lossy()
        .to_string();
    let err = match Daemon::start(backend, paths.clone(), 7) {
        Ok(_) => panic!("expected start failure"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("state write failed"), "{err}");
    {
        let s = state.borrow();
        let writes = &s.writes;
        assert!(writes.contains(&(hw("panasonic_ownership"), "managed\n".into())));
        assert!(writes.iter().any(|(p, _)| p == &hw("panasonic_pl1_w")));
        assert_eq!(
            writes.last(),
            Some(&(hw("panasonic_ownership"), "firmware\n".to_string()))
        );
    }
    assert_eq!(read_state(&paths.state).expect("missing state"), None);
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn missing_skin_safety_holds_firmware_and_recovers() {
    let mut cfg = Config::default();
    cfg.set_fan(FanMode::Percent(80)).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("skin-loss", &cfg);
    let proc_text = |g: u64| -> String {
        (0..4)
            .map(|i| format!("cpu{i} {} 0 0 {} 0 0 0 0\n", g * 80, g * 20))
            .collect()
    };
    state
        .borrow_mut()
        .files
        .insert(PROC_STAT.into(), proc_text(1));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    {
        let mut s = state.borrow_mut();
        s.files.remove(&hw("temp2_input"));
        s.files.remove(&hw("temp3_input"));
        s.files.insert(PROC_STAT.into(), proc_text(2));
        s.clear_writes();
    }
    d.tick_at(1).expect("loss tick 1");
    {
        let s = state.borrow();
        let writes = &s.writes;
        assert!(
            writes
                .iter()
                .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "firmware\n" })
        );
        for (p, v) in writes {
            let allowed = (p == &hw("panasonic_heartbeat") && v == "1\n")
                || (p == &hw("panasonic_ownership") && v == "firmware\n");
            assert!(
                allowed,
                "unexpected control write on missing skin: {p}={v:?}"
            );
        }
    }
    let st = state_file_json(&paths);
    assert_eq!(as_str(get(&st, "phase")), "firmware");
    assert_eq!(as_str(get(&st, "ownership")), "firmware");
    assert!(!as_bool(get(&st, "heartbeat_ok")));
    assert!(
        as_str(get(&st, "last_error")).contains("safety hold: temperatures"),
        "{}",
        as_str(get(&st, "last_error"))
    );
    assert_eq!(as_str(get(&st, "effective_tier")), "balanced");
    {
        let mut s = state.borrow_mut();
        s.files.insert(PROC_STAT.into(), proc_text(3));
        s.clear_writes();
    }
    assert!(d.tick_at(11).is_err(), "firmware hold rejects tick");
    assert!(state.borrow().writes.is_empty());
    {
        let mut s = state.borrow_mut();
        s.files.insert(hw("temp2_input"), "40000\n".into());
        s.files.insert(hw("temp3_input"), "41000\n".into());
        s.clear_writes();
    }
    d.reload_at(12).expect("reload with restored skin");
    assert_eq!(as_str(get(&state_file_json(&paths), "phase")), "managed");
    {
        let s = state.borrow();
        let writes = &s.writes;
        assert!(writes.contains(&(hw("pwm1_enable"), "1\n".into())));
        assert!(writes.contains(&(hw("pwm1"), "80\n".into())));
    }
    assert_eq!(as_str(get(&state_file_json(&paths), "fan")), "manual:80");
    let _ = fs::remove_dir_all(&dir);
}
#[test]
fn atomic_writes_set_0644_permissions() {
    let (dir, paths) = tmp_paths("perms");
    Config::default()
        .write_atomic(&paths.config)
        .expect("config write");
    let cfg_mode = fs::metadata(&paths.config)
        .expect("config meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(cfg_mode, 0o644);
    write_state_atomic(&paths.state, &Json::obj([("schema_version", Json::Num(1))]))
        .expect("state write");
    let state_mode = fs::metadata(&paths.state)
        .expect("state meta")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(state_mode, 0o644);
    let _ = fs::remove_dir_all(&dir);
}

fn error_text(
    acpi: i64,
    invalid: i64,
    watchdog: i64,
    thermal: i64,
    die: &str,
    reason: Option<&str>,
) -> String {
    let mut s = format!(
        "acpi_errors={acpi}\ninvalid_temp={invalid}\nwatchdog_timeouts={watchdog}\nthermal_trips={thermal}\ndie_source={die}\n"
    );
    if let Some(r) = reason {
        s.push_str(&format!("last_reason={r}\n"));
    }
    s
}
fn set_errors(state: &Rc<RefCell<MockState>>, text: &str) {
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_errors"), text.to_string());
}
fn set_temp_mc(state: &Rc<RefCell<MockState>>, name: &str, mc: i32) {
    state.borrow_mut().files.insert(hw(name), format!("{mc}\n"));
}
fn cleanup(dir: &PathBuf) {
    let _ = fs::remove_dir_all(dir);
}
#[test]
fn daemon_start_safety_gate_and_handback_idempotence() {
    let (dir, paths, backend, state) = daemon_fixture("safe-exit", &Config::default());
    set_errors(&state, &error_text(0, 0, 0, 0, "ok", Some("exit")));
    state.borrow_mut().clear_writes();
    let d = Daemon::start(backend, paths.clone(), 0).expect("clean exit start");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n")
    );
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_heartbeat") && v == "1\n")
    );
    cleanup(&dir);

    let cases: [(&str, String, &str); 7] = [
        (
            "thermal_trips",
            error_text(0, 0, 0, 1, "ok", Some("none")),
            "thermal",
        ),
        ("acpi", error_text(1, 0, 0, 0, "ok", Some("none")), "acpi"),
        (
            "watchdog",
            error_text(0, 0, 1, 0, "ok", Some("watchdog")),
            "watchdog",
        ),
        (
            "acpi_fail",
            error_text(0, 1, 0, 0, "ok", Some("acpi_fail")),
            "acpi_fail",
        ),
        (
            "unknown",
            error_text(0, 0, 0, 0, "ok", Some("weird")),
            "weird",
        ),
        (
            "degraded",
            error_text(0, 0, 0, 0, "degraded", Some("none")),
            "degraded",
        ),
        (
            "last_reason_missing",
            error_text(0, 0, 0, 0, "ok", None),
            "incomplete",
        ),
    ];
    for (tag, text, needle) in cases {
        let (dir, paths, backend, state) =
            daemon_fixture(&format!("safe-rej-{tag}"), &Config::default());
        set_errors(&state, &text);
        state.borrow_mut().clear_writes();
        let d = Daemon::start(backend, paths.clone(), 0).expect("start safety hold");
        assert_eq!(d.phase(), Phase::Firmware, "{tag}");
        assert!(
            state.borrow().writes.is_empty(),
            "{tag}: writes {:?}",
            state.borrow().writes
        );
        let st = state_file_json(&paths);
        assert_eq!(as_str(get(&st, "phase")), "firmware", "{tag}");
        assert!(
            as_str(get(&st, "last_error")).contains(needle),
            "{tag}: {}",
            as_str(get(&st, "last_error"))
        );
        cleanup(&dir);
    }
    // Clean lifecycle markers (counters 0, die ok) are auto-recoverable.
    for (tag, reason) in [
        ("suspend", "suspend"),
        ("resume", "resume"),
        ("reboot", "reboot"),
    ] {
        let (dir, paths, backend, state) =
            daemon_fixture(&format!("safe-clean-{tag}"), &Config::default());
        set_errors(&state, &error_text(0, 0, 0, 0, "ok", Some(reason)));
        let d = Daemon::start(backend, paths.clone(), 0).expect("start clean lifecycle");
        assert_eq!(d.phase(), Phase::Managed, "{tag}");
        let st = state_file_json(&paths);
        assert_eq!(as_str(get(&st, "phase")), "managed", "{tag}");
        assert!(as_bool(get(&st, "heartbeat_ok")), "{tag}");
        cleanup(&dir);
    }
    for (tag, setup) in [
        ("skin_high", 0u8),
        ("skin_missing", 1u8),
        ("vr_high", 2u8),
        ("die_high", 3u8),
        ("die_missing", 4u8),
    ] {
        let (dir, paths, backend, state) =
            daemon_fixture(&format!("safe-temp-{tag}"), &Config::default());
        match setup {
            0 => {
                set_temp_mc(&state, "temp2_input", 43000);
                set_temp_mc(&state, "temp3_input", 43000);
            }
            1 => {
                state.borrow_mut().files.remove(&hw("temp2_input"));
                state.borrow_mut().files.remove(&hw("temp3_input"));
            }
            2 => set_temp_mc(&state, "temp4_input", 52000),
            3 => {
                state.borrow_mut().files.insert(
                    format!("{THERMAL_ROOT}/thermal_zone0/temp"),
                    "90000\n".into(),
                );
            }
            _ => {
                state
                    .borrow_mut()
                    .files
                    .remove(&format!("{THERMAL_ROOT}/thermal_zone0/temp"));
            }
        }
        state.borrow_mut().clear_writes();
        let d = Daemon::start(backend, paths.clone(), 0).expect("temp safety hold");
        assert_eq!(d.phase(), Phase::Firmware, "{tag}");
        assert!(
            state.borrow().writes.is_empty(),
            "{tag}: writes {:?}",
            state.borrow().writes
        );
        assert!(
            as_str(get(&state_file_json(&paths), "last_error")).contains("temperatures"),
            "{tag}"
        );
        cleanup(&dir);
    }
    let (dir, paths, backend, state) = daemon_fixture("safe-errors-missing", &Config::default());
    state.borrow_mut().files.remove(&hw("panasonic_errors"));
    let d = Daemon::start(backend, paths.clone(), 0).expect("missing errors hold");
    assert_eq!(d.phase(), Phase::Firmware);
    assert!(state.borrow().writes.is_empty());

    let mut hb = Config::default();
    hb.set_firmware_handback(true).unwrap();
    let (dir2, paths2, backend2, state2) = daemon_fixture("handback-managed", &hb);
    state2
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "managed\n".into());
    state2.borrow_mut().clear_writes();
    let d2 = Daemon::start(backend2, paths2.clone(), 0).expect("handback from managed");
    assert_eq!(d2.phase(), Phase::Firmware);
    assert_eq!(
        state2.borrow().writes,
        vec![(hw("panasonic_ownership"), "firmware\n".to_string())]
    );
    cleanup(&dir);
    cleanup(&dir2);
}
#[test]
fn explicit_sighup_acknowledges_historical_errors_and_changes_hold() {
    let (dir, paths, backend, state) = daemon_fixture("safe-ack", &Config::default());
    set_errors(&state, &error_text(1, 0, 1, 1, "ok", Some("thermal")));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start hold");
    assert_eq!(d.phase(), Phase::Firmware);
    assert!(state.borrow().writes.is_empty());
    state.borrow_mut().clear_writes();
    d.reload_at(10).expect("explicit takeover");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n")
    );
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_heartbeat") && v == "1\n")
    );
    state.borrow_mut().clear_writes();
    d.tick_at(11).expect("acked tick");
    assert_eq!(d.phase(), Phase::Managed);
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_heartbeat") && v == "1\n")
    );
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n")
    );
    set_errors(&state, &error_text(1, 0, 1, 2, "ok", Some("thermal")));
    state.borrow_mut().clear_writes();
    let snap = d.tick_at(20).expect("changed errors hold");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_eq!(as_str(get(&snap, "phase")), "firmware");
    let writes = state.borrow().writes.clone();
    assert!(
        writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "firmware\n")
    );
    assert!(!writes.iter().any(|(p, _)| p == &hw("power1_cap")
        || p == &hw("panasonic_pl1_w")
        || p == &hw("panasonic_pl2_w")
        || p == &hw("panasonic_curve")
        || p == &hw("pwm1")
        || p == &hw("pwm1_enable")
        || p.as_str() == NO_TURBO));
    cleanup(&dir);

    let (dir, paths, backend, state) = daemon_fixture("safe-ack-drift", &Config::default());
    set_errors(&state, &error_text(0, 0, 1, 0, "ok", Some("watchdog")));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start hold");
    d.reload_at(5).expect("explicit takeover");
    assert_eq!(d.phase(), Phase::Managed);
    state
        .borrow_mut()
        .files
        .insert(hw("panasonic_ownership"), "firmware\n".into());
    state.borrow_mut().clear_writes();
    let snap = d.tick_at(6).expect("acked ownership drift holds");
    assert_eq!(d.phase(), Phase::Firmware);
    assert_eq!(as_str(get(&snap, "phase")), "firmware");
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| p == &hw("panasonic_ownership") && v == "managed\n")
    );
    cleanup(&dir);
}
#[test]
fn explicit_sighup_rejects_unsafe_temps_degraded_and_unknown() {
    type RejCase = (&'static str, String, Option<i32>, Option<i32>, Option<i32>);
    let cases: [RejCase; 5] = [
        (
            "skin_high",
            error_text(0, 0, 0, 0, "ok", Some("none")),
            Some(43000),
            None,
            None,
        ),
        (
            "vr_high",
            error_text(0, 0, 0, 0, "ok", Some("none")),
            None,
            Some(52000),
            None,
        ),
        (
            "die_high",
            error_text(0, 0, 0, 0, "ok", Some("none")),
            None,
            None,
            Some(90000),
        ),
        (
            "degraded",
            error_text(0, 0, 0, 0, "degraded", Some("none")),
            None,
            None,
            None,
        ),
        (
            "unknown_reason",
            error_text(0, 0, 0, 0, "ok", Some("weird")),
            None,
            None,
            None,
        ),
    ];
    for (tag, text, skin, vr, die) in cases {
        let (dir, paths, backend, state) =
            daemon_fixture(&format!("explicit-rej-{tag}"), &Config::default());
        set_errors(&state, &text);
        if let Some(mc) = skin {
            set_temp_mc(&state, "temp2_input", mc);
            set_temp_mc(&state, "temp3_input", mc);
        }
        if let Some(mc) = vr {
            set_temp_mc(&state, "temp4_input", mc);
        }
        if let Some(mc) = die {
            state.borrow_mut().files.insert(
                format!("{THERMAL_ROOT}/thermal_zone0/temp"),
                format!("{mc}\n"),
            );
        }
        let mut d = Daemon::start(backend, paths.clone(), 0).expect("start hold");
        assert_eq!(d.phase(), Phase::Firmware, "{tag}");
        state.borrow_mut().clear_writes();
        assert!(
            d.reload_at(10).is_err(),
            "{tag} explicit takeover should fail"
        );
        assert_eq!(d.phase(), Phase::Firmware, "{tag}");
        assert!(
            state.borrow().writes.is_empty(),
            "{tag}: writes {:?}",
            state.borrow().writes
        );
        cleanup(&dir);
    }
    let (dir, paths, backend, state) =
        daemon_fixture("explicit-rej-missing-errors", &Config::default());
    state.borrow_mut().files.remove(&hw("panasonic_errors"));
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start hold");
    state.borrow_mut().clear_writes();
    assert!(d.reload_at(10).is_err());
    assert!(state.borrow().writes.is_empty());
    cleanup(&dir);
}
#[test]
fn daemon_dynamic_pl_envelope_backstop_floor_manual_and_failure() {
    let (dir, paths, backend, state) = daemon_fixture("pl-auto", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 17);
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "17\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "17\n"
    );
    set_temp_mc(&state, "temp4_input", 50000);
    state.borrow_mut().clear_writes();
    d.tick_at(20).expect("vr50 step");
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 16);
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "16\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "16\n"
    );
    // Safe VR 51.0 (<52) steps -1 per 20 s interval down to floor 3.
    set_temp_mc(&state, "temp4_input", 51000);
    for (now, want) in [
        (40u64, 15i64),
        (60, 14),
        (80, 13),
        (100, 12),
        (120, 11),
        (140, 10),
        (160, 9),
        (180, 8),
        (200, 7),
        (220, 6),
        (240, 5),
        (260, 4),
        (280, 3),
    ] {
        d.tick_at(now).expect("safe warm down");
        assert_eq!(
            as_i64(get(&state_file_json(&paths), "pl_w")),
            want,
            "t={now}"
        );
    }
    // Skin backstop threshold (43 C) is not safe for managed control under F-001:
    // it holds FIRMWARE instead of issuing PL control writes.
    set_temp_mc(&state, "temp2_input", 43000);
    set_temp_mc(&state, "temp3_input", 43000);
    state.borrow_mut().clear_writes();
    d.tick_at(300).expect("not-safe skin safety hold");
    let st_hot = state_file_json(&paths);
    assert_eq!(as_str(get(&st_hot, "phase")), "firmware");
    assert_eq!(as_str(get(&st_hot, "ownership")), "firmware");
    assert!(
        state
            .borrow()
            .writes
            .iter()
            .any(|(p, v)| { p == &hw("panasonic_ownership") && v == "firmware\n" })
    );
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w"))
    );
    assert_eq!(as_i64(get(&st_hot, "pl_w")), 3);
    cleanup(&dir);

    let mut manual = Config {
        vendor_perf: false,
        ..Config::default()
    };
    manual.set_pl(PlMode::Manual(15)).unwrap();
    let (dir, paths, backend, state) = daemon_fixture("pl-manual", &manual);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("manual start");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "15\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "15\n"
    );
    set_temp_mc(&state, "temp4_input", 52000);
    state.borrow_mut().files.insert(
        format!("{THERMAL_ROOT}/thermal_zone0/temp"),
        "92000\n".into(),
    );
    set_temp_mc(&state, "temp2_input", 43000);
    set_temp_mc(&state, "temp3_input", 43000);
    state.borrow_mut().clear_writes();
    d.tick_at(20).expect("manual hot tick");
    assert_eq!(as_str(get(&state_file_json(&paths), "phase")), "firmware");
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl1_w")).unwrap(),
        "15\n"
    );
    assert_eq!(
        state.borrow().files.get(&hw("panasonic_pl2_w")).unwrap(),
        "15\n"
    );
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 15);
    assert!(
        !state
            .borrow()
            .writes
            .iter()
            .any(|(p, _)| p == &hw("panasonic_pl1_w") || p == &hw("panasonic_pl2_w"))
    );
    cleanup(&dir);

    let (dir, paths, backend, state) = daemon_fixture("pl-fail", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("fail start");
    set_temp_mc(&state, "temp4_input", 50000);
    state.borrow_mut().clear_writes();
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_pl1_w"), 1);
    let err = d.tick_at(20).expect_err("pl write failure");
    assert!(err.to_string().contains("panasonic_pl1_w"));
    assert_eq!(d.phase(), Phase::Error);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    assert_eq!(as_str(get(&state_file_json(&paths), "phase")), "error");
    cleanup(&dir);
}
#[test]
fn daemon_dynamic_pl_room_interval_hysteresis() {
    let legacy = Config {
        fan: FanMode::Auto,
        vendor_perf: false,
        ..Config::default()
    };
    let (dir, paths, backend, state) = daemon_fixture("pl-room-nonfar", &legacy);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    set_temp_mc(&state, "temp4_input", 50000);
    d.tick_at(20).expect("down 1");
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 16);
    set_temp_mc(&state, "temp4_input", 46000);
    d.tick_at(40).expect("blocked interval");
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 16);
    d.tick_at(80).expect("blocked hysteresis");
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 16);
    set_temp_mc(&state, "temp4_input", 44000);
    d.tick_at(100).expect("room up");
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 17);
    cleanup(&dir);

    let (dir, paths, backend, state) = daemon_fixture("pl-room-far", &legacy);
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    set_temp_mc(&state, "temp4_input", 50000);
    d.tick_at(20).expect("down 1");
    set_temp_mc(&state, "temp4_input", 42000);
    d.tick_at(40).expect("far room up 20s");
    assert_eq!(as_i64(get(&state_file_json(&paths), "pl_w")), 17);
    cleanup(&dir);
}
#[test]
fn doctor_error_fields_and_reason_matrix() {
    let (dir, paths) = tmp_paths("doctor-checks");
    let (mut backend, state) = mock_base();
    install_config(&state, &paths, &Config::default());
    fs::write(
        &paths.state,
        "{\"schema_version\":1,\"phase\":\"managed\"}\n",
    )
    .expect("write state");
    let mut reload = || Ok::<(), String>(());
    let mut run = |backend: &mut MockBackend, state: &Rc<RefCell<MockState>>, text: String| {
        set_errors(state, &text);
        execute(&args(&["doctor", "--json"]), backend, &paths, &mut reload)
    };
    for reason in ["none", "exit", "resume", "suspend", "reboot"] {
        let r = run(
            &mut backend,
            &state,
            error_text(0, 0, 0, 0, "ok", Some(reason)),
        );
        assert_eq!(r.exit_code, 0, "reason {reason}: {}", r.stdout);
        let out = Json::parse(&r.stdout).expect("doctor");
        let data = get(&out, "data");
        assert!(as_bool(get(data, "healthy")), "{reason}");
        assert!(as_bool(get(get(data, "checks"), "last_reason")), "{reason}");
    }
    for (tag, text, key) in [
        ("acpi", error_text(1, 0, 0, 0, "ok", Some("none")), "errors"),
        (
            "invalid",
            error_text(0, 1, 0, 0, "ok", Some("none")),
            "errors",
        ),
        (
            "watchdog",
            error_text(0, 0, 1, 0, "ok", Some("none")),
            "watchdog_timeouts",
        ),
        (
            "thermal",
            error_text(0, 0, 0, 1, "ok", Some("none")),
            "thermal_trips",
        ),
        (
            "degraded",
            error_text(0, 0, 0, 0, "degraded", Some("none")),
            "die_source",
        ),
        (
            "reason_thermal",
            error_text(0, 0, 0, 0, "ok", Some("thermal")),
            "last_reason",
        ),
        (
            "reason_watchdog",
            error_text(0, 0, 0, 0, "ok", Some("watchdog")),
            "last_reason",
        ),
        (
            "reason_acpi",
            error_text(0, 0, 0, 0, "ok", Some("acpi_fail")),
            "last_reason",
        ),
        (
            "reason_unknown",
            error_text(0, 0, 0, 0, "ok", Some("weird")),
            "last_reason",
        ),
        (
            "reason_missing",
            error_text(0, 0, 0, 0, "ok", None),
            "last_reason",
        ),
    ] {
        let r = run(&mut backend, &state, text);
        assert_eq!(r.exit_code, 1, "{tag}: {}", r.stdout);
        let out = Json::parse(&r.stdout).expect("doctor");
        let data = get(&out, "data");
        assert!(!as_bool(get(data, "healthy")), "{tag}");
        assert!(!as_bool(get(get(data, "checks"), key)), "{tag}: {key}");
    }
    cleanup(&dir);
}
#[test]
fn no_turbo_write_failure_fails_safe_and_shutdown_preserves_tick_error() {
    let (dir, paths, backend, state) = daemon_fixture("no-turbo-fail-start", &Config::default());
    state.borrow_mut().fail_writes.insert(NO_TURBO.into(), 1);
    let err = match Daemon::start(backend, paths.clone(), 0) {
        Ok(_) => panic!("expected no_turbo start failure"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("no_turbo"), "{err}");
    assert_eq!(as_str(get(&state_file_json(&paths), "phase")), "error");
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    cleanup(&dir);

    let (dir, paths, backend, state) = daemon_fixture("no-turbo-fail-tick", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state
        .borrow_mut()
        .files
        .insert(format!("{POWER_SUPPLY_ROOT}/AC/online"), "0\n".into());
    state.borrow_mut().clear_writes();
    state.borrow_mut().fail_writes.insert(NO_TURBO.into(), 1);
    let err = d.tick_at(1).expect_err("no_turbo tick failure");
    assert!(err.to_string().contains("no_turbo"), "{err}");
    assert_eq!(d.phase(), Phase::Error);
    assert_eq!(
        state
            .borrow()
            .files
            .get(&hw("panasonic_ownership"))
            .unwrap(),
        "firmware\n"
    );
    cleanup(&dir);

    let (dir, paths, backend, state) =
        daemon_fixture("shutdown-preserve-error", &Config::default());
    let mut d = Daemon::start(backend, paths.clone(), 0).expect("start");
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_heartbeat"), usize::MAX);
    state
        .borrow_mut()
        .fail_writes
        .insert(hw("panasonic_ownership"), usize::MAX);
    let err = d.tick_at(1).expect_err("tick error");
    assert!(err.to_string().contains("heartbeat failed"));
    assert_eq!(d.phase(), Phase::Error);
    assert!(d.shutdown(2).is_err());
    let st = state_file_json(&paths);
    let last = as_str(get(&st, "last_error"));
    assert!(last.contains("heartbeat failed"), "{last}");
    assert!(last.contains("shutdown handback failed"), "{last}");
    // Error phase must be preserved for post-mortem (shutdown must not mask it as stopped).
    assert_eq!(as_str(get(&st, "phase")), "error");
    cleanup(&dir);
}
