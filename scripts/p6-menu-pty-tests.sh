#!/usr/bin/env bash
# Offline PTY smoke tests for the rich TTY menu (P6-MENU Phase 1).
# Uses Python3 stdlib pty/select/fcntl in a private mount namespace with fake
# systemctl, temporary /etc/sv, /var/lib/sv and /run paths; only read-only or
# --dry-run commands are sent. Never calls real systemctl, writes EC/sysfs or
# runs dangerous off/on/autostart actions.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 MENU PTY TESTS: FAIL: $*" >&2
  exit 1
}
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace isolation"
command -v python3 >/dev/null 2>&1 || fail "python3 missing"
command -v unshare >/dev/null 2>&1 || fail "unshare missing"
WORK="$(mktemp -d /tmp/p6-menu-pty.XXXXXX)"
chmod 0755 "$WORK"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
SV="$WORK/sv"
if [ ! -x "$ROOT/userspace/target/release/sv" ]; then
  ( cd "$ROOT/userspace" && CARGO_NET_OFFLINE=true cargo build --offline --locked --release )
fi
install -m 0755 "$ROOT/userspace/target/release/sv" "$SV"
cp "$ROOT/systemd/config.toml" "$WORK/config.toml"
FAKE="$WORK/bin"
mkdir -p "$FAKE"
cat > "$FAKE/systemctl" <<'EOS'
#!/bin/sh
if [ -n "${CALL_LOG:-}" ]; then
  echo "systemctl $*" >> "$CALL_LOG"
fi
case "$1" in
  is-enabled) echo enabled; exit 0 ;;
  *) exit 0 ;;
esac
EOS
chmod 0755 "$FAKE/systemctl"
export WORK SV FAKE

cat > "$WORK/driver.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
WORK="$1"; SV="$2"; FAKE="$3"
fail() { echo "DRIVER FAIL: $*" >&2; exit 1; }
mount --make-rprivate /
for d in /etc/sv /var/lib/sv /run/sv /run/sv-sentinel; do
  mkdir -p "$d"
  mount -t tmpfs -o mode=0755 tmpfs "$d"
done
cp "$WORK/config.toml" /etc/sv/config.toml
chmod 0644 /etc/sv/config.toml
export CALL_LOG="$WORK/systemctl.log"
: > "$CALL_LOG"
export PATH="$FAKE:/usr/bin:/bin"
export SV
export WORK
export CALL_LOG

python3 - "$SV" "$WORK" <<'PY'
import errno
import fcntl
import os
import select
import struct
import subprocess
import sys
import termios
import time

SV, WORK = sys.argv[1], sys.argv[2]
BASE_ENV = {
    "PATH": os.environ["PATH"],
    "HOME": "/tmp",
    "CALL_LOG": os.environ["CALL_LOG"],
    "SV_MENU_TEST_TICK_MS": "150",
    "SV_MENU_TEST_IDLE_TICKS": "10000",
}

def read_some(fd, timeout, acc=bytearray()):
    end = time.time() + timeout
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], min(0.1, max(0.0, end - time.time())))
        if not r:
            continue
        try:
            chunk = os.read(fd, 65536)
        except OSError as exc:
            if exc.errno == errno.EIO:
                return bytes(acc), True
            raise
        if not chunk:
            return bytes(acc), True
        acc.extend(chunk)
    return bytes(acc), False

def read_until(fd, needle, timeout=5.0):
    acc = bytearray()
    end = time.time() + timeout
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], min(0.1, max(0.0, end - time.time())))
        if not r:
            continue
        try:
            chunk = os.read(fd, 65536)
        except OSError as exc:
            if exc.errno == errno.EIO:
                break
            raise
        if not chunk:
            break
        acc.extend(chunk)
        if needle in acc:
            return bytes(acc)
    raise AssertionError(f"timeout waiting for {needle!r}; got {bytes(acc)!r}")

def spawn_pty(args, cols=100, rows=30, term="xterm-256color", env_extra=None):
    master, slave = os.openpty()
    winsize = struct.pack("HHHH", rows, cols, 0, 0)
    fcntl.ioctl(slave, termios.TIOCSWINSZ, winsize)
    env = dict(BASE_ENV)
    env["TERM"] = term
    if env_extra:
        env.update(env_extra)
    proc = subprocess.Popen(
        args,
        stdin=slave,
        stdout=slave,
        stderr=slave,
        env=env,
        close_fds=True,
        start_new_session=True,
    )
    os.close(slave)
    return proc, master

def wait_exit(proc, master, timeout=8.0):
    data = bytearray()
    end = time.time() + timeout
    while time.time() < end:
        chunk, eof = read_some(master, 0.1, bytearray())
        data.extend(chunk)
        if proc.poll() is not None:
            chunk, _ = read_some(master, 0.1, bytearray())
            data.extend(chunk)
            break
        if eof:
            break
    if proc.poll() is None:
        proc.kill()
        raise AssertionError(f"process did not exit; output={bytes(data)!r}")
    os.close(master)
    return proc.returncode, bytes(data)

def send(master, text):
    os.write(master, text)

def check_wide_session():
    proc, master = spawn_pty([SV, "menu", "--dry-run"], cols=100)
    data = read_until(master, b"> ")
    assert b"\x1b7" in data, "initial ESC7 missing"
    assert b"sv 2.1.4" in data, "title missing"
    assert b"[1] auto" in data, "tier row missing"
    assert b"[d] details" in data, "details row missing"
    assert data.count(b"\n") >= 13, f"menu body height missing: {data!r}"
    out = bytearray(data)
    # Trigger one unchanged-frame refresh first (writes nothing), then a changed
    # row via a temporary intent fixture inside the private namespace so the
    # partial refresh path emits ESC7/ESC[13F/ESC[2K/ESC8.
    # Host sysfs telemetry may move between frames; collect any refresh bytes
    # (unchanged frames emit none without failing this smoke run).
    first_timeout, _ = read_some(master, 0.35, bytearray())
    out.extend(first_timeout)
    with open("/var/lib/sv/tier", "w", encoding="utf-8") as handle:
        handle.write("performance\n")
    refreshed = read_until(master, b"\x1b8", timeout=4.0)
    out.extend(refreshed)
    assert b"\x1b[13F" in refreshed, f"partial refresh height missing: {refreshed!r}"
    assert b"\x1b[2K" in refreshed, f"changed row clear missing: {refreshed!r}"
    assert b"\r" in refreshed, f"changed row carriage return missing: {refreshed!r}"
    os.unlink("/var/lib/sv/tier")
    steps = [
        (b"d\n", b"[D] back", b"\x1b[14F\x1b[J"),
        (b"t\n", b"tray autostart is not available", b"[1] auto"),
        (b"f\n", b"dry-run: would update firmware", None),
        (b"1\n", b"dry-run: would update tier", None),
        (b"off\n", b"confirmation required", None),
        (b"off confirm\n", b"dry-run: plan:", b"would run systemctl stop sv.service"),
        (b"on\n", b"confirmation required", None),
        (b"on confirm\n", b"dry-run: plan:", b"would run systemctl reset-failed sv.service"),
        (b"autostart on\n", b"confirmation required", None),
        (b"autostart on confirm\n", b"dry-run: plan:", b"would run systemctl enable sv.service"),
        (b"autostart off confirm\n", b"dry-run: plan:", b"would run systemctl disable sv.service"),
        (b"off nope\n", b"unknown or invalid input", None),
        (b"d\n", b"[D] back", b"\x1b[14F\x1b[J"),
        (b"d\n", b"[1] auto", b"\x1b[18F\x1b[J"),
    ]
    for cmd, needle, extra in steps:
        send(master, cmd)
        resp = read_until(master, b"> ")
        out.extend(resp)
        assert needle in resp, f"missing {needle!r} for {cmd!r}: {resp!r}"
        if extra is not None:
            assert extra in resp, f"missing {extra!r} for {cmd!r}: {resp!r}"
    send(master, b"q\n")
    rc, tail = wait_exit(proc, master)
    out.extend(tail)
    assert rc == 0, f"wide session rc={rc} out={bytes(out)!r}"
    assert b"\x1b7" in out, "ESC7 missing in full session"
    assert b"\x1b8" in out, "ESC8 missing in full session"
    assert b"\x1b[2K" in out or b"\x1b[14F\x1b[J" in out, "redraw evidence missing"
    print("PASS pty wide session: ESC7/ESC8/clear/keys/confirmations/dry-run/quit")

def check_idle_timeout_exit():
    proc, master = spawn_pty(
        [SV, "menu", "--dry-run"],
        cols=100,
        env_extra={"SV_MENU_TEST_IDLE_TICKS": "2"},
    )
    read_until(master, b"> ")
    rc, data = wait_exit(proc, master, timeout=8.0)
    assert rc == 0, f"idle exit rc={rc} out={data!r}"
    assert b"idle for 5 minutes, auto-exit" in data, f"idle note missing: {data!r}"
    print("PASS pty refresh timeout + 2-tick idle auto-exit (test env; production 5s/60)")

def check_eof_exit():
    proc, master = spawn_pty([SV, "menu", "--dry-run"], cols=100)
    read_until(master, b"> ")
    send(master, b"\x04")
    rc, data = wait_exit(proc, master)
    assert rc == 0, f"EOF rc={rc} out={data!r}"
    assert data.endswith(b"\n"), f"EOF trailing newline missing: {data!r}"
    print("PASS pty EOF exit 0 with trailing newline")

def check_narrow():
    proc, master = spawn_pty([SV, "menu", "--dry-run"], cols=50)
    rc, data = wait_exit(proc, master, timeout=5.0)
    assert rc == 0, f"narrow rc={rc} out={data!r}"
    assert b"too narrow: 64 columns needed (now 50)" in data, f"too narrow missing: {data!r}"
    assert b"read-only overview" in data, f"fallback missing: {data!r}"
    assert b"control=sv" in data, f"overview content missing: {data!r}"
    assert b"\x1b" not in data, f"narrow fallback emitted escapes: {data!r}"
    print("PASS pty narrow terminal fallback (no ANSI)")

def check_dumb():
    proc, master = spawn_pty([SV, "menu", "--dry-run"], cols=100, term="dumb")
    data = read_until(master, b"sv> ", timeout=5.0)
    assert b"\x1b" not in data, f"TERM=dumb emitted escapes: {data!r}"
    assert b"sv menu - line mode" in data, f"linear menu missing: {data!r}"
    send(master, b"q\n")
    rc, tail = wait_exit(proc, master)
    assert rc == 0, f"dumb rc={rc} out={tail!r}"
    assert b"\x1b" not in data + tail, f"TERM=dumb full output escapes: {data + tail!r}"
    print("PASS pty TERM=dumb linear fallback (no ANSI)")

def check_pipe():
    env = dict(BASE_ENV)
    env["TERM"] = "xterm-256color"
    proc = subprocess.run(
        [SV, "menu", "--dry-run"],
        input=b"status\nq\n",
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
        timeout=8,
    )
    assert proc.returncode == 0, proc
    assert b"\x1b" not in proc.stdout, proc.stdout
    assert b"sv> " in proc.stdout, proc.stdout
    assert b"sv menu - line mode" in proc.stdout, proc.stdout
    proc = subprocess.run(
        [SV],
        input=b"",
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
        timeout=8,
    )
    assert proc.returncode == 2, proc
    assert b"\x1b" not in proc.stdout + proc.stderr
    print("PASS pipe sv menu linear no ANSI; bare sv non-TTY help exit 2")

def check_no_side_effects():
    log = open(os.environ["CALL_LOG"], "r", encoding="utf-8").read()
    assert log == "", f"systemctl was called: {log!r}"
    expected = open(os.path.join(WORK, "config.toml"), "rb").read()
    actual = open("/etc/sv/config.toml", "rb").read()
    assert actual == expected, "config changed during read-only/dry-run PTY tests"
    for d in ["/var/lib/sv", "/run/sv-sentinel"]:
        entries = os.listdir(d)
        assert entries == [], f"{d} not empty: {entries}"
    print("PASS isolated config unchanged, /var/lib/sv and /run/sv-sentinel empty, zero systemctl calls")

check_pipe()
check_wide_session()
check_idle_timeout_exit()
check_eof_exit()
check_narrow()
check_dumb()
check_no_side_effects()
print("PYTHON PTY SMOKE: OK")
PY
echo "DRIVER: PTY smoke scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
unshare -m bash "$WORK/driver.sh" "$WORK" "$SV" "$FAKE"
echo "P6 MENU PTY TESTS: OK"
