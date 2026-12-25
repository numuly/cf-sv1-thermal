use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use sv::backend::{FsBackend, Paths};
use sv::cli;
use sv::daemon::{tick_due, Daemon, Phase};

const START_RETRY_ATTEMPTS: usize = 10;
const START_RETRY_DELAY_MS: u64 = 500;

pub fn is_permission_error_msg(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    m.contains("permission denied") || m.contains("os error 13") || m.contains("eacces")
}

fn read_boottime_secs() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/uptime").ok()?;
    let s = text.split_whitespace().next()?;
    let v: f64 = s.parse().ok()?;
    if v.is_finite() && v >= 0.0 {
        Some(v.floor() as u64)
    } else {
        None
    }
}
static RELOAD: AtomicBool = AtomicBool::new(false);
static SHUTDOWN: AtomicBool = AtomicBool::new(false);
const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGTERM: i32 = 15;
unsafe extern "C" {
    fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
}
extern "C" fn on_hup(_: i32) {
    RELOAD.store(true, Ordering::SeqCst);
}
extern "C" fn on_term(_: i32) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}
fn install_signals() {
    // SAFETY: POSIX signal handlers only store atomic flags.
    unsafe {
        signal(SIGHUP, on_hup);
        signal(SIGINT, on_term);
        signal(SIGTERM, on_term);
    }
}
fn run_daemon(paths: Paths) -> i32 {
    // Read-only module/hwmon precheck in the main process before any EC or
    // state write; missing module/hwmon exits 2 (stderr repair hints) which
    // RestartPreventExitStatus=2 stops from restart-looping. Transient permission
    // races (udev/group) retry briefly; permanent missing hardware does not.
    let mut precheck_ok = false;
    let mut last_precheck_err: Option<(i32, String)> = None;
    for attempt in 0..START_RETRY_ATTEMPTS {
        let mut backend = FsBackend::new();
        match cli::daemon_precheck(&mut backend, &paths) {
            Ok(_) => {
                precheck_ok = true;
                break;
            }
            Err((code, msg)) => {
                let perm = is_permission_error_msg(&msg);
                last_precheck_err = Some((code, msg.clone()));
                if perm && attempt + 1 < START_RETRY_ATTEMPTS {
                    eprintln!(
                        "sv daemon: precheck permission denied, retrying ({}/{}): {msg}",
                        attempt + 1,
                        START_RETRY_ATTEMPTS
                    );
                    thread::sleep(Duration::from_millis(START_RETRY_DELAY_MS));
                    continue;
                }
                eprintln!("{msg}");
                return code;
            }
        }
    }
    if !precheck_ok {
        if let Some((code, msg)) = last_precheck_err {
            eprintln!("{msg}");
            return code;
        }
    }
    install_signals();
    let mut daemon = {
        let mut started = None;
        for attempt in 0..START_RETRY_ATTEMPTS {
            match Daemon::start(
                FsBackend::new(),
                paths.clone(),
                read_boottime_secs().unwrap_or(0),
            ) {
                Ok(d) => {
                    started = Some(d);
                    break;
                }
                Err(e) => {
                    let msg = e.to_string();
                    if is_permission_error_msg(&msg) && attempt + 1 < START_RETRY_ATTEMPTS {
                        eprintln!(
                            "sv daemon: permission denied during start, retrying ({}/{}): {msg}",
                            attempt + 1,
                            START_RETRY_ATTEMPTS
                        );
                        thread::sleep(Duration::from_millis(START_RETRY_DELAY_MS));
                        continue;
                    }
                    eprintln!("sv daemon: {msg}");
                    return 2;
                }
            }
        }
        match started {
            Some(d) => d,
            None => {
                eprintln!("sv daemon: start failed after retries");
                return 2;
            }
        }
    };
    let started = Instant::now();
    let mut last_tick = 0u64;
    loop {
        thread::sleep(Duration::from_secs(1));
        let mono = started.elapsed().as_secs();
        let boot = read_boottime_secs().unwrap_or(mono);
        if SHUTDOWN.swap(false, Ordering::SeqCst) {
            return match daemon.shutdown(mono) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("sv daemon shutdown: {e}");
                    2
                }
            };
        }
        if RELOAD.swap(false, Ordering::SeqCst) {
            if let Err(e) = daemon.reload_at(mono) {
                eprintln!("sv daemon reload failed: {e}");
            }
        }
        if daemon.phase() == Phase::Managed {
            daemon.sample_power_at(mono);
        }
        // 1 s polls keep SIGHUP/SIGTERM/SIGINT responsive; control ticks stay on the
        // 5 s calibration cadence (heartbeat every 5 s vs default 15 s watchdog).
        if daemon.phase() == Phase::Managed && tick_due(last_tick, mono) {
            if let Err(e) = daemon.tick_clock_at(mono, boot, Some(mono)) {
                eprintln!("sv daemon tick failed: {e}");
                let _ = daemon.shutdown(mono);
                return 2;
            }
            last_tick = mono;
        }
    }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        use std::io::IsTerminal;
        if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            let menu_args = vec!["menu".to_string()];
            std::process::exit(cli::run_fs(&menu_args));
        }
        println!("{}", cli::help_text());
        std::process::exit(2);
    }
    let code = match args[0].as_str() {
        "daemon" if args.len() == 1 => run_daemon(Paths::default()),
        "daemon" => {
            eprintln!("error: daemon takes no arguments");
            2
        }
        _ => cli::run_fs(&args),
    };
    std::process::exit(code);
}
