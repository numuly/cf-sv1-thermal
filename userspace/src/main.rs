use std::os::unix::io::RawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use sv::backend::{FsBackend, Paths};
use sv::cli;
use sv::daemon::{Daemon, Phase, tick_due};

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
    #[link_name = "signal"]
    fn c_signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    #[link_name = "timerfd_create"]
    fn c_timerfd_create(clockid: i32, flags: i32) -> i32;
    #[link_name = "timerfd_settime"]
    fn c_timerfd_settime(
        fd: i32,
        flags: i32,
        new_value: *const Itimerspec,
        old_value: *mut Itimerspec,
    ) -> i32;
    #[link_name = "read"]
    fn c_read(fd: i32, buf: *mut std::ffi::c_void, count: usize) -> isize;
    #[link_name = "close"]
    fn c_close(fd: i32) -> i32;
    #[link_name = "poll"]
    fn c_poll(fds: *mut PollFd, nfds: u64, timeout: i32) -> i32;
}

const CLOCK_MONOTONIC: i32 = 1;
const TFD_CLOEXEC: i32 = 0o2000000;
const POLLIN: i16 = 0x0001;
const EINTR: i32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Itimerspec {
    it_interval: Timespec,
    it_value: Timespec,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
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
        c_signal(SIGHUP, on_hup);
        c_signal(SIGINT, on_term);
        c_signal(SIGTERM, on_term);
    }
}

struct TimerFd(RawFd);

impl TimerFd {
    fn new_1s() -> Result<Self, String> {
        // SAFETY: timerfd_create(2) called with valid constants.
        let fd = unsafe { c_timerfd_create(CLOCK_MONOTONIC, TFD_CLOEXEC) };
        if fd < 0 {
            return Err(format!(
                "timerfd_create failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let spec = Itimerspec {
            it_interval: Timespec {
                tv_sec: 1,
                tv_nsec: 0,
            },
            it_value: Timespec {
                tv_sec: 1,
                tv_nsec: 0,
            },
        };
        // SAFETY: fd is valid; pointers are valid stack references.
        let rc =
            unsafe { c_timerfd_settime(fd, 0, &spec as *const Itimerspec, std::ptr::null_mut()) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            unsafe { c_close(fd) };
            return Err(format!("timerfd_settime failed: {err}"));
        }
        Ok(Self(fd))
    }

    fn wait_tick(&self) -> Result<(), String> {
        let mut pfd = PollFd {
            fd: self.0,
            events: POLLIN,
            revents: 0,
        };
        // SAFETY: pfd is a valid stack struct for one fd.
        let rc = unsafe { c_poll(&mut pfd as *mut PollFd, 1, -1) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(EINTR) {
                return Ok(()); // signal woke us; main loop checks atomics
            }
            return Err(format!("poll(timerfd) failed: {err}"));
        }
        let mut expirations: u64 = 0;
        // SAFETY: read into valid u64 buffer.
        let n = unsafe {
            c_read(
                self.0,
                (&mut expirations as *mut u64).cast::<std::ffi::c_void>(),
                std::mem::size_of::<u64>(),
            )
        };
        if n == std::mem::size_of::<u64>() as isize {
            return Ok(());
        }
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(EINTR) {
                return Ok(());
            }
            return Err(format!("timerfd read failed: {err}"));
        }
        Err(format!("timerfd short read: {n}"))
    }
}

impl Drop for TimerFd {
    fn drop(&mut self) {
        // SAFETY: fd owned by this struct.
        unsafe { c_close(self.0) };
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
    if !precheck_ok && let Some((code, msg)) = last_precheck_err {
        eprintln!("{msg}");
        return code;
    }
    install_signals();
    let timer = match TimerFd::new_1s() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("sv daemon: {e}");
            return 2;
        }
    };
    let mut daemon = {
        let mut started = None;
        for attempt in 0..START_RETRY_ATTEMPTS {
            match Daemon::start(FsBackend::new(), paths.clone(), 0) {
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
        if let Err(e) = timer.wait_tick() {
            eprintln!("sv daemon: {e}");
            let _ = daemon.shutdown(started.elapsed().as_secs());
            return 2;
        }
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
        if RELOAD.swap(false, Ordering::SeqCst)
            && let Err(e) = daemon.reload_at(mono)
        {
            eprintln!("sv daemon reload failed: {e}");
        }
        if daemon.phase() == Phase::Managed {
            daemon.sample_power_at(mono);
            // 1 s timerfd ticks keep SIGHUP/SIGTERM/SIGINT responsive and refresh the
            // heartbeat every 1 s (>=4 s margin at the minimum heartbeat_timeout=5 s);
            // control ticks stay on the 5 s calibration cadence.
            if tick_due(last_tick, mono) {
                if let Err(e) = daemon.tick_clock_at(mono, boot, Some(mono)) {
                    eprintln!("sv daemon tick failed: {e}");
                    let _ = daemon.shutdown(mono);
                    return 2;
                }
                last_tick = mono;
            } else if let Err(e) = daemon.heartbeat_at(mono) {
                eprintln!("sv daemon heartbeat failed: {e}");
            }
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
        use std::io::Write;
        let mut out = std::io::stdout();
        let text = format!("{}\n", cli::help_text());
        if let Err(e) = out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
            if e.kind() == std::io::ErrorKind::BrokenPipe {
                std::process::exit(0);
            }
            let mut err = std::io::stderr();
            let _ = err
                .write_all(format!("error: write stdout: {e}\n").as_bytes())
                .and_then(|()| err.flush());
            std::process::exit(3);
        }
        std::process::exit(2);
    }
    let code = match args[0].as_str() {
        "daemon" if args.len() == 1 => run_daemon(Paths::default()),
        "daemon" => {
            use std::io::Write;
            let mut err = std::io::stderr();
            let msg = b"error: daemon takes no arguments\n";
            match err.write_all(msg).and_then(|()| err.flush()) {
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => 2,
                Err(_) => 2,
                Ok(()) => 2,
            }
        }
        _ => cli::run_fs(&args),
    };
    std::process::exit(code);
}
