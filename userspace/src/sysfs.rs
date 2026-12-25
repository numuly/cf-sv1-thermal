//! Sysfs/procfs reading and the whitelisted sysfs write helpers.
use crate::backend::Backend;
use crate::model::{Curve, Limits1P2};
pub const HWMON_ROOT: &str = "/sys/devices/panasonic_ec/hwmon";
pub const THERMAL_ROOT: &str = "/sys/class/thermal";
pub const POWER_SUPPLY_ROOT: &str = "/sys/class/power_supply";
pub const RAPL_ENERGY: &str = "/sys/class/powercap/intel-rapl:0/energy_uj";
pub const RAPL_MAX: &str = "/sys/class/powercap/intel-rapl:0/max_energy_range_uj";
pub const NO_TURBO: &str = "/sys/devices/system/cpu/intel_pstate/no_turbo";
pub const PPD_PID: &str = "/run/power-profiles-daemon.pid";
pub const PPD_PROFILE: &str = "/sys/firmware/acpi/platform_profile";
pub const PROC_STAT: &str = "/proc/stat";
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ErrorInfo {
    pub acpi_errors: Option<i64>,
    pub invalid_temp: Option<i64>,
    pub watchdog_timeouts: Option<i64>,
    pub thermal_trips: Option<i64>,
    pub die_source: Option<String>,
    pub last_reason: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Telemetry {
    pub hwmon: Option<String>,
    pub temps_mc: [Option<i32>; 5],
    pub skin_c: Option<f32>,
    pub vr_c: Option<f32>,
    pub die_c: Option<f32>,
    pub errors: ErrorInfo,
    pub ownership: Option<String>,
    pub heartbeat: Option<u8>,
    pub observed_curve: Option<Curve>,
    pub observed_pl_uw: Option<u64>,
    pub observed_pl1_w: Option<u8>,
    pub observed_pl2_w: Option<u8>,
    pub observed_vendor_perf: Option<bool>,
    pub rapl_energy_uj: Option<u64>,
    pub rapl_max_uj: Option<u64>,
    pub rapl_read_error: Option<String>,
    pub on_battery: Option<bool>,
    pub battery_present: bool,
    pub ppd_maybe: bool,
    pub no_turbo: Option<u8>,
}
impl Telemetry {
    pub fn all_temps_missing(&self) -> bool {
        self.temps_mc.iter().all(Option::is_none)
            && self.skin_c.is_none()
            && self.vr_c.is_none()
            && self.die_c.is_none()
    }
}
fn read_trimmed<B: Backend>(b: &mut B, path: &str) -> Option<String> {
    b.read(path).ok().map(|s| s.trim().to_string())
}
fn parse_num<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.trim().parse::<T>().ok()
}
fn read_rapl_u64<B: Backend>(backend: &mut B, path: &str) -> (Option<u64>, Option<String>) {
    match backend.read(path) {
        Ok(text) => match parse_num::<u64>(text.trim()) {
            Some(v) => (Some(v), None),
            None => (None, Some("parse_error".to_string())),
        },
        Err(e) => {
            let reason = if e.contains("Permission denied") {
                "permission_denied"
            } else if e.contains("No such file or directory") {
                "not_found"
            } else {
                "read_error"
            };
            (None, Some(reason.to_string()))
        }
    }
}
pub fn discover_hwmon<B: Backend>(backend: &mut B) -> Option<String> {
    for entry in backend.list(HWMON_ROOT) {
        let path = format!("{HWMON_ROOT}/{entry}");
        if read_trimmed(backend, &format!("{path}/name")).as_deref() == Some("panasonic_ec") {
            return Some(path);
        }
    }
    None
}
pub fn parse_panasonic_errors(text: &str) -> ErrorInfo {
    let mut info = ErrorInfo::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "acpi_errors" => info.acpi_errors = parse_num(value),
            "invalid_temp" => info.invalid_temp = parse_num(value),
            "watchdog_timeouts" => info.watchdog_timeouts = parse_num(value),
            "thermal_trips" => info.thermal_trips = parse_num(value),
            "die_source" => info.die_source = Some(value.to_string()),
            "last_reason" => info.last_reason = Some(value.to_string()),
            _ => {}
        }
    }
    info
}
fn read_thermal_die<B: Backend>(backend: &mut B) -> Option<f32> {
    let mut best: Option<i32> = None;
    for entry in backend.list(THERMAL_ROOT) {
        let base = format!("{THERMAL_ROOT}/{entry}");
        let Some(kind) = read_trimmed(backend, &format!("{base}/type")) else {
            continue;
        };
        if kind != "TCPU" && kind != "x86_pkg_temp" {
            continue;
        }
        if let Some(raw) = read_trimmed(backend, &format!("{base}/temp")) {
            if let Some(mc) = parse_num::<i32>(&raw) {
                best = Some(best.map_or(mc, |cur| cur.max(mc)));
            }
        }
    }
    best.map(|mc| mc as f32 / 1000.0)
}
fn read_power_supply<B: Backend>(backend: &mut B) -> (Option<bool>, bool) {
    let mut on_battery = None;
    let mut battery_present = false;
    for entry in backend.list(POWER_SUPPLY_ROOT) {
        let base = format!("{POWER_SUPPLY_ROOT}/{entry}");
        let Some(kind) = read_trimmed(backend, &format!("{base}/type")) else {
            continue;
        };
        if kind == "Battery" {
            battery_present = true;
        }
        if kind == "Mains" && on_battery.is_none() {
            on_battery =
                read_trimmed(backend, &format!("{base}/online")).and_then(|s| match s.as_str() {
                    "1" => Some(false),
                    "0" => Some(true),
                    _ => None,
                });
        }
    }
    (on_battery, battery_present)
}
pub fn read_telemetry<B: Backend>(backend: &mut B, hwmon: Option<&str>) -> Telemetry {
    let mut t = Telemetry {
        hwmon: hwmon.map(str::to_string),
        ..Telemetry::default()
    };
    if let Some(root) = hwmon {
        for (i, slot) in t.temps_mc.iter_mut().enumerate() {
            let path = format!("{root}/temp{}_input", i + 1);
            *slot = read_trimmed(backend, &path).and_then(|s| parse_num::<i32>(&s));
        }
        let skin = [t.temps_mc[1], t.temps_mc[2]].into_iter().flatten().max();
        t.skin_c = skin.map(|mc| mc as f32 / 1000.0);
        t.vr_c = t.temps_mc[3].map(|mc| mc as f32 / 1000.0);
        t.ownership = read_trimmed(backend, &format!("{root}/panasonic_ownership"));
        t.heartbeat = read_trimmed(backend, &format!("{root}/panasonic_heartbeat"))
            .and_then(|s| parse_num::<u8>(&s));
        t.observed_curve = read_trimmed(backend, &format!("{root}/panasonic_curve"))
            .and_then(|s| Curve::parse(&s));
        t.observed_pl_uw =
            read_trimmed(backend, &format!("{root}/power1_cap")).and_then(|s| parse_num::<u64>(&s));
        t.observed_pl1_w = read_trimmed(backend, &format!("{root}/panasonic_pl1_w"))
            .and_then(|s| parse_num::<u8>(&s));
        t.observed_pl2_w = read_trimmed(backend, &format!("{root}/panasonic_pl2_w"))
            .and_then(|s| parse_num::<u8>(&s));
        t.observed_vendor_perf = read_trimmed(backend, &format!("{root}/panasonic_vendor_perf"))
            .and_then(|s| match s.as_str() {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            });
        if let Ok(text) = backend.read(&format!("{root}/panasonic_errors")) {
            t.errors = parse_panasonic_errors(&text);
        }
    }
    t.die_c = read_thermal_die(backend);
    let (rapl_energy_uj, rapl_energy_err) = read_rapl_u64(backend, RAPL_ENERGY);
    let (rapl_max_uj, rapl_max_err) = read_rapl_u64(backend, RAPL_MAX);
    t.rapl_energy_uj = rapl_energy_uj;
    t.rapl_max_uj = rapl_max_uj;
    t.rapl_read_error = rapl_energy_err.or(rapl_max_err);
    let (on_battery, battery_present) = read_power_supply(backend);
    t.on_battery = on_battery;
    t.battery_present = battery_present;
    t.ppd_maybe = backend.exists(PPD_PID) || backend.exists(PPD_PROFILE);
    t.no_turbo = read_trimmed(backend, NO_TURBO).and_then(|s| parse_num::<u8>(&s));
    t
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CpuTimes {
    pub busy: u64,
    pub total: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CpuSample {
    pub per_cpu: Vec<CpuTimes>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuBusy {
    pub busy_cores: u8,
    pub ncpu: u8,
    pub avg_pct: f32,
}
pub fn parse_proc_stat(text: &str) -> Option<CpuSample> {
    let mut per_cpu = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else { continue };
        if !name.starts_with("cpu")
            || name.len() <= 3
            || !name[3..].bytes().all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let mut nums = [0u64; 8];
        for slot in &mut nums {
            *slot = parts.next()?.parse::<u64>().ok()?;
        }
        let [user, nice, system, idle, iowait, irq, softirq, steal] = nums;
        let total = user
            .saturating_add(nice)
            .saturating_add(system)
            .saturating_add(idle)
            .saturating_add(iowait)
            .saturating_add(irq)
            .saturating_add(softirq)
            .saturating_add(steal);
        let busy = total.saturating_sub(idle).saturating_sub(iowait);
        per_cpu.push(CpuTimes { busy, total });
    }
    if per_cpu.is_empty() {
        None
    } else {
        Some(CpuSample { per_cpu })
    }
}
pub fn read_proc_stat<B: Backend>(backend: &mut B) -> Option<CpuSample> {
    backend
        .read(PROC_STAT)
        .ok()
        .and_then(|s| parse_proc_stat(&s))
}
pub fn cpu_busy_delta(prev: &CpuSample, curr: &CpuSample) -> Option<CpuBusy> {
    if curr.per_cpu.is_empty() || prev.per_cpu.len() != curr.per_cpu.len() {
        return None;
    }
    let mut busy_cores = 0u8;
    let mut sum_pct = 0.0f32;
    for (a, b) in prev.per_cpu.iter().zip(&curr.per_cpu) {
        let dt = b.total.saturating_sub(a.total);
        let db = b.busy.saturating_sub(a.busy);
        let pct = if dt == 0 {
            0.0
        } else {
            100.0 * db as f32 / dt as f32
        };
        if pct > 50.0 {
            busy_cores = busy_cores.saturating_add(1);
        }
        sum_pct += pct;
    }
    let ncpu = curr.per_cpu.len().min(u8::MAX as usize) as u8;
    Some(CpuBusy {
        busy_cores,
        ncpu,
        avg_pct: sum_pct / ncpu.max(1) as f32,
    })
}
pub fn write_ownership<B: Backend>(
    backend: &mut B,
    hwmon: &str,
    owner: &str,
) -> Result<(), String> {
    if owner != "managed" && owner != "firmware" {
        return Err(format!("invalid ownership '{owner}'"));
    }
    backend.write(
        &format!("{hwmon}/panasonic_ownership"),
        &format!("{owner}\n"),
    )
}
pub fn write_heartbeat<B: Backend>(backend: &mut B, hwmon: &str, value: u8) -> Result<(), String> {
    if value != 1 {
        return Err(format!("invalid heartbeat {value}"));
    }
    backend.write(&format!("{hwmon}/panasonic_heartbeat"), "1\n")
}
pub fn write_curve<B: Backend>(backend: &mut B, hwmon: &str, curve: Curve) -> Result<(), String> {
    backend.write(
        &format!("{hwmon}/panasonic_curve"),
        &format!("{}\n", curve.as_str()),
    )
}
pub fn write_manual_fan<B: Backend>(backend: &mut B, hwmon: &str, pct: u8) -> Result<(), String> {
    if !(1..=100).contains(&pct) {
        return Err(format!("fan percent {pct} out of range 1..=100"));
    }
    backend.write(&format!("{hwmon}/pwm1_enable"), "1\n")?;
    backend.write(&format!("{hwmon}/pwm1"), &format!("{pct}\n"))
}
pub fn release_fan<B: Backend>(backend: &mut B, hwmon: &str) -> Result<(), String> {
    backend.write(&format!("{hwmon}/pwm1"), "0\n")
}
pub fn write_pl_watts<B: Backend>(backend: &mut B, hwmon: &str, watts: u8) -> Result<(), String> {
    if !(3..=20).contains(&watts) {
        return Err(format!("pl watts {watts} out of range 3..=20"));
    }
    let uw = u64::from(watts) * 1_000_000;
    backend.write(&format!("{hwmon}/power1_cap"), &format!("{uw}\n"))
}
/// Dual PL write: PL1 first, then PL2; refuses 0/0xFF/out-of-range with zero writes.
pub fn write_pl_pair<B: Backend>(
    backend: &mut B,
    hwmon: &str,
    limits: Limits1P2,
) -> Result<(), String> {
    for (name, value) in [("pl1", limits.pl1_w), ("pl2", limits.pl2_w)] {
        if !(3..=20).contains(&value) {
            return Err(format!("{name} watts {value} out of range 3..=20"));
        }
    }
    backend.write(
        &format!("{hwmon}/panasonic_pl1_w"),
        &format!("{}\n", limits.pl1_w),
    )?;
    backend.write(
        &format!("{hwmon}/panasonic_pl2_w"),
        &format!("{}\n", limits.pl2_w),
    )
}
/// Controlled vendor 0xFF switch (`on`/`off` only; never raw 0xFF).
pub fn write_vendor_perf<B: Backend>(backend: &mut B, hwmon: &str, on: bool) -> Result<(), String> {
    backend.write(
        &format!("{hwmon}/panasonic_vendor_perf"),
        if on { "on\n" } else { "off\n" },
    )
}
pub fn write_no_turbo<B: Backend>(backend: &mut B, value: u8) -> Result<(), String> {
    if value > 1 {
        return Err(format!("invalid no_turbo {value}"));
    }
    backend.write(NO_TURBO, &format!("{value}\n"))
}
