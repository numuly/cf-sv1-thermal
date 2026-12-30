#![allow(dead_code)]
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};
use sv::backend::{Backend, Paths};
use sv::config::Config;
use sv::json::Json;
use sv::sysfs::{HWMON_ROOT, NO_TURBO, POWER_SUPPLY_ROOT, RAPL_ENERGY, RAPL_MAX, THERMAL_ROOT};

pub const HW: &str = "/sys/devices/panasonic_ec/hwmon/hwmon0";
pub fn hw(name: &str) -> String {
    format!("{HW}/{name}")
}
#[derive(Default)]
pub struct MockState {
    pub files: HashMap<String, String>,
    pub dirs: HashMap<String, Vec<String>>,
    pub writes: Vec<(String, String)>,
    pub fail_writes: HashMap<String, usize>,
    pub fail_reads: HashSet<String>,
    pub removed: Vec<String>,
}
impl MockState {
    pub fn clear_writes(&mut self) {
        self.writes.clear();
    }
    pub fn write_paths(&self) -> Vec<&str> {
        self.writes.iter().map(|(p, _)| p.as_str()).collect()
    }
}
#[derive(Clone)]
pub struct MockBackend {
    pub state: Rc<RefCell<MockState>>,
}
impl MockBackend {
    pub fn new() -> (Self, Rc<RefCell<MockState>>) {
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
pub fn base_sysfs(state: &Rc<RefCell<MockState>>) {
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
        "acpi_errors=0\ninvalid_temp=0\nwatchdog_timeouts=0\nthermal_trips=0\ndie_source=ok\nlast_reason=none\n"
            .into(),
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
    // New doctor fixtures (module/headers/DKMS/hook/Secure Boot disabled).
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
pub fn mock_base() -> (MockBackend, Rc<RefCell<MockState>>) {
    let (backend, state) = MockBackend::new();
    base_sysfs(&state);
    (backend, state)
}
pub fn tmp_paths(tag: &str) -> (PathBuf, Paths) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("sv-p2-test-{}-{tag}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("temp dir");
    let mut paths = Paths::new(
        dir.join("config.toml").to_string_lossy(),
        dir.join("state.json").to_string_lossy(),
    );
    paths.tier_file = dir.join("tier").to_string_lossy().into_owned();
    paths.mode_file = dir.join("mode").to_string_lossy().into_owned();
    paths.turbo_file = dir.join("turbo").to_string_lossy().into_owned();
    paths.manual_fan_file = dir.join("manual-fan").to_string_lossy().into_owned();
    (dir, paths)
}
pub fn install_config(state: &Rc<RefCell<MockState>>, paths: &Paths, cfg: &Config) {
    let text = cfg.to_toml();
    state
        .borrow_mut()
        .files
        .insert(paths.config.clone(), text.clone());
    fs::write(&paths.config, text).expect("write config");
}
pub fn install_config_text(state: &Rc<RefCell<MockState>>, paths: &Paths, text: &str) {
    state
        .borrow_mut()
        .files
        .insert(paths.config.clone(), text.to_string());
    fs::write(&paths.config, text).expect("write config");
}
pub fn get<'a>(j: &'a Json, key: &str) -> &'a Json {
    if let Json::Obj(entries) = j {
        for (k, v) in entries {
            if k == key {
                return v;
            }
        }
    }
    panic!("missing json key {key} in {j}");
}
pub fn as_str(j: &Json) -> &str {
    if let Json::Str(s) = j {
        s
    } else {
        panic!("not string: {j}")
    }
}
pub fn error_text(j: &Json) -> Option<&str> {
    if let Json::Obj(entries) = j {
        entries
            .iter()
            .find(|(k, _)| k == "last_error")
            .map(|(_, v)| as_str(v))
    } else {
        None
    }
}
pub fn as_bool(j: &Json) -> bool {
    if let Json::Bool(b) = j {
        *b
    } else {
        panic!("not bool: {j}")
    }
}
pub fn as_i64(j: &Json) -> i64 {
    if let Json::Num(n) = j {
        *n
    } else {
        panic!("not num: {j}")
    }
}
pub fn state_json(paths: &Paths) -> Json {
    sv::state::read_state(&paths.state)
        .expect("read state")
        .expect("state present")
}
pub fn daemon_fixture(
    tag: &str,
    cfg: &Config,
) -> (PathBuf, Paths, MockBackend, Rc<RefCell<MockState>>) {
    let (dir, paths) = tmp_paths(tag);
    let (backend, state) = mock_base();
    install_config(&state, &paths, cfg);
    (dir, paths, backend, state)
}
