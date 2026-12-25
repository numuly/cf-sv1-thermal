#!/usr/bin/env python3
"""P6-ONSITE step 6F bounded, self-cleaning load sampler (copied from step6e-cont2-load.py; stoplines unchanged). 6F observes vendor_perf on/off and VR/fan/PL timeline around vendor leave (VR guard/fix verification); no stopline/threshold relaxation.

6F: copied from 6E-cont2; keeps vendor_perf in {off,on} baseline acceptance and all absolute stoplines/cleanup fail-closed checks unchanged.
All absolute stoplines/cleanup/PGID/external/service/temp fail-closed/max(state,raw) are unchanged;
per-second samples additionally record flat diag fields (power_w/fan_gate/fan_target_c/
fan_gate_kick_pct/fan_duty_pct/fan_integral_centi/fan_gate_initialized, pwm1/pwm1_enable,
skin/vr/die, tier/effective_tier, pl1/pl2, vendor_perf, no_turbo, RAPL energy/max) and
support --stage label:cores:duration and an alternate expected unit/daemon binary.

6C baseline rules retained (per user 2026-12-25 instruction):
- REMOVED script-level conservative/near_pause/strict/rise10 temperature stoplines.
- Only user-specified absolute safety lines remain: skin>=42.5 / VR>=51.5 / die>=89.0 C
  plus hardware critical 43/52/90, plus error/trip/watchdog/invalid_temp/last_reason,
  phase/ownership/heartbeat, service PID/NRestarts/state, temp-missing fail-closed,
  external high CPU/llama/bench/strings/8080/18080 anomaly checks, config/AC/dmesg/journal.
- service observation no longer depends on systemctl: daemon PID via /proc cmdline+cgroup+stat
  crossed with state.json; if systemctl is unavailable its fields are recorded as unknown
  (never misjudged), PID change detection is always via /proc.
- external high CPU is instantaneous /proc delta (not ps average), excludes own PID/PGID/children
  and /usr/bin/sv daemon; threshold >=50% single non-allowlisted process; port check via /proc/net/tcp*.
- temperature conservative combination max(state, raw/coremax); fail-closed if either required source missing.
- raw records status telemetry, EPP/no_turbo, hwmon pwm/pl/cap/vendor/curve/ownership/heartbeat/errors,
  state, doctor, service PID/NRestarts, AC/on_battery, external, journal/dmesg error counts, config sha/size/mode.
- bounded duration <=1800s (soak requires explicit --soak; default cap <=300s), cores <=8; 1s sampling;
  accurate wall+monotonic elapsed; flush every line; own PGID cleanup verified via /proc with SIGKILL fallback + atexit.
- No system writes (no sysfs/EC/config/service/module), no network, no package installs.
"""
import argparse
import atexit
import glob
import hashlib
import json
import os
import re
import signal
import stat
import subprocess
import sys
import time
from datetime import datetime, timezone

HWMON_GLOB = "/sys/devices/panasonic_ec/hwmon/hwmon*"
RAPL_ENERGY_PATH = "/sys/class/powercap/intel-rapl:0/energy_uj"
RAPL_MAX_PATH = "/sys/class/powercap/intel-rapl:0/max_energy_range_uj"
DAEMON_BIN = {"path": "/usr/bin/sv"}
DIAG_STATE_KEYS = (
    "power_w", "fan_gate", "fan_target_c", "fan_gate_kick_pct",
    "fan_duty_pct", "fan_integral_centi", "fan_gate_initialized",
    "tier", "effective_tier", "pl1_w", "pl2_w", "no_turbo",
    "skin_c", "vr_c", "die_c",
)
CORETEMP_GLOB = "/sys/devices/platform/coretemp.0/hwmon/hwmon*/temp*_input"
STATE_PATH = "/run/sv/state.json"
CONFIG_PATH = "/etc/sv/config.toml"
EXPECTED_CONFIG_SHA = "8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126"
EXPECTED_CONFIG_SIZE = 150
EXPECTED_CONFIG_MODE = 0o644
EXPECTED_PID = 870
ENABLED_SYMLINK = "/etc/systemd/system/multi-user.target.wants/sv.service"
# 6C stoplines (C): ONLY user-specified absolute line + hardware critical. No rise10/conservative/near-pause.
ABSOLUTE = {"skin": 42.5, "vr": 51.5, "die": 89.0}
HWCRIT = {"skin": 43.0, "vr": 52.0, "die": 90.0}
ALLOWED_LAST_REASON = {"none", "resume"}
ALLOWED_EFFECTIVE_TIERS = {"balanced", "performance"}
ALLOWED_VENDOR_PERF = {"off", "on"}
ERROR_KEYS = ("acpi_errors", "invalid_temp", "watchdog_timeouts", "thermal_trips")
OWN_PIDS = set()
OWN_PGIDS = set()
OWN_WORKERS = []
STOP_FLAG = {"reason": None}


def utcnow():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%fZ")


def read_text(path, default=None):
    try:
        with open(path, "r") as f:
            return f.read().strip()
    except Exception:
        return default


def read_num(path):
    v = read_text(path)
    if v is None:
        return None
    try:
        return float(v)
    except Exception:
        return None


def discover_hwmon():
    ds = sorted(glob.glob(HWMON_GLOB))
    return ds[-1] if ds else None


def config_info():
    try:
        st = os.stat(CONFIG_PATH)
        with open(CONFIG_PATH, "rb") as f:
            sha = hashlib.sha256(f.read()).hexdigest()
        return {"sha": sha, "size": st.st_size,
                "mode": oct(stat.S_IMODE(st.st_mode)),
                "uid": st.st_uid, "gid": st.st_gid}
    except Exception as e:
        return {"error": str(e)}


def proc_stat(pid):
    try:
        with open(f"/proc/{pid}/stat", "r") as f:
            data = f.read()
        rest = data[data.rfind(")") + 2:].split()
        return {"pid": int(data.split()[0]), "pgrp": int(rest[2]),
                "utime": int(rest[11]), "stime": int(rest[12])}
    except Exception:
        return None


def proc_cmdline(pid):
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            parts = [p.decode(errors="replace") for p in f.read().split(b"\x00") if p]
        return parts
    except Exception:
        return []


def proc_cgroup(pid):
    try:
        with open(f"/proc/{pid}/cgroup", "r") as f:
            return f.read().strip()
    except Exception:
        return None


def proc_ppid(pid):
    try:
        with open(f"/proc/{pid}/stat", "r") as f:
            data = f.read()
        rest = data[data.rfind(")") + 2:].split()
        return int(rest[1])
    except Exception:
        return None


def is_daemon_cmd(cmd):
    return (len(cmd) == 2 and cmd[1] == "daemon"
            and cmd[0] in ("/usr/bin/sv", DAEMON_BIN["path"]))


def daemon_details():
    out = {}
    for ent in os.listdir("/proc"):
        if not ent.isdigit():
            continue
        pid = int(ent)
        cmd = proc_cmdline(pid)
        if is_daemon_cmd(cmd):
            st = proc_stat(pid)
            out[pid] = {"cmdline": cmd, "cgroup": proc_cgroup(pid),
                        "pgrp": st["pgrp"] if st else None,
                        "state": read_text(f"/proc/{pid}/stat", "")}
    return out


def service_observe(expected_pid, expected_unit="sv"):
    """Systemctl-independent service observation; systemctl fields recorded unknown if unavailable."""
    det = daemon_details()
    pids = sorted(det.keys())
    rec = {
        "daemon_pids": pids,
        "daemon_details": {str(k): {"cmdline": v["cmdline"], "cgroup": v["cgroup"], "pgrp": v["pgrp"]} for k, v in det.items()},
        "expected_pid": expected_pid,
        "expected_unit": expected_unit,
        "daemon_bin": DAEMON_BIN["path"],
        "enabled_symlink": (os.path.exists(ENABLED_SYMLINK) if expected_unit == "sv" else None),
        "systemctl_available": False,
        "ActiveState": "unknown", "SubState": "unknown", "UnitFileState": "unknown",
        "MainPID": "unknown", "Result": "unknown", "NRestarts": "unknown",
        "systemctl_error": None,
    }
    try:
        r = subprocess.run(
            ["systemctl", "show", expected_unit, "-p", "ActiveState", "-p", "SubState",
             "-p", "UnitFileState", "-p", "MainPID", "-p", "Result", "-p", "NRestarts",
             "--no-pager"],
            capture_output=True, text=True, timeout=3)
        if r.returncode == 0 and "=" in (r.stdout or ""):
            d = {}
            for line in r.stdout.splitlines():
                if "=" in line:
                    k, v = line.split("=", 1)
                    d[k.strip()] = v.strip()
            rec["systemctl_available"] = True
            for k in ("ActiveState", "SubState", "UnitFileState", "MainPID", "Result", "NRestarts"):
                rec[k] = d.get(k, "unknown")
        else:
            rec["systemctl_error"] = f"rc={r.returncode} err={(r.stderr or '').strip()[:160]}"
    except Exception as e:
        rec["systemctl_error"] = str(e)[:160]
    # per-daemon cgroup check
    unit_cgroup = f"{expected_unit}.service"
    rec["cgroup_ok"] = all(unit_cgroup in (v["cgroup"] or "") for v in det.values()) if det else False
    return rec


def doctor_state():
    try:
        r = subprocess.run(["sv", "doctor", "--json"], capture_output=True, text=True, timeout=5)
        j = json.loads(r.stdout)
        d = j.get("data", {})
        checks = d.get("checks", {})
        passed = sum(1 for v in checks.values() if v is True)
        return {"ok": j.get("ok"), "healthy": d.get("healthy"),
                "passed": passed, "total": len(checks),
                "hints": d.get("hints", {}), "rc": r.returncode}
    except Exception as e:
        return {"error": str(e)}


def status_json():
    try:
        r = subprocess.run(["sv", "status", "--json"], capture_output=True, text=True, timeout=5)
        if r.returncode != 0:
            return None, f"rc={r.returncode} stderr={(r.stderr or '').strip()[:160]}"
        j = json.loads(r.stdout)
        d = j.get("data", {})
        return d, None
    except Exception as e:
        return None, str(e)


def epp_read():
    vals = []
    for c in range(8):
        vals.append(read_text(f"/sys/devices/system/cpu/cpu{c}/cpufreq/energy_performance_preference"))
    return vals


def hwmon_read(hwm):
    keys = ["pwm1", "pwm1_enable", "fan1_input", "panasonic_pl1_w", "panasonic_pl2_w",
            "power1_cap", "panasonic_vendor_perf", "panasonic_curve",
            "panasonic_ownership", "panasonic_heartbeat", "panasonic_errors",
            "temp1_input", "temp2_input", "temp3_input", "temp4_input", "temp5_input"]
    d = {}
    if not hwm:
        return d
    for k in keys:
        v = read_text(os.path.join(hwm, k))
        if v is not None:
            d[k] = v
    return d


def parse_kv_lines(raw):
    e = {}
    if not raw:
        return e
    for part in raw.splitlines():
        if "=" in part:
            k, v = part.split("=", 1)
            e[k.strip()] = v.strip()
    return e


def coretemps_c():
    vals = []
    for f in sorted(glob.glob(CORETEMP_GLOB)):
        v = read_num(f)
        if v is not None:
            vals.append(v / 1000.0)
    return vals


def hw_temp_c(hwm, n):
    v = read_num(os.path.join(hwm, f"temp{n}_input")) if hwm else None
    return v / 1000.0 if v is not None else None


_prev_cpu = {}
_last_cpu_t = [None]


def external_check(rows_meta, dt):
    """Instantaneous CPU delta from /proc/<pid>/stat; excludes own PID/PGID/children + sv daemon + kernel threads."""
    hz = os.sysconf("SC_CLK_TCK")
    now = time.monotonic()
    dt_real = (now - _last_cpu_t[0]) if _last_cpu_t[0] is not None else dt
    _last_cpu_t[0] = now
    cur = {}
    meta = {}
    own_children = set()
    mypid = os.getpid()
    for ent in os.listdir("/proc"):
        if not ent.isdigit():
            continue
        pid = int(ent)
        if pid in OWN_PIDS or pid == mypid:
            continue
        if proc_ppid(pid) == mypid:
            own_children.add(pid)
            continue
        cmd = proc_cmdline(pid)
        if not cmd:
            continue  # kernel thread
        if is_daemon_cmd(cmd):
            continue
        st = proc_stat(pid)
        if st is None:
            continue
        if st["pgrp"] in OWN_PGIDS:
            continue
        cur[pid] = st["utime"] + st["stime"]
        meta[pid] = cmd
    cpu = []
    if dt_real > 0:
        for pid, ticks in cur.items():
            prev = _prev_cpu.get(pid)
            if prev is not None:
                pct = (ticks - prev) / hz / dt_real * 100.0
                if pct > 0:
                    cpu.append({"pid": pid, "pct": round(pct, 1),
                                "comm": os.path.basename(meta[pid][0]) if meta[pid] else "",
                                "args": " ".join(meta[pid])[:160]})
    _prev_cpu.clear()
    _prev_cpu.update(cur)
    cpu.sort(key=lambda x: -x["pct"])
    findings = []
    high = [c for c in cpu if c["pct"] >= 50.0]
    if high:
        findings.append("high_cpu:" + ",".join(f"{c['pid']}:{c['comm']}:{c['pct']}%" for c in high[:5]))
    for pid, cmd in meta.items():
        hay = " ".join(cmd)
        if EXTERNAL_NAME_RE.search(hay):
            findings.append(f"name:{pid}:{os.path.basename(cmd[0])}:{hay[:80]}")
    ports = listen_ports()
    for p in ("8080", "18080"):
        if p in ports:
            findings.append(f"listen_{p}")
    starbank = [c for c in cpu if "starbank-kids" in c["args"]]
    return findings, cpu[:8], starbank, ports


EXTERNAL_NAME_RE = re.compile(
    r"(^|[/\s])(llama[^\s]*|llama-server|llama-bench|llama-cli|bench|benchmark|strings|stress-ng|stress|yes)(\s|$)",
    re.IGNORECASE)


def listen_ports():
    ports = set()
    for path in ("/proc/net/tcp", "/proc/net/tcp6"):
        try:
            with open(path, "r") as f:
                lines = f.read().splitlines()[1:]
        except Exception:
            continue
        for line in lines:
            parts = line.split()
            if len(parts) < 4:
                continue
            if parts[3] != "0A":  # LISTEN
                continue
            try:
                port = int(parts[1].split(":")[1], 16)
            except Exception:
                continue
            if port in (8080, 18080):
                ports.add(str(port))
    return sorted(ports)


DMESG_ERR_RE = re.compile(r"Oops|WARNING:|BUG:|ACPI Error|ACPI BIOS Error|thermal.*trip|EBUSY", re.IGNORECASE)


def dmesg_err_count():
    try:
        out = subprocess.run(["dmesg"], capture_output=True, text=True, timeout=3).stdout
        return sum(1 for l in out.splitlines() if DMESG_ERR_RE.search(l))
    except Exception:
        return None


def journal_since(start_iso):
    try:
        out = subprocess.run(
            ["journalctl", "-b", "--since", start_iso, "-p", "warning", "--no-pager", "-q"],
            capture_output=True, text=True, timeout=4).stdout
        return [l for l in out.splitlines() if l.strip() and not l.strip().startswith("--")]
    except Exception as e:
        return [f"journal_error:{e}"]


def sample_once(idx, hwm, phase, baseline, start_iso, dmesg_base_count, prev_t, expected_pid, expected_unit="sv"):
    now = utcnow()
    mono = time.monotonic()
    wall_now = time.time()
    state = {}
    state_mtime = None
    state_err = None
    try:
        state_mtime = os.stat(STATE_PATH).st_mtime
        with open(STATE_PATH) as f:
            state = json.load(f)
    except Exception as e:
        state = {"error": str(e)}
        state_err = str(e)
    hw = hwmon_read(hwm)
    hwerr = parse_kv_lines(hw.get("panasonic_errors"))
    t1, t2, t3, t4, t5 = [hw_temp_c(hwm, i) for i in range(1, 6)]
    core = coretemps_c()
    # raw sources: skin = max(temp2, temp3); vr = temp4; die = max(coretemp)
    skin_raw = max([x for x in (t2, t3) if x is not None], default=None)
    vr_raw = t4
    die_raw = max(core) if core else None
    skin_state = state.get("skin_c") if isinstance(state, dict) else None
    vr_state = state.get("vr_c") if isinstance(state, dict) else None
    die_state = state.get("die_c") if isinstance(state, dict) else None
    stdata, status_err = status_json()
    tel = (stdata or {}).get("telemetry", {}) if isinstance(stdata, dict) else {}
    # conservative max(state, raw/coremax); telemetry also included if present (never lowers)
    def mx(vals):
        vals = [float(x) for x in vals if isinstance(x, (int, float))]
        return max(vals) if vals else None
    skin = mx([skin_state, skin_raw, tel.get("skin_c")])
    vr = mx([vr_state, vr_raw, tel.get("vr_c")])
    die = mx([die_state, die_raw, tel.get("die_c")])
    svc = service_observe(expected_pid, expected_unit)
    doc = doctor_state()
    cfg = config_info()
    ac = read_num("/sys/class/power_supply/AC/online")
    bat_status = read_text("/sys/class/power_supply/BAT1/status")
    bat_cap = read_text("/sys/class/power_supply/BAT1/capacity")
    bat_energy_now = read_text("/sys/class/power_supply/BAT1/energy_now")
    bat_energy_full = read_text("/sys/class/power_supply/BAT1/energy_full")
    no_turbo_sys = read_text("/sys/devices/system/cpu/intel_pstate/no_turbo")
    epp = epp_read()
    dt = (mono - prev_t) if prev_t is not None else 1.0
    dcount = dmesg_err_count()
    jlines = journal_since(start_iso)
    findings, top_ext, starbank, ports = external_check([], dt)
    own_alive = sorted(p for p in OWN_PIDS if os.path.exists(f"/proc/{p}"))
    st_state = state if isinstance(state, dict) else {}
    status_state = ((stdata or {}).get("state") or {}) if isinstance(stdata, dict) else {}
    rapl_now = read_text(RAPL_ENERGY_PATH)
    rapl_max_now = read_text(RAPL_MAX_PATH)
    diag = {
        "power_w": st_state.get("power_w"),
        "fan_gate": st_state.get("fan_gate"),
        "fan_target_c": st_state.get("fan_target_c"),
        "fan_gate_kick_pct": st_state.get("fan_gate_kick_pct"),
        "fan_duty_pct": st_state.get("fan_duty_pct"),
        "fan_integral_centi": st_state.get("fan_integral_centi"),
        "fan_gate_initialized": st_state.get("fan_gate_initialized"),
        "pwm1": hw.get("pwm1"),
        "pwm1_enable": hw.get("pwm1_enable"),
        "skin_c": st_state.get("skin_c"),
        "vr_c": st_state.get("vr_c"),
        "die_c": st_state.get("die_c"),
        "tier": st_state.get("tier"),
        "effective_tier": st_state.get("effective_tier"),
        "pl1_w": st_state.get("pl1_w"),
        "pl2_w": st_state.get("pl2_w"),
        "vendor_perf": hw.get("panasonic_vendor_perf"),
        "no_turbo": st_state.get("no_turbo"),
        "rapl_energy_uj": rapl_now,
        "max_energy_range_uj": rapl_max_now,
        "state_has_diag_keys": {k: (k in st_state) for k in DIAG_STATE_KEYS},
        "status_state_has_diag_keys": {k: (k in status_state) for k in DIAG_STATE_KEYS},
    }
    rec = {
        "idx": idx, "phase": phase, "utc": now, "mono": round(mono, 3),
        "elapsed": round(mono - baseline["start_mono"], 3),
        "wall_elapsed": round(wall_now - baseline.get("wall_start", wall_now), 3),
        "state_ts": state.get("timestamp") if isinstance(state, dict) else None,
        "state_mtime": round(state_mtime, 3) if state_mtime is not None else None,
        "state_error": state_err,
        "own_pids": sorted(OWN_PIDS), "own_pgids": sorted(OWN_PGIDS), "own_alive": own_alive,
        "state": state, "hwmon": hw, "hwmon_errors": hwerr,
        "temps_c_hwmon_mc": [t1, t2, t3, t4, t5],
        "skin_state": skin_state, "vr_state": vr_state, "die_state": die_state,
        "skin_raw": skin_raw, "vr_raw": vr_raw, "die_raw": die_raw,
        "skin": skin, "vr": vr, "die": die,
        "coretemps_c": core,
        "status": {"error": status_err,
                   "telemetry": {k: tel.get(k) for k in (
                       "observed_pl1_w", "observed_pl2_w", "observed_pl_uw",
                       "observed_vendor_perf", "observed_curve", "no_turbo",
                       "ownership", "heartbeat", "on_battery", "battery_present",
                       "skin_c", "vr_c", "die_c", "errors", "ppd_maybe",
                       "rapl_energy_uj", "rapl_max_uj")}},
        "service": svc, "doctor": doc, "config": cfg,
        "config_sha": cfg.get("sha"),
        "ac_online": ac, "bat_status": bat_status, "bat_capacity": bat_cap,
        "bat_energy_now": bat_energy_now, "bat_energy_full": bat_energy_full,
        "on_battery_state": state.get("on_battery") if isinstance(state, dict) else None,
        "no_turbo_sysfs": no_turbo_sys, "epp": epp,
        "dmesg_err_count": dcount, "dmesg_err_base": dmesg_base_count,
        "new_dmesg_errs": (dcount - dmesg_base_count) if (dcount is not None and dmesg_base_count is not None) else None,
        "journal_warn_lines": jlines,
        "external_findings": findings,
        "external_top_cpu": top_ext,
        "starbank_cpu": starbank,
        "listen_ports": ports,
        "diag": diag,
    }
    return rec, mono


def evaluate_stop(rec, expected_pid, expected_config_sha):
    reasons = []
    skin, vr, die = rec.get("skin"), rec.get("vr"), rec.get("die")
    st_s, st_v, st_d = rec.get("skin_state"), rec.get("vr_state"), rec.get("die_state")
    raw_s, raw_v, raw_d = rec.get("skin_raw"), rec.get("vr_raw"), rec.get("die_raw")
    if None in (skin, vr, die):
        reasons.append(f"temp_missing:skin={skin}/vr={vr}/die={die}(fail-closed)")
    if None in (st_s, st_v, st_d) or None in (raw_s, raw_v, raw_d):
        reasons.append(f"temp_source_missing:state=({st_s},{st_v},{st_d})/raw=({raw_s},{raw_v},{raw_d})(fail-closed)")
    if None not in (skin, vr, die):
        if skin >= ABSOLUTE["skin"] or vr >= ABSOLUTE["vr"] or die >= ABSOLUTE["die"]:
            reasons.append(f"temp_absolute:skin={skin}/vr={vr}/die={die}(th {ABSOLUTE})")
        if skin >= HWCRIT["skin"] or vr >= HWCRIT["vr"] or die >= HWCRIT["die"]:
            reasons.append(f"temp_hwcrit:skin={skin}/vr={vr}/die={die}(th {HWCRIT})")
    if rec.get("state_error"):
        reasons.append(f"state_read_error:{rec.get('state_error')}")
    st = rec.get("state", {})
    err = st.get("errors", {}) if isinstance(st, dict) else None
    if not isinstance(err, dict):
        reasons.append(f"state_errors_missing:{err}")
    else:
        for k in ERROR_KEYS:
            if k not in err:
                reasons.append(f"state_errors_missing.{k}")
                continue
            try:
                if int(err.get(k)) != 0:
                    reasons.append(f"state_errors.{k}={err.get(k)}")
            except Exception:
                reasons.append(f"state_errors_unreadable.{k}={err.get(k)}")
        if err.get("die_source") != "ok":
            reasons.append(f"state.die_source={err.get('die_source')}")
        if err.get("last_reason") not in ALLOWED_LAST_REASON:
            reasons.append(f"state.last_reason={err.get('last_reason')}")
    herr = rec.get("hwmon_errors", {})
    if not isinstance(herr, dict) or not herr:
        reasons.append("hwmon_errors_missing")
    else:
        for k in ERROR_KEYS:
            if k not in herr:
                reasons.append(f"hwmon_errors_missing.{k}")
                continue
            if str(herr.get(k)) != "0":
                reasons.append(f"hwmon_errors.{k}={herr.get(k)}")
        if herr.get("die_source") != "ok":
            reasons.append(f"hwmon.die_source={herr.get('die_source')}")
        if herr.get("last_reason") not in ALLOWED_LAST_REASON:
            reasons.append(f"hwmon.last_reason={herr.get('last_reason')}")
    if st.get("phase") != "managed":
        reasons.append(f"state.phase={st.get('phase')}")
    if st.get("ownership") != "managed":
        reasons.append(f"state.ownership={st.get('ownership')}")
    if st.get("heartbeat_ok") is not True:
        reasons.append(f"state.heartbeat_ok={st.get('heartbeat_ok')}")
    hw = rec.get("hwmon", {})
    if hw.get("panasonic_ownership") != "managed":
        reasons.append(f"hwmon.ownership={hw.get('panasonic_ownership')}")
    if hw.get("panasonic_heartbeat") != "1":
        reasons.append(f"hwmon.heartbeat={hw.get('panasonic_heartbeat')}")
    if hw.get("panasonic_vendor_perf") not in ALLOWED_VENDOR_PERF:
        reasons.append(f"hwmon.vendor_perf={hw.get('panasonic_vendor_perf')} (allowed {sorted(ALLOWED_VENDOR_PERF)})")
    if hw.get("pwm1_enable") not in ("1", "2"):
        reasons.append(f"hwmon.pwm1_enable={hw.get('pwm1_enable')}")
    try:
        pwm = int(hw.get("pwm1", ""))
        if not (0 <= pwm <= 100):
            reasons.append(f"hwmon.pwm1={pwm}")
    except Exception:
        reasons.append(f"hwmon.pwm1_parse={hw.get('pwm1')}")
    if st.get("no_turbo") != 0:
        reasons.append(f"state.no_turbo={st.get('no_turbo')}")
    if rec.get("no_turbo_sysfs") != "0":
        reasons.append(f"sysfs.no_turbo={rec.get('no_turbo_sysfs')}")
    if st.get("effective_tier") not in ALLOWED_EFFECTIVE_TIERS:
        reasons.append(f"state.effective_tier={st.get('effective_tier')} (allowed {sorted(ALLOWED_EFFECTIVE_TIERS)})")
    svc = rec.get("service", {})
    pids = svc.get("daemon_pids")
    if pids != [expected_pid]:
        reasons.append(f"daemon_pids={pids} expected=[{expected_pid}]")
    if not svc.get("cgroup_ok"):
        reasons.append(f"service.cgroup_ok=false details={svc.get('daemon_details')}")
    expected_unit = svc.get("expected_unit", "sv")
    if expected_unit == "sv" and svc.get("enabled_symlink") is not True:
        reasons.append("service.enabled_symlink_missing")
    if svc.get("systemctl_available"):
        if svc.get("ActiveState") != "active" or svc.get("SubState") != "running":
            reasons.append(f"service={svc.get('ActiveState')}/{svc.get('SubState')}")
        if expected_unit == "sv" and svc.get("UnitFileState") != "enabled":
            reasons.append(f"service.UnitFileState={svc.get('UnitFileState')}")
        if svc.get("MainPID") != str(expected_pid):
            reasons.append(f"service.MainPID={svc.get('MainPID')} expected={expected_pid}")
        if svc.get("NRestarts") != "0":
            reasons.append(f"service.NRestarts={svc.get('NRestarts')}")
        if svc.get("Result") != "success":
            reasons.append(f"service.Result={svc.get('Result')}")
        for k in ("ActiveState", "SubState", "UnitFileState", "MainPID", "Result", "NRestarts"):
            if svc.get(k) == "unknown":
                reasons.append(f"service.{k}=unknown(systemctl available)")
    # if systemctl unavailable: fields recorded unknown, not misjudged; /proc PID/cgroup + symlink still enforced above
    cfg = rec.get("config", {})
    if cfg.get("sha") != expected_config_sha:
        reasons.append(f"config_sha={cfg.get('sha')} expected={expected_config_sha}")
    if cfg.get("size") != EXPECTED_CONFIG_SIZE:
        reasons.append(f"config_size={cfg.get('size')} expected={EXPECTED_CONFIG_SIZE}")
    if cfg.get("mode") != oct(EXPECTED_CONFIG_MODE):
        reasons.append(f"config_mode={cfg.get('mode')} expected={oct(EXPECTED_CONFIG_MODE)}")
    if rec.get("ac_online") != 1.0:
        reasons.append(f"ac_online={rec.get('ac_online')}")
    if st.get("on_battery") not in (None, False):
        reasons.append(f"state.on_battery={st.get('on_battery')}")
    if rec.get("bat_status") == "Discharging":
        reasons.append("bat_status=Discharging")
    doc = rec.get("doctor", {})
    if doc.get("healthy") is not True or doc.get("passed") != doc.get("total"):
        reasons.append(f"doctor={doc}")
    status_err = (rec.get("status") or {}).get("error")
    if status_err:
        reasons.append(f"status_error:{status_err}")
    nd = rec.get("new_dmesg_errs")
    if nd is not None and nd > 0:
        reasons.append(f"new_dmesg_errs={nd}")
    jl = rec.get("journal_warn_lines") or []
    if jl:
        reasons.append(f"journal_warn_lines={jl[:2]}")
    ext = rec.get("external_findings") or []
    if ext:
        reasons.append("external_load:" + ";".join(ext[:5]))
    return reasons


def spawn_load(cores):
    workers = []
    try:
        for c in cores:
            p = subprocess.Popen(
                ["taskset", "-c", str(c), sys.executable, "-c", "while True:\n    pass"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                start_new_session=True)
            workers.append(p)
            OWN_WORKERS.append(p)
            OWN_PIDS.add(p.pid)
            OWN_PGIDS.add(p.pid)
            # quick verify child exists in own pgrp
            st = proc_stat(p.pid)
            if st is None or st.get("pgrp") != p.pid:
                raise RuntimeError(f"spawn_verify_failed pid={p.pid} stat={st}")
    except Exception:
        if workers:
            cleanup_own(workers)
        raise
    return workers


def cleanup_own(workers):
    """Kill ONLY our own recorded worker process groups; verify /proc pid+pgrp+cmdline before signaling."""
    details = []
    for p in list(workers):
        pid = p.pid
        pgid = pid
        st = proc_stat(pid)
        cmd = proc_cmdline(pid)
        if st and st.get("pgrp") == pgid and pgid not in (0, 1, os.getpgrp(), os.getpid()) \
                and any("while True" in c for c in cmd):
            try:
                os.killpg(pgid, signal.SIGTERM)
                details.append(f"term_pgid={pgid}")
            except ProcessLookupError:
                pass
            except Exception as e:
                details.append(f"term_pgid_err={pgid}:{e}")
        else:
            details.append(f"skip_pgid={pgid}(pid={st.get('pgrp') if st else None},cmd={' '.join(cmd)[:40]})")
    deadline = time.monotonic() + 2.0
    for p in workers:
        rem = max(0.0, deadline - time.monotonic())
        try:
            p.wait(timeout=rem)
        except Exception:
            pass
    for p in workers:
        if p.poll() is None:
            pid = p.pid
            pgid = pid
            st = proc_stat(pid)
            cmd = proc_cmdline(pid)
            if st and st.get("pgrp") == pgid and pgid not in (0, 1, os.getpgrp(), os.getpid()) \
                    and any("while True" in c for c in cmd):
                try:
                    os.killpg(pgid, signal.SIGKILL)
                    details.append(f"kill_pgid={pgid}")
                except Exception as e:
                    details.append(f"kill_pgid_err={pgid}:{e}")
    for p in workers:
        try:
            p.wait(timeout=2.0)
        except Exception:
            pass
    time.sleep(0.2)
    alive = [p.pid for p in workers if os.path.exists(f"/proc/{p.pid}")]
    pgid_alive = []
    for pg in list(OWN_PGIDS):
        for ent in os.listdir("/proc"):
            if not ent.isdigit():
                continue
            st = proc_stat(int(ent))
            if st and st.get("pgrp") == pg:
                pgid_alive.append(int(ent))
    ok = not alive and not pgid_alive
    if ok:
        for p in workers:
            OWN_PIDS.discard(p.pid)
            OWN_PGIDS.discard(p.pid)
            if p in OWN_WORKERS:
                OWN_WORKERS.remove(p)
    return {"details": details, "alive_pids": alive, "pgid_alive": pgid_alive, "cleanup_ok": ok}


def atexit_cleanup():
    if OWN_WORKERS:
        try:
            cleanup_own(list(OWN_WORKERS))
        except Exception:
            pass


atexit.register(atexit_cleanup)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cores", default="0")
    ap.add_argument("--duration", type=float, default=20.0)
    ap.add_argument("--settle", type=float, default=15.0)
    ap.add_argument("--out", default=None)
    ap.add_argument("--label", default="stage")
    ap.add_argument("--expected-pid", type=int, default=EXPECTED_PID)
    ap.add_argument("--expected-config-sha", default=EXPECTED_CONFIG_SHA)
    ap.add_argument("--expected-unit", default="sv", help="systemd unit (without .service) expected to own the daemon")
    ap.add_argument("--daemon-bin", default="/usr/bin/sv", help="daemon binary path expected for /proc cmdline")
    ap.add_argument("--stage", default=None, help="label:cores:duration e.g. 4c120:0-3:120 (overrides label/cores/duration)")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--no-load", action="store_true", help="read-only selftest sampling, no load spawned")
    ap.add_argument("--soak", action="store_true", help="allow duration >300s up to 1800s (30min soak)")
    args = ap.parse_args()
    if args.stage:
        parts = args.stage.split(":")
        if len(parts) != 3 or not parts[0]:
            print("ERROR: --stage must be label:cores:duration e.g. 4c120:0-3:120", file=sys.stderr)
            sys.exit(2)
        args.label, core_spec, dur_spec = parts
        if dur_spec:
            try:
                args.duration = float(dur_spec)
            except Exception:
                print("ERROR: invalid --stage duration", file=sys.stderr)
                sys.exit(2)
        if core_spec:
            expanded = []
            for tok in core_spec.split(","):
                tok = tok.strip()
                if "-" in tok:
                    try:
                        lo, hi = [int(x) for x in tok.split("-", 1)]
                    except Exception:
                        print("ERROR: invalid --stage cores", file=sys.stderr)
                        sys.exit(2)
                    if lo > hi:
                        print("ERROR: invalid --stage core range", file=sys.stderr)
                        sys.exit(2)
                    expanded.extend(str(x) for x in range(lo, hi + 1))
                elif tok:
                    expanded.append(tok)
            args.cores = ",".join(expanded)
    DAEMON_BIN["path"] = args.daemon_bin
    if args.duration <= 0:
        print("ERROR: duration must be > 0", file=sys.stderr)
        sys.exit(2)
    max_dur = 1800.0 if args.soak else 300.0
    if args.duration > max_dur:
        print(f"ERROR: duration must be <= {max_dur}s (use --soak for >300s up to 1800s)", file=sys.stderr)
        sys.exit(2)
    if args.settle < 0 or args.settle > 120:
        print("ERROR: settle must be in [0, 120] seconds", file=sys.stderr)
        sys.exit(2)
    cores = [int(x) for x in args.cores.split(",") if x.strip() != ""]
    if not args.no_load and (not cores or any(c < 0 or c > 7 for c in cores)):
        print("ERROR: invalid cores", file=sys.stderr)
        sys.exit(2)
    if len(cores) > 8:
        print("ERROR: at most 8 cores allowed", file=sys.stderr)
        sys.exit(2)
    if len(set(cores)) != len(cores):
        print("ERROR: duplicate cores", file=sys.stderr)
        sys.exit(2)
    if args.no_load:
        cores = []
    hwm = discover_hwmon()
    start_iso = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S+00:00")
    dcount0 = dmesg_err_count()
    if args.dry_run:
        print("DRY-RUN plan (no system writes, no load spawned):")
        print(f"  label={args.label} cores={cores} duration={args.duration}s settle={args.settle}s "
              f"no_load={args.no_load} soak={args.soak} expected_pid={args.expected_pid} hwmon={hwm}")
        print(f"  stoplines ABSOLUTE={ABSOLUTE} HWCRIT={HWCRIT} (no rise10/conservative/near-pause/strict)")
        print(f"  state=managed/balanced, errors clean, vendor off, no_turbo=0, pwm1_enable in 1/2, "
              f"config_sha={args.expected_config_sha} size={EXPECTED_CONFIG_SIZE} mode={oct(EXPECTED_CONFIG_MODE)}")
        print(f"  expected_unit={args.expected_unit} daemon_bin={args.daemon_bin} "
              f"baseline daemon_pids={sorted(daemon_details().keys())} doctor={doctor_state()} "
              f"config={config_info()} dmesg_err_base={dcount0}")
        return
    out = open(args.out, "w") if args.out else sys.stdout

    def emit(line):
        out.write(line + "\n")
        out.flush()

    def sig_handler(signum, frame):
        STOP_FLAG["reason"] = f"signal_{signum}"

    signal.signal(signal.SIGINT, sig_handler)
    signal.signal(signal.SIGTERM, sig_handler)
    signal.signal(signal.SIGHUP, sig_handler)

    baseline = {"start_mono": time.monotonic(), "wall_start": time.time(), "start_utc": utcnow(),
                "label": args.label, "cores": cores, "duration": args.duration,
                "settle": args.settle, "hwmon": hwm, "expected_pid": args.expected_pid,
                "expected_config_sha": args.expected_config_sha, "no_load": args.no_load,
                "expected_unit": args.expected_unit, "daemon_bin": args.daemon_bin}
    emit(f"# P6-ONSITE step 6E-cont2 load run label={args.label} start_utc={baseline['start_utc']} "
         f"cores={cores} duration={args.duration} settle={args.settle} no_load={args.no_load} "
         f"soak={args.soak} hwmon={hwm} expected_pid={args.expected_pid} "
         f"expected_unit={args.expected_unit} daemon_bin={args.daemon_bin} "
         f"expected_config_sha={args.expected_config_sha}")
    emit(f"# stoplines ABSOLUTE={ABSOLUTE} HWCRIT={HWCRIT} (no rise10/conservative/near-pause/strict); "
         f"errors/trips/watchdog/invalid_temp/die_source/last_reason(/none|resume)/phase/ownership/hb/"
         f"service(pid/pid-change/NRestarts/active/enabled)/config/ad/doctor/status/dmesg/journal/external")
    # preflight read-only sample (no load)
    _prev_cpu.clear()
    pre, pre_mono = sample_once(0, hwm, "preflight", baseline, start_iso, dcount0, None, args.expected_pid, args.expected_unit)
    pre_reasons = evaluate_stop(pre, args.expected_pid, args.expected_config_sha)
    emit(f"SAMPLE_PREFLIGHT {json.dumps(pre, separators=(',', ':'))}")
    if pre_reasons:
        emit(f"PREFLIGHT_FAIL reasons={pre_reasons}")
        emit(f"RESULT label={args.label} preflight_ok=false stop_reason=preflight_fail")
        if args.out:
            out.close()
        sys.exit(3)
    emit("PREFLIGHT_OK managed=true doctor_healthy=true config_ok=true pid_ok=true temps_safe=true")
    workers = []
    duration = args.duration
    settle = args.settle if not args.no_load else 0.0
    start_mono = time.monotonic()
    wall_start = time.time()
    baseline["start_mono"] = start_mono
    baseline["wall_start"] = wall_start
    if not args.no_load:
        try:
            workers = spawn_load(cores)
        except Exception as e:
            emit(f"RESULT label={args.label} preflight_ok=true stop_reason=spawn_failed:{e}")
            if args.out:
                out.close()
            sys.exit(4)
    emit(f"OWN_LOAD_STARTED pids={sorted(OWN_PIDS)} pgids={sorted(OWN_PGIDS)} cores={cores} spawn_utc={utcnow()}")
    samples = []
    stop_reason = None
    stop_time = None
    load_prev = time.monotonic()
    idx = 0
    try:
        while True:
            now_mono = time.monotonic()
            elapsed = now_mono - start_mono
            if STOP_FLAG["reason"]:
                stop_reason = STOP_FLAG["reason"]
                stop_time = utcnow()
                break
            if elapsed >= duration:
                stop_reason = "completed_duration"
                stop_time = utcnow()
                break
            rec, mono = sample_once(idx, hwm, "load", baseline, start_iso, dcount0, load_prev, args.expected_pid, args.expected_unit)
            load_prev = mono
            samples.append(rec)
            emit(f"SAMPLE {json.dumps(rec, separators=(',', ':'))}")
            reasons = evaluate_stop(rec, args.expected_pid, args.expected_config_sha)
            if reasons:
                stop_reason = "stopline:" + "|".join(reasons)
                stop_time = utcnow()
                emit(f"STOPLINE_TRIGGERED idx={idx} t={stop_time} elapsed={rec['elapsed']:.3f} "
                     f"reasons={json.dumps(reasons, separators=(',', ':'))}")
                break
            idx += 1
            now2 = time.monotonic()
            next_tick = start_mono + idx
            sleep_s = min(max(0.0, next_tick - now2), max(0.0, duration - (now2 - start_mono)))
            if sleep_s > 0:
                time.sleep(sleep_s)
    finally:
        if workers:
            cleanup = cleanup_own(workers)
        else:
            cleanup = {"details": [], "alive_pids": [], "pgid_alive": [], "cleanup_ok": True}
        emit(f"CLEANUP {json.dumps(cleanup, separators=(',', ':'))} at={utcnow()}")
        emit(f"LOAD_END utc={utcnow()} stop_reason={stop_reason} stop_time={stop_time}")
        if settle > 0:
            settle_prev = time.monotonic()
            for s in range(int(round(settle))):
                time.sleep(1.0)
                rec, mono = sample_once(10000 + s, hwm, "settle", baseline, start_iso, dcount0,
                                        settle_prev, args.expected_pid, args.expected_unit)
                settle_prev = mono
                emit(f"SAMPLE {json.dumps(rec, separators=(',', ':'))}")
        temps = [r for r in samples if r.get("skin") is not None]
        max_skin = max((r["skin"] for r in temps), default=None)
        max_vr = max((r["vr"] for r in temps), default=None)
        max_die = max((r["die"] for r in temps), default=None)
        pwms, modes, fans = [], set(), set()
        for r in samples:
            hw = r.get("hwmon", {})
            try:
                pwms.append(int(hw.get("pwm1", "")))
            except Exception:
                pass
            if hw.get("pwm1_enable") is not None:
                modes.add(hw.get("pwm1_enable"))
            fans.add(r.get("state", {}).get("fan"))
        def _diag_vals(key):
            out = []
            for r in samples:
                v = (r.get("diag") or {}).get(key)
                if v is not None:
                    out.append(v)
            return out
        def _num_vals(key):
            out = []
            for r in samples:
                v = (r.get("diag") or {}).get(key)
                try:
                    if v is not None:
                        out.append(float(v))
                except Exception:
                    pass
            return out
        diag_summary = {
            "gate_values": sorted(str(x) for x in set(_diag_vals("fan_gate"))),
            "target_c_values": sorted(float(x) for x in set(_num_vals("fan_target_c"))),
            "kick_pct_values": sorted(float(x) for x in set(_num_vals("fan_gate_kick_pct"))),
            "duty_pct_min": (min(_num_vals("fan_duty_pct")) if _num_vals("fan_duty_pct") else None),
            "duty_pct_max": (max(_num_vals("fan_duty_pct")) if _num_vals("fan_duty_pct") else None),
            "power_w_min": (min(_num_vals("power_w")) if _num_vals("power_w") else None),
            "power_w_max": (max(_num_vals("power_w")) if _num_vals("power_w") else None),
            "power_w_samples": len(_num_vals("power_w")),
            "integral_centi_min": (min(_num_vals("fan_integral_centi")) if _num_vals("fan_integral_centi") else None),
            "integral_centi_max": (max(_num_vals("fan_integral_centi")) if _num_vals("fan_integral_centi") else None),
            "pwm1_min": (min(_num_vals("pwm1")) if _num_vals("pwm1") else None),
            "pwm1_max": (max(_num_vals("pwm1")) if _num_vals("pwm1") else None),
            "pwm1_enable_values": sorted(str(x) for x in set(_diag_vals("pwm1_enable"))),
            "gate_initialized_values": sorted(str(x) for x in set(_diag_vals("fan_gate_initialized"))),
            "rapl_energy_readable_samples": sum(1 for x in _diag_vals("rapl_energy_uj") if x),
            "max_energy_range_readable_samples": sum(1 for x in _diag_vals("max_energy_range_uj") if x),
        }
        end_mono = time.monotonic()
        end_wall = time.time()
        summary = {
            "label": args.label, "planned_duration": duration,
            "actual_elapsed": round(end_mono - start_mono, 3),
            "actual_elapsed_wall": round(end_wall - wall_start, 3),
            "wall_start_utc": datetime.fromtimestamp(wall_start, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%fZ"),
            "wall_end_utc": datetime.fromtimestamp(end_wall, timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%fZ"),
            "load_samples": len(samples), "stop_reason": stop_reason, "stop_time": stop_time,
            "max_skin": max_skin, "max_vr": max_vr, "max_die": max_die,
            "min_pwm1": min(pwms) if pwms else None, "max_pwm1": max(pwms) if pwms else None,
            "pwm1_enable_values": sorted(modes), "state_fan_values": sorted(str(x) for x in fans),
            "effective_tier_values": sorted({str((r.get("state") or {}).get("effective_tier")) for r in samples}),
            "vendor_perf_values": sorted({str((r.get("hwmon") or {}).get("panasonic_vendor_perf")) for r in samples}),
            "own_pids": sorted(OWN_PIDS) or [p.pid for p in workers],
            "own_pgids": sorted(OWN_PGIDS) or [p.pid for p in workers],
            "cleanup_ok": cleanup.get("cleanup_ok"),
            "final_state": samples[-1].get("state") if samples else None,
            "final_external_findings": samples[-1].get("external_findings") if samples else None,
            "final_external_top_cpu": samples[-1].get("external_top_cpu") if samples else None,
            "preflight_ok": True,
            "diag_summary": diag_summary,
        }
        emit(f"RESULT {json.dumps(summary, separators=(',', ':'))}")
        if args.out:
            out.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
