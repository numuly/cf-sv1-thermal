//! Controlled systemd runner: the single external command in userspace.
use std::process::Command;

pub trait ServiceRunner {
    fn systemctl(&mut self, args: &[&str]) -> Result<String, String>;
}

/// Production runner invoking `systemctl`; tests inject mocks instead.
pub struct RealRunner;
impl ServiceRunner for RealRunner {
    fn systemctl(&mut self, args: &[&str]) -> Result<String, String> {
        let output = Command::new("systemctl")
            .args(args)
            .output()
            .map_err(|e| format!("systemctl {}: {e}", args.join(" ")))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if output.status.success() {
            return Ok(stdout);
        }
        // `is-enabled` prints the state on stdout and exits non-zero for disabled units.
        if args.first() == Some(&"is-enabled") && !stdout.is_empty() {
            return Ok(stdout);
        }
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            String::new()
        } else {
            format!(": {stderr}")
        };
        Err(format!(
            "systemctl {} failed: {}{detail}",
            args.join(" "),
            output.status
        ))
    }
}

/// Runner used by the plain `execute` entrypoint; refuses service actions.
pub struct UnavailableRunner;
impl ServiceRunner for UnavailableRunner {
    fn systemctl(&mut self, args: &[&str]) -> Result<String, String> {
        Err(format!(
            "service runner unavailable for systemctl {}",
            args.join(" ")
        ))
    }
}

pub fn default_reload<R: ServiceRunner + ?Sized>(runner: &mut R) -> Result<(), String> {
    runner.systemctl(&["reload", "sv"]).map(|_| ())
}
