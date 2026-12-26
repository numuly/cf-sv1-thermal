#!/usr/bin/env python3
"""Read-only probe for the kernel platform_profile ABI.

Samples (JSONL by default) the legacy and class platform_profile
interfaces, the PPD active profile, `sv status --json`, `sv sensors`,
EPP, no_turbo and RAPL package/core energy.  It never writes the EC,
the profile or PPD; missing attributes are recorded as null (never 0).

Usage:
  scripts/platform-profile-probe.py --once
  scripts/platform-profile-probe.py --interval 2 --duration 120 > out.jsonl
"""

import argparse
import glob
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone

LEGACY = "/sys/firmware/acpi/platform_profile"
LEGACY_CHOICES = LEGACY + "_choices"
CLASS_GLOB = "/sys/class/platform-profile/platform-profile-*"
RAPL_PKG = "/sys/class/powercap/intel-rapl:0/energy_uj"
RAPL_PKG_MAX = "/sys/class/powercap/intel-rapl:0/max_energy_range_uj"
RAPL_CORE = "/sys/class/powercap/intel-rapl:0:0/energy_uj"
RAPL_CORE_MAX = "/sys/class/powercap/intel-rapl:0:0/max_energy_range_uj"
EPP = "/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference"
NO_TURBO = "/sys/devices/system/cpu/intel_pstate/no_turbo"

TIMEOUT = 3.0


def read_text(path):
    try:
        with open(path, "r", encoding="utf-8") as f:
            return f.read().strip()
    except OSError:
        return None


def read_int(path):
    v = read_text(path)
    if v is None:
        return None
    try:
        return int(v)
    except ValueError:
        return None


def run(cmd):
    """Run a read-only command; return stdout or None."""
    try:
        p = subprocess.run(
            cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            timeout=TIMEOUT, check=False, text=True,
        )
        if p.returncode != 0:
            return None
        return p.stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return None


def sv_json(args):
    out = run(["sv"] + args)
    if out is None:
        return None
    try:
        return json.loads(out)
    except ValueError:
        return None


def ppd_active():
    out = run([
        "busctl", "--json=short", "get-property",
        "net.hadess.PowerProfiles", "/net/hadess/PowerProfiles",
        "net.hadess.PowerProfiles", "ActiveProfile",
    ])
    if out is None:
        return None
    try:
        doc = json.loads(out)
        data = doc.get("data")
        if isinstance(data, list) and data and isinstance(data[0], str):
            return data[0]
        if isinstance(data, str):
            return data
    except ValueError:
        return None
    return None


def class_profile():
    paths = sorted(glob.glob(CLASS_GLOB))
    if not paths:
        return None, None, None, None
    base = paths[0]
    return base, read_text(base + "/name"), read_text(base + "/profile"), read_text(base + "/choices")


def rapl_state():
    return {
        "pkg_uj": read_int(RAPL_PKG),
        "pkg_max_uj": read_int(RAPL_PKG_MAX),
        "core_uj": read_int(RAPL_CORE),
        "core_max_uj": read_int(RAPL_CORE_MAX),
    }


class RaplPower:
    """Package/core power from consecutive energy counters."""

    def __init__(self):
        self.prev = None

    @staticmethod
    def _delta(prev, cur, max_range):
        if prev is None or cur is None:
            return None
        if cur >= prev:
            return cur - prev
        if max_range:
            return (max_range - prev) + cur
        return None

    def update(self, now, state):
        out = {"pkg_w": None, "core_w": None}
        if self.prev is not None:
            dt = now - self.prev["t"]
            if dt > 0:
                d = self._delta(self.prev["pkg_uj"], state["pkg_uj"], state["pkg_max_uj"])
                if d is not None:
                    out["pkg_w"] = round(d / 1e6 / dt, 3)
                d = self._delta(self.prev["core_uj"], state["core_uj"], state["core_max_uj"])
                if d is not None:
                    out["core_w"] = round(d / 1e6 / dt, 3)
        self.prev = dict(state, t=now)
        return out


def meta():
    dmi = {}
    for key in ("sys_vendor", "product_name", "product_version", "board_name", "bios_version", "bios_date"):
        dmi[key] = read_text("/sys/class/dmi/id/" + key)
    modinfo = {}
    for key in ("filename", "vermagic", "srcversion", "version"):
        modinfo[key] = run(["modinfo", "-F", key, "panasonic_laptop"])
        if modinfo[key] is not None and not modinfo[key].strip():
            modinfo[key] = None
    return {
        "type": "meta",
        "ts": datetime.now(timezone.utc).astimezone().isoformat(timespec="milliseconds"),
        "kernel": os.uname().release,
        "boot_id": read_text("/proc/sys/kernel/random/boot_id"),
        "cmdline": read_text("/proc/cmdline"),
        "dmi": dmi,
        "module": modinfo,
        "sysbench": (run(["sysbench", "--version"]) or "").splitlines()[0] if run(["sysbench", "--version"]) else None,
        "tools": {"gcc": (run(["gcc", "--version"]) or "").splitlines()[0] if run(["gcc", "--version"]) else None},
    }


def sample(rapl, started_ns):
    now = time.monotonic()
    wall = datetime.now(timezone.utc).astimezone().isoformat(timespec="milliseconds")
    state = rapl_state()
    power = rapl.update(now, state)
    status = sv_json(["status", "--json"])
    sensors = sv_json(["sensors"])
    class_path, class_name, class_prof, class_choices = class_profile()

    limits = None
    fan = None
    if status:
        limits = status.get("limits")
        fan = {
            "claim": status.get("fan"),
            "source": status.get("fan_source"),
            "duty": status.get("fan_duty"),
        }
    aml = (sensors or {}).get("aml")
    temps = (sensors or {}).get("temperatures_c")

    return {
        "type": "sample",
        "ts": wall,
        "elapsed_s": round((now - started_ns), 3),
        "legacy": {
            "exists": os.path.exists(LEGACY),
            "profile": read_text(LEGACY),
            "choices": read_text(LEGACY_CHOICES),
        },
        "class": {
            "path": class_path,
            "name": class_name,
            "profile": class_prof,
            "choices": class_choices,
        },
        "ppd": {"active_profile": ppd_active()},
        "sv": {
            "mode": (status or {}).get("mode"),
            "control": (status or {}).get("control"),
            "tier": (status or {}).get("effective_tier"),
            "limits_w": limits,
            "fan": fan,
            "power_watts": (status or {}).get("power_watts"),
            "power_window_s": (status or {}).get("power_window_s"),
        },
        "aml": aml,
        "temps_c": temps,
        "epp": read_text(EPP),
        "no_turbo": read_int(NO_TURBO),
        "rapl": dict(state, **power),
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--once", action="store_true", help="take one sample and exit")
    ap.add_argument("--interval", type=float, default=2.0, help="seconds between samples (default 2)")
    ap.add_argument("--duration", type=float, default=120.0, help="total seconds to sample (default 120)")
    args = ap.parse_args()

    if args.once:
        args.duration = 0.0

    started = time.monotonic()
    out = sys.stdout
    out.write(json.dumps(meta(), ensure_ascii=False) + "\n")
    out.flush()
    rapl = RaplPower()
    # Prime the RAPL baseline so the first sample can carry a power figure.
    if not args.once:
        rapl.update(time.monotonic(), rapl_state())

    next_t = started
    while True:
        out.write(json.dumps(sample(rapl, started), ensure_ascii=False) + "\n")
        out.flush()
        if args.once or time.monotonic() - started >= args.duration:
            break
        next_t += args.interval
        delay = next_t - time.monotonic()
        if delay > 0:
            time.sleep(delay)


if __name__ == "__main__":
    main()
