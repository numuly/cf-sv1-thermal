//! Offline-capable CLI: status/doctor plus atomic config writes + reload hook.
use crate::backend::{Backend, FsBackend, Paths};
use crate::config::Config;
use crate::json::Json;
use crate::model::{FanMode, PlMode, TierIntent, TurboMode};
use crate::state::read_state;
use crate::sysfs::{discover_hwmon, read_telemetry, ErrorInfo, Telemetry};
use std::process::Command;
type Cmd = Result<(Json, String, i32), CliError>;
pub struct CliResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}
struct CliError {
    code: &'static str,
    msg: String,
    exit: i32,
}
impl CliError {
    fn new(code: &'static str, exit: i32, msg: impl Into<String>) -> Self {
        Self {
            code,
            msg: msg.into(),
            exit,
        }
    }
    fn invalid(msg: impl Into<String>) -> Self {
        Self::new("invalid_argument", 2, msg)
    }
    fn config(msg: impl Into<String>) -> Self {
        Self::new("invalid_config", 2, msg)
    }
    fn io(msg: impl Into<String>) -> Self {
        Self::new("io_error", 3, msg)
    }
    fn reload(msg: impl Into<String>) -> Self {
        Self::new("reload_failed", 3, msg)
    }
}
fn config_json(cfg: &Config) -> Json {
    let fan = match cfg.fan {
        FanMode::Percent(n) => Json::obj([
            ("mode", Json::from("percent")),
            ("percent", Json::Num(i64::from(n))),
        ]),
        other => Json::obj([("mode", Json::from(other.mode_name()))]),
    };
    let pl = match cfg.pl {
        PlMode::Manual(w) => Json::obj([
            ("mode", Json::from("manual")),
            ("watts", Json::Num(i64::from(w))),
            ("vendor_perf", Json::Bool(cfg.vendor_perf)),
        ]),
        PlMode::Auto => Json::obj([
            ("mode", Json::from("auto")),
            ("vendor_perf", Json::Bool(cfg.vendor_perf)),
        ]),
    };
    Json::obj([
        ("version", Json::Num(i64::from(cfg.version))),
        ("firmware_handback", Json::Bool(cfg.firmware_handback)),
        ("tier", Json::from(cfg.tier.as_str())),
        ("skin_trust", Json::Bool(cfg.skin_trust)),
        ("fan", fan),
        ("pl", pl),
        ("turbo", Json::from(cfg.turbo.as_str())),
    ])
}
fn errors_json(e: &ErrorInfo) -> Json {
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
fn opt_f32(v: Option<f32>) -> Json {
    v.map_or(Json::Null, |x| Json::Float(f64::from(x)))
}
fn telemetry_json(hwmon: Option<&str>, t: &Telemetry) -> Json {
    let temps = Json::arr(
        t.temps_mc
            .iter()
            .map(|slot| slot.map_or(Json::Null, |mc| Json::Float(f64::from(mc) / 1000.0))),
    );
    Json::obj([
        ("hwmon", hwmon.map_or(Json::Null, Json::from)),
        ("temps_c", temps),
        ("skin_c", opt_f32(t.skin_c)),
        ("vr_c", opt_f32(t.vr_c)),
        ("die_c", opt_f32(t.die_c)),
        ("errors", errors_json(&t.errors)),
        (
            "ownership",
            t.ownership.clone().map_or(Json::Null, Json::Str),
        ),
        ("heartbeat", t.heartbeat.map_or(Json::Null, Json::from)),
        (
            "observed_curve",
            t.observed_curve
                .map_or(Json::Null, |c| Json::from(c.as_str())),
        ),
        (
            "observed_pl_uw",
            t.observed_pl_uw.map_or(Json::Null, |v| Json::Num(v as i64)),
        ),
        (
            "rapl_energy_uj",
            t.rapl_energy_uj.map_or(Json::Null, |v| Json::Num(v as i64)),
        ),
        (
            "rapl_max_uj",
            t.rapl_max_uj.map_or(Json::Null, |v| Json::Num(v as i64)),
        ),
        ("on_battery", t.on_battery.map_or(Json::Null, Json::Bool)),
        ("battery_present", Json::Bool(t.battery_present)),
        ("ppd_maybe", Json::Bool(t.ppd_maybe)),
        ("no_turbo", t.no_turbo.map_or(Json::Null, Json::from)),
    ])
}
fn read_config_required<B: Backend>(backend: &mut B, paths: &Paths) -> Result<Config, CliError> {
    let raw = backend
        .read(&paths.config)
        .map_err(|e| CliError::io(format!("config read failed: {e}")))?;
    Config::parse(&raw).map_err(|e| CliError::config(format!("invalid config: {e}")))
}
fn read_config_for_write<B: Backend>(backend: &mut B, paths: &Paths) -> Result<Config, CliError> {
    if backend.exists(&paths.config) {
        read_config_required(backend, paths)
    } else {
        Ok(Config::default())
    }
}
fn parse_percent_arg(args: &[String]) -> Result<FanMode, CliError> {
    match args {
        [one] if one == "auto" => Ok(FanMode::Auto),
        [one] if one == "quiet" => Ok(FanMode::Quiet),
        [one] if one == "cool" => Ok(FanMode::Cool),
        [kind, n] if kind == "percent" => {
            let pct = n
                .parse::<u8>()
                .map_err(|_| CliError::invalid(format!("invalid fan percent '{n}'")))?;
            if !(1..=100).contains(&pct) {
                return Err(CliError::invalid(format!(
                    "fan percent {pct} out of range 1..=100"
                )));
            }
            Ok(FanMode::Percent(pct))
        }
        _ => Err(CliError::invalid("usage: fan auto|quiet|cool|percent N")),
    }
}
fn parse_pl_arg(args: &[String]) -> Result<PlMode, CliError> {
    match args {
        [one] if one == "auto" => Ok(PlMode::Auto),
        [one] => {
            let watts = one.parse::<u8>().map_err(|_| {
                CliError::invalid(format!("invalid pl watts '{one}' (integer 3..=20)"))
            })?;
            if !(3..=20).contains(&watts) {
                return Err(CliError::invalid(format!(
                    "pl watts {watts} out of range 3..=20"
                )));
            }
            Ok(PlMode::Manual(watts))
        }
        _ => Err(CliError::invalid("usage: pl auto|N (3..=20)")),
    }
}
fn parse_tier_arg(args: &[String]) -> Result<TierIntent, CliError> {
    match args {
        [one] => {
            TierIntent::parse(one).ok_or_else(|| CliError::invalid(format!("invalid tier '{one}'")))
        }
        _ => Err(CliError::invalid(
            "usage: tier auto|power-saver|balanced|performance",
        )),
    }
}
fn parse_turbo_arg(args: &[String]) -> Result<TurboMode, CliError> {
    match args {
        [one] => TurboMode::parse(one)
            .ok_or_else(|| CliError::invalid(format!("invalid turbo mode '{one}'"))),
        _ => Err(CliError::invalid("usage: turbo auto|on|off")),
    }
}
fn parse_firmware_arg(args: &[String]) -> Result<bool, CliError> {
    match args {
        [one] if one == "on" => Ok(true),
        [one] if one == "off" => Ok(false),
        _ => Err(CliError::invalid("usage: firmware on|off")),
    }
}
enum WriteAction {
    Tier(TierIntent),
    Fan(FanMode),
    Pl(PlMode),
    Turbo(TurboMode),
    Firmware(bool),
}
impl WriteAction {
    fn name(&self) -> &'static str {
        match self {
            WriteAction::Tier(_) => "tier",
            WriteAction::Fan(_) => "fan",
            WriteAction::Pl(_) => "pl",
            WriteAction::Turbo(_) => "turbo",
            WriteAction::Firmware(_) => "firmware",
        }
    }
    fn apply(&self, cfg: &mut Config) -> Result<(), CliError> {
        let result = match *self {
            WriteAction::Tier(v) => cfg.set_tier(v),
            WriteAction::Fan(v) => cfg.set_fan(v),
            WriteAction::Pl(v) => cfg.set_pl(v),
            WriteAction::Turbo(v) => cfg.set_turbo(v),
            WriteAction::Firmware(v) => cfg.set_firmware_handback(v),
        };
        result.map_err(|e| CliError::invalid(e.to_string()))
    }
}
fn finish_write<F: FnMut() -> Result<(), String>>(
    cfg: Config,
    action: &str,
    dry_run: bool,
    paths: &Paths,
    reload: &mut F,
) -> Cmd {
    let data = Json::obj([
        ("action", Json::from(action)),
        ("dry_run", Json::Bool(dry_run)),
        ("config", config_json(&cfg)),
    ]);
    let prefix = if dry_run {
        "dry-run: would update"
    } else {
        "updated"
    };
    let text = format!("{prefix} {action}\n{}", cfg.to_toml());
    if !dry_run {
        cfg.write_atomic(&paths.config)
            .map_err(|e| CliError::io(format!("config write failed: {e}")))?;
        reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
    }
    Ok((data, text, 0))
}
fn write_cmd<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    dry_run: bool,
    action: WriteAction,
    reload: &mut F,
) -> Cmd {
    let mut cfg = read_config_for_write(backend, paths)?;
    action.apply(&mut cfg)?;
    finish_write(cfg, action.name(), dry_run, paths, reload)
}
fn cmd_status<B: Backend>(backend: &mut B, paths: &Paths, args: &[String]) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("status takes no arguments"));
    }
    let cfg = read_config_required(backend, paths)?;
    let hwmon = discover_hwmon(backend);
    let tel = read_telemetry(backend, hwmon.as_deref());
    let state = read_state(&paths.state).map_err(CliError::io)?;
    let tel_json = telemetry_json(hwmon.as_deref(), &tel);
    let state_out = state
        .clone()
        .map_or_else(|| "missing".to_string(), |s| s.to_string());
    let data = Json::obj([
        ("config", config_json(&cfg)),
        ("telemetry", tel_json.clone()),
        ("state", state.unwrap_or(Json::Null)),
    ]);
    let text = format!(
        "config:\n{}hwmon: {}\ntemps_c: {}\nskin_c={:?} vr_c={:?} die_c={:?}\nownership={:?} ppd_maybe={} no_turbo={:?}\nstate: {}",
        cfg.to_toml(),
        hwmon.as_deref().unwrap_or("missing"),
        tel_json,
        tel.skin_c,
        tel.vr_c,
        tel.die_c,
        tel.ownership,
        tel.ppd_maybe,
        tel.no_turbo,
        state_out,
    );
    Ok((data, text, 0))
}
fn cmd_doctor<B: Backend>(backend: &mut B, paths: &Paths, args: &[String]) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("doctor takes no arguments"));
    }
    let cfg = read_config_required(backend, paths);
    let hwmon = discover_hwmon(backend);
    let tel = read_telemetry(backend, hwmon.as_deref());
    let state = read_state(&paths.state);
    let e = &tel.errors;
    let checks: Vec<(&str, bool)> = vec![
        ("config", cfg.is_ok()),
        ("hwmon", hwmon.is_some()),
        ("ownership", tel.ownership.is_some()),
        (
            "errors",
            e.acpi_errors == Some(0) && e.invalid_temp == Some(0),
        ),
        ("watchdog_timeouts", e.watchdog_timeouts == Some(0)),
        ("thermal_trips", e.thermal_trips == Some(0)),
        ("die_source", e.die_source.as_deref() == Some("ok")),
        (
            "last_reason",
            matches!(
                e.last_reason.as_deref(),
                Some("none" | "exit" | "resume" | "suspend" | "reboot")
            ),
        ),
        ("state", state.is_ok()),
        (
            "rapl",
            tel.rapl_energy_uj.is_some() && tel.rapl_max_uj.is_some(),
        ),
        ("no_turbo", tel.no_turbo.is_some()),
    ];
    let healthy = checks.iter().all(|(_, ok)| *ok);
    let data = Json::obj([
        ("healthy", Json::Bool(healthy)),
        (
            "checks",
            Json::obj(checks.iter().map(|(name, ok)| (*name, Json::Bool(*ok)))),
        ),
        ("ppd_maybe", Json::Bool(tel.ppd_maybe)),
        ("config", cfg.as_ref().map_or(Json::Null, config_json)),
        ("state", state.ok().flatten().unwrap_or(Json::Null)),
    ]);
    let mut text = format!("healthy: {healthy}\n");
    for (name, ok) in &checks {
        text.push_str(&format!(
            "check {name}: {}\n",
            if *ok { "ok" } else { "FAIL" }
        ));
    }
    text.push_str(&format!("ppd_maybe: {}", tel.ppd_maybe));
    Ok((data, text, if healthy { 0 } else { 1 }))
}
fn wrapper(ok: bool, command: &str, key: &str, value: Json) -> CliResult {
    let out = Json::obj([
        ("schema_version", Json::Num(1)),
        ("ok", Json::Bool(ok)),
        ("command", Json::from(command)),
        (key, value),
    ]);
    CliResult {
        exit_code: 0,
        stdout: format!("{out}\n"),
        stderr: String::new(),
    }
}
fn fail(json: bool, command: &str, err: &CliError) -> CliResult {
    if json {
        let error = Json::obj([
            ("code", Json::from(err.code)),
            ("message", Json::from(err.msg.as_str())),
        ]);
        let mut r = wrapper(false, command, "error", error);
        r.exit_code = err.exit;
        r
    } else {
        CliResult {
            exit_code: err.exit,
            stdout: String::new(),
            stderr: format!("error: {}\n", err.msg),
        }
    }
}
pub fn execute<B: Backend, F: FnMut() -> Result<(), String>>(
    args: &[String],
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
) -> CliResult {
    let mut json = false;
    let mut dry_run = false;
    let mut words: Vec<String> = Vec::new();
    let hint = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .cloned()
        .unwrap_or_default();
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            "--dry-run" => dry_run = true,
            s if s.starts_with('-') => {
                return fail(
                    json,
                    &hint,
                    &CliError::invalid(format!("unknown flag '{s}'")),
                );
            }
            _ => words.push(arg.clone()),
        }
    }
    let Some(command) = words.first().cloned() else {
        return fail(json, "", &CliError::invalid("missing command"));
    };
    let rest = &words[1..];
    let outcome = match command.as_str() {
        "status" => cmd_status(backend, paths, rest),
        "doctor" => cmd_doctor(backend, paths, rest),
        "tier" => parse_tier_arg(rest)
            .and_then(|v| write_cmd(backend, paths, dry_run, WriteAction::Tier(v), reload)),
        "fan" => parse_percent_arg(rest)
            .and_then(|v| write_cmd(backend, paths, dry_run, WriteAction::Fan(v), reload)),
        "pl" => parse_pl_arg(rest)
            .and_then(|v| write_cmd(backend, paths, dry_run, WriteAction::Pl(v), reload)),
        "turbo" => parse_turbo_arg(rest)
            .and_then(|v| write_cmd(backend, paths, dry_run, WriteAction::Turbo(v), reload)),
        "firmware" => parse_firmware_arg(rest)
            .and_then(|v| write_cmd(backend, paths, dry_run, WriteAction::Firmware(v), reload)),
        other => Err(CliError::invalid(format!("unknown command '{other}'"))),
    };
    match outcome {
        Ok((data, text, exit)) => {
            if json {
                let mut r = wrapper(true, &command, "data", data);
                r.exit_code = exit;
                r
            } else {
                CliResult {
                    exit_code: exit,
                    stdout: format!("{text}\n"),
                    stderr: String::new(),
                }
            }
        }
        Err(err) => fail(json, &command, &err),
    }
}
pub fn default_reload() -> Result<(), String> {
    let status = Command::new("systemctl")
        .args(["reload", "sv"])
        .status()
        .map_err(|e| format!("systemctl reload sv: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("systemctl reload sv exited with {status}"))
    }
}
pub fn run_fs(args: &[String]) -> i32 {
    let mut backend = FsBackend::new();
    let paths = Paths::default();
    let mut reload = default_reload;
    let result = execute(args, &mut backend, &paths, &mut reload);
    print!("{}", result.stdout);
    eprint!("{}", result.stderr);
    result.exit_code
}
