use std::io::Read;
use std::os::unix::io::{FromRawFd, OwnedFd};
use std::process::{Command, Stdio};

type Cmd = Command;

fn sv() -> Cmd {
    Cmd::new(env!("CARGO_BIN_EXE_sv"))
}

unsafe extern "C" {
    fn pipe(fds: *mut std::os::raw::c_int) -> std::os::raw::c_int;
    fn close(fd: std::os::raw::c_int) -> std::os::raw::c_int;
}

fn broken_pipe_stdio() -> Stdio {
    let mut fds = [0 as std::os::raw::c_int; 2];
    let rc = unsafe { pipe(fds.as_mut_ptr()) };
    assert_eq!(rc, 0, "pipe() failed");
    let rc = unsafe { close(fds[0]) };
    assert_eq!(rc, 0, "close(read) failed");
    let write_end = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    Stdio::from(std::fs::File::from(write_end))
}

#[test]
fn cli_stdout_broken_pipe_exits_cleanly() {
    let mut child = sv()
        .arg("help")
        .stdout(broken_pipe_stdio())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sv help");
    let mut err = String::new();
    if let Some(mut s) = child.stderr.take() {
        s.read_to_string(&mut err).unwrap();
    }
    let status = child.wait().expect("wait");
    assert_eq!(status.code(), Some(0), "stderr={err}");
    assert!(!err.contains("panicked"), "stderr={err}");
    assert!(!err.contains("Broken pipe"), "stderr={err}");
}

#[test]
fn cli_stderr_broken_pipe_preserves_failure_exit_code() {
    let mut child = sv()
        .arg("notacommand")
        .stdout(Stdio::piped())
        .stderr(broken_pipe_stdio())
        .spawn()
        .expect("spawn sv notacommand");
    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        s.read_to_string(&mut out).unwrap();
    }
    let status = child.wait().expect("wait");
    assert_eq!(status.code(), Some(2), "stdout={out}");
    assert!(!out.contains("panicked"), "stdout={out}");
}

#[test]
fn daemon_extra_stderr_broken_pipe_exits_cleanly() {
    let mut child = sv()
        .args(["daemon", "extra"])
        .stdout(Stdio::piped())
        .stderr(broken_pipe_stdio())
        .spawn()
        .expect("spawn sv daemon extra");
    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        s.read_to_string(&mut out).unwrap();
    }
    let status = child.wait().expect("wait");
    assert_eq!(status.code(), Some(2), "stdout={out}");
    assert!(!out.contains("panicked"), "stdout={out}");
}
