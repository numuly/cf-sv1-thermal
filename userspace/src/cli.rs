//! Offline-capable CLI: command table, read-only views, writes, service controls.
use crate::backend::{
    Backend, BoundedRead, FsBackend, INTENT_FILE_MODE, MAX_INTENT_BYTES, MAX_MARKER_BYTES, Paths,
    ROOT_ONLY_MODE_FILE_MODE, bounded_reason,
};
use crate::config::Config;
use crate::intent::{
    ControlMode, ControlRead, LEVER_CHECK_NAME, ManualFan, PolicyRead, PolicySource, TierRead,
    TurboRead, classify_manual_fan, classify_mode, classify_tier, classify_turbo, lever_desired,
    lever_nodes_consistent, merge_policy,
};
use crate::json::Json;
use crate::migrate::{self, MigrationError};
use crate::model::{Curve, FanMode, Limits1P2, PlMode, Tier, TierIntent, TurboMode};
use crate::policy::{applied_pl_limits, effective_pl_w, effective_tier, manual_mode_limits};
use crate::service::{ServiceRunner, UnavailableRunner};
use crate::state::read_state;
use crate::sysfs::{ErrorInfo, Telemetry, discover_hwmon, error_info_json, read_telemetry};
use std::path::Path;

type Cmd = Result<(Json, String, i32), CliError>;
pub struct CliResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}
#[derive(Debug)]
pub struct CliError {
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
    pub fn io(msg: impl Into<String>) -> Self {
        Self::new("io_error", 3, msg)
    }
    fn reload(msg: impl Into<String>) -> Self {
        Self::new("reload_failed", 3, msg)
    }
    fn service(msg: impl Into<String>) -> Self {
        Self::new("service_error", 3, msg)
    }
}

pub const VERSION_LINE: &str = concat!("sv ", env!("CARGO_PKG_VERSION"));
const PROC_UPTIME: &str = "/proc/uptime";
const BOOT_ID: &str = "/proc/sys/kernel/random/boot_id";
const PROC_OSRELEASE: &str = "/proc/sys/kernel/osrelease";
const SYS_MODULE_PANASONIC: &str = "/sys/module/panasonic_ec";
const EFI_SECURE_BOOT: &str =
    "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const EFI_SETUP_MODE: &str =
    "/sys/firmware/efi/efivars/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const DKMS_POSTINST_HOOK: &str = "/etc/kernel/postinst.d/dkms";
const DKMS_INSTALL_DIRS: [&str; 2] = ["/etc/kernel/install.d", "/usr/lib/kernel/install.d"];
const DKMS_VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct CommandSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub usage: &'static str,
    pub summary: &'static str,
}
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "overview",
        aliases: &[],
        usage: "sv overview [--follow [--interval N]|--watch] [--json|--kv]",
        summary: "one-line summary plus read-only details",
    },
    CommandSpec {
        name: "status",
        aliases: &[],
        usage: "sv status [--json|--kv]",
        summary: "config, telemetry and daemon state",
    },
    CommandSpec {
        name: "sensors",
        aliases: &[],
        usage: "sv sensors [--json|--kv]",
        summary: "read-only telemetry, PL pair, vendor perf, RAPL and PPD",
    },
    CommandSpec {
        name: "doctor",
        aliases: &[],
        usage: "sv doctor [--all] [--unit-precheck] [--json|--kv]",
        summary: "health checks (exit 1 when unhealthy)",
    },
    CommandSpec {
        name: "policy",
        aliases: &[],
        usage: "sv policy [--json|--kv]",
        summary: "effective control/tier/turbo intent and desired lever",
    },
    CommandSpec {
        name: "pl",
        aliases: &[],
        usage: "sv pl [auto|N [M]|--reset|--clear] [--dry-run]",
        summary: "read or set PL limits in config",
    },
    CommandSpec {
        name: "fan-profile",
        aliases: &[],
        usage: "sv fan-profile [quiet|cool|list] [--dry-run]",
        summary: "read or select a fan profile and clear manual marker",
    },
    CommandSpec {
        name: "fan-speed",
        aliases: &[],
        usage: "sv fan-speed <0-100> [--dry-run]",
        summary: "write or clear the manual fan marker (0 clears)",
    },
    CommandSpec {
        name: "restore",
        aliases: &[],
        usage: "sv restore [--dry-run]",
        summary: "reset config, intents and marker to defaults",
    },
    CommandSpec {
        name: "tier",
        aliases: &["intent"],
        usage: "sv tier [auto|power-saver|balanced|performance] [--dry-run]",
        summary: "read or set tier intent (config + intent file)",
    },
    CommandSpec {
        name: "firmware",
        aliases: &["mode"],
        usage: "sv firmware [on|off|system|sv|status] [--dry-run]",
        summary: "read or set firmware handback (config + intent file)",
    },
    CommandSpec {
        name: "turbo",
        aliases: &[],
        usage: "sv turbo [auto|on|off] [--dry-run]",
        summary: "read or set turbo intent (config + intent file)",
    },
    CommandSpec {
        name: "preset",
        aliases: &[],
        usage: "sv preset [quiet|cool|max] [--dry-run]",
        summary: "list or apply fan+tier presets",
    },
    CommandSpec {
        name: "config",
        aliases: &[],
        usage: "sv config [migrate [--from PATH] [--to PATH] [--dry-run]]",
        summary: "show effective config or migrate legacy sv.conf",
    },
    CommandSpec {
        name: "completions",
        aliases: &[],
        usage: "sv completions <shell>",
        summary: "print shell completion script",
    },
    CommandSpec {
        name: "probe",
        aliases: &[],
        usage: "sv probe [--ec]",
        summary: "read-only local adapter health check",
    },
    CommandSpec {
        name: "off",
        aliases: &[],
        usage: "sv off [--dry-run]",
        summary: "stop sv.service via systemctl",
    },
    CommandSpec {
        name: "on",
        aliases: &[],
        usage: "sv on [--dry-run]",
        summary: "reset-failed then start sv.service via systemctl",
    },
    CommandSpec {
        name: "autostart",
        aliases: &[],
        usage: "sv autostart [on|off|status] [--dry-run]",
        summary: "query or change sv.service enablement",
    },
    CommandSpec {
        name: "fan",
        aliases: &[],
        usage: "sv fan auto|quiet|cool|percent N [--dry-run]",
        summary: "set fan mode in config",
    },
    CommandSpec {
        name: "menu",
        aliases: &[],
        usage: "sv menu [--dry-run]",
        summary: "interactive menu (rich TTY UI; linear on pipes/TERM=dumb)",
    },
    CommandSpec {
        name: "help",
        aliases: &[],
        usage: "sv help [command]",
        summary: "show help for all commands or one command",
    },
    CommandSpec {
        name: "daemon",
        aliases: &[],
        usage: "sv daemon",
        summary: "run the daemon (started by systemd)",
    },
];

fn find_command(name: &str) -> Option<&'static CommandSpec> {
    COMMANDS
        .iter()
        .find(|c| c.name == name || c.aliases.contains(&name))
}
fn suggestion(name: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for spec in COMMANDS {
        for candidate in std::iter::once(spec.name).chain(spec.aliases.iter().copied()) {
            let dist = edit_distance(name, candidate);
            if dist <= 3 && best.is_none_or(|(d, _)| dist < d) {
                best = Some((dist, spec.name));
            }
        }
    }
    best.map(|(_, name)| name)
}
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}
fn unknown_command(name: &str) -> CliError {
    match suggestion(name) {
        Some(hint) => {
            CliError::invalid(format!("unknown command '{name}' (did you mean '{hint}'?)"))
        }
        None => CliError::invalid(format!("unknown command '{name}'")),
    }
}
const DRY_RUN_COMMANDS: &[&str] = &[
    "pl",
    "fan-profile",
    "fan-speed",
    "restore",
    "tier",
    "intent",
    "firmware",
    "mode",
    "turbo",
    "preset",
    "config",
    "off",
    "on",
    "autostart",
    "fan",
    "menu",
];

pub fn help_text() -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "=== sv {} · CF-SV1 Thermal\n\nusage: sv <command> [args] [--json|--kv] [--dry-run]\n\n",
        env!("CARGO_PKG_VERSION")
    ));
    let groups: &[(&str, &[&str])] = &[
        (
            "Read",
            &["overview", "status", "sensors", "doctor", "policy", "probe"],
        ),
        (
            "Control",
            &[
                "pl",
                "fan-profile",
                "fan-speed",
                "fan",
                "tier",
                "turbo",
                "firmware",
                "preset",
                "config",
            ],
        ),
        ("Service", &["on", "off", "autostart", "restore", "menu"]),
        ("Other", &["completions", "help", "daemon", "version"]),
    ];
    let mut seen = vec![false; COMMANDS.len()];
    for (gname, names) in groups {
        let mut any = false;
        for name in *names {
            if let Some((i, spec)) = COMMANDS.iter().enumerate().find(|(_, s)| s.name == *name) {
                if !any {
                    out.push_str(&format!("{gname}:\n"));
                    any = true;
                }
                seen[i] = true;
                let alias = if spec.aliases.is_empty() {
                    String::new()
                } else {
                    format!(" (alias: {})", spec.aliases.join(", "))
                };
                out.push_str(&format!("  {:<14} {}{}\n", spec.name, spec.summary, alias));
            }
        }
    }
    let mut extra = false;
    for (i, spec) in COMMANDS.iter().enumerate() {
        if !seen[i] {
            if !extra {
                out.push_str("More:\n");
                extra = true;
            }
            let alias = if spec.aliases.is_empty() {
                String::new()
            } else {
                format!(" (alias: {})", spec.aliases.join(", "))
            };
            out.push_str(&format!(
                "    {:<14} {}{}\n",
                spec.name, spec.summary, alias
            ));
        }
    }
    out.push_str(
        "\n  Danger: restore / firmware on / off|on / autostart on|off / config migrate\n",
    );
    out.push_str("  Flags:  --json --kv --dry-run -h/--help -V/--version\n");
    out.push_str("  Alias:  sv ctl <command> = sv <command>\n");
    out.push_str("  Exit:   0 ok · 1 unhealthy · 2 usage/config · 3 I/O or service\n");
    out
}
fn command_help_text(spec: &CommandSpec) -> String {
    let mut out = format!(
        "=== sv help · {}\n  {}\n\n  usage: {}\n",
        spec.name, spec.summary, spec.usage
    );
    if !spec.aliases.is_empty() {
        out.push_str(&format!("  aliases: {}\n", spec.aliases.join(", ")));
    }
    let flags = if matches!(spec.name, "daemon" | "completions" | "help") {
        "-h/--help -V/--version"
    } else if DRY_RUN_COMMANDS.contains(&spec.name) {
        "--json --kv --dry-run -h/--help -V/--version"
    } else {
        "--json --kv -h/--help -V/--version"
    };
    out.push_str(&format!("  flags:   {flags}"));
    out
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
            ("pl1", Json::Num(i64::from(w))),
            ("pl2", Json::Num(i64::from(w))),
            ("vendor_perf", Json::Bool(cfg.vendor_perf)),
        ]),
        PlMode::ManualPair { pl1, pl2 } => Json::obj([
            ("mode", Json::from("manual")),
            ("pl1", Json::Num(i64::from(pl1))),
            ("pl2", Json::Num(i64::from(pl2))),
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
fn opt_f32(v: Option<f32>) -> Json {
    v.map_or(Json::Null, |x| Json::Float(f64::from(x)))
}
fn opt_u8(v: Option<u8>) -> Json {
    v.map_or(Json::Null, |x| Json::Num(i64::from(x)))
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
        ("errors", error_info_json(&t.errors)),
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
        ("observed_pl1_w", opt_u8(t.observed_pl1_w)),
        ("observed_pl2_w", opt_u8(t.observed_pl2_w)),
        (
            "observed_vendor_perf",
            t.observed_vendor_perf.map_or(Json::Null, Json::Bool),
        ),
        (
            "rapl_energy_uj",
            t.rapl_energy_uj.map_or(Json::Null, |v| Json::Num(v as i64)),
        ),
        (
            "rapl_max_uj",
            t.rapl_max_uj.map_or(Json::Null, |v| Json::Num(v as i64)),
        ),
        (
            "rapl_read_error",
            t.rapl_read_error.clone().map_or(Json::Null, Json::from),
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
fn read_policy_file<B: Backend>(backend: &mut B, path: &str) -> PolicyRead {
    PolicyRead::from_bounded(backend.read_bounded(path, MAX_INTENT_BYTES))
}
fn read_uptime<B: Backend>(backend: &mut B) -> Option<u64> {
    backend.read(PROC_UPTIME).ok().and_then(|text| {
        text.split_whitespace()
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .map(|v| {
                if v.is_finite() && v >= 0.0 {
                    v.floor() as u64
                } else {
                    0
                }
            })
    })
}
fn read_manual_fan<B: Backend>(backend: &mut B, path: &str) -> ManualFan {
    match backend.read_bounded(path, MAX_MARKER_BYTES) {
        BoundedRead::Missing => classify_manual_fan(None, None, 0),
        BoundedRead::Invalid(reason) => ManualFan::Invalid(bounded_reason(&reason)),
        BoundedRead::Value(text) => {
            let boot_id = backend
                .read(BOOT_ID)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let now = read_uptime(backend).unwrap_or(0);
            classify_manual_fan(Some(&text), boot_id.as_deref(), now)
        }
    }
}
fn manual_fan_json(m: &ManualFan) -> Json {
    let state = match m {
        ManualFan::Active(_) => "active",
        ManualFan::Inactive => "inactive",
        ManualFan::Invalid(_) => "invalid",
    };
    Json::obj([
        ("state", Json::from(state)),
        ("speed", m.speed().map_or(Json::Null, Json::from)),
        ("warning", m.warning().map_or(Json::Null, Json::from)),
    ])
}
struct PolicyEval {
    json: Json,
    effective_tier: Tier,
    control: ControlMode,
    on_battery: Option<bool>,
}
fn read_live_state<B: Backend>(backend: &mut B, path: &str) -> Option<Json> {
    let text = backend.read(path).ok()?;
    Json::parse(&text).ok()
}
fn live_state_tier(state: &Json) -> Option<Tier> {
    match data_get(state, "effective_tier") {
        Some(Json::Str(s)) => Tier::parse(s),
        _ => None,
    }
}
fn live_state_no_turbo(state: &Json) -> Option<u8> {
    match data_get(state, "no_turbo") {
        Some(Json::Num(n)) if *n == 0 || *n == 1 => Some(*n as u8),
        _ => None,
    }
}

fn eval_policy<B: Backend>(
    backend: &mut B,
    paths: &Paths,
    cfg: &Config,
    tel: &Telemetry,
) -> PolicyEval {
    let tier_read = read_policy_file(backend, &paths.tier_file);
    let mode_read = read_policy_file(backend, &paths.mode_file);
    let turbo_read = read_policy_file(backend, &paths.turbo_file);
    let merged = merge_policy(
        cfg.firmware_handback,
        cfg.tier,
        cfg.turbo,
        tier_read,
        mode_read,
        turbo_read,
    );
    let manual_fan = read_manual_fan(backend, &paths.manual_fan_file);
    let on_battery = tel.on_battery;
    let on_ac = on_battery == Some(false);
    let manual_tier = match merged.tier {
        TierIntent::Fixed(t) => Some(t),
        TierIntent::Auto => None,
    };
    let projected_eff = effective_tier(
        manual_tier,
        Tier::Balanced,
        on_battery,
        merged.mode == ControlMode::System,
    );
    let live_state = read_live_state(backend, &paths.state);
    let (eff, effective_tier_source) = live_state
        .as_ref()
        .and_then(live_state_tier)
        .map(|t| (t, "state"))
        .unwrap_or((projected_eff, "projection"));
    let (projected_no_turbo, _projected_lever) = lever_desired(
        merged.mode,
        merged.mode_source,
        merged.tier,
        projected_eff,
        on_ac,
        merged.turbo,
        merged.turbo_source,
    );
    let (_live_calc_no_turbo, desired_lever) = lever_desired(
        merged.mode,
        merged.mode_source,
        merged.tier,
        eff,
        on_ac,
        merged.turbo,
        merged.turbo_source,
    );
    let (desired_no_turbo, desired_no_turbo_source) = live_state
        .as_ref()
        .and_then(live_state_no_turbo)
        .map(|v| (v, "state"))
        .unwrap_or((projected_no_turbo, "projection"));
    let mut errors = merged.errors.clone();
    if let Some(warning) = manual_fan.warning() {
        errors.push(warning);
    }
    let json = Json::obj([
        ("control", Json::from(merged.mode.as_str())),
        ("control_source", Json::from(merged.mode_source.as_str())),
        ("tier", Json::from(merged.tier.as_str())),
        ("tier_source", Json::from(merged.tier_source.as_str())),
        ("turbo", Json::from(merged.turbo.as_str())),
        ("turbo_source", Json::from(merged.turbo_source.as_str())),
        ("effective_tier", Json::from(eff.as_str())),
        ("effective_tier_source", Json::from(effective_tier_source)),
        ("on_battery", on_battery.map_or(Json::Null, Json::Bool)),
        ("on_ac", Json::Bool(on_ac)),
        ("manual_fan", manual_fan_json(&manual_fan)),
        ("desired_no_turbo", Json::Num(i64::from(desired_no_turbo))),
        (
            "desired_no_turbo_source",
            Json::from(desired_no_turbo_source),
        ),
        ("desired_lever", Json::from(desired_lever)),
        (
            "sources",
            Json::obj([
                ("tier", Json::from(merged.tier_source.as_str())),
                ("mode", Json::from(merged.mode_source.as_str())),
                ("turbo", Json::from(merged.turbo_source.as_str())),
            ]),
        ),
        (
            "errors",
            Json::arr(errors.iter().map(|e| Json::from(e.as_str()))),
        ),
        ("ppd_maybe", Json::Bool(tel.ppd_maybe)),
        ("no_turbo", tel.no_turbo.map_or(Json::Null, Json::from)),
    ]);
    PolicyEval {
        json,
        effective_tier: eff,
        control: merged.mode,
        on_battery,
    }
}

fn flatten_kv(prefix: &str, value: &Json, out: &mut String) {
    match value {
        Json::Obj(entries) => {
            for (key, item) in entries {
                let full = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten_kv(&full, item, out);
            }
        }
        Json::Arr(items) => {
            for (i, item) in items.iter().enumerate() {
                flatten_kv(&format!("{prefix}.{i}"), item, out);
            }
        }
        Json::Null => out.push_str(&format!("{prefix}=null\n")),
        Json::Bool(v) => out.push_str(&format!("{prefix}={v}\n")),
        Json::Num(v) => out.push_str(&format!("{prefix}={v}\n")),
        Json::Float(v) => out.push_str(&format!("{prefix}={v}\n")),
        Json::Str(v) => out.push_str(&format!("{prefix}={}\n", v.replace('\n', "\\n"))),
    }
}
fn kv_text(data: &Json) -> String {
    let mut out = String::new();
    flatten_kv("", data, &mut out);
    out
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
fn parse_pl_watt(raw: &str) -> Result<u8, CliError> {
    let watts = raw
        .parse::<u8>()
        .map_err(|_| CliError::invalid(format!("invalid pl watts '{raw}' (integer 3..=20)")))?;
    if !(3..=20).contains(&watts) {
        return Err(CliError::invalid(format!(
            "pl watts {watts} out of range 3..=20"
        )));
    }
    Ok(watts)
}
fn parse_pl_arg(args: &[String]) -> Result<PlMode, CliError> {
    match args {
        [one] if one == "auto" => Ok(PlMode::Auto),
        [one] => Ok(PlMode::Manual(parse_pl_watt(one)?)),
        [a, b] => Ok(PlMode::from_pair(parse_pl_watt(a)?, parse_pl_watt(b)?)),
        _ => Err(CliError::invalid(
            "usage: pl auto|N|N M (each 3..=20)|--reset|--clear",
        )),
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
fn parse_firmware_value(raw: &str) -> Result<bool, CliError> {
    match raw {
        "on" | "system" => Ok(true),
        "off" | "sv" => Ok(false),
        other => Err(CliError::invalid(format!(
            "invalid firmware/mode value '{other}' (on|off|system|sv|status)"
        ))),
    }
}
enum WriteAction {
    Tier(TierIntent),
    Fan(FanMode),
    Turbo(TurboMode),
    Firmware(bool),
}
impl WriteAction {
    fn name(&self) -> &'static str {
        match self {
            WriteAction::Tier(_) => "tier",
            WriteAction::Fan(_) => "fan",
            WriteAction::Turbo(_) => "turbo",
            WriteAction::Firmware(_) => "firmware",
        }
    }
    fn apply(&self, cfg: &mut Config) -> Result<(), CliError> {
        let result = match *self {
            WriteAction::Tier(v) => cfg.set_tier(v),
            WriteAction::Fan(v) => cfg.set_fan(v),
            WriteAction::Turbo(v) => cfg.set_turbo(v),
            WriteAction::Firmware(v) => cfg.set_firmware_handback(v),
        };
        result.map_err(|e| CliError::invalid(e.to_string()))
    }
}
fn config_write_err(e: crate::config::ConfigError) -> CliError {
    if e.to_string().contains("Permission denied") {
        CliError::io("config write failed (needs root: sudo sv ...)".to_string())
    } else {
        CliError::io(format!("config write failed: {e}"))
    }
}
fn intent_write_err(e: String) -> CliError {
    if e.contains("Permission denied") {
        CliError::io(
            "intent write failed (needs group sv-ctl: sudo usermod -aG sv-ctl <user>)".to_string(),
        )
    } else {
        CliError::io(format!("intent write failed: {e}"))
    }
}
fn marker_write_err(e: String) -> CliError {
    if e.contains("Permission denied") {
        CliError::io(
            "marker write failed (needs group sv-ctl: sudo usermod -aG sv-ctl <user>)".to_string(),
        )
    } else {
        CliError::io(format!("marker write failed: {e}"))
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
        cfg.write_atomic(&paths.config).map_err(config_write_err)?;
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
#[allow(clippy::too_many_arguments)]
fn write_intent_cmd<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    dry_run: bool,
    action: WriteAction,
    intent_path: &str,
    intent_value: &str,
    intent_mode: u32,
    strict: bool,
    reload: &mut F,
) -> Cmd {
    let mut cfg = read_config_for_write(backend, paths)?;
    action.apply(&mut cfg)?;
    let mut intent_written = false;
    let mut config_updated = false;
    let text;
    if dry_run {
        text = format!("dry-run: would update {}\n{}", action.name(), cfg.to_toml());
    } else if strict {
        // Safety-critical (firmware/mode): config+reload must succeed; no leftover intent on config failure.
        cfg.write_atomic(&paths.config).map_err(|e| {
            if e.to_string().contains("Permission denied") {
                CliError::io(format!(
                    "config write failed (needs root: sudo sv {} {})",
                    action.name(),
                    intent_value
                ))
            } else {
                CliError::io(format!(
                    "config write failed: {e} (needs root: sudo sv {} {})",
                    action.name(),
                    intent_value
                ))
            }
        })?;
        config_updated = true;
        backend
            .write_atomic_with_mode(intent_path, &format!("{intent_value}\n"), intent_mode)
            .map_err(intent_write_err)?;
        intent_written = true;
        reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
        text = format!("updated {}\n{}", action.name(), cfg.to_toml());
    } else {
        backend
            .write_atomic_with_mode(intent_path, &format!("{intent_value}\n"), intent_mode)
            .map_err(intent_write_err)?;
        intent_written = true;
        match cfg.write_atomic(&paths.config) {
            Ok(()) => {
                reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
                config_updated = true;
                text = format!("updated {}\n{}", action.name(), cfg.to_toml());
            }
            Err(e) => {
                text = if e.to_string().contains("Permission denied") {
                    format!(
                        "updated {} intent · {} (active now)",
                        action.name(),
                        intent_value
                    )
                } else {
                    format!(
                        "updated {} intent · {} (active now; config sync failed: {e})",
                        action.name(),
                        intent_value
                    )
                };
            }
        }
    }
    let data = Json::obj([
        ("action", Json::from(action.name())),
        ("dry_run", Json::Bool(dry_run)),
        ("config", config_json(&cfg)),
        ("intent_path", Json::from(intent_path)),
        ("intent_written", Json::Bool(intent_written)),
        ("config_updated", Json::Bool(config_updated)),
    ]);
    Ok((data, text, 0))
}

fn read_tier_effective<B: Backend>(
    backend: &mut B,
    paths: &Paths,
) -> Result<(Config, TierRead), CliError> {
    let cfg = read_config_required(backend, paths)?;
    let read = read_policy_file(backend, &paths.tier_file);
    let tr = match read {
        PolicyRead::Missing => TierRead {
            value: cfg.tier,
            source: PolicySource::Missing,
            error: None,
        },
        other => classify_tier(other),
    };
    if let Some(error) = &tr.error {
        return Err(CliError::config(format!("invalid tier intent: {error}")));
    }
    Ok((cfg, tr))
}
fn read_mode_effective<B: Backend>(
    backend: &mut B,
    paths: &Paths,
) -> Result<(Config, ControlRead), CliError> {
    let cfg = read_config_required(backend, paths)?;
    let default = if cfg.firmware_handback {
        ControlMode::System
    } else {
        ControlMode::Sv
    };
    let read = read_policy_file(backend, &paths.mode_file);
    let cr = match read {
        PolicyRead::Missing => ControlRead {
            value: default,
            source: PolicySource::Missing,
            error: None,
        },
        other => classify_mode(other, cfg.firmware_handback),
    };
    if let Some(error) = &cr.error {
        return Err(CliError::config(format!("invalid mode intent: {error}")));
    }
    Ok((cfg, cr))
}
fn read_turbo_effective<B: Backend>(
    backend: &mut B,
    paths: &Paths,
) -> Result<(Config, TurboRead), CliError> {
    let cfg = read_config_required(backend, paths)?;
    let read = read_policy_file(backend, &paths.turbo_file);
    let tr = match read {
        PolicyRead::Missing => TurboRead {
            value: cfg.turbo,
            source: PolicySource::Missing,
            error: None,
        },
        other => classify_turbo(other, cfg.turbo),
    };
    if let Some(error) = &tr.error {
        return Err(CliError::config(format!("invalid turbo intent: {error}")));
    }
    Ok((cfg, tr))
}
fn cmd_tier_read<B: Backend>(backend: &mut B, paths: &Paths) -> Cmd {
    let (_cfg, tr) = read_tier_effective(backend, paths)?;
    let value = tr.value.as_str();
    let data = Json::obj([
        ("action", Json::from("tier")),
        ("tier", Json::from(value)),
        ("intent", Json::from(value)),
        ("source", Json::from(tr.source.as_str())),
    ]);
    Ok((data, value.to_string(), 0))
}
fn cmd_turbo_read<B: Backend>(backend: &mut B, paths: &Paths) -> Cmd {
    let (_cfg, tr) = read_turbo_effective(backend, paths)?;
    let (_cfg2, mr) = read_mode_effective(backend, paths)?;
    let (_cfg3, tier_r) = read_tier_effective(backend, paths)?;
    let value = tr.value.as_str();
    let effective = if mr.value == ControlMode::Sv && tier_r.value == TierIntent::Auto {
        "auto"
    } else {
        value
    };
    let data = Json::obj([
        ("action", Json::from("turbo")),
        ("turbo", Json::from(value)),
        ("effective", Json::from(effective)),
        ("source", Json::from(tr.source.as_str())),
        ("error", Json::Null),
    ]);
    Ok((data, value.to_string(), 0))
}
fn cmd_firmware_read<B: Backend>(backend: &mut B, paths: &Paths, mode_style: bool) -> Cmd {
    let (_cfg, cr) = read_mode_effective(backend, paths)?;
    let on = cr.value == ControlMode::System;
    let firmware = if on { "on" } else { "off" };
    let mode = cr.value.as_str();
    let data = Json::obj([
        ("action", Json::from("firmware")),
        ("firmware", Json::from(firmware)),
        ("mode", Json::from(mode)),
        ("source", Json::from(cr.source.as_str())),
    ]);
    let text = if mode_style { mode } else { firmware };
    Ok((data, text.to_string(), 0))
}
fn cmd_firmware<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    dry_run: bool,
    mode_style: bool,
    reload: &mut F,
) -> Cmd {
    match args {
        [] => cmd_firmware_read(backend, paths, mode_style),
        [one] if one == "status" => cmd_firmware_read(backend, paths, mode_style),
        [one] => {
            let on = parse_firmware_value(one)?;
            let mode_value = if on { "system" } else { "sv" };
            let firmware = if on { "on" } else { "off" };
            let (data, text, exit) = write_intent_cmd(
                backend,
                paths,
                dry_run,
                WriteAction::Firmware(on),
                &paths.mode_file,
                mode_value,
                ROOT_ONLY_MODE_FILE_MODE,
                true,
                reload,
            )?;
            let data = match data {
                Json::Obj(mut entries) => {
                    entries.push(("firmware".into(), Json::from(firmware)));
                    entries.push(("mode".into(), Json::from(mode_value)));
                    Json::Obj(entries)
                }
                other => other,
            };
            Ok((data, text, exit))
        }
        _ => Err(CliError::invalid("usage: firmware on|off|system|sv|status")),
    }
}

fn fmt_temp(v: Option<f32>) -> String {
    v.map_or_else(|| "n/a".to_string(), |x| format!("{x:.1} °C"))
}
fn fmt_yesno(v: bool) -> &'static str {
    if v { "yes" } else { "no" }
}
fn fmt_opt_u8(v: Option<u8>) -> String {
    v.map_or_else(|| "n/a".to_string(), |x| x.to_string())
}
fn fmt_opt_u64(v: Option<u64>) -> String {
    v.map_or_else(|| "n/a".to_string(), |x| x.to_string())
}
fn fmt_cpu_turbo(no_turbo: Option<u8>) -> &'static str {
    match no_turbo {
        Some(0) => "enabled",
        Some(1) => "disabled",
        _ => "unknown",
    }
}
fn fmt_errors(e: &ErrorInfo) -> String {
    let clean = e.acpi_errors == Some(0)
        && e.invalid_temp == Some(0)
        && e.watchdog_timeouts == Some(0)
        && e.thermal_trips == Some(0)
        && e.die_source.as_deref().is_none_or(|s| s == "ok")
        && e.last_reason.as_deref().is_none_or(|s| s == "none");
    if clean {
        return "none".to_string();
    }
    let num = |v: Option<i64>| v.map_or_else(|| "n/a".to_string(), |n| n.to_string());
    format!(
        "acpi {} · invalid_temp {} · watchdog {} · trips {} · die_source {} · reason {}",
        num(e.acpi_errors),
        num(e.invalid_temp),
        num(e.watchdog_timeouts),
        num(e.thermal_trips),
        e.die_source.as_deref().unwrap_or("n/a"),
        e.last_reason.as_deref().unwrap_or("n/a")
    )
}
fn fmt_manual_fan(data: &Json) -> String {
    let state = data_get(data, "manual_fan")
        .and_then(|v| data_get(v, "state"))
        .and_then(|v| match v {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        });
    match state {
        Some("inactive") => "inactive".to_string(),
        Some(other) => {
            let speed = data_get(data, "manual_fan").and_then(|v| data_get(v, "speed"));
            match speed {
                Some(Json::Num(n)) => format!("{other} ({n}%)"),
                _ => other.to_string(),
            }
        }
        None => "n/a".to_string(),
    }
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
    let state_present = state.is_some();
    let data = Json::obj([
        ("config", config_json(&cfg)),
        ("telemetry", tel_json.clone()),
        ("state", state.unwrap_or(Json::Null)),
    ]);
    let temps = tel
        .temps_mc
        .iter()
        .map(|slot| {
            slot.map_or_else(
                || "n/a".to_string(),
                |mc| format!("{:.1} °C", f64::from(mc) / 1000.0),
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let state_label = if state_present { "ok" } else { "missing" };
    let text = format!(
        "=== sv status · {}\n  status: {} · hwmon {}\n\n  Tier        {}\n  Fan         {} · {}\n  CPU Turbo   {}\n\n  Skin        {}\n  VR          {}\n  Die         {}\n  Temps       {}\n\n  PL          {} / {} W\n  Owner       {}\n  PPD maybe   {}\n  Errors      {}\n\nNext: sv doctor · sv policy · sv menu",
        env!("CARGO_PKG_VERSION"),
        state_label,
        hwmon.as_deref().unwrap_or("missing"),
        cfg.tier.as_str(),
        cfg.fan.mode_name(),
        tel.observed_curve
            .map_or_else(|| "n/a".to_string(), |c| c.as_str().to_string()),
        fmt_cpu_turbo(tel.no_turbo),
        fmt_temp(tel.skin_c),
        fmt_temp(tel.vr_c),
        fmt_temp(tel.die_c),
        temps,
        fmt_opt_u8(tel.observed_pl1_w),
        fmt_opt_u8(tel.observed_pl2_w),
        tel.ownership.as_deref().unwrap_or("missing"),
        fmt_yesno(tel.ppd_maybe),
        fmt_errors(&tel.errors),
    );
    Ok((data, text, 0))
}

fn json_bool_field(state: Option<&Json>, key: &str) -> bool {
    match state {
        Some(Json::Obj(entries)) => entries
            .iter()
            .find(|(k, _)| k == key)
            .is_some_and(|(_, v)| matches!(v, Json::Bool(true))),
        _ => false,
    }
}
fn raw_curve_healthy<B: Backend>(
    backend: &mut B,
    hwmon: Option<&str>,
    ownership: Option<&str>,
) -> bool {
    let Some(root) = hwmon else {
        return ownership != Some("managed");
    };
    match backend.read(&format!("{root}/panasonic_curve")) {
        Ok(raw) => Curve::parse(raw.trim()).is_some(),
        Err(_) => ownership != Some("managed"),
    }
}
fn raw_pl_healthy<B: Backend>(backend: &mut B, hwmon: Option<&str>) -> bool {
    let Some(root) = hwmon else {
        return true;
    };
    for attr in ["panasonic_pl1_w", "panasonic_pl2_w", "power1_cap"] {
        let path = format!("{root}/{attr}");
        if !backend.exists(&path) {
            continue;
        }
        let Ok(raw) = backend.read(&path) else {
            return false;
        };
        let text = raw.trim();
        let ok = if attr == "power1_cap" {
            match text.parse::<u64>() {
                Ok(uw) => uw == 0 || (3_000_000..=20_000_000).contains(&uw),
                Err(_) => false,
            }
        } else {
            match text.parse::<u8>() {
                Ok(v) => v == 0 || (3..=20).contains(&v),
                Err(_) => false,
            }
        };
        if !ok {
            return false;
        }
    }
    true
}
fn raw_vendor_healthy<B: Backend>(backend: &mut B, hwmon: Option<&str>) -> bool {
    let Some(root) = hwmon else {
        return true;
    };
    let path = format!("{root}/panasonic_vendor_perf");
    if !backend.exists(&path) {
        return true;
    }
    match backend.read(&path) {
        Ok(raw) => matches!(raw.trim(), "on" | "off"),
        Err(_) => false,
    }
}
fn intent_files_healthy<B: Backend>(backend: &mut B, paths: &Paths) -> bool {
    for (path, kind) in [
        (&paths.tier_file, 0u8),
        (&paths.mode_file, 1),
        (&paths.turbo_file, 2),
    ] {
        let text = match backend.read_bounded(path, MAX_INTENT_BYTES) {
            BoundedRead::Missing => continue,
            BoundedRead::Invalid(_) => return false,
            BoundedRead::Value(text) => text,
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        let ok = match kind {
            0 => TierIntent::parse(trimmed).is_some(),
            1 => ControlMode::parse(trimmed).is_some(),
            _ => TurboMode::parse(trimmed).is_some(),
        };
        if !ok {
            return false;
        }
    }
    true
}
fn efivar_bool<B: Backend>(backend: &mut B, path: &str) -> Option<bool> {
    let raw = backend.read(path).ok()?;
    let bytes = raw.as_bytes();
    if bytes.len() >= 5 {
        Some(bytes[4] != 0)
    } else if bytes.len() == 1 {
        Some(bytes[0] != 0)
    } else {
        None
    }
}
fn valid_dkms_version(ver: &str) -> bool {
    let parts: Vec<&str> = ver.split('.').collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}
const MODULE_EXTS: [&str; 4] = [".ko.zst", ".ko.xz", ".ko.gz", ".ko"];

fn current_module_file_exists<B: Backend>(backend: &mut B, kver: &str) -> bool {
    for dir in ["updates/dkms", "extra", "kernel/drivers/platform/x86"] {
        for ext in MODULE_EXTS {
            if backend.exists(&format!("/lib/modules/{kver}/{dir}/panasonic-ec{ext}")) {
                return true;
            }
        }
    }
    false
}
fn kernel_headers_present<B: Backend>(backend: &mut B, kver: &str) -> bool {
    backend.exists(&format!("/lib/modules/{kver}/build/Makefile"))
}
fn dkms_current_registered<B: Backend>(backend: &mut B, kver: &str) -> bool {
    if !backend.exists(&format!("/usr/src/panasonic-ec-{DKMS_VERSION}/dkms.conf")) {
        return false;
    }
    for arch in ["x86_64", "aarch64", "arm64"] {
        for ext in MODULE_EXTS {
            if backend.exists(&format!(
                "/var/lib/dkms/panasonic-ec/{DKMS_VERSION}/{kver}/{arch}/module/panasonic-ec{ext}"
            )) {
                return true;
            }
        }
    }
    false
}

fn dkms_postinst_hook_present<B: Backend>(backend: &mut B) -> bool {
    if backend.exists(DKMS_POSTINST_HOOK) {
        return true;
    }
    for dir in DKMS_INSTALL_DIRS {
        if backend.list(dir).iter().any(|entry| {
            let lower = entry.to_ascii_lowercase();
            lower.ends_with(".install") && lower.contains("dkms")
        }) {
            return true;
        }
    }
    false
}
fn dkms_stale_versions_absent<B: Backend>(backend: &mut B) -> bool {
    let current = format!("panasonic-ec-{DKMS_VERSION}");
    for name in backend.list("/usr/src") {
        if let Some(ver) = name.strip_prefix("panasonic-ec-")
            && valid_dkms_version(ver)
            && name != current
        {
            return false;
        }
    }
    for name in backend.list("/var/lib/dkms/panasonic-ec") {
        if name.starts_with("kernel-") {
            continue;
        }
        if valid_dkms_version(&name) && name != DKMS_VERSION {
            return false;
        }
    }
    true
}
fn doctor_hint(name: &str) -> String {
    let v = DKMS_VERSION;
    match name {
        "config" => "fix /etc/sv/config.toml (see 'sv config' / 'sv doctor --json')".to_string(),
        "hwmon" | "module_loaded" => format!(
            "sudo modprobe panasonic_ec; if it fails: install headers/build tools (Debian/Ubuntu: sudo apt install linux-headers-$(uname -r); Fedora/RPM: sudo dnf install kernel-devel; Arch: sudo pacman -S linux-headers), sudo dkms autoinstall -m panasonic-ec -v {v}; Secure Boot/MOK: mokutil --sb-state, sudo mokutil --import /var/lib/dkms/mok.pub, reboot to enroll"
        ),
        "module_file" => format!(
            "install kernel headers/build tools (Debian/Ubuntu: sudo apt install linux-headers-$(uname -r); Fedora/RPM: sudo dnf install kernel-devel; Arch: sudo pacman -S linux-headers); sudo dkms autoinstall -m panasonic-ec -v {v}"
        ),
        "kernel_headers" => "install kernel headers/build tools: Debian/Ubuntu sudo apt install linux-headers-$(uname -r); Fedora/RPM sudo dnf install kernel-devel; Arch sudo pacman -S linux-headers".to_string(),
        "dkms" => format!(
            "sudo dkms autoinstall -m panasonic-ec -v {v} (or dkms add/build/install -m panasonic-ec -v {v})"
        ),
        "postinst_hook" => "ensure the distro DKMS kernel hook exists (Debian/Ubuntu: /etc/kernel/postinst.d/dkms; kernel-install: /etc/kernel/install.d or /usr/lib/kernel/install.d); reinstall the dkms package, do not duplicate hooks".to_string(),
        "dkms_stale" => format!(
            "remove stale panasonic-ec DKMS versions/trees (keep current {v}; dkms remove -m panasonic-ec -v <old> --all; remove /usr/src/panasonic-ec-<old> and /var/lib/dkms/panasonic-ec/<old>)"
        ),
        "secure_boot" => "Secure Boot enabled with module not loaded/signed: mokutil --sb-state; check /var/lib/dkms/mok.pub; sudo mokutil --import /var/lib/dkms/mok.pub; reboot and enroll MOK".to_string(),
        "errors" | "thermal_trips" | "last_reason" | "die_source" | "watchdog_timeouts" => {
            "inspect kernel log/journal and 'sv status --json'; keep firmware safe mode; do not bypass thresholds".to_string()
        }
        "state" => "inspect /run/sv/state.json and journal; ensure sv daemon is running".to_string(),
        "intent" => "fix or remove invalid intent files in /var/lib/sv (tier/mode/turbo)".to_string(),
        "no_turbo" | "rapl" | "temps" | "ownership" | "heartbeat" | "curve" | "pl"
        | "vendor_perf" | LEVER_CHECK_NAME => {
            "run 'sv status --json' / 'sv doctor --json'; keep firmware safe; do not bypass safety thresholds".to_string()
        }
        _ => "inspect 'sv doctor --json' and journal".to_string(),
    }
}
fn cmd_doctor<B: Backend>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    unit_precheck: bool,
) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid(
            "doctor takes no arguments (accepts --all, --unit-precheck)",
        ));
    }
    let cfg = read_config_required(backend, paths);
    let hwmon = discover_hwmon(backend);
    let tel = read_telemetry(backend, hwmon.as_deref());
    let state = read_state(&paths.state);
    let e = &tel.errors;
    let ownership = tel.ownership.as_deref();
    let state_val = state.as_ref().ok().and_then(|s| s.as_ref());
    let heartbeat_ok = match ownership {
        Some("managed") => tel.heartbeat == Some(1) || json_bool_field(state_val, "heartbeat_ok"),
        _ => true,
    };
    let temps_ok = tel
        .skin_c
        .zip(tel.vr_c)
        .zip(tel.die_c)
        .is_some_and(|((s, v), d)| s.is_finite() && v.is_finite() && d.is_finite());
    let curve_ok = raw_curve_healthy(backend, hwmon.as_deref(), ownership);
    let pl_ok = raw_pl_healthy(backend, hwmon.as_deref());
    let vendor_ok = raw_vendor_healthy(backend, hwmon.as_deref());
    let intent_ok = intent_files_healthy(backend, paths);
    let lever_ok = lever_nodes_consistent(backend);
    let kver = backend
        .read(PROC_OSRELEASE)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let module_loaded = backend.exists(SYS_MODULE_PANASONIC);
    let module_file_ok = kver
        .as_deref()
        .is_some_and(|k| current_module_file_exists(backend, k));
    let headers_ok = kver
        .as_deref()
        .is_some_and(|k| kernel_headers_present(backend, k));
    let dkms_ok = kver
        .as_deref()
        .is_some_and(|k| dkms_current_registered(backend, k));
    let hook_ok = dkms_postinst_hook_present(backend);
    let stale_ok = dkms_stale_versions_absent(backend);
    let secure_boot = efivar_bool(backend, EFI_SECURE_BOOT);
    let setup_mode = efivar_bool(backend, EFI_SETUP_MODE);
    let secure_boot_ok = match secure_boot {
        None | Some(false) => true,
        Some(true) => module_loaded,
    };
    let secure_boot_label = match secure_boot {
        Some(false) => "disabled",
        Some(true) => "enabled",
        None => "unknown",
    };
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
        ("state", state.as_ref().is_ok_and(|s| s.is_some())),
        (
            "rapl",
            tel.rapl_energy_uj.is_some() && tel.rapl_max_uj.is_some(),
        ),
        ("no_turbo", tel.no_turbo.is_some()),
        ("heartbeat", heartbeat_ok),
        ("temps", temps_ok),
        ("curve", curve_ok),
        ("pl", pl_ok),
        ("vendor_perf", vendor_ok),
        ("intent", intent_ok),
        (LEVER_CHECK_NAME, lever_ok),
        ("module_loaded", module_loaded),
        ("module_file", module_file_ok),
        ("kernel_headers", headers_ok),
        ("dkms", dkms_ok),
        ("postinst_hook", hook_ok),
        ("dkms_stale", stale_ok),
        ("secure_boot", secure_boot_ok),
    ];
    let healthy = checks.iter().all(|(_, ok)| *ok);
    let failed_hints: Vec<(&str, String)> = checks
        .iter()
        .filter(|(_, ok)| !*ok)
        .map(|(name, _)| (*name, doctor_hint(name)))
        .collect();
    if unit_precheck {
        if module_loaded && hwmon.is_some() {
            let msg = format!(
                "sv doctor --unit-precheck: ok · kernel {} · secure_boot {}",
                kver.as_deref().unwrap_or("unknown"),
                secure_boot_label
            );
            let data = Json::obj([("ok", Json::Bool(true))]);
            return Ok((data, msg, 0));
        }
        let mut msg = format!(
            "module precheck failed (kernel={}, module_loaded={}, hwmon={}, secure_boot={})",
            kver.as_deref().unwrap_or("unknown"),
            module_loaded,
            hwmon.is_some(),
            secure_boot_label
        );
        for (name, hint) in &failed_hints {
            msg.push_str(&format!("; hint {name}: {hint}"));
        }
        return Err(CliError::new("module_unavailable", 2, msg));
    }
    let data = Json::obj([
        ("healthy", Json::Bool(healthy)),
        (
            "checks",
            Json::obj(checks.iter().map(|(name, ok)| (*name, Json::Bool(*ok)))),
        ),
        (
            "hints",
            Json::obj(
                failed_hints
                    .iter()
                    .map(|(k, v)| (*k, Json::from(v.as_str()))),
            ),
        ),
        ("kernel", kver.as_deref().map_or(Json::Null, Json::from)),
        ("secure_boot", Json::from(secure_boot_label)),
        ("setup_mode", setup_mode.map_or(Json::Null, Json::Bool)),
        ("ppd_maybe", Json::Bool(tel.ppd_maybe)),
        ("config", cfg.as_ref().map_or(Json::Null, config_json)),
        ("state", state.ok().flatten().unwrap_or(Json::Null)),
    ]);
    let total = checks.len();
    let passed = checks.iter().filter(|(_, ok)| *ok).count();
    let failed = total - passed;
    let mut text = format!("healthy: {healthy}\n{passed}/{total} passed, {failed} failed\n");
    let groups: &[(&str, &[&str])] = &[
        ("Config/Intent", &["config", "intent"]),
        (
            "Hardware/Module",
            &[
                "hwmon",
                "ownership",
                "module_loaded",
                "module_file",
                "kernel_headers",
                "dkms",
                "postinst_hook",
                "dkms_stale",
                "secure_boot",
            ],
        ),
        (
            "Thermal/Power",
            &[
                "temps",
                "curve",
                "pl",
                "vendor_perf",
                "rapl",
                "no_turbo",
                "heartbeat",
                "errors",
                "watchdog_timeouts",
                "thermal_trips",
                "die_source",
                "last_reason",
            ],
        ),
        ("State/Lever", &["state", LEVER_CHECK_NAME]),
    ];
    let mut printed = vec![false; checks.len()];
    for (group, names) in groups {
        let mut group_lines: Vec<String> = Vec::new();
        for (i, (name, ok)) in checks.iter().enumerate() {
            if names.contains(name) {
                printed[i] = true;
                group_lines.push(format!(
                    "  {} check {name}: {}",
                    if *ok { "✓" } else { "✗" },
                    if *ok { "ok" } else { "FAIL" }
                ));
            }
        }
        if !group_lines.is_empty() {
            text.push_str(&format!("\n{group}:\n"));
            for line in group_lines {
                text.push_str(&line);
                text.push('\n');
            }
        }
    }
    let mut other: Vec<String> = Vec::new();
    for (i, (name, ok)) in checks.iter().enumerate() {
        if !printed[i] {
            other.push(format!(
                "  {} check {name}: {}",
                if *ok { "✓" } else { "✗" },
                if *ok { "ok" } else { "FAIL" }
            ));
        }
    }
    if !other.is_empty() {
        text.push_str("\nOther:\n");
        for line in other {
            text.push_str(&line);
            text.push('\n');
        }
    }
    if !failed_hints.is_empty() {
        text.push_str("\nHints:\n");
        for (name, hint) in &failed_hints {
            text.push_str(&format!("  hint {name}: {hint}\n"));
        }
    }
    let setup_label = match setup_mode {
        Some(true) => "true",
        Some(false) => "false",
        None => "unknown",
    };
    text.push_str(&format!(
        "\nSystem:\n  kernel: {}\n  secure_boot: {}\n  setup_mode: {}\n  ppd_maybe: {}",
        kver.as_deref().unwrap_or("unknown"),
        secure_boot_label,
        setup_label,
        tel.ppd_maybe
    ));
    Ok((data, text, if healthy { 0 } else { 1 }))
}

/// Read-only module/hwmon precheck for the daemon main process (and the
/// `sv doctor --unit-precheck` CLI). Returns Err((exit_code, message)) with
/// repair hints (headers/DKMS/module/MOK) when the module/hwmon is missing;
/// exit code 2 is covered by systemd RestartPreventExitStatus=2 because the
/// check runs in the main process before any EC/state write.
pub fn daemon_precheck<B: Backend>(
    backend: &mut B,
    paths: &Paths,
) -> Result<String, (i32, String)> {
    match cmd_doctor(backend, paths, &[], true) {
        Ok((_, msg, 0)) => Ok(msg),
        Ok((_, msg, exit)) => Err((exit, msg)),
        Err(e) => Err((e.exit, e.msg)),
    }
}

fn cmd_sensors<B: Backend>(backend: &mut B, args: &[String]) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("sensors takes no arguments"));
    }
    let hwmon = discover_hwmon(backend);
    let tel = read_telemetry(backend, hwmon.as_deref());
    let degraded = hwmon.is_none();
    let base = telemetry_json(hwmon.as_deref(), &tel);
    let data = match base {
        Json::Obj(mut entries) => {
            entries.push(("degraded".into(), Json::Bool(degraded)));
            Json::Obj(entries)
        }
        other => other,
    };
    let curve = tel
        .observed_curve
        .map_or_else(|| "n/a".to_string(), |c| c.as_str().to_string());
    let vendor = tel.observed_vendor_perf.map_or_else(
        || "n/a".to_string(),
        |v| if v { "on" } else { "off" }.to_string(),
    );
    let on_battery = tel
        .on_battery
        .map_or_else(|| "n/a".to_string(), |v| fmt_yesno(v).to_string());
    let ac = tel
        .on_battery
        .map_or_else(|| "n/a".to_string(), |v| fmt_yesno(!v).to_string());
    let text = format!(
        "=== sv sensors · {}\n  degraded: {}\n\n  Skin        {}\n  VR          {}\n  Die         {}\n\n  Owner       {}\n  Heartbeat   {}\n  Curve       {}\n\n  PL          {} / {} W\n  Cap         {} µW\n  Vendor perf {}\n  RAPL        {} / {} µJ\n  RAPL read   {}\n\n  Battery     {} · present {}\n  AC          {}\n  PPD maybe   {}\n  CPU Turbo   {} (raw no_turbo={})\n  Errors      {}",
        hwmon.as_deref().unwrap_or("missing"),
        fmt_yesno(degraded),
        fmt_temp(tel.skin_c),
        fmt_temp(tel.vr_c),
        fmt_temp(tel.die_c),
        tel.ownership.as_deref().unwrap_or("missing"),
        fmt_opt_u8(tel.heartbeat),
        curve,
        fmt_opt_u8(tel.observed_pl1_w),
        fmt_opt_u8(tel.observed_pl2_w),
        fmt_opt_u64(tel.observed_pl_uw),
        vendor,
        fmt_opt_u64(tel.rapl_energy_uj),
        fmt_opt_u64(tel.rapl_max_uj),
        tel.rapl_read_error.as_deref().unwrap_or("none"),
        on_battery,
        fmt_yesno(tel.battery_present),
        ac,
        fmt_yesno(tel.ppd_maybe),
        fmt_cpu_turbo(tel.no_turbo),
        fmt_opt_u8(tel.no_turbo),
        fmt_errors(&tel.errors),
    );
    Ok((data, text, if degraded { 3 } else { 0 }))
}

fn cmd_policy<B: Backend>(backend: &mut B, paths: &Paths, args: &[String]) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("policy takes no arguments"));
    }
    let cfg = read_config_required(backend, paths)?;
    let hwmon = discover_hwmon(backend);
    let tel = read_telemetry(backend, hwmon.as_deref());
    let pol = eval_policy(backend, paths, &cfg, &tel);
    let data = pol.json;
    let on_battery = pol
        .on_battery
        .map_or_else(|| "n/a".to_string(), |v| fmt_yesno(v).to_string());
    let text = format!(
        "=== sv policy · control={}\n\n  Tier        {} → {}\n  Turbo       {}\n  Sources     control {} · tier {} · turbo {}\n\n  Battery     {}\n  Desired     {} · {}\n  CPU Turbo   {} · ppd_maybe {}\n\n  Manual fan  {}",
        data_str(&data, "control"),
        data_str(&data, "tier"),
        pol.effective_tier.as_str(),
        data_str(&data, "turbo"),
        data_str(&data, "control_source"),
        data_str(&data, "tier_source"),
        data_str(&data, "turbo_source"),
        on_battery,
        data_str(&data, "desired_lever"),
        fmt_cpu_turbo(data_get(&data, "desired_no_turbo").and_then(|v| match v {
            Json::Num(n) => Some(*n as u8),
            _ => None,
        })),
        fmt_cpu_turbo(tel.no_turbo),
        fmt_yesno(tel.ppd_maybe),
        fmt_manual_fan(&data),
    );
    Ok((data, text, 0))
}
fn data_get<'a>(data: &'a Json, key: &str) -> Option<&'a Json> {
    match data {
        Json::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}
fn data_str<'a>(data: &'a Json, key: &str) -> &'a str {
    match data_get(data, key) {
        Some(Json::Str(s)) => s.as_str(),
        _ => "",
    }
}

/// Legacy flat `sv --json pl` mapping (additive, from observed first then effective).
fn legacy_pl_alias(tel: &Telemetry, limits: Limits1P2) -> Json {
    let (pl1, pl2, mode) = if tel.observed_vendor_perf == Some(true) {
        (Json::Null, Json::Null, Json::from("vendor"))
    } else if let (Some(a), Some(b)) = (tel.observed_pl1_w, tel.observed_pl2_w) {
        if a > 0 || b > 0 {
            (
                Json::Num(i64::from(a)),
                Json::Num(i64::from(b)),
                Json::from("envelope"),
            )
        } else {
            (Json::Null, Json::Null, Json::from("none"))
        }
    } else {
        (
            Json::Num(i64::from(limits.pl1_w)),
            Json::Num(i64::from(limits.pl2_w)),
            Json::from("envelope"),
        )
    };
    Json::obj([
        ("pl1", pl1),
        ("pl2", pl2),
        ("known", Json::Bool(true)),
        ("mode", mode),
    ])
}
fn pl_read<B: Backend>(backend: &mut B, paths: &Paths) -> Cmd {
    let cfg = read_config_required(backend, paths)?;
    let hwmon = discover_hwmon(backend);
    let tel = read_telemetry(backend, hwmon.as_deref());
    let pol = eval_policy(backend, paths, &cfg, &tel);
    let watts = effective_pl_w(cfg.pl, pol.effective_tier, tel.on_battery);
    let limits = match manual_mode_limits(cfg.pl, tel.on_battery) {
        Some(limits) => limits,
        None => applied_pl_limits(
            effective_pl_w(PlMode::Auto, pol.effective_tier, tel.on_battery),
            tel.on_battery,
        ),
    };
    let data = Json::obj([
        ("config", config_json(&cfg)),
        (
            "effective",
            Json::obj([
                ("mode", Json::from(cfg.pl.mode_name())),
                ("watts", Json::Num(i64::from(watts))),
                ("pl1_w", Json::Num(i64::from(limits.pl1_w))),
                ("pl2_w", Json::Num(i64::from(limits.pl2_w))),
                ("effective_tier", Json::from(pol.effective_tier.as_str())),
                ("on_battery", pol.on_battery.map_or(Json::Null, Json::Bool)),
            ]),
        ),
        (
            "observed",
            Json::obj([
                ("pl1_w", opt_u8(tel.observed_pl1_w)),
                ("pl2_w", opt_u8(tel.observed_pl2_w)),
                (
                    "power1_cap_uw",
                    tel.observed_pl_uw
                        .map_or(Json::Null, |v| Json::Num(v as i64)),
                ),
                (
                    "vendor_perf",
                    tel.observed_vendor_perf.map_or(Json::Null, Json::Bool),
                ),
            ]),
        ),
        ("legacy", legacy_pl_alias(&tel, limits)),
    ]);
    let text = format!(
        "=== sv pl · config: mode={}\n  Effective   {} W\n  Limits      {} / {} W\n  Tier        {}\n\n  Observed    {} / {} W\n  Cap         {} µW\n  Vendor perf {}",
        cfg.pl.mode_name(),
        watts,
        limits.pl1_w,
        limits.pl2_w,
        pol.effective_tier.as_str(),
        fmt_opt_u8(tel.observed_pl1_w),
        fmt_opt_u8(tel.observed_pl2_w),
        fmt_opt_u64(tel.observed_pl_uw),
        tel.observed_vendor_perf
            .map_or("n/a", |v| if v { "on" } else { "off" }),
    );
    Ok((data, text, 0))
}
fn write_pl_cmd<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    dry_run: bool,
    pl: PlMode,
    reload: &mut F,
) -> Cmd {
    let mut cfg = read_config_for_write(backend, paths)?;
    let vendor_perf_disabled = pl.is_manual() && cfg.vendor_perf;
    if vendor_perf_disabled {
        cfg.vendor_perf = false;
    }
    cfg.set_pl(pl)
        .map_err(|e| CliError::invalid(e.to_string()))?;
    let data = Json::obj([
        ("action", Json::from("pl")),
        ("dry_run", Json::Bool(dry_run)),
        ("config", config_json(&cfg)),
        ("vendor_perf_disabled", Json::Bool(vendor_perf_disabled)),
    ]);
    let prefix = if dry_run {
        "dry-run: would update"
    } else {
        "updated"
    };
    let note = if vendor_perf_disabled {
        " (vendor_perf disabled for manual PL)"
    } else {
        ""
    };
    let text = format!("{prefix} pl{note}\n{}", cfg.to_toml());
    if !dry_run {
        cfg.write_atomic(&paths.config).map_err(config_write_err)?;
        reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
    }
    Ok((data, text, 0))
}
fn cmd_pl<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    reset: bool,
    clear: bool,
    dry_run: bool,
    reload: &mut F,
) -> Cmd {
    if reset && clear {
        return Err(CliError::invalid("cannot combine --reset and --clear"));
    }
    if reset || clear {
        if !args.is_empty() {
            return Err(CliError::invalid(
                "usage: pl --reset|--clear (takes no value)",
            ));
        }
        let mut cfg = read_config_for_write(backend, paths)?;
        let vendor_perf_before = cfg.vendor_perf;
        cfg.set_pl(PlMode::Auto)
            .map_err(|e| CliError::invalid(e.to_string()))?;
        if clear {
            cfg.vendor_perf = false;
        }
        let marker_present = backend.exists_no_follow(&paths.manual_fan_file);
        let (mut marker_cleared, mut vendor_perf_cleared) = (false, false);
        if !dry_run {
            cfg.write_atomic(&paths.config).map_err(config_write_err)?;
            backend
                .remove(&paths.manual_fan_file)
                .map_err(|e| CliError::io(format!("marker remove failed: {e}")))?;
            marker_cleared = marker_present;
            vendor_perf_cleared = clear && vendor_perf_before;
            reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
        }
        let mode_tag = if clear { "clear" } else { "reset" };
        let data = Json::obj([
            ("action", Json::from("pl")),
            ("mode", Json::from(mode_tag)),
            ("dry_run", Json::Bool(dry_run)),
            ("config", config_json(&cfg)),
            ("pl_mode", Json::from("auto")),
            ("marker_present", Json::Bool(marker_present)),
            ("marker_cleared", Json::Bool(marker_cleared)),
            ("vendor_perf_before", Json::Bool(vendor_perf_before)),
            ("vendor_perf_cleared", Json::Bool(vendor_perf_cleared)),
            ("vendor_perf_disabled", Json::Bool(clear)),
        ]);
        let text = if clear {
            if dry_run {
                format!(
                    "dry-run: would clear PL (mode=auto, vendor_perf=false, was={}, marker_present={}) ; full handback: sv firmware on\n{}",
                    fmt_yesno(vendor_perf_before),
                    fmt_yesno(marker_present),
                    cfg.to_toml()
                )
            } else {
                format!(
                    "updated: PL cleared (mode=auto, vendor_perf=false, cleared={}, marker_cleared={}) ; full handback: sv firmware on\n{}",
                    fmt_yesno(vendor_perf_cleared),
                    fmt_yesno(marker_cleared),
                    cfg.to_toml()
                )
            }
        } else if dry_run {
            format!(
                "dry-run: would reset PL (mode=auto, marker_present={})\n{}",
                fmt_yesno(marker_present),
                cfg.to_toml()
            )
        } else {
            format!(
                "updated: PL reset (mode=auto, marker_cleared={})\n{}",
                fmt_yesno(marker_cleared),
                cfg.to_toml()
            )
        };
        return Ok((data, text, 0));
    }
    match args {
        [] => pl_read(backend, paths),
        _ => {
            let pl = parse_pl_arg(args)?;
            write_pl_cmd(backend, paths, dry_run, pl, reload)
        }
    }
}

fn cmd_fan_profile<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    dry_run: bool,
    reload: &mut F,
) -> Cmd {
    match args {
        [] => {
            let cfg = read_config_required(backend, paths)?;
            let hwmon = discover_hwmon(backend);
            let tel = read_telemetry(backend, hwmon.as_deref());
            let manual = read_manual_fan(backend, &paths.manual_fan_file);
            let data = Json::obj([
                ("config", config_json(&cfg)),
                ("profile", Json::from(cfg.fan.mode_name())),
                (
                    "observed_curve",
                    tel.observed_curve
                        .map_or(Json::Null, |c| Json::from(c.as_str())),
                ),
                ("manual_fan", manual_fan_json(&manual)),
                (
                    "observed_vendor_perf",
                    tel.observed_vendor_perf.map_or(Json::Null, Json::Bool),
                ),
            ]);
            let curve = tel
                .observed_curve
                .map_or_else(|| "n/a".to_string(), |c| c.as_str().to_string());
            let text = format!(
                "=== sv fan-profile · {}\n  Profile     {}\n  Curve       {}\n  Manual fan  {}",
                env!("CARGO_PKG_VERSION"),
                cfg.fan.mode_name(),
                curve,
                fmt_manual_fan(&Json::obj([("manual_fan", manual_fan_json(&manual))])),
            );
            Ok((data, text, 0))
        }
        [one] if one == "list" => {
            let data = Json::obj([(
                "profiles",
                Json::arr([
                    Json::obj([
                        ("name", Json::from("cool")),
                        ("fan_mode", Json::from("cool")),
                        ("summary", Json::from("cooler auto curve")),
                    ]),
                    Json::obj([
                        ("name", Json::from("quiet")),
                        ("fan_mode", Json::from("quiet")),
                        ("summary", Json::from("quieter auto curve")),
                    ]),
                ]),
            )]);
            let text =
                "=== sv fan-profile · list\nprofiles:\n  cool    cooler auto curve\n  quiet   quieter auto curve"
                    .to_string();
            Ok((data, text, 0))
        }
        [one] if one == "quiet" || one == "cool" => {
            let mode = if one == "quiet" {
                FanMode::Quiet
            } else {
                FanMode::Cool
            };
            let mut cfg = read_config_for_write(backend, paths)?;
            cfg.set_fan(mode)
                .map_err(|e| CliError::invalid(e.to_string()))?;
            let mut marker_cleared = false;
            let text = if dry_run {
                format!(
                    "dry-run: would set fan-profile {one} (clear manual marker, reload)\n{}",
                    cfg.to_toml()
                )
            } else {
                cfg.write_atomic(&paths.config).map_err(config_write_err)?;
                marker_cleared = backend.exists_no_follow(&paths.manual_fan_file);
                backend
                    .remove(&paths.manual_fan_file)
                    .map_err(|e| CliError::io(format!("marker remove failed: {e}")))?;
                reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
                format!("updated: fan-profile {one}\n{}", cfg.to_toml())
            };
            let data = Json::obj([
                ("action", Json::from("fan-profile")),
                ("profile", Json::from(one.as_str())),
                ("dry_run", Json::Bool(dry_run)),
                ("config", config_json(&cfg)),
                ("marker_cleared", Json::Bool(marker_cleared)),
            ]);
            Ok((data, text, 0))
        }
        _ => Err(CliError::invalid("usage: fan-profile [quiet|cool|list]")),
    }
}

fn cmd_fan_speed<B: Backend>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    dry_run: bool,
) -> Cmd {
    let [raw] = args else {
        return Err(CliError::invalid("usage: fan-speed <0-100>"));
    };
    let speed = raw
        .parse::<u16>()
        .ok()
        .filter(|v| *v <= 100)
        .ok_or_else(|| CliError::invalid(format!("invalid fan speed '{raw}' (0..=100)")))?
        as u8;
    if speed == 0 {
        if !dry_run {
            backend
                .remove(&paths.manual_fan_file)
                .map_err(|e| CliError::io(format!("marker remove failed: {e}")))?;
        }
        let data = Json::obj([
            ("action", Json::from("fan-speed")),
            ("dry_run", Json::Bool(dry_run)),
            ("speed", Json::Num(0)),
            (
                "marker",
                Json::from(if dry_run { "would_remove" } else { "removed" }),
            ),
        ]);
        let text = if dry_run {
            "dry-run: would remove manual-fan marker"
        } else {
            "updated: manual-fan marker removed"
        };
        Ok((data, text.to_string(), 0))
    } else {
        let uptime_text = backend
            .read(PROC_UPTIME)
            .map_err(|e| CliError::io(format!("read {PROC_UPTIME}: {e}")))?;
        let uptime = uptime_text
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .ok_or_else(|| CliError::io(format!("invalid {PROC_UPTIME}")))?;
        let boottime = uptime.floor() as u64;
        let boot_id = backend
            .read(BOOT_ID)
            .map_err(|e| CliError::io(format!("read {BOOT_ID}: {e}")))?
            .trim()
            .to_string();
        if boot_id.is_empty() {
            return Err(CliError::io("empty boot_id"));
        }
        let content = format!("boottime={boottime}\nboot_id={boot_id}\nspeed={speed}\n");
        if !dry_run {
            backend
                .write_atomic(&paths.manual_fan_file, &content)
                .map_err(marker_write_err)?;
        }
        let data = Json::obj([
            ("action", Json::from("fan-speed")),
            ("dry_run", Json::Bool(dry_run)),
            ("speed", Json::Num(i64::from(speed))),
            (
                "marker",
                Json::obj([
                    ("boottime", Json::Num(boottime as i64)),
                    ("boot_id", Json::from(boot_id.as_str())),
                    ("speed", Json::Num(i64::from(speed))),
                    (
                        "state",
                        Json::from(if dry_run { "would_write" } else { "written" }),
                    ),
                ]),
            ),
        ]);
        let text = if dry_run {
            format!("dry-run: would write manual-fan marker (speed={speed})")
        } else {
            format!("updated: manual-fan marker written speed={speed}")
        };
        Ok((data, text, 0))
    }
}

fn cmd_restore<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    dry_run: bool,
    reload: &mut F,
) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("restore takes no arguments"));
    }
    let steps = [
        "write config defaults (firmware_handback=true)",
        "write tier intent auto",
        "write mode intent system",
        "write turbo intent auto",
        "remove manual-fan marker",
        "reload sv",
    ];
    let json_steps = if dry_run {
        steps
            .iter()
            .map(|s| Json::from(format!("would {s}")))
            .collect::<Vec<_>>()
    } else {
        steps.iter().map(|s| Json::from(*s)).collect::<Vec<_>>()
    };
    if !dry_run {
        let cfg = Config {
            firmware_handback: true,
            ..Config::default()
        };
        cfg.write_atomic(&paths.config).map_err(config_write_err)?;
        backend
            .write_atomic(&paths.tier_file, "auto\n")
            .map_err(|e| CliError::io(format!("tier {}", intent_write_err(e).msg)))?;
        backend
            .write_atomic_with_mode(&paths.mode_file, "system\n", ROOT_ONLY_MODE_FILE_MODE)
            .map_err(|e| CliError::io(format!("mode {}", intent_write_err(e).msg)))?;
        backend
            .write_atomic(&paths.turbo_file, "auto\n")
            .map_err(|e| CliError::io(format!("turbo {}", intent_write_err(e).msg)))?;
        backend
            .remove(&paths.manual_fan_file)
            .map_err(|e| CliError::io(format!("marker remove failed: {e}")))?;
        reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
    }
    let data = Json::obj([
        ("action", Json::from("restore")),
        ("dry_run", Json::Bool(dry_run)),
        ("steps", Json::arr(json_steps)),
    ]);
    let mut text = if dry_run {
        "dry-run: would restore defaults:".to_string()
    } else {
        "updated: restored defaults:".to_string()
    };
    for step in steps {
        text.push_str(&format!("\n  - {step}"));
    }
    Ok((data, text, 0))
}

fn preset_def(name: &str) -> Option<(TierIntent, FanMode)> {
    match name {
        "quiet" => Some((TierIntent::Fixed(Tier::Balanced), FanMode::Quiet)),
        "cool" => Some((TierIntent::Fixed(Tier::Balanced), FanMode::Cool)),
        "max" => Some((TierIntent::Fixed(Tier::Performance), FanMode::Cool)),
        _ => None,
    }
}
fn cmd_preset<B: Backend, F: FnMut() -> Result<(), String>>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    dry_run: bool,
    reload: &mut F,
) -> Cmd {
    match args {
        [] => {
            let cfg = read_config_required(backend, paths)?;
            let presets = [
                ("quiet", "balanced", "quiet"),
                ("cool", "balanced", "cool"),
                ("max", "performance", "cool"),
            ];
            let data = Json::obj([
                (
                    "presets",
                    Json::arr(presets.iter().map(|(name, tier, fan)| {
                        Json::obj([
                            ("name", Json::from(*name)),
                            ("tier", Json::from(*tier)),
                            ("fan", Json::from(*fan)),
                        ])
                    })),
                ),
                (
                    "current",
                    Json::obj([
                        ("tier", Json::from(cfg.tier.as_str())),
                        ("fan", Json::from(cfg.fan.mode_name())),
                    ]),
                ),
            ]);
            let text = format!(
                "=== sv preset · list\npresets:\n  quiet   tier balanced · fan quiet\n  cool    tier balanced · fan cool\n  max     tier performance · fan cool\n\nCurrent:\n  Tier    {}\n  Fan     {}",
                cfg.tier.as_str(),
                cfg.fan.mode_name()
            );
            Ok((data, text, 0))
        }
        [name] => {
            let Some((tier, fan)) = preset_def(name) else {
                return Err(CliError::invalid(format!(
                    "invalid preset '{name}' (quiet|cool|max)"
                )));
            };
            let mut cfg = read_config_for_write(backend, paths)?;
            cfg.set_tier(tier)
                .map_err(|e| CliError::invalid(e.to_string()))?;
            cfg.set_fan(fan)
                .map_err(|e| CliError::invalid(e.to_string()))?;
            let tier_intent = tier.as_str();
            let marker_cleared = !dry_run && backend.exists_no_follow(&paths.manual_fan_file);
            let mut intent_written = false;
            let text = if dry_run {
                format!("dry-run: would apply preset {name}\n{}", cfg.to_toml())
            } else {
                cfg.write_atomic(&paths.config).map_err(config_write_err)?;
                backend
                    .write_atomic(&paths.tier_file, &format!("{tier_intent}\n"))
                    .map_err(|e| CliError::io(format!("tier {}", intent_write_err(e).msg)))?;
                intent_written = true;
                backend
                    .remove(&paths.manual_fan_file)
                    .map_err(|e| CliError::io(format!("marker remove failed: {e}")))?;
                reload().map_err(|e| CliError::reload(format!("reload failed: {e}")))?;
                format!("updated: applied preset {name}\n{}", cfg.to_toml())
            };
            let data = Json::obj([
                ("action", Json::from("preset")),
                ("preset", Json::from(name.as_str())),
                ("dry_run", Json::Bool(dry_run)),
                ("config", config_json(&cfg)),
                ("intent_written", Json::Bool(intent_written)),
                ("marker_cleared", Json::Bool(marker_cleared)),
            ]);
            Ok((data, text, 0))
        }
        _ => Err(CliError::invalid("usage: preset [quiet|cool|max]")),
    }
}

fn cmd_config<B: Backend>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    from: Option<&str>,
    to: Option<&str>,
    dry_run: bool,
) -> Cmd {
    match args.first().map(String::as_str) {
        None => {
            let cfg = read_config_required(backend, paths)?;
            let data = Json::obj([
                ("path", Json::from(paths.config.as_str())),
                ("config", config_json(&cfg)),
                ("toml", Json::from(cfg.to_toml())),
            ]);
            Ok((data, cfg.to_toml(), 0))
        }
        Some("migrate") => {
            if args.len() != 1 {
                return Err(CliError::invalid(
                    "usage: config migrate [--from PATH] [--to PATH] [--dry-run]",
                ));
            }
            let from_path = from.unwrap_or("/etc/sv.conf");
            let to_path = to.unwrap_or("/etc/sv/config.toml");
            let outcome = migrate::migrate(Path::new(from_path), Path::new(to_path), dry_run)
                .map_err(|e| match e {
                    MigrationError::Io(m) => CliError::io(m),
                    other => CliError::config(other.to_string()),
                })?;
            let backup_path = outcome
                .plan
                .as_ref()
                .map(|p| p.backup_path.clone())
                .unwrap_or_else(|| migrate::backup_path_for(Path::new(from_path)));
            let warnings = outcome
                .plan
                .as_ref()
                .map(|p| p.warnings.clone())
                .unwrap_or_default();
            let errors = outcome
                .plan
                .as_ref()
                .map(|p| p.errors.clone())
                .unwrap_or_default();
            let toml = outcome.plan.as_ref().map(|p| p.toml.clone());
            let data = Json::obj([
                ("action", Json::from("config-migrate")),
                ("from", Json::from(from_path)),
                ("to", Json::from(to_path)),
                ("dry_run", Json::Bool(outcome.dry_run)),
                ("applied", Json::Bool(outcome.applied)),
                ("noop", Json::Bool(outcome.noop)),
                ("backup_written", Json::Bool(outcome.backup_written)),
                ("new_written", Json::Bool(outcome.new_written)),
                (
                    "backup_path",
                    Json::from(backup_path.to_string_lossy().into_owned()),
                ),
                (
                    "warnings",
                    Json::arr(warnings.iter().map(|w| Json::from(w.as_str()))),
                ),
                (
                    "errors",
                    Json::arr(errors.iter().map(|e| Json::from(e.as_str()))),
                ),
                ("toml", toml.as_deref().map_or(Json::Null, Json::from)),
            ]);
            let mut lines = Vec::new();
            if outcome.noop {
                lines.push(format!("no-op: no old config at {from_path}"));
            } else if outcome.dry_run {
                lines.push(format!("dry-run: would migrate {from_path} -> {to_path}"));
                lines.push(format!("backup plan: {}", backup_path.display()));
            } else {
                lines.push(format!("updated: migrated {from_path} -> {to_path}"));
                lines.push(format!(
                    "backup: {} (written={})",
                    backup_path.display(),
                    fmt_yesno(outcome.backup_written)
                ));
            }
            for warning in &warnings {
                lines.push(format!("warning: {warning}"));
            }
            if let Some(toml) = &toml {
                lines.push(toml.trim_end().to_string());
            }
            Ok((data, lines.join("\n"), 0))
        }
        Some(other) => Err(CliError::invalid(format!(
            "unknown config subcommand '{other}' (expected migrate)"
        ))),
    }
}

fn command_names() -> Vec<String> {
    let mut names = Vec::new();
    for spec in COMMANDS {
        names.push(spec.name.to_string());
        for alias in spec.aliases {
            names.push((*alias).to_string());
        }
    }
    names
}
fn cmd_completions(args: &[String]) -> Cmd {
    let [shell] = args else {
        return Err(CliError::invalid(format!(
            "usage: completions <{}>",
            crate::completions::shell_names_text()
        )));
    };
    let names = command_names();
    let Some(script) = crate::completions::completion_script(shell, &names) else {
        return Err(CliError::invalid(format!(
            "unknown shell '{shell}' (expected {})",
            crate::completions::shell_names_text()
        )));
    };
    let data = Json::obj([
        ("shell", Json::from(shell.as_str())),
        (
            "commands",
            Json::arr(names.iter().map(|n| Json::from(n.as_str()))),
        ),
        ("script", Json::from(script.as_str())),
    ]);
    Ok((data, script, 0))
}

fn cmd_probe<B: Backend>(backend: &mut B, paths: &Paths, args: &[String]) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("usage: probe [--ec]"));
    }
    let hwmon = discover_hwmon(backend)
        .ok_or_else(|| CliError::new("io_error", 3, "hwmon panasonic_ec not found"))?;
    let tel = read_telemetry(backend, Some(hwmon.as_str()));
    let state = read_state(&paths.state).map_err(CliError::io)?;
    let readable = tel.ownership.is_some()
        || tel.skin_c.is_some()
        || tel.vr_c.is_some()
        || tel.die_c.is_some()
        || tel.temps_mc.iter().any(Option::is_some);
    if !readable {
        return Err(CliError::new("io_error", 3, "hwmon telemetry not readable"));
    }
    let data = Json::obj([
        ("healthy", Json::Bool(true)),
        ("hwmon", Json::from(hwmon.as_str())),
        ("telemetry", telemetry_json(Some(hwmon.as_str()), &tel)),
        ("state", state.unwrap_or(Json::Null)),
    ]);
    Ok((data, String::new(), 0))
}

fn overview_once<B: Backend>(backend: &mut B, paths: &Paths) -> Result<(Json, String), CliError> {
    let cfg = read_config_required(backend, paths)?;
    let hwmon = discover_hwmon(backend);
    let tel = read_telemetry(backend, hwmon.as_deref());
    let state = read_state(&paths.state).map_err(CliError::io)?;
    let pol = eval_policy(backend, paths, &cfg, &tel);
    let curve = tel
        .observed_curve
        .map_or("missing".to_string(), |c| c.as_str().to_string());
    let pl1 = tel
        .observed_pl1_w
        .map_or("?".to_string(), |v| v.to_string());
    let pl2 = tel
        .observed_pl2_w
        .map_or("?".to_string(), |v| v.to_string());
    let skin = tel.skin_c.map_or("?".to_string(), |v| format!("{v:.1}C"));
    let vr = tel.vr_c.map_or("?".to_string(), |v| format!("{v:.1}C"));
    let die = tel.die_c.map_or("?".to_string(), |v| format!("{v:.1}C"));
    let owner = tel.ownership.as_deref().unwrap_or("missing");
    let vendor = tel.observed_vendor_perf.map_or("?".to_string(), |v| {
        if v { "on" } else { "off" }.to_string()
    });
    let line = format!(
        "control={} tier={} effective={} turbo={} fan={} curve={} pl={}/{}W vendor={} skin={} vr={} die={} owner={} ppd_maybe={}",
        pol.control.as_str(),
        data_str(&pol.json, "tier"),
        pol.effective_tier.as_str(),
        data_str(&pol.json, "turbo"),
        cfg.fan.mode_name(),
        curve,
        pl1,
        pl2,
        vendor,
        skin,
        vr,
        die,
        owner,
        tel.ppd_maybe,
    );
    let state_present = state.is_some();
    let details = Json::obj([
        ("config", config_json(&cfg)),
        ("policy", pol.json.clone()),
        ("telemetry", telemetry_json(hwmon.as_deref(), &tel)),
        ("state", state.unwrap_or(Json::Null)),
    ]);
    let text = format!(
        "=== sv overview · control={}\n\n  Tier        {} → {}\n  Turbo       {}\n  Fan         {} · {}\n\n  PL          {}/{} W · vendor {}\n  CPU Turbo   {} · ppd_maybe {}\n  Skin        {} · VR {} · Die {}\n  Owner       {} · Errors {}\ndetails:\n  manual_fan={} · state={}",
        pol.control.as_str(),
        data_str(&pol.json, "tier"),
        pol.effective_tier.as_str(),
        data_str(&pol.json, "turbo"),
        cfg.fan.mode_name(),
        curve,
        pl1,
        pl2,
        vendor,
        fmt_cpu_turbo(tel.no_turbo),
        fmt_yesno(tel.ppd_maybe),
        fmt_temp(tel.skin_c),
        fmt_temp(tel.vr_c),
        fmt_temp(tel.die_c),
        owner,
        fmt_errors(&tel.errors),
        fmt_manual_fan(&pol.json),
        if state_present { "present" } else { "missing" },
    );
    let data = Json::obj([("line", Json::from(line.as_str())), ("details", details)]);
    Ok((data, text))
}
pub fn overview_follow_with<B: Backend>(
    backend: &mut B,
    paths: &Paths,
    interval: u64,
    max_frames: usize,
    sleep: &mut dyn FnMut(u64),
    emit: &mut dyn FnMut(&str),
) -> Result<(), CliError> {
    if !(1..=3600).contains(&interval) {
        return Err(CliError::invalid("interval out of range 1..=3600"));
    }
    let mut frames = 0usize;
    loop {
        let (_, text) = overview_once(backend, paths)?;
        emit(&format!("{text}\n"));
        frames += 1;
        if max_frames != 0 && frames >= max_frames {
            break;
        }
        sleep(interval);
    }
    Ok(())
}
fn cmd_overview<B: Backend>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    follow: bool,
    interval: Option<u64>,
    json_or_kv: bool,
) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("overview takes no arguments"));
    }
    if let Some(seconds) = interval
        && !(1..=3600).contains(&seconds)
    {
        return Err(CliError::invalid("interval out of range 1..=3600"));
    }
    if follow {
        if json_or_kv {
            return Err(CliError::invalid(
                "overview --follow conflicts with --json/--kv",
            ));
        }
        let step = interval.unwrap_or(5);
        let mut sleep = |secs: u64| std::thread::sleep(std::time::Duration::from_secs(secs));
        let mut emit = |block: &str| {
            let mut out = std::io::stdout();
            if let Err(e) = write_bytes(&mut out, block.as_bytes()) {
                if e.kind() == std::io::ErrorKind::BrokenPipe {
                    std::process::exit(0);
                }
                let mut err = std::io::stderr();
                let _ = write_bytes(&mut err, format!("error: write stdout: {e}\n").as_bytes());
                std::process::exit(3);
            }
        };
        overview_follow_with(backend, paths, step, 0, &mut sleep, &mut emit)?;
        return Ok((Json::Null, String::new(), 0));
    }
    let (data, text) = overview_once(backend, paths)?;
    Ok((data, text, 0))
}

fn service_error(e: String) -> CliError {
    CliError::service(e)
}
fn service_steps<R: ServiceRunner + ?Sized>(
    runner: &mut R,
    steps: &[&[&str]],
    dry_run: bool,
) -> Result<(Vec<String>, Vec<String>), CliError> {
    let mut done = Vec::new();
    let mut plan = Vec::new();
    for args in steps {
        let label = format!("systemctl {}", args.join(" "));
        if dry_run {
            plan.push(format!("would run {label}"));
        } else {
            runner.systemctl(args).map_err(service_error)?;
            done.push(label);
        }
    }
    Ok((done, plan))
}
fn json_steps(items: &[String]) -> Json {
    Json::arr(items.iter().map(|s| Json::from(s.as_str())))
}
fn cmd_off_on<R: ServiceRunner + ?Sized>(
    runner: &mut R,
    args: &[String],
    dry_run: bool,
    on: bool,
) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid(if on {
            "on takes no arguments"
        } else {
            "off takes no arguments"
        }));
    }
    let steps: &[&[&str]] = if on {
        &[&["reset-failed", "sv.service"], &["start", "sv.service"]]
    } else {
        &[&["stop", "sv.service"]]
    };
    let (done, plan) = service_steps(runner, steps, dry_run)?;
    let steps_out = if dry_run { plan } else { done };
    let data = Json::obj([
        ("action", Json::from(if on { "on" } else { "off" })),
        ("dry_run", Json::Bool(dry_run)),
        ("steps", json_steps(&steps_out)),
    ]);
    let text = if dry_run {
        format!("dry-run: plan:\n  - {}", steps_out.join("\n  - "))
    } else {
        format!("updated: service steps:\n  - {}", steps_out.join("\n  - "))
    };
    Ok((data, text, 0))
}
fn cmd_autostart<R: ServiceRunner + ?Sized>(runner: &mut R, args: &[String], dry_run: bool) -> Cmd {
    let sub = args.first().map(String::as_str).unwrap_or("status");
    if args.len() > 1 {
        return Err(CliError::invalid("usage: autostart [on|off|status]"));
    }
    match sub {
        "status" => {
            let label = "systemctl is-enabled sv.service".to_string();
            if dry_run {
                let data = Json::obj([
                    ("action", Json::from("autostart")),
                    ("dry_run", Json::Bool(true)),
                    ("units", Json::obj([("sv", Json::Null)])),
                    ("steps", json_steps(&[format!("would run {label}")])),
                ]);
                return Ok((data, format!("dry-run: would run {label}"), 0));
            }
            let value = runner
                .systemctl(&["is-enabled", "sv.service"])
                .map_err(service_error)?
                .trim()
                .to_string();
            let data = Json::obj([
                ("action", Json::from("autostart")),
                ("dry_run", Json::Bool(false)),
                ("units", Json::obj([("sv", Json::from(value.as_str()))])),
                ("steps", json_steps(std::slice::from_ref(&label))),
            ]);
            Ok((data, format!("sv.service: {value}"), 0))
        }
        "on" | "off" => {
            let enable = sub == "on";
            let args_step: &[&str] = if enable {
                &["enable", "sv.service"]
            } else {
                &["disable", "sv.service"]
            };
            let (done, plan) = service_steps(runner, &[args_step], dry_run)?;
            let steps_out = if dry_run { plan } else { done };
            let unit_state = if enable { "enabled" } else { "disabled" };
            let data = Json::obj([
                ("action", Json::from("autostart")),
                ("dry_run", Json::Bool(dry_run)),
                ("units", Json::obj([("sv", Json::from(unit_state))])),
                ("steps", json_steps(&steps_out)),
            ]);
            let text = if dry_run {
                format!("dry-run: plan:\n  - {}", steps_out.join("\n  - "))
            } else {
                format!("updated: autostart sv.service {unit_state}")
            };
            Ok((data, text, 0))
        }
        other => Err(CliError::invalid(format!(
            "invalid autostart subcommand '{other}' (on|off|status)"
        ))),
    }
}

fn cmd_menu<B: Backend, F: FnMut() -> Result<(), String>, R: ServiceRunner>(
    backend: &mut B,
    paths: &Paths,
    args: &[String],
    dry_run: bool,
    reload: &mut F,
    runner: &mut R,
) -> Cmd {
    if !args.is_empty() {
        return Err(CliError::invalid("menu takes no arguments"));
    }
    use std::io::IsTerminal;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    if stdin.is_terminal() && stdout.is_terminal() && !crate::menu::term_is_dumb() {
        let events = crate::menu::spawn_stdin();
        let opts = crate::menu::production_options();
        let tick = opts.tick;
        let mut next = || crate::menu::wait_event(&events, tick);
        let mut output = stdout.lock();
        let mut cols_now = || crate::tty::terminal_columns();
        crate::menu::run_ui(
            backend,
            paths,
            reload,
            runner,
            dry_run,
            &mut output,
            &opts,
            &mut cols_now,
            &mut next,
        )?;
        return Ok((
            Json::obj([("action", Json::from("menu"))]),
            String::new(),
            0,
        ));
    }
    let input = stdin.lock();
    let mut output = stdout.lock();
    crate::menu::run_menu_with(backend, paths, reload, runner, dry_run, input, &mut output)?;
    Ok((
        Json::obj([("action", Json::from("menu"))]),
        String::new(),
        0,
    ))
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
/// Additive top-level legacy fields for old read-form `--json` scripts.
fn legacy_read_fields(
    command: &str,
    flags: &Flags,
    rest: &[String],
    data: &Json,
) -> Vec<(String, Json)> {
    let mut out = Vec::new();
    match command {
        "tier" if rest.is_empty() => {
            if let Some(value) = data_get(data, "tier") {
                out.push(("intent".to_string(), value.clone()));
                out.push(("tier".to_string(), value.clone()));
            }
        }
        "firmware" if rest.is_empty() || (rest.len() == 1 && rest[0] == "status") => {
            if let Some(value) = data_get(data, "firmware") {
                out.push(("firmware".to_string(), value.clone()));
            }
            if let Some(value) = data_get(data, "mode") {
                out.push(("mode".to_string(), value.clone()));
            }
        }
        "turbo" if rest.is_empty() => {
            for key in ["turbo", "effective", "source", "error"] {
                if let Some(value) = data_get(data, key) {
                    out.push((key.to_string(), value.clone()));
                }
            }
        }
        "pl" if rest.is_empty() && !flags.reset && !flags.clear => {
            if let Some(legacy) = data_get(data, "legacy") {
                for key in ["pl1", "pl2", "known", "mode"] {
                    if let Some(value) = data_get(legacy, key) {
                        out.push((key.to_string(), value.clone()));
                    }
                }
            }
        }
        _ => {}
    }
    out
}
fn wrapper_with_legacy(
    ok: bool,
    command: &str,
    key: &str,
    value: Json,
    legacy: Vec<(String, Json)>,
) -> CliResult {
    let mut entries: Vec<(String, Json)> = vec![
        ("schema_version".to_string(), Json::Num(1)),
        ("ok".to_string(), Json::Bool(ok)),
        ("command".to_string(), Json::from(command)),
        (key.to_string(), value),
    ];
    entries.extend(legacy);
    let out = Json::obj(entries);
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

#[derive(Default)]
struct Flags {
    json: bool,
    kv: bool,
    dry_run: bool,
    help: bool,
    version: bool,
    all: bool,
    unit_precheck: bool,
    follow: bool,
    watch: bool,
    reset: bool,
    clear: bool,
    ec: bool,
    interval: Option<u64>,
    from: Option<String>,
    to: Option<String>,
}
fn parse_args(args: &[String]) -> Result<(Flags, Vec<String>), CliError> {
    let mut flags = Flags::default();
    let mut words = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        let take_value = |i: &mut usize, inline: Option<&str>| -> Result<String, CliError> {
            if let Some(v) = inline {
                return Ok(v.to_string());
            }
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| CliError::invalid(format!("flag '{arg}' requires a value")))
        };
        match arg {
            "--json" => flags.json = true,
            "--kv" => flags.kv = true,
            "--dry-run" => flags.dry_run = true,
            "-h" | "--help" => flags.help = true,
            "-V" | "--version" => flags.version = true,
            "--all" => flags.all = true,
            "--unit-precheck" => flags.unit_precheck = true,
            "--follow" => flags.follow = true,
            "--watch" => flags.watch = true,
            "--reset" => flags.reset = true,
            "--clear" => flags.clear = true,
            "--ec" => flags.ec = true,
            "--interval" => {
                let value = take_value(&mut i, None)?;
                flags.interval = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| CliError::invalid(format!("invalid interval '{value}'")))?,
                );
            }
            "--from" => flags.from = Some(take_value(&mut i, None)?),
            "--to" => flags.to = Some(take_value(&mut i, None)?),
            s if s.starts_with("--interval=") => {
                let value = &s["--interval=".len()..];
                flags.interval = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| CliError::invalid(format!("invalid interval '{value}'")))?,
                );
            }
            s if s.starts_with("--from=") => {
                flags.from = Some(s["--from=".len()..].to_string());
            }
            s if s.starts_with("--to=") => {
                flags.to = Some(s["--to=".len()..].to_string());
            }
            s if s.starts_with('-') => {
                return Err(CliError::invalid(format!("unknown flag '{s}'")));
            }
            _ => words.push(arg.to_string()),
        }
        i += 1;
    }
    Ok((flags, words))
}
fn help_result(topic: Option<&str>) -> Result<CliResult, CliError> {
    let text = match topic {
        None | Some("ctl") => help_text(),
        Some(name) => match find_command(name) {
            Some(spec) => command_help_text(spec),
            None => return Err(unknown_command(name)),
        },
    };
    Ok(CliResult {
        exit_code: 0,
        stdout: format!("{text}\n"),
        stderr: String::new(),
    })
}

pub fn execute_with_runner<B: Backend, F: FnMut() -> Result<(), String>, R: ServiceRunner>(
    args: &[String],
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
) -> CliResult {
    let json_pre = args.iter().any(|a| a == "--json");
    let kv_pre = args.iter().any(|a| a == "--kv");
    let hint = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .cloned()
        .unwrap_or_default();
    if json_pre && kv_pre {
        return fail(
            json_pre,
            &hint,
            &CliError::invalid("--json and --kv cannot be combined"),
        );
    }
    let (flags, mut words) = match parse_args(args) {
        Ok(v) => v,
        Err(e) => return fail(json_pre, &hint, &e),
    };
    if words.first().map(String::as_str) == Some("ctl") {
        words.remove(0);
        if words.is_empty() && !flags.help && !flags.version {
            return fail(
                flags.json,
                "ctl",
                &CliError::invalid("ctl requires a command"),
            );
        }
    }
    if flags.help {
        return match help_result(words.first().map(String::as_str)) {
            Ok(r) => r,
            Err(e) => fail(flags.json, words.first().map_or("", String::as_str), &e),
        };
    }
    if flags.version {
        return CliResult {
            exit_code: 0,
            stdout: format!("{VERSION_LINE}\n"),
            stderr: String::new(),
        };
    }
    let Some(raw_command) = words.first().cloned() else {
        return fail(flags.json, "", &CliError::invalid("missing command"));
    };
    let Some(spec) = find_command(&raw_command) else {
        return fail(flags.json, &raw_command, &unknown_command(&raw_command));
    };
    let command = spec.name.to_string();
    let rest = &words[1..];
    let dry_run = flags.dry_run;
    let migrate_cmd = command == "config" && rest.first().map(String::as_str) == Some("migrate");
    let flag_checks: [(&str, bool, bool); 6] = [
        ("--all", flags.all, command != "doctor"),
        ("--unit-precheck", flags.unit_precheck, command != "doctor"),
        (
            "--follow/--watch/--interval",
            flags.follow || flags.watch || flags.interval.is_some(),
            command != "overview",
        ),
        (
            "--reset/--clear",
            flags.reset || flags.clear,
            command != "pl",
        ),
        ("--ec", flags.ec, command != "probe"),
        (
            "--from/--to",
            flags.from.is_some() || flags.to.is_some(),
            !migrate_cmd,
        ),
    ];
    for (flag, used, misplaced) in flag_checks {
        if used && misplaced {
            let msg = format!("flag {flag} is not valid for command '{command}'");
            return fail(flags.json, &command, &CliError::invalid(msg));
        }
    }
    let outcome: Cmd = match command.as_str() {
        "help" => match rest {
            [] => return help_result(None).unwrap_or_else(|e| fail(flags.json, "help", &e)),
            [topic] => match help_result(Some(topic)) {
                Ok(r) => return r,
                Err(e) => return fail(flags.json, "help", &e),
            },
            _ => Err(CliError::invalid("usage: help [command]")),
        },
        "daemon" => Err(CliError::invalid(
            "daemon is started by systemd (usage: sv daemon)",
        )),
        "menu" => cmd_menu(backend, paths, rest, dry_run, reload, runner),
        "status" => cmd_status(backend, paths, rest),
        "doctor" => cmd_doctor(backend, paths, rest, flags.unit_precheck),
        "sensors" => cmd_sensors(backend, rest),
        "policy" => cmd_policy(backend, paths, rest),
        "pl" => cmd_pl(
            backend,
            paths,
            rest,
            flags.reset,
            flags.clear,
            dry_run,
            reload,
        ),
        "fan-profile" => cmd_fan_profile(backend, paths, rest, dry_run, reload),
        "fan-speed" => cmd_fan_speed(backend, paths, rest, dry_run),
        "restore" => cmd_restore(backend, paths, rest, dry_run, reload),
        "preset" => cmd_preset(backend, paths, rest, dry_run, reload),
        "config" => cmd_config(
            backend,
            paths,
            rest,
            flags.from.as_deref(),
            flags.to.as_deref(),
            dry_run,
        ),
        "completions" => cmd_completions(rest),
        "probe" => cmd_probe(backend, paths, rest),
        "overview" => cmd_overview(
            backend,
            paths,
            rest,
            flags.follow || flags.watch,
            flags.interval,
            flags.json || flags.kv,
        ),
        "off" => cmd_off_on(runner, rest, dry_run, false),
        "on" => cmd_off_on(runner, rest, dry_run, true),
        "autostart" => cmd_autostart(runner, rest, dry_run),
        "tier" => {
            if rest.is_empty() {
                cmd_tier_read(backend, paths)
            } else {
                parse_tier_arg(rest).and_then(|v| {
                    write_intent_cmd(
                        backend,
                        paths,
                        dry_run,
                        WriteAction::Tier(v),
                        &paths.tier_file,
                        v.as_str(),
                        INTENT_FILE_MODE,
                        false,
                        reload,
                    )
                })
            }
        }
        "fan" => parse_percent_arg(rest)
            .and_then(|v| write_cmd(backend, paths, dry_run, WriteAction::Fan(v), reload)),
        "turbo" => {
            if rest.is_empty() {
                cmd_turbo_read(backend, paths)
            } else {
                parse_turbo_arg(rest).and_then(|v| {
                    write_intent_cmd(
                        backend,
                        paths,
                        dry_run,
                        WriteAction::Turbo(v),
                        &paths.turbo_file,
                        v.as_str(),
                        INTENT_FILE_MODE,
                        false,
                        reload,
                    )
                })
            }
        }
        "firmware" | "mode" => {
            cmd_firmware(backend, paths, rest, dry_run, raw_command == "mode", reload)
        }
        other => Err(CliError::invalid(format!("unknown command '{other}'"))),
    };
    match outcome {
        Ok((data, text, exit)) => {
            if flags.json {
                let legacy = legacy_read_fields(&command, &flags, rest, &data);
                let mut r = wrapper_with_legacy(true, &command, "data", data, legacy);
                r.exit_code = exit;
                r
            } else if flags.kv {
                CliResult {
                    exit_code: exit,
                    stdout: kv_text(&data),
                    stderr: String::new(),
                }
            } else if command == "probe" && flags.ec {
                let mut r = wrapper(true, &command, "data", data);
                r.exit_code = exit;
                r
            } else {
                CliResult {
                    exit_code: exit,
                    stdout: if text.is_empty() {
                        String::new()
                    } else {
                        format!("{text}\n")
                    },
                    stderr: String::new(),
                }
            }
        }
        Err(err) => fail(flags.json, &command, &err),
    }
}

pub fn execute<B: Backend, F: FnMut() -> Result<(), String>>(
    args: &[String],
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
) -> CliResult {
    let mut runner = UnavailableRunner;
    execute_with_runner(args, backend, paths, reload, &mut runner)
}

fn write_bytes(out: &mut impl std::io::Write, bytes: &[u8]) -> std::io::Result<()> {
    out.write_all(bytes)?;
    out.flush()
}

fn suppresses_color(args: &[String]) -> bool {
    if args.iter().any(|a| a == "--json" || a == "--kv") {
        return true;
    }
    let Ok((_, words)) = parse_args(args) else {
        return false;
    };
    let index = usize::from(words.first().map(String::as_str) == Some("ctl"));
    words.get(index).map(String::as_str) == Some("menu")
}

pub fn run_fs(args: &[String]) -> i32 {
    let mut backend = FsBackend::new();
    let paths = Paths::default();
    let mut reload = || crate::service::default_reload(&mut crate::service::RealRunner);
    let mut runner = crate::service::RealRunner;
    let result = execute_with_runner(args, &mut backend, &paths, &mut reload, &mut runner);
    let stdout_text = if crate::tty::color_enabled() && !suppresses_color(args) {
        crate::tty::highlight_human(&result.stdout)
    } else {
        result.stdout
    };
    let mut out = std::io::stdout();
    if let Err(e) = write_bytes(&mut out, stdout_text.as_bytes()) {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            return 0;
        }
        let mut err_out = std::io::stderr();
        let _ = write_bytes(
            &mut err_out,
            format!("error: write stdout: {e}\n").as_bytes(),
        );
        return 3;
    }
    let mut err_out = std::io::stderr();
    if let Err(e) = write_bytes(&mut err_out, result.stderr.as_bytes()) {
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            return result.exit_code;
        }
        return 3;
    }
    result.exit_code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_and_machine_output_suppress_color() {
        let words = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for args in [
            words(&["menu"]),
            words(&["ctl", "menu"]),
            words(&["--dry-run", "menu"]),
            words(&["status", "--json"]),
            words(&["config", "migrate", "--to", "menu", "--kv"]),
        ] {
            assert!(suppresses_color(&args), "{args:?}");
        }
        for args in [
            words(&["status"]),
            words(&["ctl", "status"]),
            words(&["config", "migrate", "--to", "menu"]),
        ] {
            assert!(!suppresses_color(&args), "{args:?}");
        }
    }
}
