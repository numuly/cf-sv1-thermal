//! Non-privileged daemon policy loop (time is injected for tests).
use std::fmt;
use crate::backend::{Backend, Paths};
use crate::config::Config;
use crate::json::Json;
use crate::model::{Curve, Tier, TierIntent};
use crate::policy::{desired_no_turbo, effective_fan_plan, effective_pl_w, effective_tier, AutoTier, FanPlan, TurboGuard};
use crate::state::{write_state_atomic, STATE_SCHEMA_VERSION};
use crate::sysfs::{
    cpu_busy_delta, discover_hwmon, read_proc_stat, read_telemetry, release_fan, write_curve,
    write_heartbeat, write_manual_fan, write_no_turbo, write_ownership, write_pl_watts, CpuBusy,
    CpuSample, Telemetry,
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonError(pub String);
impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) }
}
impl std::error::Error for DaemonError {}
impl From<String> for DaemonError {
    fn from(v: String) -> Self { DaemonError(v) }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase { Managed, Firmware, Error, Stopped }
impl Phase {
    pub fn as_str(self) -> &'static str {
        match self { Phase::Managed => "managed", Phase::Firmware => "firmware", Phase::Error => "error", Phase::Stopped => "stopped" }
    }
}
fn opt_f32(v: Option<f32>) -> Json { v.map_or(Json::Null, |x| Json::Float(f64::from(x))) }
fn opt_str(v: &Option<String>) -> Json { v.clone().map_or(Json::Null, Json::Str) }
fn opt_bool(v: Option<bool>) -> Json { v.map_or(Json::Null, Json::Bool) }
fn errors_json(e: &crate::sysfs::ErrorInfo) -> Json {
    Json::obj([
        ("acpi_errors", e.acpi_errors.map_or(Json::Null, Json::Num)), ("invalid_temp", e.invalid_temp.map_or(Json::Null, Json::Num)),
        ("watchdog_timeouts", e.watchdog_timeouts.map_or(Json::Null, Json::Num)), ("thermal_trips", e.thermal_trips.map_or(Json::Null, Json::Num)),
        ("die_source", opt_str(&e.die_source)), ("last_reason", opt_str(&e.last_reason)),
    ])
}
fn error_state(now: u64, phase: &str, msg: &str) -> Json {
    Json::obj([
        ("schema_version", Json::Num(STATE_SCHEMA_VERSION)), ("timestamp", Json::Num(now as i64)),
        ("phase", Json::from(phase)), ("last_error", Json::from(msg)),
    ])
}
fn write_error_state(path: &str, now: u64, phase: &str, msg: &str) {
    let _ = write_state_atomic(path, &error_state(now, phase, msg));
}
pub struct Daemon<B: Backend> {
    backend: B, paths: Paths, config: Config, hwmon: String, phase: Phase,
    auto: AutoTier, turbo: TurboGuard, curve: Curve, effective_tier: Tier,
    last_fan: Option<FanPlan>, last_curve: Option<Curve>, last_pl: Option<u8>, last_no_turbo: Option<u8>,
    last_cpu: Option<CpuSample>, last_busy: Option<CpuBusy>, telemetry: Telemetry,
    ownership: Option<String>, heartbeat_ok: bool, drift_count: u64, last_error: Option<String>,
}
impl<B: Backend> Daemon<B> {
    pub fn start(mut backend: B, paths: Paths, now: u64) -> Result<Self, DaemonError> {
        let config = match backend.read(&paths.config).map_err(|e| format!("config read failed: {e}"))
            .and_then(|raw| Config::parse(&raw).map_err(|e| format!("invalid config: {e}"))) {
            Ok(cfg) => cfg,
            Err(msg) => { write_error_state(&paths.state, now, "error", &msg); return Err(msg.into()); }
        };
        let Some(hwmon) = discover_hwmon(&mut backend) else {
            let msg = "panasonic_ec hwmon not found".to_string();
            write_error_state(&paths.state, now, "error", &msg);
            return Err(msg.into());
        };
        let mut d = Daemon {
            backend, paths, config, hwmon, phase: Phase::Firmware, auto: AutoTier::new(), turbo: TurboGuard::new(),
            curve: Curve::Cool, effective_tier: Tier::Balanced, last_fan: None, last_curve: None, last_pl: None,
            last_no_turbo: None, last_cpu: None, last_busy: None, telemetry: Telemetry::default(),
            ownership: None, heartbeat_ok: false, drift_count: 0, last_error: None,
        };
        if d.config.firmware_handback {
            if let Err(e) = write_ownership(&mut d.backend, &d.hwmon, "firmware") {
                d.phase = Phase::Error; d.last_error = Some(e.clone()); let _ = d.persist(now);
                return Err(e.into());
            }
            d.ownership = Some("firmware".into()); d.phase = Phase::Firmware; d.persist(now)?;
            return Ok(d);
        }
        if let Err(e) = write_ownership(&mut d.backend, &d.hwmon, "managed") {
            let msg = d.abort(now, e);
            return Err(msg.into());
        }
        let r = write_heartbeat(&mut d.backend, &d.hwmon, 1);
        d.chk(now, r)?;
        d.ownership = Some("managed".into()); d.heartbeat_ok = true; d.phase = Phase::Managed;
        d.apply_at(now)?;
        Ok(d)
    }
    pub fn config(&self) -> &Config { &self.config }
    pub fn phase(&self) -> Phase { self.phase }
    pub fn drift_count(&self) -> u64 { self.drift_count }
    pub fn hwmon(&self) -> &str { &self.hwmon }
    fn reset_applied(&mut self) {
        self.last_fan = None; self.last_curve = None; self.last_pl = None; self.last_no_turbo = None;
    }
    fn fan_label(&self) -> String {
        match self.last_fan.unwrap_or(FanPlan::AutoCurve(self.curve)) {
            FanPlan::AutoCurve(c) => format!("auto:{}", c.as_str()), FanPlan::Manual(n) => format!("manual:{n}"),
        }
    }
    fn state_json(&self, now: u64) -> Json {
        let temps = Json::arr(self.telemetry.temps_mc.iter().map(|slot| {
            slot.map_or(Json::Null, |mc| Json::Float(f64::from(mc) / 1000.0))
        }));
        let mut entries: Vec<(&str, Json)> = vec![
            ("schema_version", Json::Num(STATE_SCHEMA_VERSION)), ("timestamp", Json::Num(now as i64)),
            ("phase", Json::from(self.phase.as_str())), ("tier", Json::from(self.config.tier.as_str())),
            ("effective_tier", Json::from(self.effective_tier.as_str())), ("fan", Json::from(self.fan_label())),
            ("curve", Json::from(self.curve.as_str())), ("pl_w", Json::Num(i64::from(self.last_pl.unwrap_or(0)))),
            ("no_turbo", Json::Num(i64::from(self.last_no_turbo.unwrap_or(1)))), ("heartbeat_ok", Json::Bool(self.heartbeat_ok)),
            ("ownership", opt_str(&self.ownership)), ("temps_c", temps),
            ("skin_c", opt_f32(self.telemetry.skin_c)), ("vr_c", opt_f32(self.telemetry.vr_c)), ("die_c", opt_f32(self.telemetry.die_c)),
            ("errors", errors_json(&self.telemetry.errors)), ("on_battery", opt_bool(self.telemetry.on_battery)),
            ("ppd_maybe", Json::Bool(self.telemetry.ppd_maybe)), ("drift_count", Json::Num(self.drift_count as i64)),
        ];
        if let Some(err) = &self.last_error { entries.push(("last_error", Json::from(err.as_str()))); }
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
    fn chk<T>(&mut self, now: u64, r: Result<T, String>) -> Result<T, DaemonError> {
        r.map_err(|e| DaemonError(self.abort(now, e)))
    }
    fn abort(&mut self, now: u64, msg: String) -> String {
        let hb = write_ownership(&mut self.backend, &self.hwmon, "firmware");
        self.phase = Phase::Error; self.heartbeat_ok = false;
        let final_msg = match hb {
            Ok(()) => { self.ownership = Some("firmware".into()); msg }
            Err(e) => format!("{msg}; handback failed: {e}"),
        };
        self.last_error = Some(final_msg.clone());
        let snapshot = self.state_json(now);
        let _ = write_state_atomic(&self.paths.state, &snapshot);
        final_msg
    }
    fn apply_at(&mut self, now: u64) -> Result<Json, DaemonError> {
        let mut tel = read_telemetry(&mut self.backend, Some(&self.hwmon));
        if let Some(sample) = read_proc_stat(&mut self.backend) {
            if let Some(prev) = &self.last_cpu { self.last_busy = cpu_busy_delta(prev, &sample); }
            self.last_cpu = Some(sample);
        }
        if tel.ownership.as_deref() != Some("managed") {
            self.drift_count += 1;
            let r = write_ownership(&mut self.backend, &self.hwmon, "managed")
                .and_then(|()| write_heartbeat(&mut self.backend, &self.hwmon, 1));
            self.chk(now, r).map_err(|e| DaemonError(format!("ownership drift reassert failed: {e}")))?;
            self.ownership = Some("managed".into()); self.heartbeat_ok = true; tel.ownership = Some("managed".into());
            self.reset_applied();
        } else {
            self.ownership = Some("managed".into());
        }
        self.telemetry = tel;
        let tel = self.telemetry.clone();
        let sensor_loss = tel.skin_c.is_none() || tel.vr_c.is_none() || tel.die_c.is_none();
        let manual = match self.config.tier { TierIntent::Fixed(t) => Some(t), TierIntent::Auto => None };
        let (busy_cores, ncpu) = match self.last_busy {
            Some(b) => (Some(b.busy_cores), Some(b.ncpu)), None => (None, None),
        };
        let auto_out = self.auto.tick(now, busy_cores, ncpu, tel.on_battery, manual, false, sensor_loss);
        let eff_tier = effective_tier(manual, auto_out.tier, tel.on_battery, false);
        let plan = effective_fan_plan(self.config.fan, sensor_loss, self.curve, tel.skin_c, tel.die_c, tel.vr_c);
        match plan {
            FanPlan::AutoCurve(c) => {
                let prev_plan = self.last_fan;
                let mismatch = tel.observed_curve.is_some_and(|o| o != c);
                if self.last_curve == Some(c) && mismatch { self.drift_count += 1; }
                if self.last_curve != Some(c) || mismatch {
                    let r = write_curve(&mut self.backend, &self.hwmon, c);
                    self.chk(now, r)?;
                }
                if matches!(prev_plan, Some(FanPlan::Manual(_))) {
                    let r = release_fan(&mut self.backend, &self.hwmon);
                    self.chk(now, r)?;
                }
                self.curve = c; self.last_curve = Some(c);
            }
            FanPlan::Manual(pct) => {
                if self.last_fan != Some(FanPlan::Manual(pct)) {
                    let r = write_manual_fan(&mut self.backend, &self.hwmon, pct);
                    self.chk(now, r)?;
                }
            }
        }
        self.last_fan = Some(plan);
        let desired_pl = effective_pl_w(self.config.pl, eff_tier, tel.on_battery);
        let pl_mismatch = tel.observed_pl_uw.is_some_and(|u| u != u64::from(desired_pl) * 1_000_000);
        if self.last_pl == Some(desired_pl) && pl_mismatch { self.drift_count += 1; }
        if self.last_pl != Some(desired_pl) || pl_mismatch {
            let r = write_pl_watts(&mut self.backend, &self.hwmon, desired_pl);
            self.chk(now, r)?;
        }
        self.last_pl = Some(desired_pl);
        let skin1 = tel.temps_mc[1].map(|mc| mc as f32 / 1000.0);
        let skin2 = tel.temps_mc[2].map(|mc| mc as f32 / 1000.0);
        let manual_tier = matches!(self.config.tier, TierIntent::Fixed(_));
        let guard = self.turbo.step(now, skin1, skin2, tel.vr_c, tel.die_c, tel.on_battery, manual_tier, false, !sensor_loss);
        let desired_nt = desired_no_turbo(self.config.turbo, eff_tier, tel.on_battery, guard.allow);
        let nt_mismatch = tel.no_turbo.is_some_and(|v| v != desired_nt);
        if self.last_no_turbo == Some(desired_nt) && nt_mismatch { self.drift_count += 1; }
        if self.last_no_turbo != Some(desired_nt) || nt_mismatch {
            let r = write_no_turbo(&mut self.backend, desired_nt);
            self.chk(now, r)?;
        }
        self.last_no_turbo = Some(desired_nt);
        self.effective_tier = eff_tier; self.heartbeat_ok = true;
        match self.persist(now) {
            Ok(snapshot) => Ok(snapshot),
            Err(e) => { let msg = self.abort(now, format!("state write failed: {e}")); Err(msg.into()) }
        }
    }
    pub fn tick_at(&mut self, now: u64) -> Result<Json, DaemonError> {
        if self.phase != Phase::Managed { return Err("daemon not managed".to_string().into()); }
        let hb = write_heartbeat(&mut self.backend, &self.hwmon, 1);
        if let Err(e) = hb {
            let tel = read_telemetry(&mut self.backend, Some(&self.hwmon));
            if tel.ownership.as_deref() != Some("managed") {
                let r = write_ownership(&mut self.backend, &self.hwmon, "managed")
                    .and_then(|()| write_heartbeat(&mut self.backend, &self.hwmon, 1));
                if let Err(e2) = r {
                    return Err(self.abort(now, format!("heartbeat failed: {e}; reassert failed: {e2}")).into());
                }
                self.drift_count += 1; self.heartbeat_ok = true;
                self.reset_applied();
            } else {
                return Err(self.abort(now, format!("heartbeat failed: {e}")).into());
            }
        } else {
            self.heartbeat_ok = true;
        }
        self.apply_at(now)
    }
    pub fn reload_at(&mut self, now: u64) -> Result<Json, DaemonError> {
        let parsed = self.backend.read(&self.paths.config).map_err(|e| format!("config read failed: {e}"))
            .and_then(|raw| Config::parse(&raw).map_err(|e| format!("invalid config: {e}")));
        let cfg = match parsed {
            Ok(cfg) => cfg,
            Err(msg) => { let final_msg = self.abort(now, msg); return Err(final_msg.into()); }
        };
        self.config = cfg; self.last_error = None;
        self.reset_applied();
        if self.config.firmware_handback {
            let r = write_ownership(&mut self.backend, &self.hwmon, "firmware");
            self.chk(now, r)?;
            self.phase = Phase::Firmware; self.heartbeat_ok = false; self.ownership = Some("firmware".into());
            self.persist(now)
        } else {
            let r = write_ownership(&mut self.backend, &self.hwmon, "managed")
                .and_then(|()| write_heartbeat(&mut self.backend, &self.hwmon, 1));
            self.chk(now, r)?;
            self.phase = Phase::Managed; self.heartbeat_ok = true; self.ownership = Some("managed".into());
            self.apply_at(now)
        }
    }
    pub fn shutdown(&mut self, now: u64) -> Result<(), DaemonError> {
        let mut fail: Option<String> = None;
        if self.phase != Phase::Firmware && self.phase != Phase::Stopped {
            match write_ownership(&mut self.backend, &self.hwmon, "firmware") {
                Ok(()) => self.ownership = Some("firmware".into()),
                Err(e) => { self.last_error = Some(e.clone()); fail = Some(e); }
            }
        } else if self.phase == Phase::Firmware {
            self.ownership = Some("firmware".into());
        }
        self.phase = Phase::Stopped; self.heartbeat_ok = false;
        let _ = self.persist(now);
        match fail { Some(e) => Err(e.into()), None => Ok(()) }
    }
}
