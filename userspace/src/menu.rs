//! Injectable line-based interactive menu (std-only, no raw mode).
use crate::backend::{Backend, Paths};
use crate::cli::{execute_with_runner, CliError, CliResult};
use crate::service::ServiceRunner;
use std::io::{BufRead, Write};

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
  autostart on|off confirm  change sv.service enablement";

pub fn menu_header() -> String {
    "sv menu - line mode; enter a command, ? for help, q to quit".to_string()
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

enum MenuParsed {
    Run(Vec<String>),
    Prompt(String),
    Unknown,
}
fn single(name: &str, value: &str) -> Vec<String> {
    vec![name.to_string(), value.to_string()]
}
fn build_args(parts: &[&str]) -> MenuParsed {
    let action = parts[0];
    let run = |args: Vec<String>| MenuParsed::Run(args);
    match action {
        "o" | "overview" if parts.len() == 1 => run(vec!["overview".to_string()]),
        "s" | "status" if parts.len() == 1 => run(vec!["status".to_string()]),
        "d" | "doctor" if parts.len() == 1 => run(vec!["doctor".to_string()]),
        "policy" if parts.len() == 1 => run(vec!["policy".to_string()]),
        "sensors" if parts.len() == 1 => run(vec!["sensors".to_string()]),
        "config" if parts.len() == 1 => run(vec!["config".to_string()]),
        "tier" | "t" if parts.len() == 1 => run(vec!["tier".to_string()]),
        "tier" | "t" if parts.len() == 2 => run(single("tier", parts[1])),
        "turbo" if parts.len() == 1 => run(vec!["turbo".to_string()]),
        "turbo" if parts.len() == 2 => run(single("turbo", parts[1])),
        "preset" | "p" if parts.len() == 2 => run(single("preset", parts[1])),
        "fan-profile" | "fan" if parts.len() == 1 => run(vec!["fan-profile".to_string()]),
        "fan-profile" | "fan"
            if parts.len() == 2 && matches!(parts[1], "quiet" | "cool" | "list") =>
        {
            run(single("fan-profile", parts[1]))
        }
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
        "firmware" | "mode" if parts.len() == 2 => run(single(parts[0], parts[1])),
        "autostart" if parts.len() == 1 => {
            run(vec!["autostart".to_string(), "status".to_string()])
        }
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

pub fn run_menu_with<
    B: Backend,
    F: FnMut() -> Result<(), String>,
    R: ServiceRunner,
    I: BufRead,
    O: Write,
>(
    backend: &mut B,
    paths: &Paths,
    reload: &mut F,
    runner: &mut R,
    dry_run: bool,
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
        if matches!(parts[0], "q" | "quit" | "exit") {
            break;
        }
        if matches!(parts[0], "?" | "help") {
            writeln!(output, "{MENU_HELP}")
                .map_err(|e| CliError::io(format!("menu output: {e}")))?;
            continue;
        }
        let cli_args = match build_args(&parts) {
            MenuParsed::Run(mut cli_args) => {
                if dry_run {
                    cli_args.push("--dry-run".to_string());
                }
                cli_args
            }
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
        let result = execute_with_runner(&cli_args, backend, paths, reload, runner);
        write_result(output, result)?;
    }
    Ok(())
}
