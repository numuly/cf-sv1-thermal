use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use sv::backend::{FsBackend, Paths};
use sv::cli;
use sv::daemon::{tick_due, Daemon, Phase};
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
    install_signals();
    let mut daemon = match Daemon::start(FsBackend::new(), paths, 0) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("sv daemon: {e}");
            return 2;
        }
    };
    let started = Instant::now();
    let mut last_tick = 0u64;
    loop {
        thread::sleep(Duration::from_secs(1));
        let now = started.elapsed().as_secs();
        if SHUTDOWN.swap(false, Ordering::SeqCst) {
            return match daemon.shutdown(now) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("sv daemon shutdown: {e}");
                    2
                }
            };
        }
        if RELOAD.swap(false, Ordering::SeqCst) {
            if let Err(e) = daemon.reload_at(now) {
                eprintln!("sv daemon reload failed: {e}");
            }
        }
        // 1 s polls keep SIGHUP/SIGTERM/SIGINT responsive; control ticks stay on the
        // 5 s calibration cadence (heartbeat every 5 s vs default 15 s watchdog).
        if daemon.phase() == Phase::Managed && tick_due(last_tick, now) {
            if let Err(e) = daemon.tick_at(now) {
                eprintln!("sv daemon tick failed: {e}");
                let _ = daemon.shutdown(now);
                return 2;
            }
            last_tick = now;
        }
    }
}
fn print_help() {
    println!(
        "sv 0.1.0 - Panasonic CF-SV1 thermal/power control\n\n\
         usage: sv <command> [args] [--dry-run] [--json]\n\n\
         commands:\n  daemon, status, doctor,\n  \
         tier auto|power-saver|balanced|performance,\n  \
         fan auto|quiet|cool|percent N, pl auto|N (3..=20),\n  \
         turbo auto|on|off, firmware on|off, --help, --version"
    );
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_help();
        std::process::exit(2);
    }
    let code = match args[0].as_str() {
        "--help" | "-h" | "help" => {
            print_help();
            0
        }
        "--version" | "-V" => {
            println!("sv 0.1.0");
            0
        }
        "daemon" if args.len() == 1 => run_daemon(Paths::default()),
        "daemon" => {
            eprintln!("error: daemon takes no arguments");
            2
        }
        _ => cli::run_fs(&args),
    };
    std::process::exit(code);
}
