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
  tier <value>            auto|power-saver|balanced|performance
  preset <value>          quiet|cool|max
  fan-profile <value>     quiet|cool|list
  fan-speed <0-100>       set manual fan speed (0 releases marker)
  pl <value>              auto|N|reset|clear
  firmware on|off         firmware handback toggle
  turbo auto|on|off       turbo intent
  restore                 reset config, intents and marker
  ? | help                show this help
  q | quit                leave the menu";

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

fn build_args(parts: &[&str]) -> Option<Vec<String>> {
    let action = parts[0];
    let single = |name: &str, value: &str| vec![name.to_string(), value.to_string()];
    match action {
        "o" | "overview" if parts.len() == 1 => Some(vec!["overview".to_string()]),
        "s" | "status" if parts.len() == 1 => Some(vec!["status".to_string()]),
        "d" | "doctor" if parts.len() == 1 => Some(vec!["doctor".to_string()]),
        "tier" | "t" if parts.len() == 2 => Some(single("tier", parts[1])),
        "preset" | "p" if parts.len() == 2 => Some(single("preset", parts[1])),
        "fan-profile" | "fan"
            if parts.len() == 2 && matches!(parts[1], "quiet" | "cool" | "list") =>
        {
            Some(single("fan-profile", parts[1]))
        }
        "fan-speed" | "speed" if parts.len() == 2 => Some(single("fan-speed", parts[1])),
        "pl" if parts.len() == 2 => {
            let value = match parts[1] {
                "reset" => "--reset".to_string(),
                "clear" => "--clear".to_string(),
                other => other.to_string(),
            };
            Some(vec!["pl".to_string(), value])
        }
        "firmware" | "mode" if parts.len() == 2 => Some(single("firmware", parts[1])),
        "turbo" if parts.len() == 2 => Some(single("turbo", parts[1])),
        "restore" if parts.len() == 1 => Some(vec!["restore".to_string()]),
        _ => None,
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
        let Some(mut cli_args) = build_args(&parts) else {
            writeln!(
                output,
                "unknown or invalid input: '{trimmed}' (type ? for help)"
            )
            .map_err(|e| CliError::io(format!("menu output: {e}")))?;
            continue;
        };
        if dry_run {
            cli_args.push("--dry-run".to_string());
        }
        let result = execute_with_runner(&cli_args, backend, paths, reload, runner);
        write_result(output, result)?;
    }
    Ok(())
}
