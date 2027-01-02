//! Sysfs/procfs reading and the whitelisted sysfs write helpers.
use crate::backend::Backend;
use crate::json::Json;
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
    pub observed_eple_raw: Option<String>,
    pub observed_eple: Option<u64>,
    pub rapl_energy_uj: Option<u64>,
    pub rapl_max_uj: Option<u64>,
    pub rapl_read_error: Option<String>,
    pub on_battery: Option<bool>,
    pub battery_present: bool,
    pub ppd_maybe: bool,
    pub no_turbo: Option<u8>,
}
pub fn error_info_json(e: &ErrorInfo) -> Json {
    Json::obj([
        ("acpi_errors", e.acpi_errors.map_or(Json::Null, Json::Num)),
        ("invalid_temp", e.invalid_temp.map_or(Json::Null, Json::Num)),
        (
            "watchdog_timeouts",
            e.watchdog_timeouts.map_or(Json::Null, Json::Num),
        ),
        (
            "thermal_trips",
            e.thermal_trips.map_or(Json::Null, Json::Num),
        ),
        (
            "die_source",
            e.die_source.clone().map_or(Json::Null, Json::Str),
        ),
        (
            "last_reason",
            e.last_reason.clone().map_or(Json::Null, Json::Str),
        ),
    ])
}
impl Telemetry {
    pub fn all_temps_missing(&self) -> bool {
        self.temps_mc.iter().all(Option::is_none)
            && self.skin_c.is_none()
            && self.vr_c.is_none()
            && self.die_c.is_none()
    }
}

/// Cached sysfs discovery (paths/constant values). Discovery only; values are
/// still read fresh. Invalidated on read miss so transient sysfs changes recover.
#[derive(Debug, Clone, Default)]
pub struct SysfsCache {
    die_temp_paths: Option<Vec<String>>,
    mains_online_path: Option<Option<String>>,
    battery_present_path: Option<Option<String>>,
    rapl_max_uj: Option<u64>,
}
fn read_trimmed<B: Backend>(b: &mut B, path: &str) -> Option<String> {
    b.read(path).ok().map(|s| s.trim().to_string())
}
fn parse_num<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.trim().parse::<T>().ok()
}
pub fn parse_aml_hex_u64(text: &str) -> Option<u64> {
    let t = text.trim();
    let digits = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    u64::from_str_radix(digits, 16).ok()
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

/// Unified RAPL sampler: 1s peak (max interval power since take) + 5s avg
/// (energy delta / time delta since last observe). Wrap uses max_energy_range_uj.
#[derive(Debug, Clone, Default)]
pub struct RaplSampler {
    last_sample: Option<(u64, u64)>,
    obs_anchor: Option<(u64, u64)>,
    peak_w: Option<f64>,
    last_energy_uj: Option<u64>,
    max_energy_uj: Option<u64>,
    read_error: Option<String>,
}

impl RaplSampler {
    fn invalidate_after_read_error(&mut self, err: Option<String>) {
        self.last_energy_uj = None;
        self.last_sample = None;
        self.obs_anchor = None;
        self.peak_w = None;
        self.read_error = err;
    }

    /// Single RAPL read path. Updates 1s-interval peak; safe to call again at
    /// the same timestamp (no-op, no redundant read).
    pub fn sample<B: Backend>(&mut self, backend: &mut B, now: u64) {
        if self.last_sample.is_some_and(|(_, t)| t == now) {
            return;
        }
        let (energy, energy_err) = read_rapl_u64(backend, RAPL_ENERGY);
        let (max_uj, max_err) = if let Some(v) = self.max_energy_uj {
            (Some(v), None)
        } else {
            let (v, err) = read_rapl_u64(backend, RAPL_MAX);
            if let Some(max) = v.filter(|m| *m > 0) {
                self.max_energy_uj = Some(max);
            }
            (v, err)
        };
        let err = energy_err.or(max_err.clone());
        let Some(energy) = energy else {
            self.invalidate_after_read_error(err);
            return;
        };
        if max_uj == Some(0) {
            self.invalidate_after_read_error(Some("rapl_max_invalid".to_string()));
            return;
        }
        if let Some(max) = max_uj.filter(|m| *m > 0) {
            self.max_energy_uj = Some(max);
        }
        let max = self.max_energy_uj;
        if let Some(max) = max
            && energy > max
        {
            self.invalidate_after_read_error(Some("rapl_energy_out_of_range".to_string()));
            return;
        }
        self.last_energy_uj = Some(energy);
        self.read_error = err;
        let Some((prev_e, prev_t)) = self.last_sample.replace((energy, now)) else {
            return;
        };
        let dt = now.saturating_sub(prev_t);
        if dt == 0 {
            // Backwards/non-monotonic timestamp: interval is meaningless.
            // (Equal timestamp is already handled by the top guard.)
            self.invalidate_after_read_error(Some("rapl_time_non_monotonic".to_string()));
            return;
        }
        let delta = if energy >= prev_e {
            energy - prev_e
        } else {
            let Some(max) = self.max_energy_uj else {
                // Can't compute wrap without a valid max; keep this sample as new baseline.
                self.obs_anchor = None;
                self.read_error = Some("rapl_max_missing_for_wrap".to_string());
                return;
            };
            max.saturating_sub(prev_e).saturating_add(energy)
        };
        let w = delta as f64 / 1_000_000.0 / dt as f64;
        // Sanity bound: impossible power indicates bad sample/counter; fail closed.
        const MAX_PLAUSIBLE_W: f64 = 200.0;
        if !w.is_finite() || w < 0.0 || w > MAX_PLAUSIBLE_W {
            // Fully invalidate (don't keep suspicious reading as baseline).
            self.invalidate_after_read_error(Some("rapl_power_implausible".to_string()));
            return;
        }
        self.peak_w = Some(self.peak_w.map_or(w, |p| p.max(w)));
    }

    /// 5s average power since last observe. Anchor advances only here.
    pub fn observe_avg(&mut self, now: u64) -> Option<f64> {
        let energy = self.last_energy_uj?;
        let prev = self.obs_anchor.replace((energy, now));
        let (prev_energy, prev_at) = prev?;
        let dt = now.saturating_sub(prev_at);
        if dt == 0 {
            // Non-monotonic clock: anchor would be poisoned; force re-baseline.
            self.obs_anchor = None;
            self.read_error = Some("rapl_time_non_monotonic".to_string());
            return None;
        }
        let delta = if energy >= prev_energy {
            energy - prev_energy
        } else {
            let max = self.max_energy_uj?;
            max.saturating_sub(prev_energy).saturating_add(energy)
        };
        Some(delta as f64 / 1_000_000.0 / dt as f64)
    }

    pub fn take_peak_w(&mut self) -> Option<f64> {
        self.peak_w.take()
    }

    pub fn fill_telemetry(&self, t: &mut Telemetry) {
        t.rapl_energy_uj = self.last_energy_uj;
        t.rapl_max_uj = self.max_energy_uj;
        t.rapl_read_error = self.read_error.clone();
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
fn discover_die_temp_paths<B: Backend>(backend: &mut B) -> Vec<String> {
    let mut out = Vec::new();
    for entry in backend.list(THERMAL_ROOT) {
        let base = format!("{THERMAL_ROOT}/{entry}");
        let Some(kind) = read_trimmed(backend, &format!("{base}/type")) else {
            continue;
        };
        if kind != "TCPU" && kind != "x86_pkg_temp" {
            continue;
        }
        out.push(format!("{base}/temp"));
    }
    out
}

/// F-001: die temperature is physically plausible only in 0..=200_000 mC.
/// Negative values (0 C lower bound) and >200 C are treated as unavailable.
fn die_temp_mc_valid(mc: i32) -> bool {
    (0..=200_000).contains(&mc)
}

fn read_die_temp_best<B: Backend>(backend: &mut B, paths: &[String]) -> Option<i32> {
    let mut best: Option<i32> = None;
    for path in paths {
        if let Some(mc) = read_trimmed(backend, path)
            .and_then(|raw| parse_num::<i32>(&raw))
            .filter(|mc| die_temp_mc_valid(*mc))
        {
            best = Some(best.map_or(mc, |cur| cur.max(mc)));
        }
    }
    best
}

fn read_thermal_die_cached<B: Backend>(backend: &mut B, cache: &mut SysfsCache) -> Option<f32> {
    if cache.die_temp_paths.is_none() {
        cache.die_temp_paths = Some(discover_die_temp_paths(backend));
    }
    let mut best: Option<i32> = None;
    if let Some(paths) = &cache.die_temp_paths {
        best = read_die_temp_best(backend, paths);
    }
    if best.is_none() {
        // Path/value miss: rescan once (handles hotplug/renamed zones).
        let paths = discover_die_temp_paths(backend);
        best = read_die_temp_best(backend, &paths);
        cache.die_temp_paths = Some(paths);
    }
    best.map(|mc| mc as f32 / 1000.0)
}

#[derive(Debug, Clone, Default)]
struct PowerPaths {
    mains_online: Option<String>,
    battery_present: Option<String>,
}

fn discover_power_paths<B: Backend>(backend: &mut B) -> PowerPaths {
    let mut paths = PowerPaths::default();
    for entry in backend.list(POWER_SUPPLY_ROOT) {
        let base = format!("{POWER_SUPPLY_ROOT}/{entry}");
        let Some(kind) = read_trimmed(backend, &format!("{base}/type")) else {
            continue;
        };
        if kind == "Battery" && paths.battery_present.is_none() {
            paths.battery_present = Some(format!("{base}/type"));
        }
        if kind == "Mains" && paths.mains_online.is_none() {
            paths.mains_online = Some(format!("{base}/online"));
        }
    }
    paths
}

fn read_power_supply_cached<B: Backend>(
    backend: &mut B,
    cache: &mut SysfsCache,
) -> (Option<bool>, bool) {
    if cache.mains_online_path.is_none() || cache.battery_present_path.is_none() {
        let paths = discover_power_paths(backend);
        cache.mains_online_path = Some(paths.mains_online);
        cache.battery_present_path = Some(paths.battery_present);
    }
    let mains_path = cache.mains_online_path.clone().flatten();
    let mut on_battery = mains_path
        .as_deref()
        .and_then(|path| read_trimmed(backend, path))
        .and_then(|s| match s.as_str() {
            "1" => Some(false),
            "0" => Some(true),
            _ => None,
        });
    let mut battery_present = cache
        .battery_present_path
        .clone()
        .flatten()
        .and_then(|path| read_trimmed(backend, &path))
        .as_deref()
        == Some("Battery");

    // Rescan once when AC state is unknown (covers missing/unreadable mains path),
    // so a recovered Mains node is rediscovered instead of sticking to failsafe.
    if on_battery.is_none() {
        let paths = discover_power_paths(backend);
        on_battery = paths
            .mains_online
            .as_deref()
            .and_then(|path| read_trimmed(backend, path))
            .and_then(|s| match s.as_str() {
                "1" => Some(false),
                "0" => Some(true),
                _ => None,
            });
        battery_present = paths
            .battery_present
            .as_deref()
            .and_then(|path| read_trimmed(backend, path))
            .as_deref()
            == Some("Battery");
        cache.mains_online_path = Some(paths.mains_online);
        cache.battery_present_path = Some(paths.battery_present);
    }
    (on_battery, battery_present)
}

pub fn read_telemetry<B: Backend>(backend: &mut B, hwmon: Option<&str>) -> Telemetry {
    let mut cache = SysfsCache::default();
    read_telemetry_cached(backend, hwmon, &mut cache)
}

pub fn read_telemetry_cached<B: Backend>(
    backend: &mut B,
    hwmon: Option<&str>,
    cache: &mut SysfsCache,
) -> Telemetry {
    read_telemetry_cached_inner(backend, hwmon, cache, true)
}

/// Daemon apply path: RAPL is sampled by `RaplSampler` to avoid redundant reads.
pub fn read_telemetry_cached_no_rapl<B: Backend>(
    backend: &mut B,
    hwmon: Option<&str>,
    cache: &mut SysfsCache,
) -> Telemetry {
    read_telemetry_cached_inner(backend, hwmon, cache, false)
}

fn read_telemetry_cached_inner<B: Backend>(
    backend: &mut B,
    hwmon: Option<&str>,
    cache: &mut SysfsCache,
    include_rapl: bool,
) -> Telemetry {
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
        t.observed_eple_raw = read_trimmed(backend, &format!("{root}/panasonic_eple"));
        t.observed_eple = t.observed_eple_raw.as_deref().and_then(parse_aml_hex_u64);
        if let Ok(text) = backend.read(&format!("{root}/panasonic_errors")) {
            t.errors = parse_panasonic_errors(&text);
        }
    }
    t.die_c = read_thermal_die_cached(backend, cache);
    if include_rapl {
        let (rapl_energy_uj, rapl_energy_err) = read_rapl_u64(backend, RAPL_ENERGY);
        let (rapl_max_uj, rapl_max_err) = if let Some(v) = cache.rapl_max_uj {
            (Some(v), None)
        } else {
            let (v, err) = read_rapl_u64(backend, RAPL_MAX);
            if let Some(max) = v {
                cache.rapl_max_uj = Some(max);
            }
            (v, err)
        };
        t.rapl_energy_uj = rapl_energy_uj;
        t.rapl_max_uj = rapl_max_uj;
        t.rapl_read_error = rapl_energy_err.or(rapl_max_err);
    }
    let (on_battery, battery_present) = read_power_supply_cached(backend, cache);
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
/// Forced vendor 0xFF off: explicit `off-force` write token re-sends the
/// kernel off plan (`SEPL(1)`) even when the kernel mirror is already `off`.
/// Only for confirmed EC-inside/off-mirror mismatch; never raw 0xFF.
pub fn write_vendor_off_force<B: Backend>(backend: &mut B, hwmon: &str) -> Result<(), String> {
    backend.write(&format!("{hwmon}/panasonic_vendor_perf"), "off-force\n")
}
pub fn write_no_turbo<B: Backend>(backend: &mut B, value: u8) -> Result<(), String> {
    if value > 1 {
        return Err(format!("invalid no_turbo {value}"));
    }
    backend.write(NO_TURBO, &format!("{value}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Backend;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Mock {
        files: BTreeMap<String, String>,
    }
    impl Mock {
        fn set(&mut self, path: &str, v: impl Into<String>) {
            self.files.insert(path.into(), v.into());
        }
    }
    impl Backend for Mock {
        fn read(&mut self, path: &str) -> Result<String, String> {
            self.files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{path}: missing"))
        }
        fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
            self.files.insert(path.into(), value.into());
            Ok(())
        }
        fn exists(&self, path: &str) -> bool {
            self.files.contains_key(path)
        }
        fn list(&mut self, _dir: &str) -> Vec<String> {
            vec![]
        }
        fn remove(&mut self, path: &str) -> Result<(), String> {
            self.files.remove(path);
            Ok(())
        }
    }

    #[test]
    fn rapl_sampler_peak_is_max_1s_interval_and_take_clears() {
        let mut b = Mock::default();
        let mut s = RaplSampler::default();
        b.set(RAPL_ENERGY, "1000000");
        b.set(RAPL_MAX, "100000000");
        s.sample(&mut b, 0); // first sample seeds anchor, no peak
        assert_eq!(s.take_peak_w(), None);

        b.set(RAPL_ENERGY, "4000000"); // +3W over 1s
        s.sample(&mut b, 1);
        b.set(RAPL_ENERGY, "10000000"); // +6W over 1s (peak)
        s.sample(&mut b, 2);
        b.set(RAPL_ENERGY, "12000000"); // +2W over 1s
        s.sample(&mut b, 3);
        let peak = s.take_peak_w().unwrap();
        assert!((peak - 6.0).abs() < 0.001, "peak={peak}");
        assert_eq!(s.take_peak_w(), None); // cleared
    }

    #[test]
    fn rapl_sampler_avg_uses_energy_delta_over_window_and_wrap() {
        let mut b = Mock::default();
        let mut s = RaplSampler::default();
        b.set(RAPL_MAX, "10000000");
        b.set(RAPL_ENERGY, "1000000");
        s.sample(&mut b, 0);
        assert_eq!(s.observe_avg(0), None); // first observe seeds anchor

        b.set(RAPL_ENERGY, "6000000"); // +5_000_000 uJ over 5s => 1W
        s.sample(&mut b, 5);
        let avg = s.observe_avg(5).unwrap();
        assert!((avg - 1.0).abs() < 0.001, "avg={avg}");

        // wrap: prev=6_000_000, now=1_000_000, max=10_000_000 => delta=5_000_000
        b.set(RAPL_ENERGY, "1000000");
        s.sample(&mut b, 10);
        let avg_wrap = s.observe_avg(10).unwrap();
        assert!((avg_wrap - 1.0).abs() < 0.001, "avg_wrap={avg_wrap}");

        // no new sample/energy change but anchor advanced; dt=0 => None
        assert_eq!(s.observe_avg(10), None);
    }

    #[test]
    fn rapl_sampler_no_sample_returns_none_and_fills_telemetry() {
        let mut s = RaplSampler::default();
        assert_eq!(s.take_peak_w(), None);
        assert_eq!(s.observe_avg(5), None);
        let mut t = Telemetry::default();
        s.fill_telemetry(&mut t);
        assert_eq!(t.rapl_energy_uj, None);
        assert_eq!(t.rapl_max_uj, None);
        assert_eq!(t.rapl_read_error, None);

        let mut b = Mock::default();
        b.set(RAPL_ENERGY, "123");
        b.set(RAPL_MAX, "999");
        s.sample(&mut b, 1);
        s.fill_telemetry(&mut t);
        assert_eq!(t.rapl_energy_uj, Some(123));
        assert_eq!(t.rapl_max_uj, Some(999));
        assert_eq!(t.rapl_read_error, None);
    }

    #[test]
    fn rapl_sampler_wrap_without_max_skips_safely() {
        let mut b = Mock::default();
        let mut s = RaplSampler::default();
        b.set(RAPL_ENERGY, "5000000");
        // no RAPL_MAX: decreasing sample must be skipped, not produce bogus peak
        s.sample(&mut b, 0);
        b.set(RAPL_ENERGY, "1000000");
        s.sample(&mut b, 1);
        assert_eq!(s.take_peak_w(), None);
        assert_eq!(s.observe_avg(2), None);
    }

    #[test]
    fn rapl_sampler_wrap_with_max_computes_delta() {
        let mut b = Mock::default();
        let mut s = RaplSampler::default();
        b.set(RAPL_MAX, "10000000");
        b.set(RAPL_ENERGY, "8000000");
        s.sample(&mut b, 0);
        let _ = s.observe_avg(0); // seed avg anchor
        b.set(RAPL_ENERGY, "1000000"); // wrap: (10M-8M)+1M = 3M uJ over 1s => 3W
        s.sample(&mut b, 1);
        let peak = s.take_peak_w().unwrap();
        assert!((peak - 3.0).abs() < 0.001, "peak={peak}");
        let avg = s.observe_avg(1).unwrap();
        assert!((avg - 3.0).abs() < 0.001, "avg={avg}");
    }

    #[derive(Default)]
    struct ListMock {
        files: BTreeMap<String, String>,
        dirs: BTreeMap<String, Vec<String>>,
    }
    impl ListMock {
        fn set(&mut self, path: &str, v: impl Into<String>) {
            self.files.insert(path.into(), v.into());
        }
        fn set_dir(&mut self, dir: &str, entries: &[&str]) {
            self.dirs.insert(
                dir.into(),
                entries.iter().map(|s| (*s).to_string()).collect(),
            );
        }
    }
    impl Backend for ListMock {
        fn read(&mut self, path: &str) -> Result<String, String> {
            self.files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{path}: missing"))
        }
        fn write(&mut self, path: &str, value: &str) -> Result<(), String> {
            self.files.insert(path.into(), value.into());
            Ok(())
        }
        fn exists(&self, path: &str) -> bool {
            self.files.contains_key(path)
        }
        fn list(&mut self, dir: &str) -> Vec<String> {
            self.dirs.get(dir).cloned().unwrap_or_default()
        }
        fn remove(&mut self, path: &str) -> Result<(), String> {
            self.files.remove(path);
            Ok(())
        }
    }

    #[test]
    fn power_supply_cache_rescans_when_ac_state_unknown_even_if_battery_present() {
        let mut b = ListMock::default();
        let mut cache = SysfsCache::default();
        b.set_dir(POWER_SUPPLY_ROOT, &["BAT0", "AC"]);
        b.set(&format!("{POWER_SUPPLY_ROOT}/BAT0/type"), "Battery");
        // AC online path missing/unreadable -> on_battery unknown, but battery present.
        let (on_battery, battery_present) = read_power_supply_cached(&mut b, &mut cache);
        assert_eq!(on_battery, None);
        assert!(battery_present);

        // AC path recovers later; cache must rescan (unknown AC state) and pick it up.
        b.set(&format!("{POWER_SUPPLY_ROOT}/AC/type"), "Mains");
        b.set(&format!("{POWER_SUPPLY_ROOT}/AC/online"), "1");
        let (on_battery2, battery_present2) = read_power_supply_cached(&mut b, &mut cache);
        assert_eq!(on_battery2, Some(false));
        assert!(battery_present2);
    }

    #[test]
    fn thermal_die_rejects_invalid_out_of_range_values() {
        let mut b = ListMock::default();
        let mut cache = SysfsCache::default();
        b.set_dir(THERMAL_ROOT, &["thermal_zone0", "thermal_zone1"]);
        b.set(
            &format!("{THERMAL_ROOT}/thermal_zone0/type"),
            "x86_pkg_temp",
        );
        b.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), "-274000"); // THERMAL_TEMP_INVALID
        b.set(&format!("{THERMAL_ROOT}/thermal_zone1/type"), "TCPU");
        b.set(&format!("{THERMAL_ROOT}/thermal_zone1/temp"), "55000");
        let die = read_thermal_die_cached(&mut b, &mut cache);
        assert_eq!(die, Some(55.0));

        // both invalid => no die
        let mut b2 = ListMock::default();
        let mut cache2 = SysfsCache::default();
        b2.set_dir(THERMAL_ROOT, &["thermal_zone0"]);
        b2.set(
            &format!("{THERMAL_ROOT}/thermal_zone0/type"),
            "x86_pkg_temp",
        );
        b2.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), "-274000");
        assert_eq!(read_thermal_die_cached(&mut b2, &mut cache2), None);

        // boundaries
        let mut b3 = ListMock::default();
        let mut cache3 = SysfsCache::default();
        b3.set_dir(
            THERMAL_ROOT,
            &["thermal_zone0", "thermal_zone1", "thermal_zone2"],
        );
        b3.set(
            &format!("{THERMAL_ROOT}/thermal_zone0/type"),
            "x86_pkg_temp",
        );
        b3.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), "-50001");
        b3.set(&format!("{THERMAL_ROOT}/thermal_zone1/type"), "TCPU");
        b3.set(&format!("{THERMAL_ROOT}/thermal_zone1/temp"), "200001");
        b3.set(
            &format!("{THERMAL_ROOT}/thermal_zone2/type"),
            "x86_pkg_temp",
        );
        b3.set(&format!("{THERMAL_ROOT}/thermal_zone2/temp"), "-50000");
        // F-001: negative die temperatures are impossible/unavailable, never Some(negative).
        assert_eq!(read_thermal_die_cached(&mut b3, &mut cache3), None);
    }

    #[test]
    fn thermal_die_negative_unavailable_zero_and_upper_bound_valid() {
        // Negative-only variants are None via both cached and rescan paths.
        for raw in ["-1", "-50000", "-274000"] {
            let mut b = ListMock::default();
            let mut cache = SysfsCache::default();
            b.set_dir(THERMAL_ROOT, &["thermal_zone0"]);
            b.set(
                &format!("{THERMAL_ROOT}/thermal_zone0/type"),
                "x86_pkg_temp",
            );
            b.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), raw);
            assert_eq!(
                read_thermal_die_cached(&mut b, &mut cache),
                None,
                "cached negative raw={raw}"
            );

            let mut b2 = ListMock::default();
            let mut cache2 = SysfsCache {
                die_temp_paths: Some(vec![format!("{THERMAL_ROOT}/thermal_zone0/temp")]),
                ..SysfsCache::default()
            };
            b2.set_dir(THERMAL_ROOT, &["thermal_zone0"]);
            b2.set(
                &format!("{THERMAL_ROOT}/thermal_zone0/type"),
                "x86_pkg_temp",
            );
            b2.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), raw);
            assert_eq!(
                read_thermal_die_cached(&mut b2, &mut cache2),
                None,
                "rescan negative raw={raw}"
            );
        }

        // Bounds: 0 and 200000 mC valid; 200001 invalid.
        for (raw, want) in [("0", Some(0.0)), ("200000", Some(200.0)), ("200001", None)] {
            let mut b = ListMock::default();
            let mut cache = SysfsCache::default();
            b.set_dir(THERMAL_ROOT, &["thermal_zone0"]);
            b.set(&format!("{THERMAL_ROOT}/thermal_zone0/type"), "TCPU");
            b.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), raw);
            assert_eq!(
                read_thermal_die_cached(&mut b, &mut cache),
                want,
                "raw={raw}"
            );
        }

        // Mixed: negative never wins; valid max (including 0) wins.
        let mut b = ListMock::default();
        let mut cache = SysfsCache::default();
        b.set_dir(
            THERMAL_ROOT,
            &["thermal_zone0", "thermal_zone1", "thermal_zone2"],
        );
        b.set(
            &format!("{THERMAL_ROOT}/thermal_zone0/type"),
            "x86_pkg_temp",
        );
        b.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), "-50000");
        b.set(&format!("{THERMAL_ROOT}/thermal_zone1/type"), "TCPU");
        b.set(&format!("{THERMAL_ROOT}/thermal_zone1/temp"), "0");
        b.set(
            &format!("{THERMAL_ROOT}/thermal_zone2/type"),
            "x86_pkg_temp",
        );
        b.set(&format!("{THERMAL_ROOT}/thermal_zone2/temp"), "-1");
        assert_eq!(read_thermal_die_cached(&mut b, &mut cache), Some(0.0));

        let mut b = ListMock::default();
        let mut cache = SysfsCache::default();
        b.set_dir(THERMAL_ROOT, &["thermal_zone0", "thermal_zone1"]);
        b.set(
            &format!("{THERMAL_ROOT}/thermal_zone0/type"),
            "x86_pkg_temp",
        );
        b.set(&format!("{THERMAL_ROOT}/thermal_zone0/temp"), "-50000");
        b.set(&format!("{THERMAL_ROOT}/thermal_zone1/type"), "TCPU");
        b.set(&format!("{THERMAL_ROOT}/thermal_zone1/temp"), "55000");
        assert_eq!(read_thermal_die_cached(&mut b, &mut cache), Some(55.0));
    }
}
