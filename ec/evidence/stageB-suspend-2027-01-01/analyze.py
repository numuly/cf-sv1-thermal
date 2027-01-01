#!/usr/bin/env python3
"""Reproduce Stage B suspend-handback trace/audio summary from archived raw files.

Requires numpy (audio RMS only). Trace/state parsing uses the Python standard library.
This script is evidence analysis, not part of the offline build gate.
"""
from __future__ import annotations

import datetime as dt
import re
import sys
from pathlib import Path

import numpy as np

BASE = Path(__file__).resolve().parent
SR = 48000
TZ = dt.timezone(dt.timedelta(hours=8))
AUDIO_START_LATENCY_S = 0.003  # measured ~3 ms from arecord ready message to first sample
PM_ENTRY_TO_ACTION3_S = 0.011  # battery boot-clock calibration observation
PM_EXIT_MINUS_ACTION4_S = 0.016  # battery boot-clock calibration observation

TRACE_RE = re.compile(
    r"\s*(\S+)-(\d+)\s+\[(\d+)\].*?\s+([0-9]+\.[0-9]+):\s+"
    r"(pm_notify|exec_op_ret|exec_op):\s+(.*)"
)
OP_RE = re.compile(
    r"kind=(-?\d+) arg=(-?\d+) reg=(-?\d+) lo=(-?\d+) hi=(-?\d+)"
)


def fmt_wall(ts: float) -> str:
    return dt.datetime.fromtimestamp(ts, TZ).strftime("%Y-%m-%d %H:%M:%S.%f")[:-3]


def parse_trace(name: str):
    events = []
    for line in (BASE / name).read_text().splitlines():
        m = TRACE_RE.match(line)
        if m:
            task, pid, cpu, ts, typ, rest = m.groups()
            events.append(
                dict(
                    task=task,
                    pid=int(pid),
                    cpu=int(cpu),
                    ts=float(ts),
                    typ=typ,
                    rest=rest,
                )
            )
    return events


def parse_ops(events):
    """Pair systemd-sleep exec_op entries with their exec_op_ret call sites."""
    ops = []
    pending = None
    for ev in events:
        if ev["typ"] == "exec_op" and ev["task"].startswith("systemd-sleep"):
            m = OP_RE.search(ev["rest"])
            assert m, ev["rest"]
            kind, arg, reg, lo, hi = map(int, m.groups())
            pending = dict(
                kind=kind,
                arg=arg,
                reg=reg,
                lo=lo,
                hi=hi,
                start=ev["ts"],
                ret_ts=None,
                ret=None,
                symbol=None,
                cpu_start=ev["cpu"],
                cpu_ret=None,
            )
        elif ev["typ"] == "exec_op_ret" and ev["task"].startswith("systemd-sleep"):
            assert pending is not None
            rm = re.search(r"ret=(-?\d+)", ev["rest"])
            assert rm, ev["rest"]
            pending["ret"] = int(rm.group(1))
            pending["ret_ts"] = ev["ts"]
            pending["symbol"] = ev["rest"]
            pending["cpu_ret"] = ev["cpu"]
            ops.append(pending)
            pending = None
    return ops


def extract_cycles(events, expected=2):
    cycles = []
    cur = None
    for idx, ev in enumerate(events):
        if ev["typ"] != "pm_notify" or not ev["task"].startswith("systemd-sleep"):
            continue
        am = re.search(r"action=(\d+)", ev["rest"])
        if not am:
            continue
        action = int(am.group(1))
        if action == 3:
            assert cur is None, "nested action=3"
            cur = dict(action3_idx=idx, action3=ev, action4_idx=None, action4=None)
        elif action == 4:
            assert cur is not None and cur["action4"] is None
            cur["action4_idx"] = idx
            cur["action4"] = ev
            cycles.append(cur)
            cur = None
    assert cur is None and len(cycles) == expected, f"expected {expected} cycles, got {len(cycles)}"
    for c in cycles:
        seg = events[c["action3_idx"] + 1 : c["action4_idx"]]
        c["hb_ops"] = parse_ops(seg)
        c["all_ops"] = parse_ops(events[: c["action4_idx"] + 1])
    return cycles


def parse_state(name: str):
    text = (BASE / name).read_text()
    out = {"raw": text}

    def grab(pattern, key):
        m = re.search(pattern, text, re.M)
        if m:
            out[key] = m.group(1).strip()

    grab(r"^AC=(\d+)", "ac")
    grab(r"\bBAT=(\S+)", "bat")
    grab(r"\bCAP=(\d+)", "cap")
    grab(r"^panasonic_ownership=(\S+)", "ownership")
    grab(r"^panasonic_heartbeat=(\S+)", "heartbeat")
    grab(r"^panasonic_curve=(\S+)", "curve")
    grab(r"^power1_cap=(\d+)", "power_cap")
    grab(r"^panasonic_pl1_w=(\d+)", "pl1")
    grab(r"^panasonic_pl2_w=(\d+)", "pl2")
    grab(r"^panasonic_vendor_perf=(\S+)", "vendor")
    em = re.search(
        r"^panasonic_errors=acpi_errors=(\d+) invalid_temp=(\d+) "
        r"watchdog_timeouts=(\d+) thermal_trips=(\d+) die_source=(\S+) last_reason=(\S+)",
        text,
        re.M,
    )
    assert em, f"errors line missing in {name}"
    out["errors"] = tuple(map(int, em.groups()[:4]))
    out["die_source"] = em.group(5)
    out["last_reason"] = em.group(6)
    sm = re.search(r"^sv_state=(\{.*\})$", text, re.M)
    assert sm, f"sv_state missing in {name}"
    import json

    st = json.loads(sm.group(1))
    out["phase"] = st.get("phase")
    out["effective_tier"] = st.get("effective_tier")
    out["on_battery"] = st.get("on_battery")
    out["fan"] = st.get("fan")
    return out


def trace_errors_ok(events):
    rets = []
    for ev in events:
        if ev["typ"] == "exec_op_ret":
            m = re.search(r"ret=(-?\d+)", ev["rest"])
            assert m, ev["rest"]
            rets.append(int(m.group(1)))
    assert rets and all(r == 0 for r in rets), f"nonzero EC op ret present: {rets}"
    return len(rets)


def daemon_resume_info(events, cycle):
    a4_idx = cycle["action4_idx"]
    a4_ts = cycle["action4"]["ts"]
    # ops executed by sv in resume context: sv ops after previous action4 through first write_pl2 batch
    sv_events = [
        ev
        for ev in events[:]
        if ev["task"] == "sv" and ev["typ"] in ("exec_op", "exec_op_ret")
    ]
    # First sv exec_op near/after action4 (allow up to 1 s before action4 for notifier ordering)
    near = [
        ev
        for ev in sv_events
        if a4_ts - 1.0 <= ev["ts"]
        and ev["ts"] <= a4_ts + 10.0
    ]
    assert near, "no sv resume ops found"
    # Build ops from sv events in that near window up to first write_pl2 completion cluster.
    ops = []
    pending = None
    for ev in near:
        if ev["typ"] == "exec_op":
            m = OP_RE.search(ev["rest"])
            assert m, ev["rest"]
            kind, arg, reg, lo, hi = map(int, m.groups())
            pending = dict(kind=kind, arg=arg, reg=reg, lo=lo, hi=hi, start=ev["ts"])
        elif ev["typ"] == "exec_op_ret":
            if pending is None:
                continue
            rm = re.search(r"ret=(-?\d+)", ev["rest"])
            pending["ret"] = int(rm.group(1))
            pending["ret_ts"] = ev["ts"]
            pending["symbol"] = ev["rest"]
            ops.append(pending)
            pending = None
    pl2_ops = [op for op in ops if "panasonic_ec_write_pl2" in op["symbol"]]
    assert pl2_ops, "no write_pl2 completion in resume window"
    # First cluster of write_pl2 rets: split when gap > 2 s.
    cluster = [pl2_ops[0]]
    for op in pl2_ops[1:]:
        if op["ret_ts"] - cluster[-1]["ret_ts"] > 2.0:
            break
        cluster.append(op)
    takeover_ts = cluster[-1]["ret_ts"]
    cluster_ops = [op for op in ops if op["start"] <= takeover_ts and op["ret_ts"] <= takeover_ts]
    first_sv = min(op["start"] for op in cluster_ops)
    pre_a4 = [op for op in cluster_ops if op["start"] < a4_ts]
    names = []
    for op in cluster_ops:
        m = re.search(r"panasonic_ec_(write_[a-z0-9_]+)", op["symbol"])
        if m and m.group(1) not in names:
            names.append(m.group(1))
    assert all(op["ret"] == 0 for op in cluster_ops)
    return dict(
        first=first_sv,
        takeover=takeover_ts,
        ops=cluster_ops,
        names=names,
        pre_action4_ops=len(pre_a4),
        pre_action4_earliest=(min(op["start"] for op in pre_a4) if pre_a4 else None),
    )


def audio_metrics(x: np.ndarray):
    if len(x) == 0:
        return dict(dur=0.0, rms=0.0, peak=0.0, p50=0.0, p95=0.0, max10=0.0, clip=0.0)
    x = x.astype(np.float64)
    w = 480  # 10 ms
    n = len(x) // w
    if n:
        r = np.sqrt((x[: n * w].reshape(n, w) ** 2).mean(axis=1))
        p50 = float(np.median(r))
        p95 = float(np.percentile(r, 95))
        max10 = float(r.max())
    else:
        p50 = p95 = max10 = 0.0
    return dict(
        dur=len(x) / SR,
        rms=float(np.sqrt((x * x).mean())),
        peak=float(np.abs(x).max()),
        p50=p50,
        p95=p95,
        max10=max10,
        clip=float(np.mean(np.abs(x) >= 32000)),
    )


def fmt_metrics(m):
    return (
        f"dur={m['dur']:.3f}s rms={m['rms']:.1f} peak={m['peak']:.0f} "
        f"median10ms={m['p50']:.1f} p95_10ms={m['p95']:.1f} "
        f"max10ms={m['max10']:.1f} clip={m['clip']:.4f}"
    )


def loud_events(x: np.ndarray, wall0: float, threshold: float = 3000.0, limit: int = 6):
    if len(x) < 480:
        return []
    x = x.astype(np.float64)
    w = 480
    n = len(x) // w
    r = np.sqrt((x[: n * w].reshape(n, w) ** 2).mean(axis=1))
    mask = r > threshold
    out = []
    st = None
    for i, v in enumerate(mask):
        if v and st is None:
            st = i
        elif not v and st is not None:
            out.append((wall0 + st * w / SR, wall0 + i * w / SR, float(r[st:i].max()), float(np.abs(x[st * w : i * w]).max())))
            st = None
    if st is not None:
        out.append((wall0 + st * w / SR, wall0 + n * w / SR, float(r[st:].max()), float(np.abs(x[st * w : n * w]).max())))
    return out[:limit], len(out)


def parse_arecord_log(name: str):
    lines = (BASE / name).read_text().splitlines()
    vehicles = []
    for ln in lines:
        m = re.match(r"([0-9]+\.[0-9]+)\s+mono=", ln)
        if m:
            vehicles.append((float(m.group(1)), ln))
    assert len(vehicles) == 4, f"expected start/ready/2 recoveries in {name}, got {len(vehicles)}"
    return dict(
        wrapper_start=vehicles[0][0],
        ready=vehicles[1][0],
        recoveries=[vehicles[2][0], vehicles[3][0]],
    )


def parse_post_pm_times(post_text: str):
    entries, exits = [], []
    for ln in post_text.splitlines():
        m = re.match(r"(\S+) mint kernel: PM: suspend (entry|exit)", ln)
        if m:
            t = dt.datetime.fromisoformat(m.group(1)).timestamp()
            (entries if m.group(2) == "entry" else exits).append(t)
    return entries, exits


def find_boundaries(raw: np.ndarray, approx: list[float]):
    """First sample after the last >|100| sample before the silent run."""
    out = []
    for c in approx:
        s = int((c - 0.10) * SR)
        e = int((c + 0.10) * SR)
        seg = np.abs(raw[s:e])
        # find last sample in the neighborhood with |x| > 100 before the boundary;
        # search only in the 100 ms immediately preceding approx+30 ms.
        lim = int((c + 0.03) * SR)
        idx = np.where(np.abs(raw[s:lim]) > 100)[0]
        assert len(idx), c
        boundary = s + int(idx[-1]) + 1
        out.append(boundary)
    return out


def section(title):
    print("\n" + "=" * 78)
    print(title)
    print("=" * 78)


def main() -> int:
    # ---------------- trace assertions ----------------
    btrace = parse_trace("battery_trace.txt")
    atrace = parse_trace("ac_trace.txt")
    bcycles = extract_cycles(btrace)
    acycles = extract_cycles(atrace)
    b_ret_count = trace_errors_ok(btrace)
    a_ret_count = trace_errors_ok(atrace)

    bmeta = dict(
        re.findall(r"^(.*?)=(.*)$", (BASE / "battery_meta.txt").read_text(), re.M)
    )
    wall_minus_boot = float(bmeta["cal_wall"]) - float(bmeta["cal_boot"])

    for c in bcycles + acycles:
        ops = c["hb_ops"]
        assert len(ops) == 2, f"expected 2 suspend handback ops, got {len(ops)}"
        assert [(op["kind"], op["arg"]) for op in ops] == [(0, 0), (2, 1)]
        assert all(op["ret"] == 0 for op in ops)
        assert all("panasonic_ec_suspend_handback" in op["symbol"] for op in ops)
        assert not any(op["kind"] in (1, 3) for op in ops)

    # Baseline old trace: four-step fail-safe on action=3.
    oldtrace = parse_trace("baseline_battery_trace.txt")
    oldcycles = extract_cycles(oldtrace, expected=1)
    assert len(oldcycles) == 1
    oldops = oldcycles[0]["hb_ops"]
    assert [(op["kind"], op["arg"]) for op in oldops] == [(0, 0), (1, 0), (2, 1), (3, 181)]
    assert oldops[3]["reg"] == 121 and oldops[3]["lo"] == 0 and oldops[3]["hi"] == 0
    assert all(op["ret"] == 0 for op in oldops)
    trace_errors_ok(oldtrace)

    bpre = parse_state("battery_pre.txt")
    bpost = parse_state("battery_post.txt")
    apre = parse_state("ac_pre.txt")
    apost = parse_state("ac_post.txt")
    for label, st in [("ac_pre", apre), ("ac_post", apost), ("battery_pre", bpre), ("battery_post", bpost)]:
        assert st["ownership"] == "managed", label
        assert st["vendor"] == "off", label
        assert st["errors"] == (0, 0, 0, 0), label
        assert st["die_source"] == "ok", label
    assert apre["last_reason"] == "none" and bpre["last_reason"] == "resume"
    assert apost["last_reason"] == "resume" and bpost["last_reason"] == "resume"
    assert apre["on_battery"] is True and bpre["on_battery"] is True
    assert apost["on_battery"] is False and bpost["on_battery"] is True
    assert apost["ac"] == "1" and apost["bat"] == "Charging"
    assert bpre["ac"] == "0" and bpost["ac"] == "0" and bpost["bat"] == "Discharging"

    section("TRACE: suspend handback and daemon resume")
    print(f"battery trace clock: boot; cal wall-boot offset={wall_minus_boot:.6f}s")
    print(f"battery trace exec_op_ret count={b_ret_count}; all ret=0")
    print(f"AC trace clock: local (per-CPU; cross-CPU/absolute times approximate); ret count={a_ret_count}; all ret=0")
    print(f"baseline trace handback ops: {[(o['kind'], o['arg']) for o in oldops]} "
          f"duration≈{(oldops[-1]['ret_ts'] - oldcycles[0]['action3']['ts']) * 1000:.0f} ms "
          f"(old full four-step; local uncalibrated clock, approximate)")

    def summarize_trace(label, cycles, offset=None):
        for i, c in enumerate(cycles, 1):
            a3 = c["action3"]["ts"]
            a4 = c["action4"]["ts"]
            ops = c["hb_ops"]
            end = ops[-1]["ret_ts"]
            dur = (end - a3) * 1000
            info = daemon_resume_info(
                btrace if label == "battery" else atrace, c
            )
            print(f"\n[{label} cycle {i}]")
            if offset is not None:
                print(
                    f"  PM_SUSPEND_PREPARE action=3 wall={fmt_wall(a3 + offset)} "
                    f"trace={a3:.6f} (cpu {c['action3']['cpu']})"
                )
                print(
                    f"  handback end        wall={fmt_wall(end + offset)} trace={end:.6f}; "
                    f"duration={dur:.3f} ms"
                )
                print(
                    f"  PM_POST_SUSPEND     wall={fmt_wall(a4 + offset)} trace={a4:.6f} "
                    f"(cpu {c['action4']['cpu']}); action3->action4={(a4 - a3):.6f}s"
                )
                print(
                    f"  daemon takeover end wall={fmt_wall(info['takeover'] + offset)} "
                    f"trace={info['takeover']:.6f}; action4->takeover="
                    f"{(info['takeover'] - a4):.6f}s"
                )
            else:
                print(
                    f"  PM_SUSPEND_PREPARE action=3 trace(local)={a3:.6f} "
                    f"(cpu {c['action3']['cpu']})"
                )
                print(
                    f"  handback end        trace(local)={end:.6f} "
                    f"(cpu {ops[-1]['cpu_ret']}); duration≈{dur:.0f} ms "
                    f"(local per-CPU clock; approximate only, not a precise timing measurement)"
                )
                print(
                    f"  PM_POST_SUSPEND     trace(local)={a4:.6f} "
                    f"(cpu {c['action4']['cpu']}); action3->action4≈{(a4 - a3):.1f}s (local-approx)"
                )
                print(
                    f"  daemon takeover end trace(local)={info['takeover']:.6f}; "
                    f"action4->takeover≈{(info['takeover'] - a4):.1f}s (cross-CPU local-approx)"
                )
            for op in ops:
                if offset is not None:
                    timing = (
                        f"start={(op['start'] - a3) * 1000:.3f}ms "
                        f"ret_at={(op['ret_ts'] - a3) * 1000:.3f}ms"
                    )
                else:
                    timing = (
                        f"start≈{(op['start'] - a3) * 1000:.0f}ms "
                        f"ret_at≈{(op['ret_ts'] - a3) * 1000:.0f}ms "
                        f"(local-clock approximate)"
                    )
                print(
                    f"    handback op kind={op['kind']} arg={op['arg']} ret={op['ret']} "
                    f"{timing} "
                    f"symbol={'suspend_handback' if 'panasonic_ec_suspend_handback' in op['symbol'] else op['symbol']}"
                )
            print(
                f"    SEFM/EC88 check: kinds={[o['kind'] for o in ops]} "
                f"regs={[o['reg'] for o in ops]} -> no kind=1/EC88(0x79) in prepare"
            )
            print(
                f"    daemon writes: {info['names']} ops={len(info['ops'])} all ret=0"
            )
            if info["pre_action4_ops"]:
                print(
                    f"    note: {info['pre_action4_ops']} sv resume op(s) logged "
                    f"{(a4 - info['pre_action4_earliest']) * 1000:.0f} ms before action=4 "
                    f"(resume path, not suspend handback)"
                )
        return info

    summarize_trace("battery", bcycles, offset=wall_minus_boot)
    summarize_trace("AC", acycles)

    # ---------------- audio analysis ----------------
    section("AUDIO: three measurement windows (DMIC 48 kHz mono S16LE)")
    braw = np.fromfile(BASE / "battery_mic.raw", dtype="<i2")
    araw = np.fromfile(BASE / "ac_mic.raw", dtype="<i2")
    oraw = np.fromfile(BASE / "baseline_battery_mic.raw", dtype="<i2")
    b_log = parse_arecord_log("battery_arecord.log")
    a_log = parse_arecord_log("ac_arecord.log")
    b_bounds = find_boundaries(braw, [23.30, 39.85])
    a_bounds = find_boundaries(araw, [78.25, 103.08])
    o_bounds = find_boundaries(oraw, [44.20])
    print("battery sample boundaries:", b_bounds, [round(x / SR, 4) for x in b_bounds])
    print("AC sample boundaries:     ", a_bounds, [round(x / SR, 4) for x in a_bounds])
    print("baseline sample boundary: ", o_bounds, [round(x / SR, 4) for x in o_bounds])
    print("arecord log anchors (epoch seconds):")
    print(f"  battery ready={b_log['ready']:.6f}, recoveries={['%.6f' % t for t in b_log['recoveries']]}")
    print(f"  AC ready={a_log['ready']:.6f}, recoveries={['%.6f' % t for t in a_log['recoveries']]}")

    B1, B2 = b_bounds
    A1, A2 = a_bounds
    O1 = o_bounds[0]
    b_seg_starts = [b_log["ready"] + AUDIO_START_LATENCY_S, b_log["recoveries"][0], b_log["recoveries"][1]]
    a_seg_starts = [a_log["ready"] + AUDIO_START_LATENCY_S, a_log["recoveries"][0], a_log["recoveries"][1]]

    b_info = [daemon_resume_info(btrace, c) for c in bcycles]
    a_info = [daemon_resume_info(atrace, c) for c in acycles]
    b_cycles = []
    for c, info in zip(bcycles, b_info):
        b_cycles.append(
            dict(
                a3=c["action3"]["ts"] + wall_minus_boot,
                hb_end=c["hb_ops"][-1]["ret_ts"] + wall_minus_boot,
                a4=c["action4"]["ts"] + wall_minus_boot,
                takeover=info["takeover"] + wall_minus_boot,
                trace_hb_ms=(c["hb_ops"][-1]["ret_ts"] - c["action3"]["ts"]) * 1000,
            )
        )

    # AC wall anchors: journal PM entry/exit, with battery-calibrated offsets.
    a_entries, a_exits = parse_post_pm_times(apost["raw"])
    assert len(a_entries) == 2 and len(a_exits) == 2
    a_cycles = []
    for i, (c, info, entry, exit_) in enumerate(zip(acycles, a_info, a_entries, a_exits)):
        a3_approx = entry + PM_ENTRY_TO_ACTION3_S
        a4_approx = exit_ - PM_EXIT_MINUS_ACTION4_S
        takeover_approx = a4_approx + (info["takeover"] - c["action4"]["ts"])
        a_cycles.append(
            dict(
                a3=a3_approx,
                hb_end=a3_approx + (c["hb_ops"][-1]["ret_ts"] - c["action3"]["ts"]),
                a4=a4_approx,
                takeover=takeover_approx,
                trace_hb_ms=(c["hb_ops"][-1]["ret_ts"] - c["action3"]["ts"]) * 1000,
            )
        )

    def raw_slice(raw, seg, seg_starts, bounds, t0, t1):
        starts = [0, bounds[0], bounds[1]]
        ends = [bounds[0], bounds[1], len(raw)]
        base = seg_starts[seg]
        i0 = max(starts[seg], starts[seg] + int(round((t0 - base) * SR)))
        i1 = min(ends[seg], starts[seg] + int(round((t1 - base) * SR)))
        if i1 <= i0:
            return np.array([], dtype=raw.dtype), base + (i0 - starts[seg]) / SR
        return raw[i0:i1], base + (i0 - starts[seg]) / SR

    def print_window(label, metrics, evs, total):
        print(f"  {label}: {fmt_metrics(metrics)}")
        if total:
            s = ", ".join(
                f"{fmt_wall(a)[11:]}-{fmt_wall(b)[11:]} max10={m:.0f} peak={p:.0f}"
                for a, b, m, p in evs
            )
            print(f"    >3k RMS 10ms events={total}: {s}" + (" ..." if total > len(evs) else ""))
        else:
            print("    >3k RMS 10ms events=0")

    for label, cycles, raw, starts, bounds, offset in [
        ("battery", b_cycles, braw, b_seg_starts, b_bounds, wall_minus_boot),
        ("AC", a_cycles, araw, a_seg_starts, a_bounds, None),
    ]:
        section(f"AUDIO WINDOWS: {label.upper()}")
        for i, cyc in enumerate(cycles, 1):
            b_start = starts[0] + bounds[0] / SR if i == 1 else starts[1] + (bounds[1] - bounds[0]) / SR
            gap_ms = (cyc["a3"] - b_start) * 1000
            print(f"\n[{label} cycle {i}]")
            dur_txt = (
                f"trace {cyc['trace_hb_ms']:.3f} ms"
                if label == "battery"
                else f"trace≈{cyc['trace_hb_ms']:.0f} ms, local clock approximate"
            )
            print(
                f"  W1 PM_SUSPEND_PREPARE handback: "
                f"{fmt_wall(cyc['a3'])} .. {fmt_wall(cyc['hb_end'])} "
                f"({dur_txt})"
            )
            print(
                f"     raw pre-suspend segment ends at {fmt_wall(b_start)}; "
                f"ends {gap_ms:.1f} ms BEFORE action=3"
            )
            print(
                "     NOTE: arecord/ALSA buffering stops before userspace freeze; "
                "the actual EC handback interval is not present in the raw file."
            )
            for bits in (50, 250):
                n = int(bits / 1000 * SR)
                seg_end = bounds[0] if i == 1 else bounds[1]
                seg_start = 0 if i == 1 else bounds[0]
                x = raw[seg_end - n : seg_end]
                t0 = starts[i - 1] + (seg_end - n - seg_start) / SR
                m = audio_metrics(x)
                evs, tot = loud_events(x, t0)
                print(
                    f"     W1 proxy last {bits} ms [raw { (seg_end-n)/SR:.4f}-{seg_end/SR:.4f}s, "
                    f"wall {fmt_wall(t0)}..{fmt_wall(t0 + bits/1000)}]: {fmt_metrics(m)}"
                )
                if tot:
                    print(
                        "       >3k events: "
                        + ", ".join(
                            f"{fmt_wall(a)[11:]}-{fmt_wall(b)[11:]} max10={mm:.0f} peak={p:.0f}"
                            for a, b, mm, p in evs
                        )
                        + (" ..." if tot > len(evs) else "")
                    )
            # W2: resume to takeover, segment i+1 (cycle 1 -> seg2, cycle 2 -> seg3)
            seg = i  # 0-based: cycle1 seg index 1, cycle2 seg index 2
            w2_x, w2_t0 = raw_slice(raw, seg, starts, bounds, cyc["a4"], cyc["takeover"])
            w2_m = audio_metrics(w2_x)
            evs, tot = loud_events(w2_x, w2_t0)
            print(
                f"  W2 PM_POST_SUSPEND -> daemon takeover: "
                f"wall {fmt_wall(cyc['a4'])}..{fmt_wall(cyc['takeover'])} "
                f"target={ (cyc['takeover']-cyc['a4'])*1000:.1f} ms"
            )
            print_window("captured W2 audio", w2_m, evs, tot)
            # W3: after takeover until audio/capture end
            end_wall = cycles[1]["a3"] if i == 1 else (
                1798803142.460289 if label == "battery" else 1798793658.305019
            )
            w3_x, w3_t0 = raw_slice(raw, seg, starts, bounds, cyc["takeover"], end_wall)
            w3_m = audio_metrics(w3_x)
            evs, tot = loud_events(w3_x, w3_t0)
            print(
                f"  W3 stable post-takeover: wall {fmt_wall(cyc['takeover'])}.."
                f"{fmt_wall(w3_t0 + len(w3_x)/SR)} (audio end; target {fmt_wall(end_wall)})"
            )
            print_window("captured W3 audio", w3_m, evs, tot)

    # Baseline audio proxy (alignment approximate: no timestamped arecord log in baseline capture).
    section("AUDIO WINDOWS: OLD BASELINE PROXY (approximate alignment)")
    ostart = 1798791284.657036 + 0.055
    print(
        f"baseline handback trace duration≈{(oldops[-1]['ret_ts'] - oldcycles[0]['action3']['ts'])*1000:.0f} ms "
        f"(local uncalibrated clock, approximate); "
        f"ops={[(o['kind'], o['arg'], o['lo']) for o in oldops]}"
    )
    print(
        f"baseline pre-suspend raw segment ends at {fmt_wall(ostart + O1/SR)} "
        f"(approx; baseline metadata has no arecord ready timestamp)"
    )
    for bits in (50, 250):
        n = int(bits / 1000 * SR)
        x = oraw[O1 - n : O1]
        t0 = ostart + (O1 - n) / SR
        m = audio_metrics(x)
        evs, tot = loud_events(x, t0)
        print(
            f"  baseline proxy last {bits} ms [raw {(O1-n)/SR:.4f}-{O1/SR:.4f}s, "
            f"wall {fmt_wall(t0)}..{fmt_wall(t0+bits/1000)}]: {fmt_metrics(m)}"
        )
        if tot:
            print(
                "    >3k events: "
                + ", ".join(
                    f"{fmt_wall(a)[11:]}-{fmt_wall(b)[11:]} max10={mm:.0f} peak={p:.0f}"
                    for a, b, mm, p in evs
                )
            )

    section("STATE ASSERTIONS")
    for label, pre, post in [("AC", apre, apost), ("battery", bpre, bpost)]:
        print(
            f"{label}: pre AC={pre['ac']} BAT={pre['bat']} CAP={pre['cap']} "
            f"on_battery={pre['on_battery']} tier={pre['effective_tier']} "
            f"power_cap={pre['power_cap']} pl={pre['pl1']}/{pre['pl2']} "
            f"owner={pre['ownership']} vendor={pre['vendor']} curve={pre['curve']} "
            f"errors={pre['errors']} last_reason={pre['last_reason']}"
        )
        print(
            f"{label}: post AC={post['ac']} BAT={post['bat']} CAP={post['cap']} "
            f"on_battery={post['on_battery']} tier={post['effective_tier']} "
            f"power_cap={post['power_cap']} pl={post['pl1']}/{post['pl2']} "
            f"owner={post['ownership']} vendor={post['vendor']} curve={post['curve']} "
            f"errors={post['errors']} last_reason={post['last_reason']}"
        )
    print(
        "AC capture AC-state note: pre snapshot was captured at 16:51:18 (on battery); "
        "UPower timeline shows adapter plugged and charging before cycle 1 PM entry:"
    )
    for line in (BASE / "upower_power_timeline.txt").read_text().splitlines():
        if "AC capture window (UPower rate)" in line:
            take = True
            continue
        if line.startswith("===") and "AC capture window" not in line:
            take = False
        if "take" in locals() and take and ("charging" in line or "fully-charged" in line or "discharging" in line):
            print("  " + line)
        if line.startswith("===") and "AC capture window (UPower charge)" in line:
            break
    print("\nALL STAGE B TRACE/STATE ASSERTIONS: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
