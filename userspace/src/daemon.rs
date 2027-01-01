//! Non-privileged daemon policy loop (time is injected for tests).
use crate::backend::{
    Backend, BoundedRead, MAX_INTENT_BYTES, MAX_MARKER_BYTES, Paths, bounded_reason,
};
use crate::config::Config;
use crate::epp::{self, AcEdgeState, CPU_ROOT};
use crate::fan::{self, FanController, FanInput, FanStep, Gate, IdleGateCfg};
use crate::intent::{
    ControlMode, ManualFan, PolicyRead, classify_manual_fan, classify_mode, merge_policy,
};
use crate::json::Json;
use crate::model::{
    BootTime, Curve, FanMode, Limits1P2, PL_FAR_VR_C, PL_MIN_W, PL_UP_FAST_S, PL_UP_INTERVAL_S,
    PlMode, SAFETY_DIE_MAX_C, SAFETY_SKIN_MAX_C, SAFETY_VR_MAX_C, Tier, TierIntent,
};
use crate::policy::{
    AutoTier, FanPlan, TurboGuard, applied_pl_fallback_w, applied_pl_limits, battery_failsafe,
    curve_desired_cfg, desired_no_turbo, effective_fan_plan, effective_pl_w, effective_tier,
    manual_mode_limits, pl_duty_stable, pl_envelope_step, pl_skin_backstop, temp_physically_valid,
};
use crate::reassert::{Bootstrap, GapTracker, ReassertSchedule};
use crate::skin_trust::{SkinSample, SkinTrust, skin_hi_c};
use crate::state::{STATE_SCHEMA_VERSION, write_state_atomic};
use crate::sysfs::{
    CpuBusy, CpuSample, ErrorInfo, RaplSampler, SysfsCache, Telemetry, cpu_busy_delta,
    discover_hwmon, error_info_json, read_proc_stat, read_telemetry_cached_no_rapl, release_fan,
    write_curve, write_heartbeat, write_manual_fan, write_no_turbo, write_ownership, write_pl_pair,
    write_pl_watts,
};
use crate::vendor::{VendorController, VendorInput, wants_vendor_perf};
use std::fmt;

/// Production control tick period; 1 s signal polling stays in `main.rs`.
pub const DAEMON_TICK_S: u64 = 5;
/// Daemon heartbeat cadence on the 1 s signal/timerfd loop. Keeps a 1 s
/// heartbeat interval well inside the minimum legal kernel 5 s
/// `heartbeat_timeout` (>=4 s margin) while control ticks stay at 5 s.
pub const HEARTBEAT_INTERVAL_S: u64 = 1;
/// Bounded immediate retries inside one tick for the PM_POST_SUSPEND/daemon
/// takeover race. The kernel resume notifier can reset ownership to FIRMWARE
/// after the first daemon write; retrying immediately avoids waiting a full
/// 5 s control tick while preserving the existing non-resume fail-safe path.
const RESUME_RACE_RETRIES: usize = 2;
/// Whether the next control tick is due (first tick at 5 s, then every 5 s).
pub fn tick_due(last_tick: u64, now: u64) -> bool {
    now.saturating_sub(last_tick) >= DAEMON_TICK_S
}
/// Sensor-loss override release decision: write pwm1=0 once on entering the
/// loss state (manual marker/state, non-zero duty, or pending release), then
/// stay quiet on subsequent identical ticks. A pending release (resume/gap
/// reset or a failed write) always forces another attempt.
fn sensor_loss_release_needed(
    manual_marker: bool,
    last_fan_manual: bool,
    duty: u8,
    release_pending: bool,
    sensor_loss_released: bool,
) -> bool {
    duty > 0 || release_pending || last_fan_manual || (manual_marker && !sensor_loss_released)
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonError(pub String);
impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for DaemonError {}
impl From<String> for DaemonError {
    fn from(v: String) -> Self {
        DaemonError(v)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Managed,
    Firmware,
    Error,
    Stopped,
}
impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Managed => "managed",
            Phase::Firmware => "firmware",
            Phase::Error => "error",
            Phase::Stopped => "stopped",
        }
    }
}
fn opt_f32(v: Option<f32>) -> Json {
    v.map_or(Json::Null, |x| Json::Float(f64::from(x)))
}
fn opt_str(v: &Option<String>) -> Json {
    v.clone().map_or(Json::Null, Json::Str)
}
fn opt_bool(v: Option<bool>) -> Json {
    v.map_or(Json::Null, Json::Bool)
}
fn error_state(now: u64, phase: &str, msg: &str) -> Json {
    Json::obj([
        ("schema_version", Json::Num(STATE_SCHEMA_VERSION)),
        ("timestamp", Json::Num(now as i64)),
        ("phase", Json::from(phase)),
        ("last_error", Json::from(msg)),
    ])
}
fn write_error_state(path: &str, now: u64, phase: &str, msg: &str) {
    let _ = write_state_atomic(path, &error_state(now, phase, msg));
}
fn errors_complete(e: &ErrorInfo) -> bool {
    e.acpi_errors.is_some()
        && e.invalid_temp.is_some()
        && e.watchdog_timeouts.is_some()
        && e.thermal_trips.is_some()
        && e.die_source.is_some()
        && e.last_reason.is_some()
}
fn known_reason(e: &ErrorInfo) -> bool {
    matches!(
        e.last_reason.as_deref(),
        Some(
            "none"
                | "exit"
                | "thermal"
                | "watchdog"
                | "acpi_fail"
                | "suspend"
                | "resume"
                | "reboot"
        )
    )
}
fn auto_clean_errors(e: &ErrorInfo) -> bool {
    // Lifecycle markers (resume/suspend/reboot) are auto-clean when counters
    // are zero and die source is ok: they do not indicate a thermal/watchdog
    // fault, only a power-state transition already survived by the kernel.
    errors_complete(e)
        && e.acpi_errors == Some(0)
        && e.invalid_temp == Some(0)
        && e.watchdog_timeouts == Some(0)
        && e.thermal_trips == Some(0)
        && e.die_source.as_deref() == Some("ok")
        && matches!(
            e.last_reason.as_deref(),
            Some("none" | "exit" | "resume" | "suspend" | "reboot")
        )
}
fn sensor_loss_of(t: &Telemetry) -> bool {
    !temp_physically_valid(t.skin_c)
        || !temp_physically_valid(t.vr_c)
        || !temp_physically_valid(t.die_c)
}
fn temps_safe(t: &Telemetry) -> bool {
    temp_physically_valid(t.skin_c)
        && temp_physically_valid(t.vr_c)
        && temp_physically_valid(t.die_c)
        && matches!(
            (t.skin_c, t.vr_c, t.die_c),
            (Some(s), Some(v), Some(d)) if s < SAFETY_SKIN_MAX_C && v < SAFETY_VR_MAX_C && d < SAFETY_DIE_MAX_C
        )
}
fn auto_safe(t: &Telemetry) -> bool {
    auto_clean_errors(&t.errors) && temps_safe(t)
}
fn explicit_safe(t: &Telemetry) -> bool {
    errors_complete(&t.errors)
        && t.errors.die_source.as_deref() == Some("ok")
        && known_reason(&t.errors)
        && temps_safe(t)
}
fn safety_reason(t: &Telemetry) -> String {
    let e = &t.errors;
    if !errors_complete(e) {
        return "safety hold: panasonic_errors incomplete".into();
    }
    if e.die_source.as_deref() != Some("ok") {
        return format!(
            "safety hold: die_source={}",
            e.die_source.as_deref().unwrap_or("missing")
        );
    }
    if e.acpi_errors != Some(0)
        || e.invalid_temp != Some(0)
        || e.watchdog_timeouts != Some(0)
        || e.thermal_trips != Some(0)
        || !matches!(
            e.last_reason.as_deref(),
            Some("none" | "exit" | "resume" | "suspend" | "reboot")
        )
    {
        return format!(
            "safety hold: errors acpi={:?} invalid={:?} watchdog={:?} thermal={:?} last_reason={}",
            e.acpi_errors,
            e.invalid_temp,
            e.watchdog_timeouts,
            e.thermal_trips,
            e.last_reason.as_deref().unwrap_or("missing")
        );
    }
    if !temps_safe(t) {
        return format!(
            "safety hold: temperatures skin={:?} vr={:?} die={:?}",
            t.skin_c, t.vr_c, t.die_c
        );
    }
    "safety hold: errors not acceptable".into()
}
fn read_policy<B: Backend>(backend: &mut B, path: &str) -> PolicyRead {
    PolicyRead::from_bounded(backend.read_bounded(path, MAX_INTENT_BYTES))
}
fn mode_is_handback<B: Backend>(backend: &mut B, path: &str, firmware_handback: bool) -> bool {
    classify_mode(read_policy(backend, path), firmware_handback).value == ControlMode::System
}
fn is_fan_warning(err: &str) -> bool {
    err.starts_with("fan:")
        || err.starts_with("fan duty write")
        || err.starts_with("fan writes refused")
}
const PROC_UPTIME: &str = "/proc/uptime";
const BOOT_ID: &str = "/proc/sys/kernel/random/boot_id";
fn read_marker_clock<B: Backend>(backend: &mut B, boot_fallback: u64) -> (u64, Option<String>) {
    let marker_now = backend
        .read(PROC_UPTIME)
        .ok()
        .and_then(|text| text.split_whitespace().next()?.parse::<f64>().ok())
        .filter(|secs| secs.is_finite() && *secs >= 0.0)
        .map_or(boot_fallback, |secs| secs.floor() as u64);
    let boot_id = backend
        .read(BOOT_ID)
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    (marker_now, boot_id)
}
fn read_manual_fan<B: Backend>(
    backend: &mut B,
    path: &str,
    marker_now: u64,
    current_boot_id: Option<&str>,
) -> ManualFan {
    match backend.read_bounded(path, MAX_MARKER_BYTES) {
        BoundedRead::Missing => classify_manual_fan(None, current_boot_id, marker_now),
        BoundedRead::Invalid(reason) => ManualFan::Invalid(bounded_reason(&reason)),
        BoundedRead::Value(text) => classify_manual_fan(Some(&text), current_boot_id, marker_now),
    }
}
pub struct Daemon<B: Backend> {
    backend: B,
    paths: Paths,
    config: Config,
    hwmon: String,
    phase: Phase,
    auto: AutoTier,
    turbo: TurboGuard,
    curve: Curve,
    effective_tier: Tier,
    last_fan: Option<FanPlan>,
    last_curve: Option<Curve>,
    last_pl: Option<Limits1P2>,
    last_no_turbo: Option<u8>,
    pl_ceiling: Option<u8>,
    pl_cur: Option<u8>,
    pl_last_step: Option<u64>,
    pl_last_up: Option<u64>,
    pl_last_send: Option<u64>,
    pl_hyst: bool,
    last_pl_duty: Option<u8>,
    last_cpu: Option<CpuSample>,
    last_busy: Option<CpuBusy>,
    telemetry: Telemetry,
    ownership: Option<String>,
    heartbeat_ok: bool,
    drift_count: u64,
    last_error: Option<String>,
    policy_errors: Vec<String>,
    safety_ack: Option<ErrorInfo>,
    fan: FanController,
    skin: SkinTrust,
    vendor: VendorController,
    reassert: ReassertSchedule,
    bootstrap: Bootstrap,
    gap: GapTracker,
    ac_edge: AcEdgeState,
    boot_origin: u64,
    rapl: RaplSampler,
    last_power_w: Option<f64>,
    fan_target_c: Option<i32>,
    fan_gate_kick_pct: Option<u8>,
    fan_gate_initialized: bool,
    manual_active: bool,
    sensor_loss_released: bool,
    sysfs_cache: SysfsCache,
    epp_cache: epp::EppNodeCache,
}
impl<B: Backend> Daemon<B> {
    pub fn start(mut backend: B, paths: Paths, now: u64) -> Result<Self, DaemonError> {
        let config = match backend
            .read(&paths.config)
            .map_err(|e| format!("config read failed: {e}"))
            .and_then(|raw| Config::parse(&raw).map_err(|e| format!("invalid config: {e}")))
        {
            Ok(cfg) => cfg,
            Err(msg) => {
                write_error_state(&paths.state, now, "error", &msg);
                return Err(msg.into());
            }
        };
        let Some(hwmon) = discover_hwmon(&mut backend) else {
            let msg = "panasonic_ec hwmon not found".to_string();
            write_error_state(&paths.state, now, "error", &msg);
            return Err(msg.into());
        };
        let handback = mode_is_handback(&mut backend, &paths.mode_file, config.firmware_handback);
        let (boot_now, _) = read_marker_clock(&mut backend, now);
        let mut gap = GapTracker::new();
        let _ = gap.observe(boot_now, Some(now), config.gap_reset);
        let bootstrap = Bootstrap::new(now, config.bootstrap_at.clone());
        let mut d = Daemon {
            backend,
            paths,
            config,
            hwmon,
            phase: Phase::Firmware,
            auto: AutoTier::new(),
            turbo: TurboGuard::new(),
            curve: Curve::Cool,
            effective_tier: Tier::Balanced,
            last_fan: None,
            last_curve: None,
            last_pl: None,
            last_no_turbo: None,
            pl_ceiling: None,
            pl_cur: None,
            pl_last_step: None,
            pl_last_up: None,
            pl_last_send: None,
            pl_hyst: false,
            last_pl_duty: None,
            last_cpu: None,
            last_busy: None,
            telemetry: Telemetry::default(),
            ownership: None,
            heartbeat_ok: false,
            drift_count: 0,
            last_error: None,
            policy_errors: Vec::new(),
            safety_ack: None,
            fan: FanController::new(),
            skin: SkinTrust::new(),
            vendor: VendorController::new(),
            reassert: ReassertSchedule::new(now),
            bootstrap,
            gap,
            ac_edge: AcEdgeState::new(),
            boot_origin: now,
            rapl: RaplSampler::default(),
            last_power_w: None,
            fan_target_c: None,
            fan_gate_kick_pct: None,
            fan_gate_initialized: false,
            manual_active: false,
            sensor_loss_released: false,
            sysfs_cache: SysfsCache::default(),
            epp_cache: None,
        };
        let tel = read_telemetry_cached_no_rapl(&mut d.backend, Some(&d.hwmon), &mut d.sysfs_cache);
        d.telemetry = tel.clone();
        d.ownership = tel.ownership.clone();
        d.rapl.sample(&mut d.backend, now);
        d.rapl.fill_telemetry(&mut d.telemetry);
        if handback {
            if let Err(e) = epp::write_epp_desired_cached(
                &mut d.backend,
                CPU_ROOT,
                epp::EPP_BALANCE,
                &mut d.epp_cache,
            ) {
                let msg = d.abort(now, format!("neutral handback write failed: {e}"));
                return Err(msg.into());
            }
            if tel.ownership.as_deref() != Some("firmware") {
                if let Err(e) = write_ownership(&mut d.backend, &d.hwmon, "firmware") {
                    d.phase = Phase::Error;
                    d.last_error = Some(e.clone());
                    let _ = d.persist(now);
                    return Err(e.into());
                }
                d.ownership = Some("firmware".into());
            }
            d.phase = Phase::Firmware;
            d.heartbeat_ok = false;
            d.persist(now)?;
            return Ok(d);
        }
        if !auto_safe(&tel) {
            let reason = safety_reason(&tel);
            let own = tel.ownership.as_deref();
            d.safety_hold(now, own, reason);
            return Ok(d);
        }
        if let Err(e) = write_ownership(&mut d.backend, &d.hwmon, "managed") {
            let msg = d.abort(now, e);
            return Err(msg.into());
        }
        let r = write_heartbeat(&mut d.backend, &d.hwmon, 1);
        d.chk(now, r)?;
        d.ownership = Some("managed".into());
        d.heartbeat_ok = true;
        d.phase = Phase::Managed;
        d.apply_clock_at(now, boot_now, Some(now))?;
        Ok(d)
    }
    pub fn config(&self) -> &Config {
        &self.config
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn drift_count(&self) -> u64 {
        self.drift_count
    }
    pub fn hwmon(&self) -> &str {
        &self.hwmon
    }
    pub fn vendor_mode(&self) -> crate::vendor::PlModeInternal {
        self.vendor.mode()
    }
    pub fn fan_duty(&self) -> u8 {
        self.fan.duty()
    }
    pub fn heartbeat_ok(&self) -> bool {
        self.heartbeat_ok
    }
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
    fn reset_applied(&mut self) {
        self.sensor_loss_released = false;
        self.last_fan = None;
        self.last_curve = None;
        self.last_pl = None;
        self.last_no_turbo = None;
        self.pl_ceiling = None;
        self.pl_cur = None;
        self.pl_last_step = None;
        self.pl_last_up = None;
        self.pl_last_send = None;
        self.pl_hyst = false;
        self.last_pl_duty = None;
        self.fan.on_reconnect();
    }
    fn fan_label(&self) -> String {
        match self.last_fan.unwrap_or(FanPlan::AutoCurve(self.curve)) {
            FanPlan::AutoCurve(c) => format!("auto:{}", c.as_str()),
            FanPlan::Manual(n) => format!("manual:{n}"),
        }
    }
    fn state_json(&self, now: u64) -> Json {
        let temps = Json::arr(
            self.telemetry
                .temps_mc
                .iter()
                .map(|slot| slot.map_or(Json::Null, |mc| Json::Float(f64::from(mc) / 1000.0))),
        );
        let pl_pair = self.last_pl.unwrap_or(Limits1P2::new(0, 0));
        let sensor_loss = sensor_loss_of(&self.telemetry);
        let mut entries: Vec<(&str, Json)> = vec![
            ("schema_version", Json::Num(STATE_SCHEMA_VERSION)),
            ("timestamp", Json::Num(now as i64)),
            ("phase", Json::from(self.phase.as_str())),
            ("tier", Json::from(self.config.tier.as_str())),
            ("effective_tier", Json::from(self.effective_tier.as_str())),
            ("fan", Json::from(self.fan_label())),
            ("curve", Json::from(self.curve.as_str())),
            ("pl_w", Json::Num(i64::from(pl_pair.pl2_w))),
            ("pl1_w", Json::Num(i64::from(pl_pair.pl1_w))),
            ("pl2_w", Json::Num(i64::from(pl_pair.pl2_w))),
            (
                "no_turbo",
                Json::Num(i64::from(self.last_no_turbo.unwrap_or(1))),
            ),
            ("heartbeat_ok", Json::Bool(self.heartbeat_ok)),
            ("ownership", opt_str(&self.ownership)),
            ("temps_c", temps),
            ("skin_c", opt_f32(self.telemetry.skin_c)),
            ("vr_c", opt_f32(self.telemetry.vr_c)),
            ("die_c", opt_f32(self.telemetry.die_c)),
            ("errors", error_info_json(&self.telemetry.errors)),
            ("on_battery", opt_bool(self.telemetry.on_battery)),
            ("ppd_maybe", Json::Bool(self.telemetry.ppd_maybe)),
            ("drift_count", Json::Num(self.drift_count as i64)),
            ("power_w", self.last_power_w.map_or(Json::Null, Json::Float)),
            ("rapl_read_error", opt_str(&self.telemetry.rapl_read_error)),
            ("fan_gate", Json::from(self.fan.gate().as_str())),
            ({
                let vendor_on = self.vendor.vendor_on();
                let off_pending = self.vendor.off_pending();
                // Phase takes precedence: stopped/error/firmware are not actively managing the fan.
                let mode = if self.phase == Phase::Stopped {
                    "stopped"
                } else if self.phase == Phase::Firmware {
                    "firmware"
                } else if self.phase == Phase::Error {
                    "error"
                } else if off_pending {
                    "vendor_exit_pending"
                } else if vendor_on {
                    "vendor"
                } else if sensor_loss {
                    // Actual control path: !vendor_on && sensor_loss => force Cool curve + release.
                    // This overrides manual/PI/auto_curve regardless of fan config.
                    "sensor_loss_cool"
                } else if self.manual_active {
                    "manual"
                } else if self.config.fan == crate::model::FanMode::Pi {
                    "pi"
                } else {
                    "auto_curve"
                };
                ("fan_control_mode", Json::from(mode))
            }),
            (
                "fan_gate_active",
                Json::Bool({
                    self.phase == Phase::Managed
                        && self.ownership.as_deref() == Some("managed")
                        && !self.vendor.off_pending()
                        && !self.vendor.vendor_on()
                        && !sensor_loss
                        && !self.manual_active
                        && self.config.fan == crate::model::FanMode::Pi
                }),
            ),
            (
                "vendor_mode",
                Json::from(match self.vendor.mode() {
                    crate::vendor::PlModeInternal::TierEnvelope => "tier_envelope",
                    crate::vendor::PlModeInternal::Staging => "staging",
                    crate::vendor::PlModeInternal::VendorPerf => "vendor_perf",
                }),
            ),
            ("vendor_off_pending", Json::Bool(self.vendor.off_pending())),
            ("vendor_staging", Json::Bool(self.vendor.staging())),
            (
                "vendor_off_pending_for_s",
                self.vendor
                    .off_pending_for_s(now)
                    .map_or(Json::Null, |v| Json::Num(v as i64)),
            ),
            (
                "vendor_mirror",
                opt_bool(self.telemetry.observed_vendor_perf),
            ),
            ("eple_raw", opt_str(&self.telemetry.observed_eple_raw)),
            (
                "eple",
                self.telemetry
                    .observed_eple
                    .map_or(Json::Null, |v| Json::Num(v as i64)),
            ),
            (
                "vendor_truth",
                Json::from(
                    match crate::vendor::VendorTruth::from_eple(self.telemetry.observed_eple) {
                        crate::vendor::VendorTruth::Inside => "inside",
                        crate::vendor::VendorTruth::Left(_) => "left",
                        crate::vendor::VendorTruth::Unknown => "unknown",
                    },
                ),
            ),
            (
                "fan_target_c",
                self.fan_target_c
                    .map_or(Json::Null, |v| Json::Num(i64::from(v))),
            ),
            (
                "fan_gate_kick_pct",
                self.fan_gate_kick_pct
                    .map_or(Json::Null, |v| Json::Num(i64::from(v))),
            ),
            ("fan_duty_pct", Json::Num(i64::from(self.fan.duty()))),
            (
                "fan_integral_centi",
                Json::Num(i64::from(self.fan.integral())),
            ),
            (
                "fan_gate_initialized",
                Json::Bool(self.fan_gate_initialized),
            ),
        ];
        if let Some(err) = &self.last_error {
            entries.push(("last_error", Json::from(err.as_str())));
        }
        if !self.policy_errors.is_empty() {
            entries.push((
                "policy_errors",
                Json::arr(self.policy_errors.iter().cloned().map(Json::from)),
            ));
        }
        Json::obj(entries)
    }
    fn persist(&mut self, now: u64) -> Result<Json, DaemonError> {
        let snapshot = self.state_json(now);
        if let Err(e) = write_state_atomic(&self.paths.state, &snapshot) {
            self.last_error = Some(e.clone());
            return Err(e.into());
        }
        Ok(snapshot)
    }
    fn set_warnings(&mut self, warnings: &[String]) {
        if warnings.is_empty() {
            return;
        }
        match &self.last_error {
            Some(e) if e.starts_with("manual-fan marker invalid") || e == epp::AC_EDGE_WARN => {}
            _ => self.last_error = Some(warnings.join("; ")),
        }
    }
    fn chk<T>(&mut self, now: u64, r: Result<T, String>) -> Result<T, DaemonError> {
        match r {
            Ok(v) => Ok(v),
            Err(e) => {
                let perm = e.contains("Operation not permitted") || e.contains("Permission denied");
                let resume_like = matches!(
                    self.telemetry.errors.last_reason.as_deref(),
                    Some("resume" | "suspend")
                );
                if perm && resume_like {
                    return Err(DaemonError(format!("resume race: {e}")));
                }
                Err(DaemonError(self.abort(now, e)))
            }
        }
    }
    fn abort(&mut self, now: u64, msg: String) -> String {
        let hb = write_ownership(&mut self.backend, &self.hwmon, "firmware");
        self.phase = Phase::Error;
        self.heartbeat_ok = false;
        self.safety_ack = None;
        let final_msg = match hb {
            Ok(()) => {
                self.ownership = Some("firmware".into());
                msg
            }
            Err(e) => format!("{msg}; handback failed: {e}"),
        };
        self.last_error = Some(final_msg.clone());
        let snapshot = self.state_json(now);
        let _ = write_state_atomic(&self.paths.state, &snapshot);
        final_msg
    }
    fn safety_hold(&mut self, now: u64, ownership: Option<&str>, reason: String) -> Json {
        let mut msg = reason;
        if ownership == Some("firmware") {
            self.ownership = Some("firmware".into());
        } else {
            match write_ownership(&mut self.backend, &self.hwmon, "firmware") {
                Ok(()) => self.ownership = Some("firmware".into()),
                Err(e) => msg = format!("{msg}; firmware write failed: {e}"),
            }
        }
        self.phase = Phase::Firmware;
        self.heartbeat_ok = false;
        self.safety_ack = None;
        self.last_error = Some(msg.clone());
        let snapshot = self.state_json(now);
        if let Err(e) = write_state_atomic(&self.paths.state, &snapshot) {
            self.last_error = Some(format!("{msg}; state write failed: {e}"));
            return self.state_json(now);
        }
        snapshot
    }
    fn desired_pl(
        &mut self,
        now: u64,
        tier: Tier,
        on_battery: Option<bool>,
        tel: &Telemetry,
        current_duty: Option<u8>,
        sensor_loss: bool,
    ) -> u8 {
        if self.config.pl.is_manual() {
            return effective_pl_w(self.config.pl, tier, on_battery);
        }
        let ceiling = effective_pl_w(PlMode::Auto, tier, on_battery);
        let Some(mut cur) = self.pl_cur else {
            let init = if sensor_loss {
                PL_MIN_W.min(ceiling)
            } else {
                ceiling
            };
            self.pl_cur = Some(init);
            self.pl_ceiling = Some(ceiling);
            self.pl_last_step = Some(now);
            self.pl_last_up = Some(now);
            self.pl_hyst = false;
            return init;
        };
        let prev_ceiling = self.pl_ceiling.unwrap_or(ceiling);
        if ceiling != prev_ceiling {
            if ceiling < prev_ceiling {
                let next = cur.min(ceiling);
                if next < cur {
                    self.pl_hyst = true;
                }
                cur = next;
            } else if sensor_loss {
                // sensor loss: never step up on ceiling increase
                cur = cur.min(ceiling);
            } else {
                cur = ceiling;
                self.pl_hyst = false;
                self.pl_last_up = Some(now);
            }
            self.pl_ceiling = Some(ceiling);
        } else if self
            .pl_last_step
            .is_none_or(|t| now.saturating_sub(t) >= self.config.pl_step_interval)
        {
            let far = tel.vr_c.is_some_and(|v| v <= PL_FAR_VR_C);
            let up_interval = if far { PL_UP_FAST_S } else { PL_UP_INTERVAL_S };
            let rate_ok = self
                .pl_last_up
                .is_none_or(|t| now.saturating_sub(t) >= up_interval);
            let duty_stable = pl_duty_stable(self.last_pl_duty, current_duty);
            let up_allowed = !sensor_loss && rate_ok && (duty_stable || far);
            let stepped = pl_envelope_step(
                ceiling,
                cur,
                tel.vr_c,
                tel.die_c,
                PL_MIN_W,
                up_allowed,
                self.pl_hyst,
            );
            let next = pl_skin_backstop(stepped, tel.skin_c, PL_MIN_W);
            let next = if sensor_loss { next.min(cur) } else { next };
            if next > cur {
                self.pl_hyst = false;
                self.pl_last_up = Some(now);
            } else if next < cur {
                self.pl_hyst = true;
            }
            cur = next;
            self.pl_last_step = Some(now);
            self.last_pl_duty = current_duty;
        }
        cur = cur.clamp(PL_MIN_W, ceiling);
        self.pl_cur = Some(cur);
        cur
    }
    /// 1s RAPL sample: tracks interval peak power (fails silently).
    pub fn sample_power_at(&mut self, now: u64) {
        self.rapl.sample(&mut self.backend, now);
    }
    fn observe_power(&mut self, now: u64) -> Option<f64> {
        self.rapl.observe_avg(now)
    }
    fn apply_clock_at(
        &mut self,
        now: u64,
        boot: u64,
        mono: Option<u64>,
    ) -> Result<Json, DaemonError> {
        let gap_detected = self
            .gap
            .observe(boot, mono, self.config.gap_reset)
            .is_some();
        if gap_detected {
            self.skin.note_gap(BootTime(now));
            self.reassert.force_resume();
            self.bootstrap.clear_backoff();
            self.fan.reset_for_resume();
            self.vendor.reset_for_resume();
            // RAPL anchor/peak across a time discontinuity would produce bogus-low power.
            // Fail closed: force fresh baseline so power is unknown until resampled.
            self.rapl = RaplSampler::default();
            self.last_power_w = None;
        }
        // Ensure RAPL sample is fresh (no-op if already sampled this second).
        self.sample_power_at(now);
        let mut tel = read_telemetry_cached_no_rapl(
            &mut self.backend,
            Some(&self.hwmon),
            &mut self.sysfs_cache,
        );
        self.rapl.fill_telemetry(&mut tel);
        if let Some(sample) = read_proc_stat(&mut self.backend) {
            if let Some(prev) = &self.last_cpu {
                self.last_busy = cpu_busy_delta(prev, &sample);
            }
            self.last_cpu = Some(sample);
        }
        let prev_errors = self.telemetry.errors.clone();
        let prev_complete = errors_complete(&prev_errors);
        if tel.ownership.as_deref() != Some("managed") {
            let own = tel.ownership.clone();
            if self.safety_ack.is_some() {
                self.telemetry = tel;
                return Ok(self.safety_hold(
                    now,
                    own.as_deref(),
                    "safety hold: external ownership change requires explicit SIGHUP".into(),
                ));
            }
            if !auto_safe(&tel) {
                let reason = safety_reason(&tel);
                self.telemetry = tel;
                return Ok(self.safety_hold(now, own.as_deref(), reason));
            }
            let resume_like = !gap_detected
                && matches!(
                    tel.errors.last_reason.as_deref(),
                    Some("resume") | Some("suspend")
                );
            // Persist fresh telemetry even if the reassert hits a transient resume-race EPERM.
            self.telemetry = tel.clone();
            let r = write_ownership(&mut self.backend, &self.hwmon, "managed")
                .and_then(|()| write_heartbeat(&mut self.backend, &self.hwmon, 1));
            self.chk(now, r)
                .map_err(|e| DaemonError(format!("ownership drift reassert failed: {e}")))?;
            self.ownership = Some("managed".into());
            self.heartbeat_ok = true;
            tel.ownership = Some("managed".into());
            self.drift_count += 1;
            self.last_error = None;
            if resume_like {
                self.skin.note_gap(BootTime(now));
                self.reassert.force_resume();
                self.bootstrap.clear_backoff();
                self.fan.reset_for_resume();
                self.vendor.reset_for_resume();
                // Same as gap path: stale RAPL window across suspend/resume is meaningless.
                self.rapl = RaplSampler::default();
                self.last_power_w = None;
            }
            self.reset_applied();
        } else {
            let errors_ok = match &self.safety_ack {
                Some(ack) => {
                    // A clean snapshot is always safe; otherwise require the exact acked snapshot.
                    auto_clean_errors(&tel.errors)
                        || (errors_complete(&tel.errors)
                            && &tel.errors == ack
                            && known_reason(&tel.errors))
                }
                None => auto_clean_errors(&tel.errors),
            };
            // Clean lifecycle transitions (none/exit/resume/suspend/reboot, counters 0)
            // are not dangerous; only changes to a non-clean snapshot force a hold.
            let changed =
                prev_complete && prev_errors != tel.errors && !auto_clean_errors(&tel.errors);
            // F-001: re-check physical temperature safety before any control write
            // while managed; not-safe/missing/non-finite temperatures hold FIRMWARE.
            let temps_ok = temps_safe(&tel);
            if !errors_ok || !temps_ok || changed {
                let reason = if !errors_ok || !temps_ok {
                    safety_reason(&tel)
                } else {
                    "safety hold: panasonic_errors snapshot changed".into()
                };
                let own = tel.ownership.clone();
                self.telemetry = tel;
                return Ok(self.safety_hold(now, own.as_deref(), reason));
            }
            if auto_clean_errors(&tel.errors) {
                self.safety_ack = None;
            }
            self.ownership = Some("managed".into());
        }
        self.telemetry = tel;
        let tel = self.telemetry.clone();
        // Policy files (valid files override config; invalid gives conservative + error).
        let tier_read = read_policy(&mut self.backend, &self.paths.tier_file);
        let mode_read = read_policy(&mut self.backend, &self.paths.mode_file);
        let turbo_read = read_policy(&mut self.backend, &self.paths.turbo_file);
        let merged = merge_policy(
            self.config.firmware_handback,
            self.config.tier,
            self.config.turbo,
            tier_read,
            mode_read,
            turbo_read,
        );
        self.policy_errors = merged.errors.clone();
        if merged.mode == ControlMode::System {
            if let Err(e) = epp::write_epp_desired_cached(
                &mut self.backend,
                CPU_ROOT,
                epp::EPP_BALANCE,
                &mut self.epp_cache,
            ) {
                let msg = self.abort(now, format!("neutral handback write failed: {e}"));
                return Err(msg.into());
            }
            if tel.ownership.as_deref() != Some("firmware") {
                let r = write_ownership(&mut self.backend, &self.hwmon, "firmware");
                self.chk(now, r)?;
            }
            self.ownership = Some("firmware".into());
            self.safety_ack = None;
            self.phase = Phase::Firmware;
            self.heartbeat_ok = false;
            self.last_error = None;
            return self.persist(now);
        }
        let manual_path = self.paths.manual_fan_file.clone();
        let (marker_now, current_boot_id) = read_marker_clock(&mut self.backend, boot);
        let manual_state = read_manual_fan(
            &mut self.backend,
            &manual_path,
            marker_now,
            current_boot_id.as_deref(),
        );
        if let Some(warning) = manual_state.warning() {
            self.last_error = Some(warning);
        } else if self
            .last_error
            .as_deref()
            .is_some_and(|e| e.starts_with("manual-fan marker invalid"))
        {
            self.last_error = None;
        }
        let manual_speed = manual_state.speed();
        let manual_active = manual_speed.is_some();
        if self.manual_active && !manual_active {
            self.fan.on_manual_cleared();
        }
        self.manual_active = manual_active;
        let sensor_loss = sensor_loss_of(&tel);
        if !sensor_loss {
            self.sensor_loss_released = false;
        }
        let manual = match merged.tier {
            TierIntent::Fixed(t) => Some(t),
            TierIntent::Auto => None,
        };
        let (busy_cores, ncpu) = match self.last_busy {
            Some(b) => (Some(b.busy_cores), Some(b.ncpu)),
            None => (None, None),
        };
        let auto_out = self.auto.tick(
            now,
            busy_cores,
            ncpu,
            tel.on_battery,
            manual,
            false,
            sensor_loss,
        );
        let eff_tier = effective_tier(manual, auto_out.tier, tel.on_battery, false);
        let power_w = self.observe_power(now);
        let rapl_peak_w = self.rapl.take_peak_w();
        self.last_power_w = power_w;
        let power_peak_for_skin = match (power_w, rapl_peak_w) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        self.fan_gate_kick_pct = None;
        let skin1 = tel.temps_mc[1].map(|mc| (mc as f32 / 1000.0).round() as i32);
        let skin2 = tel.temps_mc[2].map(|mc| (mc as f32 / 1000.0).round() as i32);
        let die_i = tel.die_c.map(|d| d.round() as i32);
        let vr_i = tel.vr_c.map(|v| v.round() as i32);
        let fan_continuous = self.config.fan == FanMode::Pi;
        let claim = if manual_active {
            "manual".to_string()
        } else if fan_continuous && self.fan.duty() > 0 && !self.vendor.vendor_on() {
            format!("override:{}", self.fan.duty())
        } else if self.last_fan == Some(FanPlan::Manual(0)) {
            "override:0".to_string()
        } else {
            "auto".to_string()
        };
        let fan_source = Some(self.fan.source(fan_continuous, &claim, manual_active));
        let skin_sample = SkinSample {
            skin1,
            skin2,
            die_c: die_i,
            vr_c: vr_i,
            power_w,
            power_peak_w: power_peak_for_skin,
            fan_duty_pct: (self.config.fan == FanMode::Pi).then(|| f64::from(self.fan.duty())),
            fan_source,
            idle_released: self.config.fan == FanMode::Pi && self.fan.duty() == 0,
        };
        let trusted = if self.config.skin_trust {
            self.skin.step(&skin_sample, BootTime(now))
        } else {
            true
        };
        let untrusted = self.config.skin_trust && !trusted;
        let gate_c = self.config.skin_gate_c.map(|v| v as f32);
        let desired_curve = if untrusted || sensor_loss {
            Curve::Cool
        } else {
            curve_desired_cfg(
                self.curve,
                tel.skin_c,
                tel.die_c,
                tel.vr_c,
                gate_c,
                self.config.skin_gate_hyst_c as f32,
                self.config.die_reflex_c as f32,
            )
        };
        let mut want_vendor = wants_vendor_perf(self.config.vendor_perf, tel.on_battery, eff_tier);
        // VR guard: vendor_on bypasses fan/curve/PL; force leave before hard stopline.
        let vr_exit_c = crate::vendor::vendor_vr_exit_c(self.config.vendor_vr_fallback_c);
        if self.vendor.vendor_on() && tel.vr_c.is_some_and(|v| v >= vr_exit_c) {
            want_vendor = false;
        }
        // Sensor loss: refuse vendor staging/on and force leave 0xFF.
        if sensor_loss {
            want_vendor = false;
        }
        let applied_duty = if self.config.fan == FanMode::Pi {
            Some(self.fan.duty())
        } else {
            match self.last_fan {
                Some(FanPlan::Manual(n)) => Some(n),
                _ => None,
            }
        };
        let vin = VendorInput {
            now,
            want: want_vendor,
            busy_pct: self.last_busy.map(|b| b.avg_pct),
            duty: applied_duty,
            vr: tel.vr_c,
            die: tel.die_c,
            skin: tel.skin_c,
            manual: manual_speed,
            observed: tel.observed_vendor_perf,
            eple: tel.observed_eple,
            min_busy_pct: self.config.vendor_min_busy_pct,
            vr_fallback_c: self.config.vendor_vr_fallback_c,
        };
        let vout = match self.vendor.step(&vin, &mut self.backend, &self.hwmon) {
            Ok(o) => o,
            Err(e) => return Err(self.abort(now, e).into()),
        };
        self.set_warnings(&vout.warnings);
        if vout.warnings.is_empty()
            && !self.vendor.off_pending()
            && self
                .last_error
                .as_deref()
                .is_some_and(|e| e.starts_with("vendor perf:"))
        {
            self.last_error = None;
        }
        let vendor_on = vout.vendor_on;
        if vout.off_pending || vout.entered_vendor {
            if vout.entered_vendor {
                self.fan.on_vendor_handoff();
                self.last_fan = Some(FanPlan::AutoCurve(self.curve));
            }
            self.effective_tier = eff_tier;
            self.heartbeat_ok = true;
            return self.persist(now);
        }
        if vout.left_vendor {
            if let Some(speed) = vout.manual_written.filter(|s| Some(*s) == manual_speed) {
                self.fan.note_manual_retake(speed);
                self.last_fan = Some(FanPlan::Manual(speed));
            } else {
                // Vendor released fan to EC auto; reassert this tick (no early return).
                self.fan.on_vendor_handoff();
                self.fan.on_resume();
                self.fan.note_claim_change();
                self.last_fan = None;
            }
        }
        let bootstrap_point = self.bootstrap.due(now);
        let reassert_due = self.reassert.due(
            now,
            desired_curve == Curve::Cool,
            tel.skin_c,
            self.config.reassert_cool,
            self.config.reassert_quiet,
            self.config.low as f32,
        );
        let force = bootstrap_point.is_some() || reassert_due;
        let staging_floor = vout.fan_floor.is_some()
            && power_w.is_some_and(|w| w >= self.config.fan_tuning.load_power_w);
        // Curve / fan block.
        let mut curve_applied = false;
        if !vendor_on {
            if sensor_loss {
                // Fail-safe: any sensor missing => cool curve, release override, no manual/PI control.
                let mismatch = tel.observed_curve.is_some_and(|o| o != Curve::Cool);
                if self.last_curve != Some(Curve::Cool) || mismatch || force {
                    let r = write_curve(&mut self.backend, &self.hwmon, Curve::Cool);
                    self.chk(now, r)?;
                }
                let last_fan_manual = matches!(self.last_fan, Some(FanPlan::Manual(_)));
                if sensor_loss_release_needed(
                    manual_speed.is_some(),
                    last_fan_manual,
                    self.fan.duty(),
                    self.fan.release_pending(),
                    self.sensor_loss_released,
                ) {
                    let r = release_fan(&mut self.backend, &self.hwmon);
                    self.chk(now, r)?;
                    self.fan.on_system_release(true);
                    self.sensor_loss_released = true;
                }
                self.curve = Curve::Cool;
                self.last_curve = Some(Curve::Cool);
                self.last_fan = Some(FanPlan::AutoCurve(Curve::Cool));
            } else if let Some(speed) = manual_speed {
                if self.last_fan != Some(FanPlan::Manual(speed)) || force {
                    let r = write_manual_fan(&mut self.backend, &self.hwmon, speed);
                    self.chk(now, r)?;
                }
                self.last_fan = Some(FanPlan::Manual(speed));
                self.fan.note_manual_retake(speed);
            } else if self.config.fan == FanMode::Pi {
                // Curve first so applied=true re-asserts the fan.
                let mismatch = tel.observed_curve.is_some_and(|o| o != desired_curve);
                if self.last_curve == Some(desired_curve) && mismatch {
                    self.drift_count += 1;
                }
                if self.last_curve != Some(desired_curve) || mismatch || force {
                    let r = write_curve(&mut self.backend, &self.hwmon, desired_curve);
                    self.chk(now, r)?;
                    curve_applied = true;
                }
                self.curve = desired_curve;
                self.last_curve = Some(desired_curve);
                let mut cfg = fan::FanDutyCfg::from_tuning(&self.config.fan_tuning, eff_tier);
                if vout.fan_floor.is_some() || self.vendor.staging() {
                    cfg.die_hard_wind_integral = true;
                    cfg.target_c = crate::vendor::vendor_vr_target(cfg.target_c, tel.vr_c);
                }
                let skin_for_pi = if untrusted {
                    die_i.map(|d| skin_hi_c(d, power_w) as f32)
                } else if die_i.is_none() {
                    None
                } else {
                    tel.skin_c
                };
                let die_for_pi = die_i.unwrap_or(99);
                let gate_cfg = IdleGateCfg {
                    idle_target_c: self.config.fan_tuning.target_idle_c,
                    load_target_c: fan::target_for_tier(eff_tier, &self.config.fan_tuning),
                    idle_power_w: self.config.fan_tuning.idle_power_w,
                    load_power_w: self.config.fan_tuning.load_power_w,
                    idle_dwell_s: self.config.fan_tuning.idle_dwell_s,
                    load_dwell_s: self.config.fan_tuning.load_dwell_s,
                    kick_pct: self.config.fan_tuning.load_kick_pct,
                    deadband_c: self.config.fan_tuning.deadband_c,
                    boot_grace: now.saturating_sub(self.boot_origin) < fan::BOOT_GRACE_S,
                };
                let gate_step = self.fan.gate_step(
                    power_w,
                    skin_for_pi.map(|s| s.round() as i32),
                    die_for_pi,
                    BootTime(now),
                    &gate_cfg,
                );
                // Load holds a minimum fan duty; VR pressure raises it; staging keeps 100.
                let mut duty_floor = match gate_step.gate {
                    Gate::Load => {
                        let vr_floor = if tel.vr_c.is_some_and(|v| v >= 48.0) {
                            70
                        } else if tel.vr_c.is_some_and(|v| v >= 45.0) {
                            45
                        } else {
                            0
                        };
                        Some(gate_cfg.kick_pct.max(vr_floor).min(cfg.duty_max))
                    }
                    Gate::Idle => None,
                };
                if staging_floor {
                    duty_floor = Some(100);
                }
                // The gate owns the target: idle 34 C vs per-tier load target.
                self.fan_target_c = Some(gate_step.target_c);
                self.fan_gate_kick_pct = gate_step.kick;
                self.fan_gate_initialized |= gate_step.initialized;
                cfg.target_c = gate_step.target_c;
                let untrusted_for = self.skin.untrusted_for(BootTime(now));
                let hwmon = self.hwmon.clone();
                let fan_input = FanInput {
                    fan_continuous: true,
                    skin: skin_for_pi,
                    die: die_for_pi,
                    envelope: untrusted,
                    trusted,
                    applied: curve_applied,
                    manual: false,
                    now: BootTime(now),
                    untrusted_for,
                    reassert_cool: self.config.reassert_cool,
                    dry_run: false,
                    kick: gate_step.kick,
                    duty_floor,
                    cfg: &cfg,
                };
                let backend = &mut self.backend;
                let fan = &mut self.fan;
                let outcome = fan.step(fan_input, &mut |duty| {
                    if duty > 0 {
                        write_manual_fan(backend, &hwmon, duty)
                    } else {
                        release_fan(backend, &hwmon)
                    }
                });
                let fan_fault_active = self.fan.refused() > 0
                    || self.fan.fallback_until().is_some_and(|until| now < until.0);
                if outcome.step == FanStep::FallbackCool {
                    let ok = write_curve(&mut self.backend, &self.hwmon, Curve::Cool);
                    let fallback_notes = self.fan.note_fallback(ok.is_ok());
                    if ok.is_ok() {
                        self.curve = Curve::Cool;
                        self.last_curve = Some(Curve::Cool);
                        let mut notes = outcome.warnings.clone();
                        notes.extend(fallback_notes);
                        self.set_warnings(&notes);
                        if notes.is_empty()
                            && !fan_fault_active
                            && self.last_error.as_deref().is_some_and(is_fan_warning)
                        {
                            self.last_error = None;
                        }
                    } else {
                        let msg = if fallback_notes.is_empty() {
                            "fan: cool fallback curve write failed".to_string()
                        } else {
                            format!(
                                "fan: cool fallback curve write failed: {}",
                                fallback_notes.join("; ")
                            )
                        };
                        return Err(self.abort(now, msg).into());
                    }
                } else {
                    self.set_warnings(&outcome.warnings);
                    if outcome.warnings.is_empty()
                        && !fan_fault_active
                        && self.last_error.as_deref().is_some_and(is_fan_warning)
                    {
                        self.last_error = None;
                    }
                }
                if self.fan.duty() > 0 {
                    self.last_fan = Some(FanPlan::Manual(self.fan.duty()));
                } else {
                    self.last_fan = Some(FanPlan::AutoCurve(self.curve));
                }
            } else if staging_floor {
                if self.last_fan != Some(FanPlan::Manual(100)) || force {
                    let r = write_manual_fan(&mut self.backend, &self.hwmon, 100);
                    self.chk(now, r)?;
                }
                self.last_fan = Some(FanPlan::Manual(100));
            } else {
                let mut plan = effective_fan_plan(
                    self.config.fan,
                    sensor_loss,
                    self.curve,
                    tel.skin_c,
                    tel.die_c,
                    tel.vr_c,
                );
                if untrusted && let FanPlan::AutoCurve(_) = plan {
                    plan = FanPlan::AutoCurve(Curve::Cool);
                }
                match plan {
                    FanPlan::AutoCurve(c) => {
                        let prev_plan = self.last_fan;
                        let mismatch = tel.observed_curve.is_some_and(|o| o != c);
                        if self.last_curve == Some(c) && mismatch {
                            self.drift_count += 1;
                        }
                        if self.last_curve != Some(c) || mismatch || force {
                            let r = write_curve(&mut self.backend, &self.hwmon, c);
                            self.chk(now, r)?;
                        }
                        if matches!(prev_plan, Some(FanPlan::Manual(_))) {
                            let r = release_fan(&mut self.backend, &self.hwmon);
                            self.chk(now, r)?;
                        }
                        self.curve = c;
                        self.last_curve = Some(c);
                    }
                    FanPlan::Manual(pct) => {
                        if self.last_fan != Some(FanPlan::Manual(pct)) || force {
                            let r = write_manual_fan(&mut self.backend, &self.hwmon, pct);
                            self.chk(now, r)?;
                        }
                    }
                }
                self.last_fan = Some(plan);
            }
        }
        // PL dual-value block.
        if !vendor_on {
            let desired_limits =
                if let Some(limits) = manual_mode_limits(self.config.pl, tel.on_battery) {
                    limits
                } else {
                    let w = self.desired_pl(
                        now,
                        eff_tier,
                        tel.on_battery,
                        &tel,
                        applied_duty,
                        sensor_loss,
                    );
                    applied_pl_limits(w, tel.on_battery)
                };
            let hwmon_pl1 = format!("{}/panasonic_pl1_w", self.hwmon);
            let hwmon_pl2 = format!("{}/panasonic_pl2_w", self.hwmon);
            let use_pair = self.backend.exists(&hwmon_pl1) && self.backend.exists(&hwmon_pl2);
            let mismatch = if use_pair {
                match (tel.observed_pl1_w, tel.observed_pl2_w) {
                    (Some(a), Some(b)) => Limits1P2::new(a, b) != desired_limits,
                    _ => false,
                }
            } else {
                let fallback_uw = u64::from(applied_pl_fallback_w(desired_limits)) * 1_000_000;
                tel.observed_pl_uw.is_some_and(|u| u != fallback_uw)
            };
            if self.last_pl == Some(desired_limits) && mismatch {
                self.drift_count += 1;
            }
            let manual_resend = self.config.pl.is_manual()
                && self
                    .pl_last_send
                    .is_none_or(|t| now.saturating_sub(t) >= self.config.pl_reassert);
            if self.last_pl != Some(desired_limits) || mismatch || force || manual_resend {
                let r = if use_pair {
                    write_pl_pair(&mut self.backend, &self.hwmon, desired_limits)
                } else {
                    write_pl_watts(
                        &mut self.backend,
                        &self.hwmon,
                        applied_pl_fallback_w(desired_limits),
                    )
                };
                if self.config.pl.is_manual() {
                    self.pl_last_send = Some(now);
                }
                self.chk(now, r)?;
            }
            self.last_pl = Some(desired_limits);
        }
        // Turbo/no_turbo block.
        let skin1_raw = tel.temps_mc[1].map(|mc| mc as f32 / 1000.0);
        let skin2_raw = tel.temps_mc[2].map(|mc| mc as f32 / 1000.0);
        let manual_tier = manual.is_some();
        let guard = self.turbo.step(
            now,
            skin1_raw,
            skin2_raw,
            tel.vr_c,
            tel.die_c,
            tel.on_battery,
            manual_tier,
            false,
            !sensor_loss,
        );
        let desired_nt = desired_no_turbo(merged.turbo, eff_tier, tel.on_battery, guard.allow);
        let nt_mismatch = tel.no_turbo.is_some_and(|v| v != desired_nt);
        if self.last_no_turbo == Some(desired_nt) && nt_mismatch {
            self.drift_count += 1;
        }
        if self.last_no_turbo != Some(desired_nt) || nt_mismatch || force {
            let r = write_no_turbo(&mut self.backend, desired_nt);
            self.chk(now, r)?;
        }
        self.last_no_turbo = Some(desired_nt);
        // EPP write via discovered cpuN cpufreq nodes (no nodes = skip).
        let on_ac = !battery_failsafe(tel.on_battery);
        let (_, desired_epp) = epp::desired_lever(
            merged.mode,
            merged.mode_source,
            merged.tier,
            eff_tier,
            on_ac,
            merged.turbo,
            merged.turbo_source,
        );
        if let Err(e) = epp::write_epp_desired_cached(
            &mut self.backend,
            CPU_ROOT,
            desired_epp,
            &mut self.epp_cache,
        ) {
            self.chk(now, Err::<(), String>(e))?;
        }
        // AC edge default policy write (non-fatal; 60 s warning backoff).
        let manual_name = match merged.tier {
            TierIntent::Fixed(_) => Some(merged.tier.as_str()),
            TierIntent::Auto => None,
        };
        if let Some(edge) = self
            .ac_edge
            .step(now, tel.on_battery, merged.mode, manual_name)
        {
            let r = self
                .backend
                .write_atomic(&self.paths.tier_file, &format!("{}\n", edge.tier))
                .and_then(|()| {
                    self.backend
                        .write_atomic(&self.paths.turbo_file, &format!("{}\n", edge.turbo))
                });
            match self.ac_edge.note_result(r.is_ok(), now) {
                Some(warn) => self.last_error = Some(warn),
                None if r.is_ok() && self.last_error.as_deref() == Some(epp::AC_EDGE_WARN) => {
                    self.last_error = None;
                }
                None => {}
            }
        }
        if !vendor_on {
            if let Some(point) = bootstrap_point {
                self.bootstrap.note_result(point, now, true);
            }
            if force {
                self.reassert.record(now, true);
            }
        }
        self.effective_tier = eff_tier;
        self.heartbeat_ok = true;
        match self.persist(now) {
            Ok(snapshot) => Ok(snapshot),
            Err(e) => {
                let msg = self.abort(now, format!("state write failed: {e}"));
                Err(msg.into())
            }
        }
    }
    /// Lightweight heartbeat for 1 s main-loop ticks between control ticks.
    /// Writes only `panasonic_heartbeat=1` while Managed. Failures are
    /// recorded (bounded) without panic or control writes; the next 5 s
    /// control tick's existing resume-race/abort logic handles recovery.
    pub fn heartbeat_at(&mut self, now: u64) -> Result<(), DaemonError> {
        let _ = now;
        if self.phase != Phase::Managed {
            return Ok(());
        }
        match write_heartbeat(&mut self.backend, &self.hwmon, 1) {
            Ok(()) => {
                self.heartbeat_ok = true;
                if self.last_error.as_deref().is_some_and(|e| {
                    e.starts_with("heartbeat failed:") || e.starts_with("resume race:")
                }) {
                    self.last_error = None;
                }
                Ok(())
            }
            Err(e) => {
                self.heartbeat_ok = false;
                let msg = bounded_reason(&format!("heartbeat failed: {e}"));
                self.last_error = Some(msg.clone());
                Err(DaemonError(msg))
            }
        }
    }
    pub fn tick_at(&mut self, now: u64) -> Result<Json, DaemonError> {
        self.tick_clock_at(now, now, Some(now))
    }
    pub fn tick_clock_at(
        &mut self,
        now: u64,
        boottime: u64,
        monotonic: Option<u64>,
    ) -> Result<Json, DaemonError> {
        let mut retries = 0usize;
        loop {
            match self.tick_clock_at_body(now, boottime, monotonic) {
                Ok(v) => {
                    let retry_heartbeat_failure = retries < RESUME_RACE_RETRIES
                        && self
                            .last_error
                            .as_deref()
                            .is_some_and(|e| e.starts_with("heartbeat failed:"))
                        && matches!(
                            self.telemetry.errors.last_reason.as_deref(),
                            Some("resume" | "suspend")
                        );
                    if retry_heartbeat_failure {
                        retries += 1;
                        continue;
                    }
                    return Ok(v);
                }
                Err(e) if e.0.contains("resume race:") => {
                    if retries < RESUME_RACE_RETRIES {
                        retries += 1;
                        continue;
                    }
                    self.heartbeat_ok = false;
                    self.ownership = None;
                    if self.last_error.is_none() {
                        self.last_error = Some(e.0.clone());
                    }
                    return self.persist(now);
                }
                Err(e) => return Err(e),
            }
        }
    }
    fn tick_clock_at_body(
        &mut self,
        now: u64,
        boottime: u64,
        monotonic: Option<u64>,
    ) -> Result<Json, DaemonError> {
        if self.phase != Phase::Managed {
            return Err("daemon not managed".to_string().into());
        }
        let hb = write_heartbeat(&mut self.backend, &self.hwmon, 1);
        if let Err(e) = hb {
            let mut tel = read_telemetry_cached_no_rapl(
                &mut self.backend,
                Some(&self.hwmon),
                &mut self.sysfs_cache,
            );
            self.rapl.fill_telemetry(&mut tel);
            self.telemetry = tel.clone();
            if tel.ownership.as_deref() != Some("managed") {
                let own = tel.ownership.clone();
                if self.safety_ack.is_some() || !auto_safe(&tel) {
                    let reason = if self.safety_ack.is_some() {
                        "safety hold: external ownership change requires explicit SIGHUP".into()
                    } else {
                        safety_reason(&tel)
                    };
                    self.telemetry = tel;
                    return Ok(self.safety_hold(now, own.as_deref(), reason));
                }
                let resume_like = matches!(
                    tel.errors.last_reason.as_deref(),
                    Some("resume") | Some("suspend")
                );
                let r = write_ownership(&mut self.backend, &self.hwmon, "managed")
                    .and_then(|()| write_heartbeat(&mut self.backend, &self.hwmon, 1));
                if let Err(e2) = r {
                    let msg = format!("heartbeat failed: {e}; reassert failed: {e2}");
                    let perm = e.contains("Operation not permitted")
                        || e.contains("Permission denied")
                        || e2.contains("Operation not permitted")
                        || e2.contains("Permission denied");
                    if perm && resume_like {
                        // Resume/PM race can flip ownership to firmware between writes; recover next tick.
                        self.heartbeat_ok = false;
                        self.ownership = None;
                        self.last_error = Some(msg);
                        return self.persist(now);
                    }
                    return Err(self.abort(now, msg).into());
                }
                self.ownership = Some("managed".into());
                self.drift_count += 1;
                self.heartbeat_ok = true;
                if self.last_error.as_deref().is_some_and(|err| {
                    err.starts_with("heartbeat failed:") || err.starts_with("resume race:")
                }) {
                    self.last_error = None;
                }
                if resume_like {
                    self.skin.note_gap(BootTime(now));
                    self.reassert.force_resume();
                    self.bootstrap.clear_backoff();
                    self.fan.reset_for_resume();
                    self.vendor.reset_for_resume();
                }
                self.reset_applied();
            } else {
                let msg = format!("heartbeat failed: {e}");
                let perm = e.contains("Operation not permitted") || e.contains("Permission denied");
                let resume_like = matches!(
                    tel.errors.last_reason.as_deref(),
                    Some("resume") | Some("suspend")
                );
                if perm && resume_like {
                    // The first recovery write may have succeeded before the
                    // resume race reset ownership again; keep the bounded
                    // resume retry/tick recovery path instead of aborting.
                    self.heartbeat_ok = false;
                    self.ownership = None;
                    self.last_error = Some(msg);
                    return self.persist(now);
                }
                return Err(self.abort(now, msg).into());
            }
        } else {
            self.heartbeat_ok = true;
            if self.last_error.as_deref().is_some_and(|e| {
                e.starts_with("heartbeat failed:") || e.starts_with("resume race:")
            }) {
                self.last_error = None;
            }
        }
        self.apply_clock_at(now, boottime, monotonic)
    }
    pub fn reload_at(&mut self, now: u64) -> Result<Json, DaemonError> {
        let parsed = self
            .backend
            .read(&self.paths.config)
            .map_err(|e| format!("config read failed: {e}"))
            .and_then(|raw| Config::parse(&raw).map_err(|e| format!("invalid config: {e}")));
        let cfg = match parsed {
            Ok(cfg) => cfg,
            Err(msg) => {
                let final_msg = self.abort(now, msg);
                return Err(final_msg.into());
            }
        };
        self.config = cfg;
        if let Some(hwmon) = discover_hwmon(&mut self.backend) {
            self.hwmon = hwmon;
        }
        // Reload clears stale errors, but never hides an active vendor/fan fault.
        if !self.vendor.off_pending()
            && self.fan.refused() == 0
            && !self.fan.fallback_until().is_some_and(|until| now < until.0)
        {
            self.last_error = None;
        }
        self.policy_errors.clear();
        self.reset_applied();
        self.bootstrap = Bootstrap::new(now, self.config.bootstrap_at.clone());
        let mode_path = self.paths.mode_file.clone();
        let handback =
            mode_is_handback(&mut self.backend, &mode_path, self.config.firmware_handback);
        let mut tel = read_telemetry_cached_no_rapl(
            &mut self.backend,
            Some(&self.hwmon),
            &mut self.sysfs_cache,
        );
        self.rapl.fill_telemetry(&mut tel);
        let own = tel.ownership.clone();
        self.telemetry = tel.clone();
        if handback {
            if let Err(e) = epp::write_epp_desired_cached(
                &mut self.backend,
                CPU_ROOT,
                epp::EPP_BALANCE,
                &mut self.epp_cache,
            ) {
                let msg = self.abort(now, format!("neutral handback write failed: {e}"));
                return Err(msg.into());
            }
            if own.as_deref() != Some("firmware") {
                let r = write_ownership(&mut self.backend, &self.hwmon, "firmware");
                self.chk(now, r)?;
            }
            self.ownership = Some("firmware".into());
            self.safety_ack = None;
            self.phase = Phase::Firmware;
            self.heartbeat_ok = false;
            self.persist(now)
        } else {
            if !explicit_safe(&tel) {
                let reason = safety_reason(&tel);
                let _ = self.safety_hold(now, own.as_deref(), reason.clone());
                return Err(reason.into());
            }
            let r = write_ownership(&mut self.backend, &self.hwmon, "managed")
                .and_then(|()| write_heartbeat(&mut self.backend, &self.hwmon, 1));
            self.chk(now, r)?;
            self.phase = Phase::Managed;
            self.heartbeat_ok = true;
            self.ownership = Some("managed".into());
            self.safety_ack = if auto_clean_errors(&tel.errors) {
                None
            } else {
                Some(tel.errors.clone())
            };
            self.telemetry = Telemetry::default();
            self.reset_applied();
            self.reassert.reset_origin(now);
            let (boot_now, _) = read_marker_clock(&mut self.backend, now);
            self.gap.reset();
            let _ = self.gap.observe(boot_now, Some(now), self.config.gap_reset);
            self.skin.note_gap(BootTime(now));
            self.ac_edge.reset();
            self.apply_clock_at(now, boot_now, Some(now))
        }
    }
    pub fn shutdown(&mut self, now: u64) -> Result<(), DaemonError> {
        let mut fail: Option<String> = None;
        let was_error = self.phase == Phase::Error;
        if self.phase != Phase::Firmware && self.phase != Phase::Stopped {
            match write_ownership(&mut self.backend, &self.hwmon, "firmware") {
                Ok(()) => self.ownership = Some("firmware".into()),
                Err(e) => {
                    let msg = match &self.last_error {
                        Some(prev) => format!("{prev}; shutdown handback failed: {e}"),
                        None => e.clone(),
                    };
                    self.last_error = Some(msg);
                    fail = Some(e);
                }
            }
        } else if self.phase == Phase::Firmware {
            self.ownership = Some("firmware".into());
        }
        // Preserve Error so post-mortem state is not misreported as a clean stop.
        self.phase = if was_error {
            Phase::Error
        } else {
            Phase::Stopped
        };
        self.heartbeat_ok = false;
        let _ = self.persist(now);
        match fail {
            Some(e) => Err(e.into()),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean_errors() -> ErrorInfo {
        ErrorInfo {
            acpi_errors: Some(0),
            invalid_temp: Some(0),
            watchdog_timeouts: Some(0),
            thermal_trips: Some(0),
            die_source: Some("ok".into()),
            last_reason: Some("none".into()),
        }
    }

    fn tel(skin: Option<f32>, vr: Option<f32>, die: Option<f32>) -> Telemetry {
        Telemetry {
            skin_c: skin,
            vr_c: vr,
            die_c: die,
            errors: clean_errors(),
            ..Telemetry::default()
        }
    }

    #[test]
    fn f001_temps_safe_rejects_negative_nan_and_non_finite() {
        assert!(temps_safe(&tel(Some(40.0), Some(40.0), Some(50.0))));
        assert!(temps_safe(&tel(Some(0.0), Some(0.0), Some(0.0))));
        assert!(!temps_safe(&tel(Some(40.0), Some(40.0), Some(-50.0))));
        assert!(!temps_safe(&tel(Some(40.0), Some(40.0), Some(-0.001))));
        assert!(!temps_safe(&tel(Some(-1.0), Some(40.0), Some(50.0))));
        assert!(!temps_safe(&tel(Some(40.0), Some(-1.0), Some(50.0))));
        assert!(!temps_safe(&tel(Some(40.0), Some(40.0), Some(f32::NAN))));
        assert!(!temps_safe(&tel(
            Some(f32::INFINITY),
            Some(40.0),
            Some(50.0)
        )));
        assert!(!temps_safe(&tel(
            Some(40.0),
            Some(f32::NEG_INFINITY),
            Some(50.0)
        )));
        assert!(!temps_safe(&tel(Some(40.0), Some(40.0), None)));
        // Upper safety limits are unchanged (strictly below 43/52/90).
        assert!(temps_safe(&tel(Some(42.99), Some(51.99), Some(89.99))));
        assert!(!temps_safe(&tel(Some(43.0), Some(40.0), Some(50.0))));
        assert!(!temps_safe(&tel(Some(40.0), Some(52.0), Some(50.0))));
        assert!(!temps_safe(&tel(Some(40.0), Some(40.0), Some(90.0))));
    }

    #[test]
    fn f001_auto_and_explicit_safe_reject_negative_and_non_finite() {
        let ok = tel(Some(40.0), Some(40.0), Some(50.0));
        assert!(auto_safe(&ok));
        assert!(explicit_safe(&ok));
        for bad in [
            tel(Some(40.0), Some(40.0), Some(-50.0)),
            tel(Some(-1.0), Some(40.0), Some(50.0)),
            tel(Some(40.0), Some(-1.0), Some(50.0)),
            tel(Some(40.0), Some(40.0), Some(f32::NAN)),
            tel(Some(f32::NAN), Some(40.0), Some(50.0)),
            tel(Some(40.0), Some(f32::INFINITY), Some(50.0)),
            tel(Some(40.0), Some(40.0), None),
        ] {
            assert!(!temps_safe(&bad));
            assert!(!auto_safe(&bad));
            assert!(!explicit_safe(&bad));
        }
        let mut degraded = ok.clone();
        degraded.errors.die_source = Some("degraded".into());
        assert!(!auto_safe(&degraded));
        assert!(!explicit_safe(&degraded));
        let mut incomplete = ok.clone();
        incomplete.errors.die_source = None;
        assert!(!auto_safe(&incomplete));
        assert!(!explicit_safe(&incomplete));
    }

    #[test]
    fn f001_sensor_loss_predicate_matches_physical_validity() {
        assert!(!sensor_loss_of(&tel(Some(40.0), Some(40.0), Some(50.0))));
        assert!(!sensor_loss_of(&tel(Some(0.0), Some(0.0), Some(0.0))));
        assert!(sensor_loss_of(&tel(Some(40.0), Some(40.0), Some(-1.0))));
        assert!(sensor_loss_of(&tel(Some(-1.0), Some(40.0), Some(40.0))));
        assert!(sensor_loss_of(&tel(Some(40.0), Some(-1.0), Some(40.0))));
        assert!(sensor_loss_of(&tel(Some(40.0), Some(40.0), Some(f32::NAN))));
        assert!(sensor_loss_of(&tel(Some(40.0), Some(40.0), None)));
    }

    #[test]
    fn b1_sensor_loss_release_transition_is_once_and_failed_keeps_pending() {
        // First loss tick while manual is applied: release required.
        let mut fan = FanController::new();
        fan.note_manual_retake(55);
        assert_eq!(fan.duty(), 55);
        assert!(!fan.release_pending());
        let mut released = false;
        assert!(sensor_loss_release_needed(
            true,
            true,
            fan.duty(),
            fan.release_pending(),
            released
        ));
        // Simulated successful release: pending cleared and marker no longer
        // forces repeated writes on identical loss ticks.
        fan.on_system_release(true);
        released = true;
        assert_eq!(fan.duty(), 0);
        assert!(!fan.release_pending());
        assert!(!sensor_loss_release_needed(
            true,
            false,
            fan.duty(),
            fan.release_pending(),
            released
        ));
        // Marker appears before any applied manual write on first loss tick.
        fan.on_released();
        assert!(sensor_loss_release_needed(
            true,
            false,
            fan.duty(),
            fan.release_pending(),
            false
        ));
        // Duty > 0 alone requires release even without a marker.
        let mut fan2 = FanController::new();
        fan2.note_manual_retake(30);
        assert!(sensor_loss_release_needed(
            false,
            false,
            fan2.duty(),
            fan2.release_pending(),
            true
        ));
        // Applied Manual state requires release even if duty reports 0.
        assert!(sensor_loss_release_needed(false, true, 0, false, true));
        // Failed release keeps release_pending and retries next tick.
        let mut fan3 = FanController::new();
        fan3.note_manual_retake(55);
        fan3.reset_for_resume();
        let released3 = true; // stale released flag must not mask pending
        assert!(fan3.release_pending());
        assert_eq!(fan3.duty(), 0);
        assert!(sensor_loss_release_needed(
            true,
            false,
            fan3.duty(),
            fan3.release_pending(),
            released3
        ));
        // Simulated failure: do not call on_system_release(true), pending stays.
        assert!(fan3.release_pending());
        assert!(sensor_loss_release_needed(
            true,
            false,
            fan3.duty(),
            fan3.release_pending(),
            false
        ));
        // Retry success clears pending exactly once; next call no release.
        fan3.on_system_release(true);
        assert!(!fan3.release_pending());
        assert!(!sensor_loss_release_needed(
            true,
            false,
            fan3.duty(),
            fan3.release_pending(),
            true
        ));
        // All-clear state performs no release.
        assert!(!sensor_loss_release_needed(false, false, 0, false, true));
    }

    #[test]
    fn b1_resume_release_pending_duty_zero_clears_after_one_release() {
        let mut fan = FanController::new();
        fan.reset_for_resume();
        assert_eq!(fan.duty(), 0);
        assert!(fan.release_pending());
        assert!(sensor_loss_release_needed(
            false,
            false,
            fan.duty(),
            fan.release_pending(),
            true
        ));
        fan.on_system_release(true);
        assert!(!fan.release_pending());
        assert!(!sensor_loss_release_needed(
            false,
            false,
            fan.duty(),
            fan.release_pending(),
            true
        ));
        // A second resume resets pending again and permits exactly one more.
        fan.reset_for_resume();
        assert!(sensor_loss_release_needed(
            false,
            false,
            fan.duty(),
            fan.release_pending(),
            true
        ));
        fan.on_system_release(true);
        assert!(!fan.release_pending());
        assert!(!sensor_loss_release_needed(
            false,
            false,
            fan.duty(),
            fan.release_pending(),
            true
        ));
    }
}
