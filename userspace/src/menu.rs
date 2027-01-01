//! Interactive menu: line-based non-TTY menu plus rich TTY UI.
//!
//! The linear path (`run_menu_with`) keeps the existing `sv> ` command menu
//! for pipes, tests and `TERM=dumb`. The rich path (`run_ui`) ports the old
//! interactive menu behaviour onto the new read-only stack: line input on a
//! separate stdin thread with a channel and 5 s refresh timeout, two pages
//! (Menu fixed 13 rows, Details dynamic height), ANSI in-place redraw with
//! ESC 7 / ESC 8 / ESC [nF / ESC [2K, prompt `> ` preserving half-typed
//! input, narrow-terminal fallback (<64 cols: too-narrow + read-only
//! overview), 60 idle ticks auto-exit, q/EOF exit 0 with a trailing newline,
//! and no raw mode/termios/signals installed.
use crate::backend::{
    Backend, BoundedRead, MAX_INTENT_BYTES, MAX_MARKER_BYTES, Paths, bounded_reason,
};
use crate::cli::{CliError, CliResult, execute_with_runner};
use crate::config::Config;
use crate::intent::{PolicyRead, classify_manual_fan, merge_policy};
use crate::json::Json;
use crate::model::{PlMode, Tier};
use crate::policy::{applied_pl_limits, effective_pl_w, effective_tier, manual_mode_limits};
use crate::service::ServiceRunner;
use crate::sysfs::{discover_hwmon, read_telemetry};
use std::io::Write;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

pub const MENU_HELP: &str = "\
commands:
  o | overview            show overview summary
  s | status              show status
  d | doctor              run doctor checks
  policy                  show effective policy (read-only)
  sensors                 show read-only telemetry
  config                  show effective config (read-only)
  tier [value]            read or set auto|power-saver|balanced|performance
  preset <value>          quiet|cool|max
  fan-profile [value]     read, or set quiet|cool (list lists profiles)
  fan-speed <0-100>       set manual fan speed (0 releases marker)
  pl [auto|N|N M|reset|clear]  read or set PL limits
  firmware|mode [value]   read or set on|off|system|sv (status reads)
  turbo [value]           read or set auto|on|off
  autostart [status]      show sv.service enablement (read-only)
  restore                 reset config, intents and marker
  ? | help                show this help
  q | quit                leave the menu
danger (confirmation required):
  off confirm             stop sv.service via systemctl
  on confirm              reset-failed then start sv.service
  autostart on|off confirm  change sv.service enablement
rich TTY keys (stdin+stdout terminal, TERM != dumb; case-insensitive):
  1|2|3|4                 set tier auto|power-saver|balanced|performance
  F|f                     toggle firmware handback (sv firmware on/off)
  R|r                     toggle turbo on|off
  D|d                     open details page; D again returns; Q quits
  ? | help                show help
  Q|q | quit | exit       leave the menu
notes:
  - non-TTY pipes and TERM=dumb keep this linear `sv> ` menu with no ANSI bytes
  - in the linear menu `d` is the doctor alias; in the rich TTY menu use `doctor`
  - root-only writes (pl/fan-profile/fan/preset/restore/off/on/autostart on|off/config migrate)
    print `needs root: sudo sv ...` and do not write when not root";

pub const REFRESH_S: u64 = 5;
pub const MENU_IDLE_TICKS: u64 = 60;
pub const MIN_COLS: usize = 64;
pub const DEFAULT_COLS: usize = 80;
pub const MENU_HEIGHT: usize = 13;
pub const RICH_PROMPT: &str = "> ";
pub const SAVE_CURSOR: &str = "\x1b7";
pub const RESTORE_CURSOR: &str = "\x1b8";
pub const IDLE_EXIT_NOTE: &str = "idle for 5 minutes, auto-exit";
const HELP_NOTE: &str = "help: 1-4 tier  D Details  F Firmware  R Turbo  ? Help  Q Quit  |  typed: doctor/status/overview/config/tier/preset/pl/firmware/turbo/autostart/restore";

pub fn menu_header() -> String {
    "sv menu - line mode; enter a command, ? for help, q to quit".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Line(String),
    Timeout,
    Eof,
}

/// Read stdin on a thread and deliver complete lines. Dropping the sender (EOF)
/// closes the channel, which the loop reads as [`Event::Eof`].
#[must_use]
pub fn spawn_stdin() -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in std::io::stdin().lines() {
            match line {
                Ok(line) => {
                    if sender.send(line).is_err() {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
    });
    receiver
}

/// Wait up to `tick` for a line.
#[must_use]
pub fn wait_event(receiver: &Receiver<String>, tick: Duration) -> Event {
    match receiver.recv_timeout(tick) {
        Ok(line) => Event::Line(line),
        Err(RecvTimeoutError::Timeout) => Event::Timeout,
        Err(RecvTimeoutError::Disconnected) => Event::Eof,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Menu,
    Details,
}

#[derive(Debug, Clone)]
enum Step {
    Exit,
    Stay(Option<String>),
}

/// Options for the rich TTY loop; tests inject them to avoid real waits.
#[derive(Debug, Clone)]
pub struct UiOptions {
    pub in_place: bool,
    pub tick: Duration,
    pub idle_ticks: u64,
    pub is_root: bool,
    pub color: bool,
}

impl UiOptions {
    pub fn new(in_place: bool, is_root: bool) -> Self {
        Self {
            in_place,
            tick: Duration::from_secs(REFRESH_S),
            idle_ticks: MENU_IDLE_TICKS,
            is_root,
            color: false,
        }
    }
}

/// Production options: default 5 s / 60 ticks; test-only environment overrides
/// (`SV_MENU_TEST_TICK_MS`, `SV_MENU_TEST_IDLE_TICKS`) never change defaults.
#[must_use]
pub fn production_options() -> UiOptions {
    let tick_ms = std::env::var("SV_MENU_TEST_TICK_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .unwrap_or(REFRESH_S * 1000);
    let idle_ticks = std::env::var("SV_MENU_TEST_IDLE_TICKS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|ticks| *ticks > 0)
        .unwrap_or(MENU_IDLE_TICKS);
    UiOptions {
        in_place: true,
        tick: Duration::from_millis(tick_ms),
        idle_ticks,
        is_root: process_is_root(),
        color: crate::tty::color_enabled(),
    }
}

/// Effective uid from `/proc/self/status` (read-only); unreadable means non-root.
#[must_use]
pub fn process_is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("Uid:")
                    .and_then(|rest| rest.split_whitespace().nth(1))
                    .and_then(|value| value.parse::<u32>().ok())
            })
        })
        == Some(0)
}

#[must_use]
pub fn term_is_dumb() -> bool {
    std::env::var("TERM")
        .map(|value| value.eq_ignore_ascii_case("dumb"))
        .unwrap_or(false)
}

fn visible_chars(text: &str) -> impl Iterator<Item = char> + '_ {
    let mut chars = text.chars().peekable();
    std::iter::from_fn(move || {
        loop {
            let ch = chars.next()?;
            if ch == '\x1b' && chars.peek() == Some(&'[') {
                chars.next();
                for ch in chars.by_ref() {
                    if ('@'..='~').contains(&ch) {
                        break;
                    }
                }
                continue;
            }
            return Some(ch);
        }
    })
}

#[must_use]
pub fn display_width(text: &str) -> usize {
    visible_chars(text).count()
}

#[must_use]
pub fn physical_height(body: &[String], cols: usize) -> usize {
    let cols = cols.max(1);
    body.iter()
        .map(|line| {
            let width = display_width(line).max(1);
            width.div_ceil(cols)
        })
        .sum()
}

fn fit_line(line: &str, cols: usize) -> String {
    let cols = cols.max(1);
    if display_width(line) <= cols {
        return line.to_owned();
    }
    let mut out = String::new();
    for (index, ch) in line.chars().enumerate() {
        if index + 2 > cols {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

/// Read-only snapshot of the new stack for menu rendering. Never writes,
/// reloads or calls sockets; missing fields render as `?`/`-`/`missing`.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuView {
    pub config_present: bool,
    pub config_ok: bool,
    pub config_error: Option<String>,
    pub control: String,
    pub control_source: String,
    pub tier: String,
    pub tier_source: String,
    pub effective_tier: String,
    pub turbo: String,
    pub turbo_source: String,
    pub fan: String,
    pub pl_mode: String,
    pub pl_effective_w: Option<u8>,
    pub pl_limits: Option<(u8, u8)>,
    pub skin_c: Option<f32>,
    pub vr_c: Option<f32>,
    pub die_c: Option<f32>,
    pub ownership: Option<String>,
    pub heartbeat: Option<u8>,
    pub observed_curve: Option<String>,
    pub observed_pl1: Option<u8>,
    pub observed_pl2: Option<u8>,
    pub observed_vendor_perf: Option<bool>,
    pub on_battery: Option<bool>,
    pub battery_present: bool,
    pub no_turbo: Option<u8>,
    pub errors_clean: bool,
    pub errors_detail: String,
    pub hwmon_present: bool,
    pub phase: String,
    pub state_present: bool,
    pub hb_ok: Option<bool>,
    pub last_reason: Option<String>,
    pub thermal_trips: Option<i64>,
    pub manual_fan: String,
    pub ppd_maybe: bool,
    pub policy_errors: Vec<String>,
}

fn read_policy_value<B: Backend>(backend: &mut B, path: &str) -> PolicyRead {
    PolicyRead::from_bounded(backend.read_bounded(path, MAX_INTENT_BYTES))
}

fn json_str<'a>(value: Option<&'a Json>, key: &str) -> Option<&'a str> {
    match value {
        Some(Json::Obj(entries)) => entries.iter().find_map(|(name, item)| {
            if name != key {
                return None;
            }
            match item {
                Json::Str(text) => Some(text.as_str()),
                _ => None,
            }
        }),
        _ => None,
    }
}

fn json_bool(value: Option<&Json>, key: &str) -> Option<bool> {
    match value {
        Some(Json::Obj(entries)) => entries.iter().find_map(|(name, item)| {
            if name != key {
                return None;
            }
            match item {
                Json::Bool(flag) => Some(*flag),
                _ => None,
            }
        }),
        _ => None,
    }
}

/// Read the menu's view data from the backend without side effects.
#[must_use]
pub fn read_view<B: Backend>(backend: &mut B, paths: &Paths) -> MenuView {
    let config_present = backend.exists(&paths.config);
    let (cfg, config_ok, config_error) = if config_present {
        match backend.read(&paths.config) {
            Ok(raw) => match Config::parse(&raw) {
                Ok(cfg) => (cfg, true, None),
                Err(err) => (Config::default(), false, Some(err.to_string())),
            },
            Err(err) => (Config::default(), false, Some(err)),
        }
    } else {
        (Config::default(), false, None)
    };

    let hwmon = discover_hwmon(backend);
    let hwmon_present = hwmon.is_some();
    let tel = read_telemetry(backend, hwmon.as_deref());

    let tier_read = read_policy_value(backend, &paths.tier_file);
    let mode_read = read_policy_value(backend, &paths.mode_file);
    let turbo_read = read_policy_value(backend, &paths.turbo_file);
    let merged = merge_policy(
        cfg.firmware_handback,
        cfg.tier,
        cfg.turbo,
        tier_read,
        mode_read,
        turbo_read,
    );
    let manual_tier = match merged.tier {
        crate::model::TierIntent::Auto => None,
        crate::model::TierIntent::Fixed(tier) => Some(tier),
    };
    let projected_eff = effective_tier(
        manual_tier,
        Tier::Balanced,
        tel.on_battery,
        merged.mode == crate::intent::ControlMode::System,
    );
    let live_state = backend
        .read(&paths.state)
        .ok()
        .and_then(|t| crate::json::Json::parse(&t).ok());
    let eff = live_state
        .as_ref()
        .and_then(|s| match s {
            crate::json::Json::Obj(entries) => entries
                .iter()
                .find(|(k, _)| k == "effective_tier")
                .and_then(|(_, v)| match v {
                    crate::json::Json::Str(x) => Tier::parse(x),
                    _ => None,
                }),
            _ => None,
        })
        .unwrap_or(projected_eff);
    let watts = effective_pl_w(cfg.pl, eff, tel.on_battery);
    let limits = manual_mode_limits(cfg.pl, tel.on_battery).unwrap_or_else(|| {
        applied_pl_limits(
            effective_pl_w(PlMode::Auto, eff, tel.on_battery),
            tel.on_battery,
        )
    });

    let boot_id = backend
        .read("/proc/sys/kernel/random/boot_id")
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    let now = backend
        .read("/proc/uptime")
        .ok()
        .and_then(|text| {
            text.split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok())
        })
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value.floor() as u64)
        .unwrap_or(0);
    let manual = match backend.read_bounded(&paths.manual_fan_file, MAX_MARKER_BYTES) {
        BoundedRead::Missing => classify_manual_fan(None, boot_id.as_deref(), now),
        BoundedRead::Invalid(reason) => crate::intent::ManualFan::Invalid(bounded_reason(&reason)),
        BoundedRead::Value(text) => classify_manual_fan(Some(&text), boot_id.as_deref(), now),
    };
    let manual_fan = match &manual {
        crate::intent::ManualFan::Active(speed) => format!("active:{speed}"),
        crate::intent::ManualFan::Inactive => "inactive".to_string(),
        crate::intent::ManualFan::Invalid(reason) => {
            format!("invalid:{}", bounded_reason(reason))
        }
    };

    let state_text = if backend.exists(&paths.state) {
        backend.read(&paths.state).ok()
    } else {
        None
    };
    let state_json = state_text
        .as_deref()
        .and_then(|text| Json::parse(text).ok());
    let state_present = state_json.is_some();
    let state_ref = state_json.as_ref();
    let phase = json_str(state_ref, "phase")
        .unwrap_or("missing")
        .to_string();
    let hb_ok = json_bool(state_ref, "heartbeat_ok");

    let errors_clean = tel.errors.acpi_errors == Some(0)
        && tel.errors.invalid_temp == Some(0)
        && tel.errors.watchdog_timeouts == Some(0)
        && tel.errors.thermal_trips == Some(0);
    let errors_detail = if errors_clean
        && tel.errors.die_source.as_deref().is_none_or(|s| s == "ok")
        && tel
            .errors
            .last_reason
            .as_deref()
            .is_none_or(|s| s == "none")
    {
        "none".to_string()
    } else {
        let num = |v: Option<i64>| v.map_or_else(|| "n/a".to_string(), |n| n.to_string());
        format!(
            "acpi {} · invalid {} · watchdog {} · trips {} · die {} · reason {}",
            num(tel.errors.acpi_errors),
            num(tel.errors.invalid_temp),
            num(tel.errors.watchdog_timeouts),
            num(tel.errors.thermal_trips),
            tel.errors.die_source.as_deref().unwrap_or("n/a"),
            tel.errors.last_reason.as_deref().unwrap_or("n/a"),
        )
    };

    let mut policy_errors = merged.errors.clone();
    if let Some(warning) = manual.warning() {
        policy_errors.push(warning);
    }
    if let Some(error) = &config_error {
        policy_errors.push(format!("config invalid: {error}"));
    }

    let dash = "?".to_string();
    let control = if config_ok {
        merged.mode.as_str().to_string()
    } else {
        dash.clone()
    };
    let tier = if config_ok {
        merged.tier.as_str().to_string()
    } else {
        dash.clone()
    };
    let turbo = if config_ok {
        merged.turbo.as_str().to_string()
    } else {
        dash.clone()
    };

    MenuView {
        config_present,
        config_ok,
        config_error,
        control,
        control_source: merged.mode_source.as_str().to_string(),
        tier,
        tier_source: merged.tier_source.as_str().to_string(),
        effective_tier: eff.as_str().to_string(),
        turbo,
        turbo_source: merged.turbo_source.as_str().to_string(),
        fan: if config_ok {
            cfg.fan.mode_name().to_string()
        } else {
            dash.clone()
        },
        pl_mode: if config_ok {
            cfg.pl.mode_name().to_string()
        } else {
            dash.clone()
        },
        pl_effective_w: if config_ok { Some(watts) } else { None },
        pl_limits: if config_ok {
            Some((limits.pl1_w, limits.pl2_w))
        } else {
            None
        },
        skin_c: tel.skin_c,
        vr_c: tel.vr_c,
        die_c: tel.die_c,
        ownership: tel.ownership.clone(),
        heartbeat: tel.heartbeat,
        observed_curve: tel.observed_curve.map(|curve| curve.as_str().to_string()),
        observed_pl1: tel.observed_pl1_w,
        observed_pl2: tel.observed_pl2_w,
        observed_vendor_perf: tel.observed_vendor_perf,
        on_battery: tel.on_battery,
        battery_present: tel.battery_present,
        no_turbo: tel.no_turbo,
        errors_clean,
        errors_detail,
        hwmon_present,
        phase,
        state_present,
        hb_ok,
        last_reason: tel.errors.last_reason.clone(),
        thermal_trips: tel.errors.thermal_trips,
        manual_fan,
        ppd_maybe: tel.ppd_maybe,
        policy_errors,
    }
}

fn fmt_temp(value: Option<f32>) -> String {
    value.map_or_else(|| "?".to_string(), |c| format!("{c:.1}C"))
}

fn fmt_opt_u8(value: Option<u8>) -> String {
    value.map_or_else(|| "?".to_string(), |v| v.to_string())
}

fn fmt_opt_bool(value: Option<bool>) -> String {
    value.map_or_else(
        || "?".to_string(),
        |v| if v { "on" } else { "off" }.to_string(),
    )
}

fn fmt_opt_str(value: Option<&str>) -> String {
    value.map_or_else(|| "?".to_string(), str::to_string)
}

fn cpu_turbo_label(no_turbo: Option<u8>) -> &'static str {
    match no_turbo {
        Some(0) => "enabled",
        Some(1) => "disabled",
        _ => "n/a",
    }
}

fn fit_left(text: &str, cols: usize) -> String {
    fit_line(text, cols.max(1))
}

/// Fixed label column so every value starts at the same column (11 + 1 = 12).
fn kv(label: &str, value: &str, cols: usize) -> String {
    fit_left(&format!("{label:<11} {value}"), cols)
}

fn rule(cols: usize) -> String {
    fit_left(&"─".repeat(48), cols)
}

fn header_line(view: &MenuView, cols: usize, tag: &str) -> String {
    let chip = if view.errors_clean && view.config_ok {
        "✓ healthy"
    } else {
        "✗ check errors"
    };
    let tag = if tag.is_empty() {
        String::new()
    } else {
        format!("  {tag}")
    };
    fit_left(
        &format!(
            "=== sv {} · CF-SV1 Thermal  {chip}{tag}",
            env!("CARGO_PKG_VERSION")
        ),
        cols,
    )
}

fn status_sentence(view: &MenuView) -> String {
    let health = if view.errors_clean {
        "ok"
    } else {
        "check errors"
    };
    let config = if view.config_ok { "ok" } else { "issue" };
    let phase = if view.state_present {
        view.phase.as_str()
    } else {
        "missing"
    };
    format!("{phase} · health {health} · config {config}")
}

fn key_grid(cells: [&str; 4], cols: usize) -> String {
    fit_left(
        &format!(
            "{:<19}{:<19}{:<19}{}",
            cells[0], cells[1], cells[2], cells[3]
        ),
        cols,
    )
}

fn tier_keys(view: &MenuView, cols: usize) -> String {
    let choices = [
        ("1", "Auto"),
        ("2", "Power-Saver"),
        ("3", "Balanced"),
        ("4", "Performance"),
    ];
    let active = match view.tier.as_str() {
        "power-saver" => "Power-Saver",
        "auto" => "Auto",
        "balanced" => "Balanced",
        "performance" => "Performance",
        other => other,
    };
    let cells: [String; 4] = std::array::from_fn(|i| {
        let (key, name) = choices[i];
        if name == active {
            format!("[{key}] {name} ▸")
        } else {
            format!("[{key}] {name}")
        }
    });
    key_grid(
        [
            cells[0].as_str(),
            cells[1].as_str(),
            cells[2].as_str(),
            cells[3].as_str(),
        ],
        cols,
    )
}

fn menu_page(view: &MenuView, note: Option<&str>, cols: usize) -> Vec<String> {
    let limits = view
        .pl_limits
        .map_or_else(|| "?".to_string(), |(pl1, pl2)| format!("{pl1}/{pl2} W"));
    let lines = vec![
        header_line(view, cols, ""),
        kv(
            "Tier:",
            &format!("{} → {}", view.tier, view.effective_tier),
            cols,
        ),
        kv("Control:", &view.control, cols),
        kv(
            "Fan:",
            &format!(
                "{} · {}",
                view.fan,
                fmt_opt_str(view.observed_curve.as_deref())
            ),
            cols,
        ),
        kv("CPU Turbo:", cpu_turbo_label(view.no_turbo), cols),
        // keep "temps:" prefix for stable UI/tests
        kv(
            "temps:",
            &format!(
                "skin {}  vr {}  die {}",
                fmt_temp(view.skin_c),
                fmt_temp(view.vr_c),
                fmt_temp(view.die_c)
            ),
            cols,
        ),
        kv(
            "Power:",
            &format!("PL {} W ({})", fmt_opt_u8(view.pl_effective_w), limits),
            cols,
        ),
        kv("Vendor:", &fmt_opt_bool(view.observed_vendor_perf), cols),
        rule(cols),
        tier_keys(view, cols),
        key_grid(
            ["[D] Details", "[F] Firmware", "[R] Turbo", "[?] Help"],
            cols,
        ),
        fit_left("[Q] Quit", cols),
        fit_left(note.unwrap_or(""), cols),
    ];
    debug_assert_eq!(lines.len(), MENU_HEIGHT);
    lines
}

fn details_page(view: &MenuView, cols: usize) -> Vec<String> {
    let limits = view
        .pl_limits
        .map_or_else(|| "?".to_string(), |(a, b)| format!("{a}/{b} W"));
    let battery = view.on_battery.map_or_else(
        || "?".to_string(),
        |v| if v { "battery" } else { "AC" }.to_string(),
    );
    let config_state = if view.config_ok {
        "ok"
    } else if view.config_present {
        "invalid"
    } else {
        "missing"
    };
    let mut rows = vec![
        kv("status:", &status_sentence(view), cols),
        kv(
            "control:",
            &format!("{} ({})", view.control, view.control_source),
            cols,
        ),
        kv("effective:", &view.effective_tier, cols),
        kv(
            "tier:",
            &format!("{} ({})", view.tier, view.tier_source),
            cols,
        ),
        kv(
            "turbo:",
            &format!("{} ({})", view.turbo, view.turbo_source),
            cols,
        ),
        kv(
            "fan:",
            &format!(
                "{} · {}",
                view.fan,
                fmt_opt_str(view.observed_curve.as_deref())
            ),
            cols,
        ),
        kv("manual_fan:", &view.manual_fan, cols),
        kv(
            "PL:",
            &format!(
                "{} {} W ({})",
                view.pl_mode,
                fmt_opt_u8(view.pl_effective_w),
                limits
            ),
            cols,
        ),
        kv(
            "observed:",
            &format!(
                "{}/{} W",
                fmt_opt_u8(view.observed_pl1),
                fmt_opt_u8(view.observed_pl2)
            ),
            cols,
        ),
        kv(
            "temps:",
            &format!(
                "skin {} · vr {} · die {}",
                fmt_temp(view.skin_c),
                fmt_temp(view.vr_c),
                fmt_temp(view.die_c)
            ),
            cols,
        ),
        kv(
            "runtime:",
            &format!(
                "owner {} · heartbeat {} · {} · ppd_maybe {}",
                fmt_opt_str(view.ownership.as_deref()),
                fmt_opt_u8(view.heartbeat),
                battery,
                if view.ppd_maybe { "yes" } else { "no" }
            ),
            cols,
        ),
        kv(
            "levers:",
            &format!(
                "cpu {} · vendor {} · battery present {}",
                cpu_turbo_label(view.no_turbo),
                fmt_opt_bool(view.observed_vendor_perf),
                if view.battery_present { "yes" } else { "no" }
            ),
            cols,
        ),
        kv(
            "errors:",
            &format!(
                "{} · trips {} · reason {}",
                view.errors_detail,
                view.thermal_trips
                    .map_or_else(|| "?".to_string(), |v| v.to_string()),
                fmt_opt_str(view.last_reason.as_deref())
            ),
            cols,
        ),
        kv(
            "state:",
            &format!(
                "phase {} · hb_ok {} · present {}",
                view.phase,
                fmt_opt_bool(view.hb_ok),
                view.state_present
            ),
            cols,
        ),
        kv(
            "sources:",
            &format!(
                "config {} · hwmon {}",
                config_state,
                if view.hwmon_present { "ok" } else { "missing" }
            ),
            cols,
        ),
    ];
    let mut lines = vec![header_line(view, cols, "details")];
    lines.append(&mut rows);
    for error in &view.policy_errors {
        lines.push(fit_left(&format!("warning: {error}"), cols));
    }
    lines.push(fit_left(
        "[D] Back  [Q] Quit  (actions return to the menu)",
        cols,
    ));
    lines
}

fn page_body(
    page: Page,
    view: &MenuView,
    note: Option<&str>,
    cols: usize,
    color: bool,
) -> Vec<String> {
    let mut lines = match page {
        Page::Menu => menu_page(view, note, cols),
        Page::Details => details_page(view, cols),
    };
    if color {
        for line in &mut lines {
            *line = crate::tty::highlight_human(line);
        }
    }
    lines
}

fn draw_first<W: Write>(
    out: &mut W,
    body: &[String],
    prompt: &str,
    in_place: bool,
) -> std::io::Result<()> {
    if in_place {
        write!(out, "{SAVE_CURSOR}")?;
    }
    for line in body {
        writeln!(out, "{line}")?;
    }
    write!(out, "{prompt}")?;
    out.flush()
}

fn repaint_from_prompt<W: Write>(
    out: &mut W,
    old_height: usize,
    body: &[String],
    prompt: &str,
    in_place: bool,
) -> std::io::Result<()> {
    if in_place {
        write!(out, "\x1b[{old_height}F\x1b[J")?;
    }
    for line in body {
        writeln!(out, "{line}")?;
    }
    write!(out, "{prompt}")?;
    out.flush()
}

fn refresh_changed<W: Write>(
    out: &mut W,
    old: &[String],
    new: &[String],
    height: usize,
    in_place: bool,
) -> std::io::Result<()> {
    if !in_place {
        return Ok(());
    }
    debug_assert_eq!(old.len(), new.len());
    write!(out, "{SAVE_CURSOR}")?;
    write!(out, "\x1b[{height}F")?;
    for (before, after) in old.iter().zip(new) {
        write!(out, "\r")?;
        if before != after {
            write!(out, "\x1b[2K{after}")?;
        }
        write!(out, "\x1b[1B")?;
    }
    write!(out, "{RESTORE_CURSOR}")?;
    out.flush()
}

fn change_page<W: Write>(
    out: &mut W,
    old_height: usize,
    prompt_lines: usize,
    body: &[String],
    prompt: &str,
    in_place: bool,
) -> std::io::Result<()> {
    if in_place {
        write!(out, "\x1b[{}F\x1b[J", old_height + prompt_lines)?;
    }
    for line in body {
        writeln!(out, "{line}")?;
    }
    write!(out, "{prompt}")?;
    out.flush()
}

fn too_narrow(cols: usize) -> String {
    format!("too narrow: {MIN_COLS} columns needed (now {cols})")
}

fn write_result<O: Write>(output: &mut O, result: CliResult) -> Result<(), CliError> {
    output
        .write_all(result.stdout.as_bytes())
        .map_err(|e| CliError::io(format!("menu output: {e}")))?;
    output
        .write_all(result.stderr.as_bytes())
        .map_err(|e| CliError::io(format!("menu output: {e}")))?;
    Ok(())
}

fn compact_result(result: CliResult) -> String {
    let mut lines: Vec<&str> = result
        .stdout
        .lines()
        .chain(result.stderr.lines())
        .map(str::trim)
        .filter(|l| {
            !l.is_empty() && !l.starts_with("===") && !l.ends_with(':') && !l.ends_with(']')
        })
        .collect();
    if lines.is_empty() {
        return format!("exit {}", result.exit_code);
    }
    let mut note = lines.remove(0).to_string();
    if note.starts_with("healthy:")
        && let Some(summary) = lines.first()
    {
        note.push_str(" · ");
        note.push_str(summary);
    }
    note
}

fn is_quit(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    matches!(lower.as_str(), "q" | "quit" | "exit")
}

fn args_need_root(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("pl") => args.len() > 1,
        Some("fan-profile") => matches!(args.get(1).map(String::as_str), Some("quiet" | "cool")),
        Some("fan") => args.len() > 1,
        Some("preset") => args.len() > 1,
        Some("restore") => true,
        Some("off") | Some("on") => true,
        Some("autostart") => matches!(args.get(1).map(String::as_str), Some("on" | "off")),
        Some("config") => args.get(1).map(String::as_str) == Some("migrate"),
        _ => false,
    }
}

fn needs_root_message(args: &[String]) -> String {
    format!("needs root: sudo sv {}", args.join(" "))
}

fn append_dry_run(args: &mut Vec<String>, dry_run: bool) {
    if dry_run {
        args.push("--dry-run".to_string());
    }
}

fn single(name: &str, value: &str) -> Vec<String> {
    vec![name.to_string(), value.to_string()]
}

fn build_args(parts: &[&str]) -> MenuParsed {
    let action = parts[0].to_ascii_lowercase();
    let run = |args: Vec<String>| MenuParsed::Run(args);
    match action.as_str() {
        "o" | "overview" if parts.len() == 1 => run(vec!["overview".to_string()]),
        "s" | "status" if parts.len() == 1 => run(vec!["status".to_string()]),
        "d" | "doctor" if parts.len() == 1 => run(vec!["doctor".to_string()]),
        "policy" if parts.len() == 1 => run(vec!["policy".to_string()]),
        "sensors" if parts.len() == 1 => run(vec!["sensors".to_string()]),
        "config" if parts.len() == 1 => run(vec!["config".to_string()]),
        "config" if parts.get(1) == Some(&"migrate") => {
            run(parts.iter().map(|s| (*s).to_string()).collect())
        }
        "tier" | "t" if parts.len() == 1 => run(vec!["tier".to_string()]),
        "tier" | "t" if parts.len() == 2 => run(single("tier", parts[1])),
        "turbo" if parts.len() == 1 => run(vec!["turbo".to_string()]),
        "turbo" if parts.len() == 2 => run(single("turbo", parts[1])),
        "preset" | "p" if parts.len() == 2 => run(single("preset", parts[1])),
        "preset" | "p" => MenuParsed::Prompt("usage: preset quiet|cool|max".into()),
        "fan-profile" | "fan" if parts.len() == 1 => run(vec!["fan-profile".to_string()]),
        "fan-profile" | "fan"
            if parts.len() == 2 && matches!(parts[1], "quiet" | "cool" | "list") =>
        {
            run(single("fan-profile", parts[1]))
        }
        "fan" if parts.len() == 2 && parts[1] == "auto" => run(single("fan", parts[1])),
        "fan" if parts.len() == 3 && parts[1] == "percent" => run(vec![
            "fan".to_string(),
            "percent".to_string(),
            parts[2].to_string(),
        ]),
        "fan-speed" | "speed" if parts.len() == 2 => run(single("fan-speed", parts[1])),
        "pl" if parts.len() == 1 => run(vec!["pl".to_string()]),
        "pl" if parts.len() == 2 => {
            let value = match parts[1] {
                "reset" => "--reset".to_string(),
                "clear" => "--clear".to_string(),
                other => other.to_string(),
            };
            run(vec!["pl".to_string(), value])
        }
        "pl" if parts.len() == 3 => run(vec![
            "pl".to_string(),
            parts[1].to_string(),
            parts[2].to_string(),
        ]),
        "firmware" | "mode" if parts.len() == 1 => run(vec![parts[0].to_string()]),
        "f" if parts.len() == 1 => run(vec!["firmware".to_string()]),
        "firmware" | "mode" if parts.len() == 2 => run(single(parts[0], parts[1])),
        "autostart" if parts.len() == 1 => run(vec!["autostart".to_string(), "status".to_string()]),
        "autostart" if parts.len() == 2 && parts[1] == "status" => {
            run(vec!["autostart".to_string(), "status".to_string()])
        }
        "autostart" if parts.len() == 2 && matches!(parts[1], "on" | "off") => {
            MenuParsed::Prompt(format!(
                "confirmation required: type 'autostart {} confirm' to change sv.service enablement (no action taken)",
                parts[1]
            ))
        }
        "autostart"
            if parts.len() == 3 && matches!(parts[1], "on" | "off") && parts[2] == "confirm" =>
        {
            run(vec!["autostart".to_string(), parts[1].to_string()])
        }
        "off" if parts.len() == 1 => MenuParsed::Prompt(
            "confirmation required: type 'off confirm' to stop sv.service (no action taken)"
                .to_string(),
        ),
        "off" if parts.len() == 2 && parts[1] == "confirm" => run(vec!["off".to_string()]),
        "on" if parts.len() == 1 => MenuParsed::Prompt(
            "confirmation required: type 'on confirm' to start sv.service (no action taken)"
                .to_string(),
        ),
        "on" if parts.len() == 2 && parts[1] == "confirm" => run(vec!["on".to_string()]),
        "restore" if parts.len() == 1 => run(vec!["restore".to_string()]),
        _ => MenuParsed::Unknown,
    }
}

enum MenuParsed {
    Run(Vec<String>),
    Prompt(String),
    Unknown,
}

fn dispatch_cli<B: Backend, F: FnMut() -> Result<(), String>, R: ServiceRunner>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    is_root: bool,
    base_args: Vec<String>,
) -> Result<CliResult, String> {
    if args_need_root(&base_args) && !is_root {
        return Err(needs_root_message(&base_args));
    }
    let mut cli_args = base_args;
    append_dry_run(&mut cli_args, dry_run);
    Ok(execute_with_runner(
        &cli_args, backend, paths, reload, runner,
    ))
}

#[allow(clippy::too_many_arguments)]
fn rich_action<B: Backend, F: FnMut() -> Result<(), String>, R: ServiceRunner>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    opts: &UiOptions,
    view: &MenuView,
    key: &str,
) -> String {
    let lower = key.to_ascii_lowercase();
    let action_result = match lower.as_str() {
        "1" | "2" | "3" | "4" => {
            let index = lower.parse::<usize>().unwrap_or(1).saturating_sub(1);
            let tier = ["auto", "power-saver", "balanced", "performance"]
                .get(index)
                .copied()
                .unwrap_or("auto");
            dispatch_cli(
                backend,
                paths,
                reload,
                runner,
                dry_run,
                opts.is_root,
                vec!["tier".to_string(), tier.to_string()],
            )
        }
        "f" => {
            let value = if view.control == "sv" { "on" } else { "off" };
            if !opts.is_root && !dry_run {
                return format!("needs root: sudo sv firmware {value}");
            }
            dispatch_cli(
                backend,
                paths,
                reload,
                runner,
                dry_run,
                opts.is_root,
                vec!["firmware".to_string(), value.to_string()],
            )
        }
        "r" => {
            let value = if view.turbo == "off" { "on" } else { "off" };
            dispatch_cli(
                backend,
                paths,
                reload,
                runner,
                dry_run,
                opts.is_root,
                vec!["turbo".to_string(), value.to_string()],
            )
        }
        _ => {
            let parts: Vec<&str> = key.split_whitespace().collect();
            if parts.is_empty() {
                return String::new();
            }
            match build_args(&parts) {
                MenuParsed::Prompt(message) => return message,
                MenuParsed::Unknown => {
                    return format!("unknown or invalid input: '{key}' (type ? for help)");
                }
                MenuParsed::Run(args) => {
                    dispatch_cli(backend, paths, reload, runner, dry_run, opts.is_root, args)
                }
            }
        }
    };
    match action_result {
        Ok(result) => compact_result(result),
        Err(message) => message,
    }
}

#[allow(clippy::too_many_arguments)]
fn act<B: Backend, F: FnMut() -> Result<(), String>, R: ServiceRunner>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    opts: &UiOptions,
    page: &mut Page,
    view: &MenuView,
    key: &str,
) -> Step {
    if is_quit(key) {
        return Step::Exit;
    }
    if key.is_empty() {
        return Step::Stay(None);
    }
    match *page {
        Page::Menu => {
            if key.eq_ignore_ascii_case("d") {
                *page = Page::Details;
                return Step::Stay(None);
            }
            if key == "?" || key.eq_ignore_ascii_case("help") {
                return Step::Stay(Some(HELP_NOTE.to_string()));
            }
            let note = rich_action(backend, paths, reload, runner, dry_run, opts, view, key);
            Step::Stay(Some(note))
        }
        Page::Details => {
            if key.eq_ignore_ascii_case("d") {
                *page = Page::Menu;
                return Step::Stay(None);
            }
            let note = if key == "?" || key.eq_ignore_ascii_case("help") {
                HELP_NOTE.to_string()
            } else {
                rich_action(backend, paths, reload, runner, dry_run, opts, view, key)
            };
            *page = Page::Menu;
            Step::Stay(Some(note))
        }
    }
}

/// Run the rich interactive loop with injected event source and width probe.
/// Returns Ok on q/EOF/idle; writes a trailing newline on exit.
#[allow(clippy::too_many_arguments)]
pub fn run_ui<B, F, R, W, C, N>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    out: &mut W,
    opts: &UiOptions,
    mut cols_now: C,
    mut next: N,
) -> Result<(), CliError>
where
    B: Backend,
    F: FnMut() -> Result<(), String>,
    R: ServiceRunner,
    W: Write,
    C: FnMut() -> usize,
    N: FnMut() -> Event,
{
    let in_place = opts.in_place;
    let mut cols = if in_place { cols_now() } else { DEFAULT_COLS };
    if cols < MIN_COLS {
        return narrow_with_cols(backend, paths, reload, runner, out, cols);
    }
    let mut page = Page::Menu;
    let mut note: Option<String> = None;
    let mut view = read_view(backend, paths);
    let body = page_body(page, &view, note.as_deref(), cols, opts.color);
    let mut height = physical_height(&body, cols);
    let mut last_body = body.clone();
    let mut idle_ticks: u64 = 0;
    draw_first(out, &body, RICH_PROMPT, in_place)
        .map_err(|e| CliError::io(format!("menu output: {e}")))?;

    loop {
        match next() {
            Event::Eof => break,
            Event::Timeout => {
                view = read_view(backend, paths);
                let new_cols = if in_place { cols_now() } else { DEFAULT_COLS };
                if new_cols < MIN_COLS {
                    writeln!(out).map_err(|e| CliError::io(format!("menu output: {e}")))?;
                    return narrow_with_cols(backend, paths, reload, runner, out, new_cols);
                }
                let new_body = page_body(page, &view, None, new_cols, opts.color);
                if new_cols != cols {
                    repaint_from_prompt(out, height, &new_body, RICH_PROMPT, in_place)
                        .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                    cols = new_cols;
                    height = physical_height(&new_body, cols);
                } else if new_body == last_body {
                    // Identical frame: write nothing at all.
                } else {
                    let new_height = physical_height(&new_body, cols);
                    let one_row_each = new_body.iter().all(|line| display_width(line) <= cols);
                    if new_height == height && one_row_each {
                        refresh_changed(out, &last_body, &new_body, height, in_place)
                            .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                        height = new_height;
                    } else {
                        repaint_from_prompt(out, height, &new_body, RICH_PROMPT, in_place)
                            .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                        height = new_height;
                    }
                }
                last_body = new_body;
                idle_ticks += 1;
                if idle_ticks >= opts.idle_ticks {
                    writeln!(out, "{IDLE_EXIT_NOTE}")
                        .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                    break;
                }
            }
            Event::Line(line) => {
                idle_ticks = 0;
                let key = line.trim().to_string();
                if is_quit(&key) {
                    break;
                }
                let on_screen = height;
                let old_cols = cols;
                if in_place {
                    let new_cols = cols_now();
                    if new_cols < MIN_COLS {
                        writeln!(out).map_err(|e| CliError::io(format!("menu output: {e}")))?;
                        return narrow_with_cols(backend, paths, reload, runner, out, new_cols);
                    }
                    cols = new_cols;
                }
                let prompt_width = (RICH_PROMPT.len() + display_width(&line)).max(1);
                let prompt_lines = prompt_width.div_ceil(old_cols.max(1)).max(1);
                match act(
                    backend, paths, reload, runner, dry_run, opts, &mut page, &view, &key,
                ) {
                    Step::Exit => break,
                    Step::Stay(next_note) => note = next_note,
                }
                view = read_view(backend, paths);
                let new_body = page_body(page, &view, note.as_deref(), cols, opts.color);
                change_page(
                    out,
                    on_screen,
                    prompt_lines,
                    &new_body,
                    RICH_PROMPT,
                    in_place,
                )
                .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                height = physical_height(&new_body, cols);
                last_body = new_body;
            }
        }
    }
    writeln!(out).map_err(|e| CliError::io(format!("menu output: {e}")))?;
    Ok(())
}

fn narrow_with_cols<B, F, R, W>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    out: &mut W,
    cols: usize,
) -> Result<(), CliError>
where
    B: Backend,
    F: FnMut() -> Result<(), String>,
    R: ServiceRunner,
    W: Write,
{
    writeln!(out, "{}", too_narrow(cols))
        .and_then(|()| writeln!(out, "read-only overview; need {MIN_COLS} cols"))
        .map_err(|e| CliError::io(format!("menu output: {e}")))?;
    let result = execute_with_runner(&["overview".to_string()], backend, paths, reload, runner);
    write_result(out, result)
}

/// Existing linear menu: `sv> ` prompt, no ANSI bytes, no refresh timer.
pub fn run_menu_with<
    B: Backend,
    F: FnMut() -> Result<(), String>,
    R: ServiceRunner,
    I: std::io::BufRead,
    O: Write,
>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    input: I,
    output: &mut O,
) -> Result<(), CliError> {
    run_menu_with_as(
        backend,
        paths,
        reload,
        runner,
        dry_run,
        process_is_root(),
        input,
        output,
    )
}

/// Linear menu with an explicit root flag (tests inject identity; production
/// `run_menu_with` reads the effective uid from `/proc/self/status`).
#[allow(clippy::too_many_arguments)]
pub fn run_menu_with_as<
    B: Backend,
    F: FnMut() -> Result<(), String>,
    R: ServiceRunner,
    I: std::io::BufRead,
    O: Write,
>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
    is_root: bool,
    mut input: I,
    output: &mut O,
) -> Result<(), CliError> {
    writeln!(output, "{}", menu_header()).map_err(|e| CliError::io(format!("menu output: {e}")))?;
    let overview = execute_with_runner(&["overview".to_string()], backend, paths, reload, runner);
    write_result(output, overview)?;
    writeln!(output, "{MENU_HELP}").map_err(|e| CliError::io(format!("menu output: {e}")))?;
    loop {
        output
            .write_all(b"sv> ")
            .and_then(|()| output.flush())
            .map_err(|e| CliError::io(format!("menu output: {e}")))?;
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if is_quit(parts[0]) {
            break;
        }
        if parts[0] == "?" || parts[0].eq_ignore_ascii_case("help") {
            writeln!(output, "{MENU_HELP}")
                .map_err(|e| CliError::io(format!("menu output: {e}")))?;
            continue;
        }
        let cli_args = match build_args(&parts) {
            MenuParsed::Run(cli_args) => cli_args,
            MenuParsed::Prompt(message) => {
                writeln!(output, "{message}")
                    .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                continue;
            }
            MenuParsed::Unknown => {
                writeln!(
                    output,
                    "unknown or invalid input: '{trimmed}' (type ? for help)"
                )
                .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                continue;
            }
        };
        let result = match dispatch_cli(backend, paths, reload, runner, dry_run, is_root, cli_args)
        {
            Ok(result) => result,
            Err(message) => {
                writeln!(output, "{message}")
                    .map_err(|e| CliError::io(format!("menu output: {e}")))?;
                continue;
            }
        };
        write_result(output, result)?;
    }
    Ok(())
}
