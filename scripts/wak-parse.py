#!/usr/bin/env python3
"""Offline parser for WAK observation traces (strategy A).

Reconstructs EC mailbox transactions from byte-level acpi_ec_space_handler
writes, associates them with module exec_op calls and resume context, and
reports a candidate timeline. It never asserts firmware provenance from a time
window alone: unmatched writes in the suspend/resume window are labelled
"wak_candidate" together with their evidence and quality flags.
"""
from __future__ import annotations

import argparse
import errno
import json
import os
import re
import stat
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

MAX_TRACE_BYTES = 64 * 1024 * 1024
MAX_META_BYTES = 8 * 1024 * 1024
MAX_PRE_BYTES = 8 * 1024 * 1024
MAX_POST_BYTES = 8 * 1024 * 1024

RESUME_GRACE_S = 2.0
TIMESTAMP_EPS = 1e-9


class ParseError(Exception):
    pass


def read_input_text(path, label, max_bytes):
    """Read a regular file safely with lstat + O_NOFOLLOW + fstat checks and a size limit."""
    try:
        pre = os.lstat(path)
    except OSError as exc:
        raise ParseError(f"wak-parse: cannot stat {label} input: {path}: {exc.strerror or exc}")
    if stat.S_ISLNK(pre.st_mode):
        raise ParseError(f"wak-parse: refusing symlink {label} input: {path}")
    if not stat.S_ISREG(pre.st_mode):
        raise ParseError(f"wak-parse: refusing non-regular {label} input: {path}")
    if pre.st_size > max_bytes:
        raise ParseError(
            f"wak-parse: {label} input exceeds size limit {max_bytes} bytes: {path}"
        )
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_CLOEXEC", 0)
    try:
        fd = os.open(path, flags)
    except OSError as exc:
        if exc.errno == errno.ELOOP:
            raise ParseError(f"wak-parse: refusing symlink {label} input: {path}")
        raise ParseError(f"wak-parse: cannot open {label} input: {path}: {exc.strerror or exc}")
    try:
        try:
            st = os.fstat(fd)
        except OSError as exc:
            raise ParseError(f"wak-parse: cannot stat open {label} input: {path}: {exc.strerror or exc}")
        if not stat.S_ISREG(st.st_mode):
            raise ParseError(f"wak-parse: refusing non-regular {label} input: {path}")
        if (st.st_dev, st.st_ino) != (pre.st_dev, pre.st_ino):
            raise ParseError(f"wak-parse: {label} input changed during validation: {path}")
        if st.st_size > max_bytes:
            raise ParseError(
                f"wak-parse: {label} input exceeds size limit {max_bytes} bytes: {path}"
            )
        chunks = []
        total = 0
        while True:
            remaining = max_bytes - total
            try:
                chunk = os.read(fd, min(1024 * 1024, remaining + 1))
            except OSError as exc:
                raise ParseError(
                    f"wak-parse: failed reading {label} input: {path}: {exc.strerror or exc}"
                )
            if not chunk:
                break
            total += len(chunk)
            if total > max_bytes:
                raise ParseError(
                    f"wak-parse: {label} input exceeds size limit {max_bytes} bytes: {path}"
                )
            chunks.append(chunk)
        return b"".join(chunks).decode("utf-8", errors="replace")
    finally:
        os.close(fd)


def write_json_output(path, result):
    """Atomically replace a regular JSON output file with a 0600 temp file in its directory."""
    target = os.fspath(path)
    try:
        pre = os.lstat(target)
    except FileNotFoundError:
        pre = None
    except OSError as exc:
        raise ParseError(f"wak-parse: cannot inspect --json output path: {target}: {exc.strerror or exc}")
    if pre is not None:
        if stat.S_ISLNK(pre.st_mode):
            raise ParseError(f"wak-parse: refusing symlink --json output path: {target}")
        if not stat.S_ISREG(pre.st_mode):
            raise ParseError(f"wak-parse: refusing non-regular --json output path: {target}")
    parent = os.path.dirname(os.path.abspath(target)) or "."
    if not os.path.isdir(parent):
        raise ParseError(f"wak-parse: --json output parent directory missing: {parent}")
    payload = json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    fd = None
    tmp_path = None
    try:
        fd, tmp_path = tempfile.mkstemp(prefix=".wak-parse-json.", dir=parent)
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            fd = None
            fh.write(payload)
            fh.flush()
            os.fsync(fh.fileno())
        try:
            post = os.lstat(target)
        except FileNotFoundError:
            post = None
        except OSError as exc:
            raise ParseError(
                f"wak-parse: cannot re-check --json output path: {target}: {exc.strerror or exc}"
            )
        if post is not None:
            if stat.S_ISLNK(post.st_mode):
                raise ParseError(f"wak-parse: refusing symlink --json output path: {target}")
            if not stat.S_ISREG(post.st_mode):
                raise ParseError(f"wak-parse: refusing non-regular --json output path: {target}")
        os.replace(tmp_path, target)
        tmp_path = None
    except ParseError:
        raise
    except OSError as exc:
        raise ParseError(f"wak-parse: failed to write --json output: {target}: {exc.strerror or exc}")
    finally:
        if fd is not None:
            try:
                os.close(fd)
            except OSError:
                pass
        if tmp_path is not None:
            try:
                os.unlink(tmp_path)
            except OSError:
                pass

TRACE_RE = re.compile(
    r"^\s*(?P<task>.*?)-(?P<pid>\d+)\s+\[(?P<cpu>\d+)\]\s+"
    r"(?P<flags>\S+)\s+(?P<ts>\d+\.\d+):\s+"
    r"(?P<event>(?:[A-Za-z0-9_]+/)?[A-Za-z0-9_]+):\s*(?P<rest>.*)$"
)
INT_FIELD_RE = re.compile(r"\b([A-Za-z_][A-Za-z0-9_]*)=(-?\d+)\b")
ACTION_RE = re.compile(r"\baction=([A-Za-z0-9_]+)\b")
CAL_RE = re.compile(r"\bwall=([0-9]+\.[0-9]+)\s+boot=([0-9]+\.[0-9]+)\b")
CALLER_RE = re.compile(r"\((panasonic_ec_[A-Za-z0-9_.]+)\+")

WAK_REGISTERS = {
    0xCA: "REPL_PL",
    0xCB: "REPL_PL",
    0x79: "REFM",
    0x77: "REFD",
    0x6F: "SCGR",
}
REQUIRED_FIELDS = (4, 5, 6, 7)


def hx(value):
    return None if value is None else f"0x{value:x}"


def parse_trace_text(text):
    events = []
    unparsed = []
    for line_no, raw in enumerate(text.splitlines(), 1):
        m = TRACE_RE.match(raw)
        if not m:
            if raw.strip():
                unparsed.append({"line_no": line_no, "raw": raw})
            continue
        event_full = m.group("event")
        event = event_full.split("/")[-1]
        rest = m.group("rest")
        fields = {k: int(v) for k, v in INT_FIELD_RE.findall(rest)}
        ev = {
            "line_no": line_no,
            "raw": raw,
            "task": m.group("task").strip(),
            "pid": int(m.group("pid")),
            "cpu": int(m.group("cpu")),
            "flags": m.group("flags"),
            "ts": float(m.group("ts")),
            "event": event,
            "event_full": event_full,
            "rest": rest,
            "fields": fields,
        }
        if event in ("pm_notify", "suspend_resume"):
            am = ACTION_RE.search(rest)
            if am:
                val = am.group(1)
                ev["action"] = int(val) if val.lstrip("-").isdigit() else val
        if event == "tracing_mark_write":
            cm = CAL_RE.search(rest)
            if cm:
                ev["cal_wall"] = float(cm.group(1))
                ev["cal_boot"] = float(cm.group(2))
        events.append(ev)
    return events, unparsed


def parse_key_values(text):
    out = {}
    for line in text.splitlines():
        if "=" not in line or line.lstrip().startswith("#"):
            continue
        k, v = line.split("=", 1)
        k = k.strip()
        if k and " " not in k:
            out[k] = v.strip()
    return out


def float_or_none(value):
    try:
        if value is None or value == "":
            return None
        return float(value)
    except (TypeError, ValueError):
        return None


def detect_timestamp_anomalies(events):
    anomalies = []
    prev = None
    for ev in events:
        if prev is not None and ev["ts"] + TIMESTAMP_EPS < prev["ts"]:
            anomalies.append(
                {
                    "line_no": ev["line_no"],
                    "prev_line_no": prev["line_no"],
                    "prev_ts": prev["ts"],
                    "ts": ev["ts"],
                    "delta_s": ev["ts"] - prev["ts"],
                }
            )
        prev = ev
    return anomalies


def analyze_clock(meta, events):
    meta_wall = float_or_none(meta.get("cal_wall"))
    meta_boot = float_or_none(meta.get("cal_boot"))
    markers = [
        {
            "line_no": ev["line_no"],
            "ts": ev["ts"],
            "wall": ev["cal_wall"],
            "boot": ev["cal_boot"],
        }
        for ev in events
        if ev["event"] == "tracing_mark_write" and "cal_wall" in ev
    ]
    meta_offset = None
    marker_offset = None
    if meta_wall is not None and meta_boot is not None:
        meta_offset = meta_boot - meta_wall
    if markers:
        marker_offset = markers[0]["boot"] - markers[0]["wall"]

    flags = []
    status = "ok"
    if meta_offset is None and marker_offset is None:
        status = "missing"
        flags.append("clock_calibration_missing")
    elif meta_offset is None or marker_offset is None:
        status = "partial"
        flags.append("clock_calibration_partial")
    elif abs(meta_offset - marker_offset) > 0.05:
        status = "mismatch"
        flags.append("clock_calibration_mismatch")

    trace_clock = meta.get("trace_clock")
    if trace_clock and trace_clock != "boot":
        flags.append("trace_clock_not_boot")

    return {
        "status": status,
        "flags": flags,
        "offset_boot_minus_wall": marker_offset if marker_offset is not None else meta_offset,
        "meta_offset_boot_minus_wall": meta_offset,
        "marker_offset_boot_minus_wall": marker_offset,
        "meta_cal_wall": meta_wall,
        "meta_cal_boot": meta_boot,
        "trace_markers": markers,
        "trace_clock": trace_clock,
    }


def collect_ec_entries(events):
    entries = []
    open_by_pid = defaultdict(list)
    orphan_rets = []
    nested_entries = []
    for ev in events:
        if ev["event"] == "ec_space":
            f = ev["fields"]
            stack = open_by_pid[ev["pid"]]
            if stack:
                nested_entries.append(
                    {
                        "line_no": ev["line_no"],
                        "pid": ev["pid"],
                        "comm": ev["task"],
                        "ts": ev["ts"],
                        "open_depth": len(stack),
                        "raw": ev["raw"],
                    }
                )
            entry = {
                "line_no": ev["line_no"],
                "raw": ev["raw"],
                "pid": ev["pid"],
                "comm": ev["task"],
                "cpu": ev["cpu"],
                "ts": ev["ts"],
                "function": f.get("function"),
                "addr": f.get("addr"),
                "bits": f.get("bits"),
                "val": f.get("val"),
                "ret": None,
                "ret_found": False,
                "ret_ts": None,
                "ret_line_no": None,
                "nested_depth": len(stack),
            }
            entries.append(entry)
            open_by_pid[ev["pid"]].append(entry)
        elif ev["event"] == "ec_space_ret":
            pid = ev["pid"]
            stack = open_by_pid[pid]
            if stack:
                entry = stack.pop()
                entry["ret"] = ev["fields"].get("ret")
                entry["ret_found"] = True
                entry["ret_ts"] = ev["ts"]
                entry["ret_line_no"] = ev["line_no"]
            else:
                orphan_rets.append(
                    {
                        "line_no": ev["line_no"],
                        "pid": pid,
                        "comm": ev["task"],
                        "ts": ev["ts"],
                        "raw": ev["raw"],
                    }
                )
    return entries, orphan_rets, nested_entries


def expand_mailbox_writes(entries):
    writes = []
    quality = {
        "non_write_ec_calls": 0,
        "unaligned_bits_calls": 0,
        "large_bits_clamped_calls": 0,
        "ec_entries_missing_ret": 0,
        "ec_entries_nonzero_ret": 0,
    }
    for entry in entries:
        if not entry["ret_found"]:
            quality["ec_entries_missing_ret"] += 1
        elif entry["ret"] not in (0, None):
            quality["ec_entries_nonzero_ret"] += 1
        if entry["function"] != 1:
            quality["non_write_ec_calls"] += 1
            continue
        addr = entry["addr"]
        bits = entry["bits"]
        val = entry["val"]
        if addr is None or bits is None or val is None:
            continue
        if bits <= 0:
            continue
        if bits % 8 != 0:
            quality["unaligned_bits_calls"] += 1
        nbytes = max(1, bits // 8)
        if nbytes > 8:
            quality["large_bits_clamped_calls"] += 1
            nbytes = 8
        for i in range(nbytes):
            off = addr + i
            if not (4 <= off <= 7):
                continue
            byte = (val >> (8 * i)) & 0xFF
            writes.append(
                {
                    "order": (entry["line_no"], i),
                    "line_no": entry["line_no"],
                    "raw": entry["raw"],
                    "pid": entry["pid"],
                    "comm": entry["comm"],
                    "cpu": entry["cpu"],
                    "ts": entry["ts"],
                    "addr": off,
                    "value": byte,
                    "bits": bits,
                    "byte_index": i,
                    "handler_ret": entry["ret"],
                    "handler_ret_found": entry["ret_found"],
                    "handler_ret_ts": entry["ret_ts"],
                    "entry_line_no": entry["line_no"],
                }
            )
    return writes, quality


def _unique_raw_events(writes):
    seen = set()
    raw = []
    for w in sorted(writes, key=lambda x: x["order"]):
        key = (w["line_no"], w["raw"])
        if key in seen:
            continue
        seen.add(key)
        raw.append(
            {
                "line_no": w["line_no"],
                "ts": w["ts"],
                "pid": w["pid"],
                "comm": w["comm"],
                "cpu": w["cpu"],
                "raw": w["raw"],
            }
        )
    return raw


def _finalize_transaction(tx, complete, reason, tx_id):
    fields = tx["fields"]
    writes = sorted(fields.values(), key=lambda x: x["order"])
    command = fields[4]["value"] if 4 in fields else None
    register = fields[5]["value"] if 5 in fields else None
    value = fields[6]["value"] if 6 in fields else None
    extra = fields[7]["value"] if 7 in fields else None
    missing = [a for a in REQUIRED_FIELDS if a not in fields]
    ts_values = [w["ts"] for w in writes]
    handler_rets = [
        {"ret": w["handler_ret"], "found": w["handler_ret_found"], "line_no": w["line_no"]}
        for w in writes
    ]
    return {
        "id": tx_id,
        "pid": tx["pid"],
        "comm": tx["comm"],
        "cpu": tx["cpu"],
        "start_ts": min(ts_values),
        "end_ts": max(ts_values),
        "start_line_no": min(w["line_no"] for w in writes),
        "end_line_no": max(w["line_no"] for w in writes),
        "command": command,
        "register": register,
        "value": value,
        "extra": extra,
        "command_hex": hx(command),
        "register_hex": hx(register),
        "value_hex": hx(value),
        "extra_hex": hx(extra),
        "reg_name": WAK_REGISTERS.get(register) if command == 0xB5 else None,
        "complete": bool(complete),
        "missing_fields": missing,
        "reason": reason,
        "handler_rets": handler_rets,
        "handler_ret_known": all(w["handler_ret_found"] for w in writes),
        "handler_ret_nonzero": any(
            w["handler_ret_found"] and w["handler_ret"] not in (0, None) for w in writes
        ),
        "raw_events": _unique_raw_events(writes),
        "writes": [
            {
                "line_no": w["line_no"],
                "addr": w["addr"],
                "value": w["value"],
                "byte_index": w["byte_index"],
                "bits": w["bits"],
                "handler_ret": w["handler_ret"],
                "handler_ret_found": w["handler_ret_found"],
            }
            for w in writes
        ],
    }


def reconstruct_transactions(writes):
    transactions = []
    unexpected_er04 = []
    pending_pre = defaultdict(dict)
    open_tx = {}
    tx_id = 0

    def next_id():
        nonlocal tx_id
        tx_id += 1
        return tx_id

    def make_tx(pid, fields):
        first = sorted(fields.values(), key=lambda x: x["order"])[0]
        return {
            "pid": pid,
            "comm": first["comm"],
            "cpu": first["cpu"],
            "fields": dict(fields),
        }

    def flush_pre(pid, reason):
        pre = pending_pre.get(pid)
        if not pre:
            return
        pending_pre[pid] = {}
        tx = make_tx(pid, pre)
        complete = all(a in tx["fields"] for a in REQUIRED_FIELDS)
        transactions.append(_finalize_transaction(tx, complete, reason, next_id()))

    def record_unexpected_er04(w, reason):
        unexpected_er04.append(
            {
                "line_no": w["line_no"],
                "ts": w["ts"],
                "pid": w["pid"],
                "comm": w["comm"],
                "cpu": w["cpu"],
                "addr": w["addr"],
                "value": w["value"],
                "value_hex": hx(w["value"]),
                "bits": w["bits"],
                "handler_ret": w["handler_ret"],
                "handler_ret_found": w["handler_ret_found"],
                "source_class": "unexpected_er04_write",
                "reason": reason,
                "raw": w["raw"],
            }
        )

    for w in writes:
        pid = w["pid"]
        addr = w["addr"]
        if addr in (5, 6, 7):
            tx = open_tx.get(pid)
            if tx is not None:
                if addr in tx["fields"]:
                    # A field repeats before the anchored transaction completed:
                    # preserve the old transaction, then stage this write as the
                    # beginning of a later transaction.
                    open_tx.pop(pid)
                    transactions.append(
                        _finalize_transaction(tx, False, "superseded_by_new_field", next_id())
                    )
                    pending_pre[pid] = {addr: w}
                else:
                    tx["fields"][addr] = w
                    if all(a in tx["fields"] for a in REQUIRED_FIELDS):
                        open_tx.pop(pid)
                        transactions.append(
                            _finalize_transaction(tx, True, "complete", next_id())
                        )
            else:
                pre = pending_pre[pid]
                if addr in pre:
                    # New staged field overwrites an incomplete pre-ER04 sequence.
                    flush_pre(pid, "overwritten_before_er04")
                    pre = pending_pre[pid]
                pre[addr] = w
        elif addr == 4:
            if w["value"] != 0xB5:
                # Only ER04=0xB5 starts/commits a WAK mailbox transaction.
                # Any other ER04 value is preserved as an unexpected write and
                # never becomes a fabricated mailbox transaction.
                record_unexpected_er04(w, "non_b5_er04_write")
                if pid in open_tx:
                    old = open_tx.pop(pid)
                    transactions.append(
                        _finalize_transaction(
                            old, False, "er04_non_b5_overwrote_command", next_id()
                        )
                    )
                flush_pre(pid, "non_b5_er04_intervened")
                continue
            if pid in open_tx:
                old = open_tx.pop(pid)
                transactions.append(
                    _finalize_transaction(old, False, "superseded_by_new_er04", next_id())
                )
            pre = dict(pending_pre.get(pid, {}))
            pending_pre[pid] = {}
            fields = dict(pre)
            fields[4] = w
            tx = make_tx(pid, fields)
            if all(a in tx["fields"] for a in REQUIRED_FIELDS):
                transactions.append(_finalize_transaction(tx, True, "complete", next_id()))
            else:
                open_tx[pid] = tx

    for pid, tx in list(open_tx.items()):
        transactions.append(_finalize_transaction(tx, False, "incomplete_at_eof", next_id()))
    open_tx.clear()
    for pid in list(pending_pre.keys()):
        flush_pre(pid, "missing_er04_at_eof")
    transactions.sort(key=lambda t: (t["start_ts"], t["start_line_no"], t["id"]))
    unexpected_er04.sort(key=lambda u: (u["ts"], u["line_no"]))
    return transactions, unexpected_er04


def collect_exec_ops(events):
    ops = []
    stack_by_pid = defaultdict(list)
    orphan_rets = []
    for ev in events:
        if ev["event"] == "exec_op":
            f = ev["fields"]
            op = {
                "pid": ev["pid"],
                "comm": ev["task"],
                "cpu": ev["cpu"],
                "start_ts": ev["ts"],
                "start_line_no": ev["line_no"],
                "end_ts": None,
                "end_line_no": None,
                "ret": None,
                "caller": None,
                "kind": f.get("kind"),
                "arg": f.get("arg"),
                "reg": f.get("reg"),
                "lo": f.get("lo"),
                "hi": f.get("hi"),
                "raw_entry": ev["raw"],
            }
            ops.append(op)
            stack_by_pid[ev["pid"]].append(op)
        elif ev["event"] == "exec_op_ret":
            pid = ev["pid"]
            stack = stack_by_pid[pid]
            if stack:
                op = stack.pop()
                op["end_ts"] = ev["ts"]
                op["end_line_no"] = ev["line_no"]
                op["ret"] = ev["fields"].get("ret")
                cm = CALLER_RE.search(ev["rest"])
                op["caller"] = cm.group(1) if cm else None
                op["raw_ret"] = ev["raw"]
            else:
                orphan_rets.append(
                    {
                        "line_no": ev["line_no"],
                        "pid": pid,
                        "comm": ev["task"],
                        "ts": ev["ts"],
                        "raw": ev["raw"],
                    }
                )
    return ops, orphan_rets


def build_windows(events):
    pm_events = [ev for ev in events if ev["event"] == "pm_notify" and "action" in ev]
    windows = []
    prepare = None
    for ev in pm_events:
        action = ev["action"]
        if action == 3:
            prepare = ev
        elif action == 4:
            windows.append(
                {
                    "prepare_ts": prepare["ts"] if prepare else None,
                    "prepare_line_no": prepare["line_no"] if prepare else None,
                    "post_ts": ev["ts"],
                    "post_line_no": ev["line_no"],
                    "grace_end_ts": ev["ts"] + RESUME_GRACE_S,
                }
            )
            prepare = None
    return pm_events, windows


def classify_window(ts, windows):
    for idx, window in enumerate(windows):
        if window["prepare_ts"] is not None:
            if window["prepare_ts"] <= ts <= window["post_ts"]:
                return "suspend_resume_window", idx
        else:
            if ts <= window["post_ts"]:
                return "pre_post_resume_window", idx
        if window["post_ts"] < ts <= window["grace_end_ts"]:
            return "post_resume_grace", idx
    return None, None


def op_summary(op, ref_ts=None):
    ts = op["end_ts"] if op["end_ts"] is not None else op["start_ts"]
    return {
        "ts": ts,
        "delta_s": None if ref_ts is None else ts - ref_ts,
        "start_ts": op["start_ts"],
        "end_ts": op["end_ts"],
        "pid": op["pid"],
        "comm": op["comm"],
        "caller": op["caller"],
        "ret": op["ret"],
        "kind": op["kind"],
        "arg": op["arg"],
        "reg": op["reg"],
        "reg_hex": hx(op["reg"]),
        "lo": op["lo"],
        "hi": op["hi"],
        "start_line_no": op["start_line_no"],
        "end_line_no": op["end_line_no"],
    }


def match_active_exec_op(tx, ops):
    candidates = []
    for op in ops:
        if op["pid"] != tx["pid"]:
            continue
        op_start = op["start_ts"]
        op_end = op["end_ts"] if op["end_ts"] is not None else float("inf")
        if op_start <= tx["end_ts"] + TIMESTAMP_EPS and op_end >= tx["start_ts"] - TIMESTAMP_EPS:
            candidates.append(op)
    if not candidates:
        return None
    candidates.sort(key=lambda o: (o["start_ts"], o["start_line_no"]))
    return candidates[-1]


def build_daemon_timeline(ops, events):
    pm_events, windows = build_windows(events)
    resume_markers = [w["post_ts"] for w in windows]
    timeline = []
    for idx, window in enumerate(windows):
        marker = window["post_ts"]
        next_prepare = None
        for ev in pm_events:
            if ev["action"] == 3 and ev["ts"] > marker:
                next_prepare = ev["ts"]
                break
        end = next_prepare if next_prepare is not None else marker + 60.0
        eligible = []
        for op in ops:
            ts = op["end_ts"] if op["end_ts"] is not None else op["start_ts"]
            if marker - TIMESTAMP_EPS <= ts <= end + TIMESTAMP_EPS:
                eligible.append((ts, op))
        eligible.sort(key=lambda x: (x[0], x[1]["start_line_no"]))

        def first_where(pred):
            for ts, op in eligible:
                if pred(op):
                    return op_summary(op, marker)
            return None

        ownership = first_where(
            lambda o: (o["caller"] or "").find("write_ownership") >= 0
        )
        quiet = first_where(
            lambda o: (o["caller"] or "").find("write_curve") >= 0
            and o["reg"] == 0x79
            and o["lo"] == 5
        )
        pl1 = first_where(lambda o: (o["caller"] or "").find("write_pl1") >= 0)
        pl2 = first_where(lambda o: (o["caller"] or "").find("write_pl2") >= 0)
        timeline.append(
            {
                "cycle": idx + 1,
                "prepare_ts": window["prepare_ts"],
                "resume_ts": marker,
                "window_end_ts": end,
                "resume_marker_line_no": window["post_line_no"],
                "ownership": ownership,
                "quiet_curve": quiet,
                "pl1": pl1,
                "pl2": pl2,
            }
        )
    return timeline, resume_markers, windows


def parse_state_text(text):
    if not text:
        return {}
    out = parse_key_values(text)
    # panasonic_errors and sv_state are the useful final-state fields.
    return out


def analyze(trace_text, meta_text="", pre_text="", post_text=""):
    events, unparsed = parse_trace_text(trace_text)
    meta = parse_key_values(meta_text) if meta_text else {}
    pre_state = parse_state_text(pre_text)
    post_state = parse_state_text(post_text)
    anomalies = detect_timestamp_anomalies(events)
    clock = analyze_clock(meta, events)
    flags = list(clock["flags"])
    if anomalies:
        flags.append("non_monotonic_timestamp")

    start_wall = float_or_none(meta.get("start_time_wall"))
    stop_wall = float_or_none(meta.get("stop_time_wall"))
    offset = clock["offset_boot_minus_wall"]
    before_start = []
    after_stop = []
    if offset is not None and start_wall is not None:
        start_boot = start_wall + offset
        before_start = [
            {"line_no": ev["line_no"], "ts": ev["ts"], "start_boot": start_boot}
            for ev in events
            if ev["ts"] < start_boot - 1.0
        ]
        if before_start:
            flags.append("timestamp_before_start")
    if offset is not None and stop_wall is not None:
        stop_boot = stop_wall + offset
        after_stop = [
            {"line_no": ev["line_no"], "ts": ev["ts"], "stop_boot": stop_boot}
            for ev in events
            if ev["ts"] > stop_boot + 2.0
        ]
        if after_stop:
            flags.append("timestamp_after_stop")

    ec_entries, orphan_ec_rets, nested_ec_entries = collect_ec_entries(events)
    writes, ec_quality = expand_mailbox_writes(ec_entries)
    transactions, unexpected_ec_writes = reconstruct_transactions(writes)
    ops, orphan_exec_rets = collect_exec_ops(events)
    daemon_timeline, resume_markers, windows = build_daemon_timeline(ops, events)
    pm_events = [ev for ev in events if ev["event"] == "pm_notify" and "action" in ev]

    if not windows:
        flags.append("missing_resume_window")
    if not any(ev["event"] == "ec_space" for ev in events):
        flags.append("missing_ec_space")
    if not any(ev["event"] == "ec_space_ret" for ev in events):
        flags.append("missing_ec_space_ret")
    if not any(ev["event"] == "pm_notify" for ev in events):
        flags.append("missing_pm_notify")
    if not any(ev["event"] == "exec_op" for ev in events):
        flags.append("missing_exec_op")
    if not any(ev["event"] == "tracing_mark_write" for ev in events):
        flags.append("missing_trace_marker")

    if ec_quality["ec_entries_missing_ret"]:
        flags.append("ec_space_ret_missing_for_entry")
    if ec_quality["ec_entries_nonzero_ret"]:
        flags.append("acpi_ec_handler_nonzero_return")
    if ec_quality["unaligned_bits_calls"]:
        flags.append("unaligned_ec_bits")
    if ec_quality["large_bits_clamped_calls"]:
        flags.append("ec_bits_exceed_u64")
    if orphan_ec_rets:
        flags.append("orphan_ec_space_ret")
    if nested_ec_entries:
        flags.append("nested_ec_space_entries")
    if orphan_exec_rets:
        flags.append("orphan_exec_op_ret")
    if unexpected_ec_writes:
        flags.append("unexpected_er04_write")

    for tx in transactions:
        tx["source_class"] = "unattributed_ec_write"
        tx["attribution_reasons"] = []
        tx["matched_exec_op"] = None
        matched = match_active_exec_op(tx, ops)
        window_reason, window_idx = classify_window(tx["end_ts"], windows)
        if matched is not None:
            tx["source_class"] = "daemon_op"
            tx["attribution_reasons"] = [
                "same_pid_exec_op_interval",
                "caller=" + str(matched["caller"]),
            ]
            tx["matched_exec_op"] = op_summary(matched)
        elif window_reason and (tx["command"] is None or tx["command"] == 0xB5):
            tx["source_class"] = "wak_candidate"
            reasons = [window_reason, "no_matching_exec_op", "same_pid_mailbox_sequence"]
            if tx["command"] == 0xB5:
                reasons.append("command_0xB5")
            else:
                reasons.append("partial_mailbox_sequence")
            if tx["reg_name"]:
                reasons.append("known_wak_register_" + tx["reg_name"])
            else:
                reasons.append("register_not_classified")
            tx["attribution_reasons"] = reasons
            tx["wak_window_index"] = window_idx
        elif not tx["complete"]:
            tx["source_class"] = "incomplete_transaction"
            tx["attribution_reasons"] = ["missing_fields=" + ",".join(map(str, tx["missing_fields"]))]
        else:
            reasons = ["outside_resume_window_or_unmatched"]
            if tx["command"] == 0xB5:
                reasons.append("command_0xB5")
            if tx["reg_name"]:
                reasons.append("known_wak_register_" + tx["reg_name"])
            tx["attribution_reasons"] = reasons
        tx["quality_flags"] = []
        if not tx["complete"]:
            tx["quality_flags"].append("incomplete_transaction")
            flags.append("incomplete_transaction")
        if not tx["handler_ret_known"]:
            tx["quality_flags"].append("handler_status_unknown")
            flags.append("handler_status_unknown")
        if tx["handler_ret_nonzero"]:
            tx["quality_flags"].append("acpi_handler_error")
            flags.append("acpi_handler_error")

    # Last relevant write: all mailbox writes plus daemon ownership/curve/PL ops.
    last_candidates = []
    for tx in transactions:
        last_candidates.append(
            {
                "ts": tx["end_ts"],
                "line_no": tx["end_line_no"],
                "kind": "mailbox_transaction",
                "source_class": tx["source_class"],
                "transaction_id": tx["id"],
                "comm": tx["comm"],
                "pid": tx["pid"],
                "register_hex": tx["register_hex"],
                "value_hex": tx["value_hex"],
            }
        )
    for op in ops:
        caller = op["caller"] or ""
        if any(
            token in caller
            for token in ("write_ownership", "write_curve", "write_pl1", "write_pl2")
        ):
            s = op_summary(op)
            last_candidates.append(
                {
                    "ts": s["ts"],
                    "line_no": s["end_line_no"],
                    "kind": "module_exec_op",
                    "source_class": "daemon_op",
                    "caller": s["caller"],
                    "comm": s["comm"],
                    "pid": s["pid"],
                    "register_hex": s["reg_hex"],
                    "value": s["lo"],
                }
            )
    last_relevant = (
        max(last_candidates, key=lambda x: (x["ts"], x["line_no"])) if last_candidates else None
    )
    stable_after = None
    if offset is not None and stop_wall is not None and last_relevant is not None:
        stable_after = (stop_wall + offset) - last_relevant["ts"]
        if stable_after < -1.0:
            flags.append("last_write_after_stop")
    elif last_relevant is not None:
        flags.append("stable_delta_unavailable")

    candidates = [tx for tx in transactions if tx["source_class"] == "wak_candidate"]
    daemon_tx = [tx for tx in transactions if tx["source_class"] == "daemon_op"]
    unattributed = [tx for tx in transactions if tx["source_class"] == "unattributed_ec_write"]
    incomplete = [tx for tx in transactions if not tx["complete"]]

    unique_flags = sorted(set(flags))
    return {
        "summary": {
            "events_parsed": len(events),
            "unparsed_nonempty_lines": len(unparsed),
            "mailbox_writes_expanded": len(writes),
            "transactions_total": len(transactions),
            "transactions_complete": sum(1 for tx in transactions if tx["complete"]),
            "transactions_incomplete": len(incomplete),
            "wak_candidates": len(candidates),
            "daemon_mailbox_transactions": len(daemon_tx),
            "unattributed_transactions": len(unattributed),
            "unexpected_er04_writes": len(unexpected_ec_writes),
            "exec_ops": len(ops),
            "resume_cycles": len(windows),
            "clock_calibration_status": clock["status"],
        },
        "quality": {
            "flags": unique_flags,
            "timestamp_anomalies": anomalies,
            "clock": clock,
            "timestamp_before_start": before_start[:20],
            "timestamp_after_stop": after_stop[:20],
            "ec_quality": ec_quality,
            "orphan_ec_space_rets": orphan_ec_rets,
            "nested_ec_space_entries": nested_ec_entries,
            "orphan_exec_op_rets": orphan_exec_rets,
            "unparsed_lines": unparsed[:50],
        },
        "suspend_markers": [
            {
                "line_no": ev["line_no"],
                "ts": ev["ts"],
                "pid": ev["pid"],
                "comm": ev["task"],
                "action": ev["action"],
            }
            for ev in pm_events
        ],
        "wak_windows": windows,
        "mailbox_transactions": transactions,
        "wak_candidates": candidates,
        "daemon_mailbox_transactions": daemon_tx,
        "unattributed_transactions": unattributed,
        "unexpected_ec_writes": unexpected_ec_writes,
        "daemon_timeline": daemon_timeline,
        "last_relevant_write": last_relevant,
        "stable_after_last_write_s": stable_after,
        "pre_state": pre_state,
        "post_state": post_state,
    }


def _fmt_ts(value):
    return "n/a" if value is None else f"{value:.6f}"


def _tx_line(tx):
    parts = [
        f"#{tx['id']}",
        f"t={_fmt_ts(tx['end_ts'])}",
        f"{tx['comm']}-{tx['pid']}",
        f"cmd={tx['command_hex']}",
        f"reg={tx['register_hex']}",
        f"val={tx['value_hex']}",
        f"extra={tx['extra_hex']}",
    ]
    if tx["reg_name"]:
        parts.append(f"name={tx['reg_name']}")
    parts.append("complete" if tx["complete"] else f"incomplete({tx['reason']})")
    parts.append(f"source={tx['source_class']}")
    if tx["quality_flags"]:
        parts.append("flags=" + ",".join(tx["quality_flags"]))
    return " ".join(parts)


def format_report(result):
    lines = []
    s = result["summary"]
    lines.append("WAK observation parse report")
    lines.append(
        "events={events_parsed} unparsed={unparsed_nonempty_lines} "
        "tx={transactions_total} complete={transactions_complete} "
        "incomplete={transactions_incomplete} wak_candidates={wak_candidates} "
        "daemon_tx={daemon_mailbox_transactions} unattributed={unattributed_transactions} "
        "unexpected_er04={unexpected_er04_writes}".format(**s)
    )
    clock = result["quality"]["clock"]
    lines.append(
        "clock: status={} offset_boot_minus_wall={} trace_clock={}".format(
            clock["status"], clock["offset_boot_minus_wall"], clock["trace_clock"]
        )
    )
    lines.append("quality_flags: " + (", ".join(result["quality"]["flags"]) or "none"))
    anomalies = result["quality"]["timestamp_anomalies"]
    if anomalies:
        lines.append("timestamp_anomalies:")
        for a in anomalies:
            lines.append(
                f"  line {a['line_no']} ts={a['ts']:.6f} prev_line={a['prev_line_no']} "
                f"prev_ts={a['prev_ts']:.6f} delta={a['delta_s']:.6f}"
            )
    lines.append("suspend markers:")
    if not result["suspend_markers"]:
        lines.append("  none")
    for ev in result["suspend_markers"]:
        lines.append(
            f"  line {ev['line_no']} t={ev['ts']:.6f} {ev['comm']}-{ev['pid']} action={ev['action']}"
        )
    lines.append("WAK candidate mailbox transactions:")
    if not result["wak_candidates"]:
        lines.append("  none")
    for tx in result["wak_candidates"]:
        lines.append("  " + _tx_line(tx))
        lines.append("    reasons: " + ", ".join(tx["attribution_reasons"]))
        for raw in tx["raw_events"]:
            lines.append(f"    raw L{raw['line_no']}: {raw['raw']}")
    lines.append("daemon mailbox transactions:")
    if not result["daemon_mailbox_transactions"]:
        lines.append("  none")
    for tx in result["daemon_mailbox_transactions"]:
        lines.append("  " + _tx_line(tx))
    lines.append("unattributed/incomplete mailbox transactions:")
    others = [
        tx
        for tx in result["mailbox_transactions"]
        if tx["source_class"] not in ("wak_candidate", "daemon_op")
    ]
    if not others:
        lines.append("  none")
    for tx in others:
        lines.append("  " + _tx_line(tx))
    lines.append("unexpected ER04 (non-0xB5) writes:")
    if not result["unexpected_ec_writes"]:
        lines.append("  none")
    for uw in result["unexpected_ec_writes"]:
        lines.append(
            f"  line {uw['line_no']} t={uw['ts']:.6f} {uw['comm']}-{uw['pid']} "
            f"addr={uw['addr']} value={uw['value_hex']} reason={uw['reason']}"
        )
        lines.append(f"    raw L{uw['line_no']}: {uw['raw']}")
    lines.append("daemon resume timeline:")
    if not result["daemon_timeline"]:
        lines.append("  none")
    for cyc in result["daemon_timeline"]:
        lines.append(
            f"  cycle {cyc['cycle']} resume_t={_fmt_ts(cyc['resume_ts'])} "
            f"prepare_t={_fmt_ts(cyc['prepare_ts'])}"
        )
        for key, label in (
            ("ownership", "ownership takeover"),
            ("quiet_curve", "quiet curve restore"),
            ("pl1", "PL1 restore"),
            ("pl2", "PL2 restore"),
        ):
            ev = cyc[key]
            if ev is None:
                lines.append(f"    {label}: missing")
            else:
                lines.append(
                    f"    {label}: t={ev['ts']:.6f} delta={ev['delta_s']:+.6f}s "
                    f"caller={ev['caller']} ret={ev['ret']}"
                )
    last = result["last_relevant_write"]
    lines.append("last relevant write:")
    if last is None:
        lines.append("  none")
    else:
        lines.append(
            f"  t={last['ts']:.6f} line={last['line_no']} kind={last['kind']} "
            f"source={last['source_class']}"
        )
    lines.append(
        "stable_after_last_write_s="
        + ("n/a" if result["stable_after_last_write_s"] is None else f"{result['stable_after_last_write_s']:.3f}")
    )
    post = result.get("post_state") or {}
    if post:
        keys = [
            "panasonic_ownership",
            "panasonic_curve",
            "panasonic_pl1_w",
            "panasonic_pl2_w",
            "panasonic_vendor_perf",
            "panasonic_errors",
            "sv_state",
        ]
        lines.append("final state (post snapshot):")
        for k in keys:
            if k in post:
                lines.append(f"  {k}={post[k]}")
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Parse WAK observation traces offline")
    parser.add_argument("--trace", required=True, help="trace text file from wak-observe.sh --stop")
    parser.add_argument("--meta", default=None, help="meta.txt")
    parser.add_argument("--pre", default=None, help="pre.txt")
    parser.add_argument("--post", default=None, help="post.txt")
    parser.add_argument("--json", dest="json_path", default=None, help="write JSON report; '-' for stdout only")
    args = parser.parse_args(argv)

    try:
        trace_text = read_input_text(args.trace, "trace", MAX_TRACE_BYTES)
        meta_text = (
            read_input_text(args.meta, "meta", MAX_META_BYTES) if args.meta else ""
        )
        pre_text = read_input_text(args.pre, "pre", MAX_PRE_BYTES) if args.pre else ""
        post_text = read_input_text(args.post, "post", MAX_POST_BYTES) if args.post else ""
    except ParseError as exc:
        print(str(exc), file=sys.stderr)
        return 2

    result = analyze(trace_text, meta_text, pre_text, post_text)
    if args.json_path == "-":
        json.dump(result, sys.stdout, indent=2, ensure_ascii=False)
        sys.stdout.write("\n")
    else:
        if args.json_path:
            try:
                write_json_output(args.json_path, result)
            except ParseError as exc:
                print(str(exc), file=sys.stderr)
                return 2
        print(format_report(result))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
