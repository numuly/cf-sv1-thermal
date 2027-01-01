#!/usr/bin/env python3
import importlib.util
import json
import os
import platform
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PARSER_PATH = ROOT / "scripts/wak-parse.py"
OBSERVE_PATH = ROOT / "scripts/wak-observe.sh"


def load_parser():
    spec = importlib.util.spec_from_file_location("wak_parse", PARSER_PATH)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def tl(task, pid, ts, event, rest="", cpu=2):
    return f"{task:>16}-{pid:<6} [{cpu:03d}] ..... {ts:.6f}: {event}: {rest}"


def ec_line(task, pid, ts, off, val, bits=8, ret=None):
    line = tl(
        task,
        pid,
        ts,
        "ec_space",
        f"(acpi_ec_space_handler+0x0/0x60 [vmlinux]) function=1 addr={off} bits={bits} val={val}",
    )
    if ret is None:
        return [line]
    ret_line = tl(
        task,
        pid,
        ts + 0.0001,
        "ec_space_ret",
        f"(acpi_ec_space_handler+0x60/0x60 [vmlinux] <- acpi_ec_space_handler) ret={ret}",
    )
    return [line, ret_line]


def pm_line(pid, ts, action, task="systemd-sleep"):
    return tl(
        task,
        pid,
        ts,
        "pm_notify",
        f"(panasonic_ec_pm_notify+0x0/0x240 [panasonic_ec]) action={action}",
    )


def exec_entry(pid, ts, task="sv", kind=3, arg=181, reg=121, lo=5, hi=0):
    return tl(
        task,
        pid,
        ts,
        "exec_op",
        f"(panasonic_ec_exec_op+0x0/0x1b0 [panasonic_ec]) kind={kind} arg={arg} reg={reg} lo={lo} hi={hi}",
    )


def exec_ret(pid, ts, caller, task="sv", ret=0):
    return tl(
        task,
        pid,
        ts,
        "exec_op_ret",
        f"({caller}+0x1c4/0x480 [panasonic_ec] <- panasonic_ec_exec_op) ret={ret}",
    )


def meta_ok():
    return "\n".join(
        [
            "trace_clock=boot",
            "start_time_wall=1000.000000",
            "cal_wall=1000.000000",
            "cal_boot=100.000000",
            "stop_time_wall=1100.000000",
        ]
    )


def marker_line(wall=1000.0, boot=100.0):
    return tl(
        "sh",
        24718,
        boot,
        "tracing_mark_write",
        f"cal wall={wall:.6f} boot={boot:.6f}",
        cpu=6,
    )


def test_complete_transaction_and_timeline():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.0, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.05, 4, 0xB5, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    lines.append(exec_entry(852, 130.10, kind=0))
    lines.append(exec_ret(852, 130.20, "panasonic_ec_write_ownership"))
    lines.append(exec_entry(852, 130.30, kind=3, arg=181, reg=0x79, lo=5))
    lines.append(exec_ret(852, 130.40, "panasonic_ec_write_curve"))
    lines.append(exec_entry(852, 130.50, kind=1))
    lines.append(exec_ret(852, 130.60, "panasonic_ec_write_pl1"))
    lines.append(exec_entry(852, 130.70, kind=1))
    lines.append(exec_ret(852, 130.80, "panasonic_ec_write_pl2"))
    trace = "\n".join(lines) + "\n"
    post = "panasonic_curve=quiet\npanasonic_pl1_w=17\npanasonic_pl2_w=17\n"
    r = mod.analyze(trace, meta_ok(), "", post)

    assert r["summary"]["transactions_total"] == 1, r["summary"]
    tx = r["mailbox_transactions"][0]
    assert tx["complete"] is True
    assert tx["command"] == 0xB5 and tx["register"] == 0x79
    assert tx["value"] == 5 and tx["extra"] == 0
    assert tx["reg_name"] == "REFM"
    assert tx["source_class"] == "wak_candidate"
    assert "no_matching_exec_op" in tx["attribution_reasons"]
    assert tx["raw_events"] and len(tx["raw_events"]) == 4
    assert r["summary"]["wak_candidates"] == 1

    tl0 = r["daemon_timeline"][0]
    assert tl0["ownership"]["caller"] == "panasonic_ec_write_ownership"
    assert tl0["quiet_curve"]["caller"] == "panasonic_ec_write_curve"
    assert tl0["quiet_curve"]["reg"] == 0x79 and tl0["quiet_curve"]["lo"] == 5
    assert tl0["pl1"]["caller"] == "panasonic_ec_write_pl1"
    assert tl0["pl2"]["caller"] == "panasonic_ec_write_pl2"
    assert abs(tl0["ownership"]["delta_s"] - 0.20) < 1e-6
    assert r["stable_after_last_write_s"] is not None
    assert abs(r["stable_after_last_write_s"] - (200.0 - 130.80)) < 1e-6
    assert r["post_state"]["panasonic_curve"] == "quiet"
    print("PASS complete_transaction_and_timeline")


def test_er04_anchored_sequences_and_overwritten_incomplete():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    # EC87-style fields then ER04 completes transaction.
    lines += ec_line("kworker/0:1", 900, 120.00, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.03, 4, 0xB5, ret=0)
    # ER04=0xB5 starts a transaction; subsequent 5/6/7 complete it.
    lines += ec_line("kworker/0:1", 900, 121.00, 4, 0xB5, ret=0)
    lines += ec_line("kworker/0:1", 900, 121.01, 5, 0xCA, ret=0)
    lines += ec_line("kworker/0:1", 900, 121.02, 6, 17, ret=0)
    lines += ec_line("kworker/0:1", 900, 121.03, 7, 0, ret=0)
    # New ER04 arrives before old anchored transaction completes: keep old.
    lines += ec_line("kworker/0:1", 900, 122.00, 4, 0xB5, ret=0)
    lines += ec_line("kworker/0:1", 900, 122.01, 5, 0xCB, ret=0)
    lines += ec_line("kworker/0:1", 900, 122.10, 4, 0xB5, ret=0)
    lines += ec_line("kworker/0:1", 900, 122.11, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 122.12, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 122.13, 7, 0, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())

    txs = r["mailbox_transactions"]
    assert len(txs) == 4, [(t["id"], t["reason"]) for t in txs]
    assert txs[0]["complete"] and txs[0]["register"] == 0x79
    assert txs[1]["complete"] and txs[1]["register"] == 0xCA and txs[1]["value"] == 17
    assert txs[2]["complete"] is False
    assert txs[2]["reason"] == "superseded_by_new_er04"
    assert txs[2]["register"] == 0xCB
    assert 6 in txs[2]["missing_fields"] and 7 in txs[2]["missing_fields"]
    assert txs[2]["raw_events"]
    assert txs[3]["complete"] and txs[3]["register"] == 0x79
    assert any(t["reg_name"] == "REPL_PL" for t in txs)
    assert r["summary"]["transactions_incomplete"] == 1
    print("PASS er04_anchored_sequences_and_overwritten_incomplete")


def test_incomplete_at_eof_is_preserved():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.00, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())
    txs = r["mailbox_transactions"]
    assert len(txs) == 1, txs
    assert txs[0]["complete"] is False
    assert txs[0]["reason"] == "missing_er04_at_eof"
    assert txs[0]["command"] is None
    assert txs[0]["register"] == 0x79 and txs[0]["value"] == 5
    assert len(txs[0]["raw_events"]) == 2
    assert "incomplete_transaction" in r["quality"]["flags"]
    print("PASS incomplete_at_eof_is_preserved")


def test_interleaved_pids_and_daemon_exec_context():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    # Two WAK-candidate sequences from different pids interleaved.
    lines += ec_line("kworker/0:1", 900, 120.00, 5, 0x79, ret=0)
    lines += ec_line("kworker/1:2", 901, 120.01, 5, 0xCA, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 6, 5, ret=0)
    lines += ec_line("kworker/1:2", 901, 120.03, 6, 17, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.04, 7, 0, ret=0)
    lines += ec_line("kworker/1:2", 901, 120.05, 7, 0, ret=0)
    # Daemon sv pid 852 opens exec_op and performs mailbox writes inside it.
    lines.append(exec_entry(852, 123.00, kind=3, arg=181, reg=0x79, lo=5))
    lines += ec_line("sv", 852, 123.01, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 123.02, 4, 0xB5, ret=0)
    lines += ec_line("sv", 852, 123.03, 4, 0xB5, ret=0)
    lines += ec_line("sv", 852, 123.04, 6, 5, ret=0)
    lines += ec_line("sv", 852, 123.05, 7, 0, ret=0)
    lines.append(exec_ret(852, 123.10, "panasonic_ec_write_curve"))
    lines += ec_line("kworker/1:2", 901, 123.06, 4, 0xB5, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())

    txs = r["mailbox_transactions"]
    assert len(txs) == 3, [(t["pid"], t["reason"], t["register"]) for t in txs]
    by_pid = {}
    for t in txs:
        by_pid.setdefault(t["pid"], []).append(t)
    assert len(by_pid[900]) == 1 and by_pid[900][0]["register"] == 0x79
    assert by_pid[900][0]["source_class"] == "wak_candidate"
    assert len(by_pid[901]) == 1 and by_pid[901][0]["register"] == 0xCA
    assert by_pid[901][0]["source_class"] == "wak_candidate"
    assert len(by_pid[852]) == 1
    daemon_tx = by_pid[852][0]
    assert daemon_tx["complete"] is True
    assert daemon_tx["source_class"] == "daemon_op"
    assert daemon_tx["matched_exec_op"]["caller"] == "panasonic_ec_write_curve"
    assert any("same_pid_exec_op_interval" in x for x in daemon_tx["attribution_reasons"])
    assert r["summary"]["wak_candidates"] == 2
    assert r["summary"]["daemon_mailbox_transactions"] == 1
    print("PASS interleaved_pids_and_daemon_exec_context")


def test_unattributed_outside_resume_window():
    mod = load_parser()
    # No pm_notify window at all.
    lines = [marker_line()]
    lines += ec_line("kworker/0:1", 900, 120.0, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.03, 4, 0xB5, ret=0)
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())
    tx = r["mailbox_transactions"][0]
    assert tx["source_class"] == "unattributed_ec_write", tx
    assert r["summary"]["wak_candidates"] == 0
    assert "missing_resume_window" in r["quality"]["flags"]
    print("PASS unattributed_outside_resume_window")


def test_multibyte_bits_expansion():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    val = 0xB5 | (0x79 << 8) | (5 << 16) | (0 << 24)
    lines += ec_line("kworker/0:1", 900, 120.0, 4, val, bits=32, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())
    assert r["summary"]["mailbox_writes_expanded"] == 4
    txs = r["mailbox_transactions"]
    assert len(txs) == 1, txs
    tx = txs[0]
    assert tx["complete"] is True
    assert tx["command"] == 0xB5
    assert tx["register"] == 0x79 and tx["value"] == 5 and tx["extra"] == 0
    assert tx["source_class"] == "wak_candidate"
    assert len(tx["raw_events"]) == 1
    print("PASS multibyte_bits_expansion")


def test_handler_return_quality_and_missing_ret():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.00, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.03, 4, 0xB5, ret=0x3003)
    lines.append(pm_line(24840, 130.0, 4))
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())
    tx = r["mailbox_transactions"][0]
    assert tx["handler_ret_known"] is True
    assert tx["handler_ret_nonzero"] is True
    assert "acpi_handler_error" in tx["quality_flags"]
    assert "acpi_handler_error" in r["quality"]["flags"]

    # Entry without a return probe: keep the transaction but flag unknown status.
    lines2 = [marker_line(), pm_line(24840, 110.0, 3)]
    lines2 += ec_line("kworker/0:1", 900, 120.00, 5, 0x79, ret=None)
    lines2 += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=None)
    lines2 += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=None)
    lines2 += ec_line("kworker/0:1", 900, 120.03, 4, 0xB5, ret=None)
    lines2.append(pm_line(24840, 130.0, 4))
    r2 = mod.analyze("\n".join(lines2) + "\n", meta_ok())
    tx2 = r2["mailbox_transactions"][0]
    assert tx2["handler_ret_known"] is False
    assert "handler_status_unknown" in tx2["quality_flags"]
    assert "ec_space_ret_missing_for_entry" in r2["quality"]["flags"]
    print("PASS handler_return_quality_and_missing_ret")


def test_timestamp_anomaly_and_clock_mismatch():
    mod = load_parser()
    lines = [marker_line(wall=1000.0, boot=100.0), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.0, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.03, 4, 0xB5, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    # Out-of-order event after the resume marker.
    lines.append(tl("stray", 777, 105.0, "pm_notify", "action=99"))
    meta = "\n".join(
        [
            "trace_clock=boot",
            "cal_wall=2000.000000",
            "cal_boot=100.000000",
        ]
    )
    r = mod.analyze("\n".join(lines) + "\n", meta)
    assert r["quality"]["clock"]["status"] == "mismatch", r["quality"]["clock"]
    assert "clock_calibration_mismatch" in r["quality"]["flags"]
    assert r["quality"]["timestamp_anomalies"], r["quality"]
    assert "non_monotonic_timestamp" in r["quality"]["flags"]
    # Parsing still completed and kept the transaction.
    assert r["summary"]["transactions_total"] == 1
    assert r["mailbox_transactions"][0]["complete"] is True
    print("PASS timestamp_anomaly_and_clock_mismatch")


def test_cli_json_output():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.0, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.03, 4, 0xB5, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    with tempfile.TemporaryDirectory() as td:
        trace = Path(td) / "trace.txt"
        meta = Path(td) / "meta.txt"
        trace.write_text("\n".join(lines) + "\n")
        meta.write_text(meta_ok() + "\n")
        out = subprocess.check_output(
            [
                sys.executable,
                str(PARSER_PATH),
                "--trace",
                str(trace),
                "--meta",
                str(meta),
                "--json",
                "-",
            ],
            text=True,
        )
        data = json.loads(out)
        assert data["summary"]["wak_candidates"] == 1
        assert data["mailbox_transactions"][0]["register"] == 0x79
    print("PASS cli_json_output")


def test_non_b5_er04_is_preserved_but_not_a_transaction():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.0, 4, 0xAA, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())
    assert r["mailbox_transactions"] == [], r["mailbox_transactions"]
    assert r["summary"]["unexpected_er04_writes"] == 1
    assert r["summary"]["wak_candidates"] == 0
    uw = r["unexpected_ec_writes"][0]
    assert uw["value"] == 0xAA and uw["value_hex"] == "0xaa"
    assert uw["source_class"] == "unexpected_er04_write"
    assert uw["reason"] == "non_b5_er04_write"
    assert uw["raw"]
    assert "unexpected_er04_write" in r["quality"]["flags"]

    # A non-B5 ER04 during a B5-anchored transaction preserves it incomplete.
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.0, 4, 0xB5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 5, 0xCA, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 4, 0xAA, ret=0)
    # Pre-ER04 fields interrupted by a non-B5 ER04 are also preserved.
    lines += ec_line("kworker/0:2", 901, 121.0, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:2", 901, 121.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:2", 901, 121.02, 4, 0xCC, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    r2 = mod.analyze("\n".join(lines) + "\n", meta_ok())
    txs = r2["mailbox_transactions"]
    assert len(txs) == 2, txs
    reasons = sorted(tx["reason"] for tx in txs)
    assert reasons == ["er04_non_b5_overwrote_command", "non_b5_er04_intervened"], reasons
    assert all(tx["complete"] is False for tx in txs)
    assert [u["value"] for u in r2["unexpected_ec_writes"]] == [0xAA, 0xCC]
    print("PASS non_b5_er04_is_preserved_but_not_a_transaction")


def test_orphan_and_nested_ec_space_returns():
    mod = load_parser()
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    # Orphan return with no entry.
    lines.append(
        tl(
            "kworker/0:1",
            900,
            119.0,
            "ec_space_ret",
            "(acpi_ec_space_handler+0x60/0x60 [vmlinux] <- acpi_ec_space_handler) ret=0",
        )
    )
    # Nested entries before any return: both entries share one pid stack.
    lines.append(
        tl(
            "kworker/0:1",
            900,
            120.0,
            "ec_space",
            "(acpi_ec_space_handler+0x0/0x60 [vmlinux]) function=1 addr=5 bits=8 val=0x79",
        )
    )
    lines.append(
        tl(
            "kworker/0:1",
            900,
            120.01,
            "ec_space",
            "(acpi_ec_space_handler+0x0/0x60 [vmlinux]) function=1 addr=6 bits=8 val=5",
        )
    )
    lines.append(
        tl(
            "kworker/0:1",
            900,
            120.02,
            "ec_space_ret",
            "(acpi_ec_space_handler+0x60/0x60 [vmlinux] <- acpi_ec_space_handler) ret=0",
        )
    )
    lines.append(
        tl(
            "kworker/0:1",
            900,
            120.03,
            "ec_space_ret",
            "(acpi_ec_space_handler+0x60/0x60 [vmlinux] <- acpi_ec_space_handler) ret=0",
        )
    )
    # Third entry deliberately has no return event.
    lines.append(
        tl(
            "kworker/0:1",
            900,
            120.04,
            "ec_space",
            "(acpi_ec_space_handler+0x0/0x60 [vmlinux]) function=1 addr=7 bits=8 val=0",
        )
    )
    lines.append(pm_line(24840, 130.0, 4))
    r = mod.analyze("\n".join(lines) + "\n", meta_ok())
    flags = r["quality"]["flags"]
    assert "orphan_ec_space_ret" in flags
    assert "nested_ec_space_entries" in flags
    assert "ec_space_ret_missing_for_entry" in flags
    assert len(r["quality"]["orphan_ec_space_rets"]) == 1
    assert len(r["quality"]["nested_ec_space_entries"]) == 1
    assert r["quality"]["nested_ec_space_entries"][0]["open_depth"] == 1
    assert r["quality"]["ec_quality"]["ec_entries_missing_ret"] == 1
    # The missing return must not be reported as a successful handler return.
    for tx in r["mailbox_transactions"]:
        if any(w["line_no"] == 8 for w in tx["raw_events"]):
            assert "handler_status_unknown" in tx["quality_flags"] or tx["complete"] is False
    print("PASS orphan_and_nested_ec_space_returns")


def make_fake_tracefs(base):
    root = Path(base) / "tracing"
    (root / "instances").mkdir(parents=True)
    sr = root / "events" / "power" / "suspend_resume"
    sr.mkdir(parents=True)
    (sr / "enable").write_text("0\n")
    (sr / "filter").write_text("")
    (root / "kprobe_events").write_text("")
    (root / "trace_clock").write_text("local\n")
    (root / "trace").write_text("GLOBAL_TRACE_SENTINEL\n")
    (root / "available_filter_functions").write_text(
        "acpi_ec_space_handler\n"
        "panasonic_ec_exec_op [panasonic_ec]\n"
        "panasonic_ec_pm_notify [panasonic_ec]\n"
    )
    return root


def test_enable_stop_lifecycle_cleans_probes_and_instance():
    if platform.machine() != "x86_64":
        print("SKIP enable_stop_lifecycle_cleans_probes_and_instance (non-x86_64)")
        return
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        out = Path(td) / "out"
        env = observe_env()
        proc = subprocess.run(
            observe_cmd(root, "--enable", "--out", str(out), "--tag", "lifecycle"),
            text=True,
            capture_output=True,
            env=env,
        )
        assert proc.returncode == 0, proc.stdout + proc.stderr
        assert "armed WAK observation" in proc.stdout

        state_text = (out / "wakobs_state.env").read_text()
        created_lines = [
            line for line in state_text.splitlines() if line.startswith("CREATED_PROBES=")
        ]
        assert created_lines == [
            "CREATED_PROBES=ec_space ec_space_ret exec_op exec_op_ret pm_notify"
        ], created_lines
        group = [
            line.split("=", 1)[1]
            for line in state_text.splitlines()
            if line.startswith("GROUP=")
        ][0]

        kp = (root / "kprobe_events").read_text()
        defs = [line for line in kp.splitlines() if line.strip()]
        assert len(defs) == 5, kp
        for ev in ("ec_space", "ec_space_ret", "exec_op", "exec_op_ret", "pm_notify"):
            assert f"{group}/{ev}" in kp, (group, ev, kp)
        inst_dirs = list((root / "instances").iterdir())
        assert len(inst_dirs) == 1
        inst = inst_dirs[0]
        assert (inst / "trace_clock").read_text().strip() == "boot"
        assert (inst / "tracing_on").read_text().strip() == "1"
        assert (root / "trace").read_text() == "GLOBAL_TRACE_SENTINEL\n"
        assert (root / "trace_clock").read_text() == "local\n"

        proc2 = subprocess.run(
            observe_cmd(root, "--stop", "--out", str(out)),
            text=True,
            capture_output=True,
            env=env,
        )
        assert proc2.returncode == 0, proc2.stdout + proc2.stderr
        assert "cleanup_verified=yes" in proc2.stdout
        state2 = (out / "wakobs_state.env").read_text()
        assert "STOPPED=1" in state2.splitlines()
        assert "CLEANUP_VERIFIED=yes" in state2.splitlines()
        assert len([l for l in state2.splitlines() if l.startswith("CREATED_PROBES=")]) == 1
        assert (root / "kprobe_events").read_text().strip() == "", (
            root / "kprobe_events"
        ).read_text()
        assert list((root / "instances").iterdir()) == []
        assert (out / "trace.txt").is_file()
        assert (root / "trace").read_text() == "GLOBAL_TRACE_SENTINEL\n"
        assert (root / "trace_clock").read_text() == "local\n"
        assert (root / "events" / "power" / "suspend_resume" / "enable").read_text().strip() == "0"
    print("PASS enable_stop_lifecycle_cleans_probes_and_instance")


def test_stop_cleanup_failure_keeps_stopped_zero_and_can_retry():
    if platform.machine() != "x86_64":
        print("SKIP stop_cleanup_failure_keeps_stopped_zero_and_can_retry (non-x86_64)")
        return
    real_mv = shutil.which("mv")
    assert real_mv
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        out = Path(td) / "out"
        env = observe_env()
        proc = subprocess.run(
            observe_cmd(root, "--enable", "--out", str(out), "--tag", "retry"),
            text=True,
            capture_output=True,
            env=env,
        )
        assert proc.returncode == 0, proc.stdout + proc.stderr
        inst = next((root / "instances").iterdir())
        (inst / "trace").write_text("CAPTURED_TRACE\n")

        # Intercept only mv targeting kprobe_events; state file updates still work.
        fakebin = Path(td) / "fakebin"
        fakebin.mkdir()
        fake_mv = fakebin / "mv"
        fake_mv.write_text(
            "#!/usr/bin/env bash\n"
            "for a in \"$@\"; do\n"
            "  case \"$a\" in *kprobe_events) exit 1;; esac\n"
            "done\n"
            f"exec {real_mv} \"$@\"\n"
        )
        fake_mv.chmod(0o755)
        bad_env = dict(env)
        bad_env["PATH"] = str(fakebin) + os.pathsep + os.environ.get("PATH", "")

        proc1 = subprocess.run(
            observe_cmd(root, "--stop", "--out", str(out)),
            text=True,
            capture_output=True,
            env=bad_env,
        )
        assert proc1.returncode != 0, proc1.stdout + proc1.stderr
        assert "cleanup_verified=no" in proc1.stdout
        state1 = (out / "wakobs_state.env").read_text().splitlines()
        assert "STOPPED=0" in state1, state1
        assert "CLEANUP_VERIFIED=no" in state1, state1
        assert "wakobs_" in (root / "kprobe_events").read_text()
        assert (out / "trace.txt").read_text() == "CAPTURED_TRACE\n"

        proc2 = subprocess.run(
            observe_cmd(root, "--stop", "--out", str(out)),
            text=True,
            capture_output=True,
            env=env,
        )
        assert proc2.returncode == 0, proc2.stdout + proc2.stderr
        assert "cleanup_verified=yes" in proc2.stdout
        state2 = (out / "wakobs_state.env").read_text().splitlines()
        assert "STOPPED=1" in state2, state2
        assert "CLEANUP_VERIFIED=yes" in state2, state2
        assert (root / "kprobe_events").read_text().strip() == ""
        assert list((root / "instances").iterdir()) == []
        assert (out / "trace.txt").read_text() == "CAPTURED_TRACE\n"
        meta_lines = (out / "meta.txt").read_text().splitlines()
        assert len([l for l in meta_lines if l.startswith("stop_time_wall=")]) == 1
    print("PASS stop_cleanup_failure_keeps_stopped_zero_and_can_retry")


def test_probe_self_test_in_fake_root_checks_format_and_cleans():
    if platform.machine() != "x86_64":
        print("SKIP probe_self_test_in_fake_root_checks_format_and_cleans (non-x86_64)")
        return
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        env = observe_env()
        proc = subprocess.run(
            observe_cmd(root, "--probe-self-test"),
            text=True,
            capture_output=True,
            env=env,
        )
        assert proc.returncode == 0, proc.stdout + proc.stderr
        assert "probe_self_test_status=OK" in proc.stdout
        assert "cleanup_verified=yes" in proc.stdout
        assert "trace_enabled=no suspend_triggered=no" in proc.stdout
        assert (root / "kprobe_events").read_text().strip() == ""
        events_dir = root / "events"
        groups = [p for p in events_dir.iterdir() if p.name.startswith("wakobs_")]
        assert groups == [], groups
        assert (root / "trace").read_text() == "GLOBAL_TRACE_SENTINEL\n"
        assert (root / "trace_clock").read_text() == "local\n"
        assert list((root / "instances").iterdir()) == []
    print("PASS probe_self_test_in_fake_root_checks_format_and_cleans")


def test_dry_run_is_read_only():
    if platform.machine() != "x86_64":
        print("SKIP dry_run_is_read_only (non-x86_64 host)")
        return
    with tempfile.TemporaryDirectory() as td:
        root = Path(td) / "tracing"
        (root / "instances").mkdir(parents=True)
        (root / "events" / "power" / "suspend_resume").mkdir(parents=True)
        (root / "kprobe_events").write_text("")
        (root / "trace_clock").write_text("local\n")
        (root / "available_filter_functions").write_text(
            "acpi_ec_space_handler\n"
            "panasonic_ec_exec_op [panasonic_ec]\n"
            "panasonic_ec_pm_notify [panasonic_ec]\n"
        )
        out = Path(td) / "out"
        env = observe_env()
        proc = subprocess.run(
            observe_cmd(root, "--dry-run", "--out", str(out)),
            text=True,
            capture_output=True,
            env=env,
        )
        assert proc.returncode == 0, proc.stdout + proc.stderr
        assert "does not test kprobe registration" in proc.stdout
        assert "dry_run_status=OK" in proc.stdout
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []
        assert not out.exists()
        assert (root / "trace_clock").read_text() == "local\n"
    print("PASS dry_run_is_read_only")


def observe_env(env_extra=None):
    env = dict(os.environ)
    env.pop("WAK_TRACE_ROOT", None)
    if env_extra:
        env.update(env_extra)
    return env


def observe_cmd(root, *args):
    return ["bash", str(OBSERVE_PATH), "--fake-trace-root", str(root), *args]


def run_observe(root, *args, env_extra=None):
    return subprocess.run(
        observe_cmd(root, *args),
        text=True,
        capture_output=True,
        env=observe_env(env_extra),
    )


def parse_state(path):
    return dict(
        line.split("=", 1) for line in path.read_text().splitlines() if "=" in line
    )


def replace_state_line(text, key, value):
    lines = []
    found = False
    for line in text.splitlines():
        if line.startswith(key + "="):
            lines.append(f"{key}={value}")
            found = True
        else:
            lines.append(line)
    assert found, key
    return "\n".join(lines) + "\n"


def setup_capture(td):
    root = make_fake_tracefs(td)
    out = Path(td) / "out"
    proc = run_observe(root, "--enable", "--out", str(out), "--tag", "sec")
    assert proc.returncode == 0, proc.stdout + proc.stderr
    state = parse_state(out / "wakobs_state.env")
    return root, out, state, state["GROUP"]


def assert_stop_rejected(root, out, victim=None, victim_text=None):
    kp_before = (root / "kprobe_events").read_text()
    inst_before = sorted(p.name for p in (root / "instances").iterdir())
    state_path = out / "wakobs_state.env"
    state_before = None
    if state_path.is_file() and not state_path.is_symlink():
        state_before = state_path.read_text()
    proc = run_observe(root, "--stop", "--out", str(out))
    assert proc.returncode != 0, proc.stdout + proc.stderr
    assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
    if victim is not None:
        assert victim.read_text() == victim_text
    assert (root / "kprobe_events").read_text() == kp_before
    assert sorted(p.name for p in (root / "instances").iterdir()) == inst_before
    if state_before is not None:
        assert state_path.read_text() == state_before
        assert "STOPPED=1" not in state_before.splitlines()


def assert_stop_ok(root, out):
    proc = run_observe(root, "--stop", "--out", str(out))
    assert proc.returncode == 0, proc.stdout + proc.stderr
    assert "cleanup_verified=yes" in proc.stdout
    state = (out / "wakobs_state.env").read_text().splitlines()
    assert "STOPPED=1" in state, state
    assert "CLEANUP_VERIFIED=yes" in state, state
    assert (root / "kprobe_events").read_text().strip() == ""
    assert list((root / "instances").iterdir()) == []
    assert (out / "trace.txt").is_file()


def test_f003_enable_rejects_unsafe_out_paths():
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        victim = Path(td) / "victim"
        victim.mkdir(mode=0o700)
        sentinel = victim / "keep.txt"
        sentinel.write_text("KEEP\n")
        link = Path(td) / "outlink"
        link.symlink_to(victim)
        proc = run_observe(root, "--enable", "--out", str(link), "--tag", "x")
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert sorted(p.name for p in victim.iterdir()) == ["keep.txt"]
        assert sentinel.read_text() == "KEEP\n"
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []
        link.unlink()

        realparent = Path(td) / "realparent"
        realparent.mkdir(mode=0o700)
        mid = Path(td) / "mid"
        mid.symlink_to(realparent)
        proc = run_observe(root, "--enable", "--out", str(mid / "out"), "--tag", "x")
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert not (realparent / "out").exists()
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []
        mid.unlink()

        out755 = Path(td) / "out755"
        out755.mkdir()
        out755.chmod(0o755)
        proc = run_observe(root, "--enable", "--out", str(out755), "--tag", "x")
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert not (out755 / "wakobs_state.env").exists()
        assert list(out755.iterdir()) == []
        assert (root / "kprobe_events").read_text() == ""

        if os.geteuid() == 0:
            outown = Path(td) / "outown"
            outown.mkdir(mode=0o700)
            os.chown(outown, 65534, 65534)
            proc = run_observe(root, "--enable", "--out", str(outown), "--tag", "x")
            assert proc.returncode != 0, proc.stdout + proc.stderr
            assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
            assert list(outown.iterdir()) == []
            assert (root / "kprobe_events").read_text() == ""

        outfile = Path(td) / "outfile"
        outfile.write_text("x")
        outfile.chmod(0o600)
        proc = run_observe(root, "--enable", "--out", str(outfile), "--tag", "x")
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert outfile.read_text() == "x"

        amb = Path(td) / "sub" / ".." / "outdots"
        proc = run_observe(root, "--enable", "--out", str(amb), "--tag", "x")
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert not (Path(td) / "outdots").exists()

        missing = Path(td) / "missing_out"
        proc = run_observe(root, "--stop", "--out", str(missing))
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert not missing.exists()
    print("PASS f003_enable_rejects_unsafe_out_paths")


def test_f003_new_out_permissions_and_output_files():
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        out = Path(td) / "out"
        proc = run_observe(root, "--enable", "--out", str(out), "--tag", "perms")
        assert proc.returncode == 0, proc.stdout + proc.stderr
        assert "armed WAK observation" in proc.stdout
        st = out.lstat()
        assert stat.S_ISDIR(st.st_mode)
        assert stat.S_IMODE(st.st_mode) == 0o700, oct(st.st_mode)
        assert st.st_uid == os.geteuid()
        for name in ("wakobs_state.env", "pre.txt", "meta.txt"):
            f = out / name
            lst = f.lstat()
            assert stat.S_ISREG(lst.st_mode), name
            assert not f.is_symlink(), name
            assert stat.S_IMODE(lst.st_mode) == 0o600, (name, oct(lst.st_mode))
            assert lst.st_uid == os.geteuid(), name
            assert lst.st_nlink == 1, name
        assert list(out.glob(".wakobs.*")) == []
        assert_stop_ok(root, out)
        for name in ("wakobs_state.env", "pre.txt", "meta.txt", "trace.txt", "post.txt"):
            f = out / name
            lst = f.lstat()
            assert stat.S_ISREG(lst.st_mode), name
            assert stat.S_IMODE(lst.st_mode) == 0o600, (name, oct(lst.st_mode))
            assert lst.st_uid == os.geteuid(), name
            assert lst.st_nlink == 1, name
        assert list(out.glob(".wakobs.*")) == []
    print("PASS f003_new_out_permissions_and_output_files")


def test_f003_enable_rejects_symlink_output_targets():
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        victim = Path(td) / "victim"
        victim.write_text("VICTIM\n")
        victim.chmod(0o600)
        for idx, name in enumerate(
            ("wakobs_state.env", "pre.txt", "meta.txt", "trace.txt", "post.txt")
        ):
            out = Path(td) / f"out_{idx}"
            out.mkdir(mode=0o700)
            (out / name).symlink_to(victim)
            proc = run_observe(root, "--enable", "--out", str(out), "--tag", "x")
            assert proc.returncode != 0, (name, proc.stdout + proc.stderr)
            assert "wak-observe:" in proc.stderr, (name, proc.stdout + proc.stderr)
            assert victim.read_text() == "VICTIM\n", name
            assert sorted(p.name for p in out.iterdir()) == [name], name
            assert (root / "kprobe_events").read_text() == "", name
            assert list((root / "instances").iterdir()) == [], name

        out = Path(td) / "out_dangling"
        out.mkdir(mode=0o700)
        missing_target = Path(td) / "no_such_victim"
        (out / "trace.txt").symlink_to(missing_target)
        proc = run_observe(root, "--enable", "--out", str(out), "--tag", "x")
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert not missing_target.exists()
        assert sorted(p.name for p in out.iterdir()) == ["trace.txt"]
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []
    print("PASS f003_enable_rejects_symlink_output_targets")


def test_f003_stop_rejects_tampered_state():
    # state is a symlink
    with tempfile.TemporaryDirectory() as td:
        root, out, state, _ = setup_capture(td)
        victim = Path(td) / "victim"
        victim.write_text("VICTIM\n")
        victim.chmod(0o600)
        sf = out / "wakobs_state.env"
        orig = sf.read_text()
        sf.unlink()
        sf.symlink_to(victim)
        assert_stop_rejected(root, out, victim, "VICTIM\n")
        sf.unlink()
        sf.write_text(orig)
        sf.chmod(0o600)
        assert_stop_ok(root, out)
        assert victim.read_text() == "VICTIM\n"

    # state permissions wrong
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        sf = out / "wakobs_state.env"
        sf.chmod(0o644)
        assert_stop_rejected(root, out)
        sf.chmod(0o600)
        assert_stop_ok(root, out)

    # state replaced by a directory (non-regular)
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        sf = out / "wakobs_state.env"
        orig = sf.read_text()
        sf.unlink()
        sf.mkdir(mode=0o700)
        assert_stop_rejected(root, out)
        sf.rmdir()
        sf.write_text(orig)
        sf.chmod(0o600)
        assert_stop_ok(root, out)

    # state OUT_DIR redirects to another directory
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        other = Path(td) / "other"
        other.mkdir(mode=0o700)
        sf = out / "wakobs_state.env"
        orig = sf.read_text()
        sf.write_text(replace_state_line(orig, "OUT_DIR", str(other)))
        sf.chmod(0o600)
        assert_stop_rejected(root, out)
        sf.write_text(orig)
        sf.chmod(0o600)
        assert_stop_ok(root, out)

    # invalid INSTANCE / GROUP / CREATED_PROBES token
    for key, bad in (
        ("INSTANCE", "evil_instance"),
        ("GROUP", "notwakobs_x"),
        ("CREATED_PROBES", "ec_space ../../escape"),
    ):
        with tempfile.TemporaryDirectory() as td:
            root, out, _, _ = setup_capture(td)
            sf = out / "wakobs_state.env"
            orig = sf.read_text()
            sf.write_text(replace_state_line(orig, key, bad))
            sf.chmod(0o600)
            assert_stop_rejected(root, out)
            sf.write_text(orig)
            sf.chmod(0o600)
            assert_stop_ok(root, out)
            _ = root
    print("PASS f003_stop_rejects_tampered_state")


def test_f003_stop_rejects_unsafe_targets():
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        victim = Path(td) / "victim"
        victim.write_text("VICTIM\n")
        victim.chmod(0o600)
        saved = {}
        for name in ("meta.txt", "trace.txt", "post.txt"):
            f = out / name
            saved[name] = f.read_text() if f.exists() else None
            if f.exists() or f.is_symlink():
                f.unlink()
            f.symlink_to(victim)
            assert_stop_rejected(root, out, victim, "VICTIM\n")
            f.unlink()
            if saved[name] is not None:
                f.write_text(saved[name])
                f.chmod(0o600)
        assert_stop_ok(root, out)
        assert victim.read_text() == "VICTIM\n"

    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        for name in ("meta.txt", "trace.txt", "post.txt"):
            f = out / name
            original = f.read_text() if f.exists() else None
            if original is None:
                f.write_text("")
            f.chmod(0o644)
            assert_stop_rejected(root, out)
            if original is None:
                f.unlink()
            else:
                f.chmod(0o600)
        assert_stop_ok(root, out)

    # hard-linked meta target (nlink != 1) is also rejected
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        meta = out / "meta.txt"
        extra_link = Path(td) / "meta-link"
        os.link(meta, extra_link)
        assert_stop_rejected(root, out)
        extra_link.unlink()
        assert_stop_ok(root, out)
    print("PASS f003_stop_rejects_unsafe_targets")


def test_f003_dry_run_rejects_symlink_out():
    if platform.machine() != "x86_64":
        print("SKIP f003_dry_run_rejects_symlink_out (non-x86_64 host)")
        return
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        victim = Path(td) / "victim"
        victim.mkdir(mode=0o700)
        sentinel = victim / "keep"
        sentinel.write_text("KEEP\n")
        link = Path(td) / "outlink"
        link.symlink_to(victim)
        proc = run_observe(root, "--dry-run", "--out", str(link))
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "symlink" in proc.stderr.lower() or "wak-observe:" in proc.stderr
        assert sorted(p.name for p in victim.iterdir()) == ["keep"]
        assert sentinel.read_text() == "KEEP\n"
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []
    print("PASS f003_dry_run_rejects_symlink_out")


def run_observe_raw(args, env_extra=None):
    return subprocess.run(
        ["bash", str(OBSERVE_PATH), *args],
        text=True,
        capture_output=True,
        env=observe_env(env_extra),
    )


def test_f005_normal_mode_rejects_non_tracefs_root():
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        out = Path(td) / "out"
        for mode_args in (
            ("--enable", "--out", str(out)),
            ("--dry-run", "--out", str(out)),
        ):
            proc = run_observe_raw(mode_args, env_extra={"WAK_TRACE_ROOT": str(root)})
            assert proc.returncode != 0, proc.stdout + proc.stderr
            assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
            assert "--fake-trace-root" in proc.stderr, proc.stderr
            assert not out.exists()
            assert (root / "kprobe_events").read_text() == ""
            assert list((root / "instances").iterdir()) == []
        proc = run_observe_raw(
            ["--fake-trace-root", str(root), "--dry-run", "--out", str(out)],
            env_extra={"WAK_TRACE_ROOT": str(root)},
        )
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stderr
        assert "cannot be combined" in proc.stderr, proc.stderr
        assert not out.exists()
    print("PASS f005_normal_mode_rejects_non_tracefs_root")


def test_f005_normal_mode_rejects_unsafe_trace_root():
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        link = Path(td) / "trace-link"
        link.symlink_to(root)
        out = Path(td) / "out"
        proc = run_observe_raw(
            ["--enable", "--out", str(out)],
            env_extra={"WAK_TRACE_ROOT": str(link)},
        )
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert not out.exists()
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []

    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        root.chmod(0o775)
        out = Path(td) / "out"
        proc = run_observe_raw(
            ["--enable", "--out", str(out)],
            env_extra={"WAK_TRACE_ROOT": str(root)},
        )
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert "writable" in proc.stderr or "mode" in proc.stderr, proc.stderr
        assert not out.exists()
        assert (root / "kprobe_events").read_text() == ""

    if os.geteuid() == 0:
        with tempfile.TemporaryDirectory() as td:
            root = make_fake_tracefs(td)
            os.chown(root, 65534, 65534)
            out = Path(td) / "out"
            proc = run_observe_raw(
                ["--enable", "--out", str(out)],
                env_extra={"WAK_TRACE_ROOT": str(root)},
            )
            assert proc.returncode != 0, proc.stdout + proc.stderr
            assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
            assert "owned by uid 0" in proc.stderr or "owner" in proc.stderr, proc.stderr
            assert not out.exists()
            assert (root / "kprobe_events").read_text() == ""
    print("PASS f005_normal_mode_rejects_unsafe_trace_root")


def test_f005_fake_root_rejects_unsafe_paths():
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        link = Path(td) / "fake-link"
        link.symlink_to(root)
        out = Path(td) / "out"
        proc = run_observe(link, "--enable", "--out", str(out))
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
        assert not out.exists()
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []

    for mode in (0o775, 0o777):
        with tempfile.TemporaryDirectory() as td:
            root = make_fake_tracefs(td)
            root.chmod(mode)
            out = Path(td) / "out"
            proc = run_observe(root, "--enable", "--out", str(out))
            assert proc.returncode != 0, (oct(mode), proc.stdout + proc.stderr)
            assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
            assert "writable" in proc.stderr or "mode" in proc.stderr, proc.stderr
            assert not out.exists()
            assert (root / "kprobe_events").read_text() == ""

    if os.geteuid() == 0:
        with tempfile.TemporaryDirectory() as td:
            root = make_fake_tracefs(td)
            os.chown(root, 65534, 65534)
            out = Path(td) / "out"
            proc = run_observe(root, "--enable", "--out", str(out))
            assert proc.returncode != 0, proc.stdout + proc.stderr
            assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
            assert "owned by uid" in proc.stderr or "owner" in proc.stderr, proc.stderr
            assert not out.exists()
            assert (root / "kprobe_events").read_text() == ""

    for key in ("kprobe_events", "instances", "events"):
        with tempfile.TemporaryDirectory() as td:
            root = make_fake_tracefs(td)
            victim_dir = Path(td) / "victim"
            victim_dir.mkdir(mode=0o700)
            victim_file = victim_dir / "keep"
            victim_file.write_text("KEEP\n")
            target = root / key
            if target.is_dir():
                shutil.rmtree(target)
            else:
                target.unlink()
            link_target = victim_dir if key in ("instances", "events") else victim_file
            target.symlink_to(link_target)
            out = Path(td) / "out"
            proc = run_observe(root, "--enable", "--out", str(out))
            assert proc.returncode != 0, (key, proc.stdout + proc.stderr)
            assert "wak-observe:" in proc.stderr, proc.stdout + proc.stderr
            assert not out.exists()
            assert victim_file.read_text() == "KEEP\n"
            assert sorted(p.name for p in victim_dir.iterdir()) == ["keep"]
    print("PASS f005_fake_root_rejects_unsafe_paths")


def make_fake_command(fakebin, name, real_cmd, fail_pattern):
    fakebin.mkdir(parents=True, exist_ok=True)
    path = fakebin / name
    path.write_text(
        "#!/usr/bin/env bash\n"
        'for a in "$@"; do\n'
        f'  case "$a" in {fail_pattern}) exit 1;; esac\n'
        "done\n"
        f'exec {real_cmd} "$@"\n'
    )
    path.chmod(0o755)
    return path


def break_suspend_resume_enable(root):
    en = root / "events" / "power" / "suspend_resume" / "enable"
    en.unlink()
    en.mkdir()
    return en


def fake_path_env(fakebin):
    return str(fakebin) + os.pathsep + os.environ.get("PATH", "")


def test_f004_enable_failure_partial_probe_cleanup_retry():
    real_mv = shutil.which("mv")
    assert real_mv
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        break_suspend_resume_enable(root)
        out = Path(td) / "out"
        fakebin = Path(td) / "fakebin"
        make_fake_command(fakebin, "mv", real_mv, "*kprobe_events")
        proc = run_observe(
            root,
            "--enable",
            "--out",
            str(out),
            "--tag",
            "f004",
            env_extra={"PATH": fake_path_env(fakebin)},
        )
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "enable failed; cleaning up" in proc.stderr, proc.stderr
        state = parse_state(out / "wakobs_state.env")
        assert state.get("STOPPED") == "0", state
        assert state.get("CLEANUP_VERIFIED") == "no", state
        err = state.get("CLEANUP_ERROR", "")
        assert err != "", state
        assert "\n" not in err
        group = state["GROUP"]
        kp = (root / "kprobe_events").read_text()
        for ev in ("ec_space", "ec_space_ret", "exec_op", "exec_op_ret", "pm_notify"):
            assert f"{group}/{ev}" in kp, (ev, kp)
        assert list((root / "instances").iterdir()) == []

        proc2 = run_observe(root, "--stop", "--out", str(out))
        assert proc2.returncode == 0, proc2.stdout + proc2.stderr
        assert "cleanup_verified=yes" in proc2.stdout
        state2 = parse_state(out / "wakobs_state.env")
        assert state2.get("STOPPED") == "1", state2
        assert state2.get("CLEANUP_VERIFIED") == "yes", state2
        assert state2.get("CLEANUP_ERROR", "") == "", state2
        assert state2.get("TRACE_CAPTURED") == "no", state2
        assert state2.get("CAPTURE_ERROR", "") == "", state2
        assert (root / "kprobe_events").read_text().strip() == ""
        assert list((root / "instances").iterdir()) == []
        assert (out / "trace.txt").is_file()
    print("PASS f004_enable_failure_partial_probe_cleanup_retry")


def test_f004_enable_failure_full_cleanup_marks_verified():
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        break_suspend_resume_enable(root)
        out = Path(td) / "out"
        proc = run_observe(root, "--enable", "--out", str(out), "--tag", "f004ok")
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "enable failed; cleaning up" in proc.stderr, proc.stderr
        state = parse_state(out / "wakobs_state.env")
        assert state.get("STOPPED") == "1", state
        assert state.get("CLEANUP_VERIFIED") == "yes", state
        assert state.get("CLEANUP_ERROR", "") == "", state
        assert (root / "kprobe_events").read_text() == ""
        assert list((root / "instances").iterdir()) == []
        assert list(out.glob(".wakobs.*")) == []
    print("PASS f004_enable_failure_full_cleanup_marks_verified")


def test_f004_enable_failure_instance_removal_retry():
    real_rmdir = shutil.which("rmdir")
    assert real_rmdir
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        break_suspend_resume_enable(root)
        out = Path(td) / "out"
        fakebin = Path(td) / "fakebin"
        make_fake_command(fakebin, "rmdir", real_rmdir, "*/instances/*")
        proc = run_observe(
            root,
            "--enable",
            "--out",
            str(out),
            "--tag",
            "f004inst",
            env_extra={"PATH": fake_path_env(fakebin)},
        )
        assert proc.returncode != 0, proc.stdout + proc.stderr
        state = parse_state(out / "wakobs_state.env")
        assert state.get("STOPPED") == "0", state
        assert state.get("CLEANUP_VERIFIED") == "no", state
        err = state.get("CLEANUP_ERROR", "")
        assert err != "", state
        assert "\n" not in err
        assert "instance" in err, err
        assert (root / "kprobe_events").read_text() == ""
        residual = list((root / "instances").iterdir())
        assert len(residual) == 1
        # Fake residual instance was emptied before failed rmdir; give it a
        # regular trace file as a real tracefs instance would have.
        (residual[0] / "trace").write_text("")

        proc2 = run_observe(root, "--stop", "--out", str(out))
        assert proc2.returncode == 0, proc2.stdout + proc2.stderr
        assert "cleanup_verified=yes" in proc2.stdout
        state2 = parse_state(out / "wakobs_state.env")
        assert state2.get("STOPPED") == "1", state2
        assert state2.get("CLEANUP_VERIFIED") == "yes", state2
        assert state2.get("CLEANUP_ERROR", "") == "", state2
        assert (root / "kprobe_events").read_text().strip() == ""
        assert list((root / "instances").iterdir()) == []
        assert (out / "trace.txt").is_file()
    print("PASS f004_enable_failure_instance_removal_retry")


def test_f004_enable_failure_before_meta_retry():
    real_mv = shutil.which("mv")
    real_rmdir = shutil.which("rmdir")
    assert real_mv and real_rmdir
    with tempfile.TemporaryDirectory() as td:
        root = make_fake_tracefs(td)
        out = Path(td) / "out"
        fakebin = Path(td) / "fakebin"
        make_fake_command(fakebin, "mv", real_mv, "*/pre.txt")
        make_fake_command(fakebin, "rmdir", real_rmdir, "*/instances/*")
        proc = run_observe(
            root,
            "--enable",
            "--out",
            str(out),
            "--tag",
            "f004pre",
            env_extra={"PATH": fake_path_env(fakebin)},
        )
        assert proc.returncode != 0, proc.stdout + proc.stderr
        state = parse_state(out / "wakobs_state.env")
        assert state.get("STOPPED") == "0", state
        assert state.get("CLEANUP_VERIFIED") == "no", state
        assert state.get("CLEANUP_ERROR", "") != "", state
        assert not (out / "meta.txt").exists()
        assert not (out / "pre.txt").exists()
        assert not (out / "trace.txt").exists()
        assert not (out / "post.txt").exists()
        residual = list((root / "instances").iterdir())
        assert len(residual) == 1
        (residual[0] / "trace").write_text("")

        proc2 = run_observe(root, "--stop", "--out", str(out))
        assert proc2.returncode == 0, proc2.stdout + proc2.stderr
        assert "cleanup_verified=yes" in proc2.stdout
        state2 = parse_state(out / "wakobs_state.env")
        assert state2.get("STOPPED") == "1", state2
        assert state2.get("CLEANUP_VERIFIED") == "yes", state2
        assert state2.get("CLEANUP_ERROR", "") == "", state2
        for name in ("meta.txt", "trace.txt", "post.txt"):
            f = out / name
            assert f.is_file(), name
            assert not f.is_symlink(), name
            assert stat.S_IMODE(f.lstat().st_mode) == 0o600, name
        assert list((root / "instances").iterdir()) == []
        assert (root / "kprobe_events").read_text().strip() == ""
    print("PASS f004_enable_failure_before_meta_retry")


def test_f004_stop_instance_removal_failure_retry():
    real_rmdir = shutil.which("rmdir")
    assert real_rmdir
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        inst = next((root / "instances").iterdir())
        (inst / "trace").write_text("CAPTURED_TRACE\n")
        fakebin = Path(td) / "fakebin"
        make_fake_command(fakebin, "rmdir", real_rmdir, "*/instances/*")
        proc = run_observe(
            root,
            "--stop",
            "--out",
            str(out),
            env_extra={"PATH": fake_path_env(fakebin)},
        )
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "cleanup_verified=no" in proc.stdout
        state1 = parse_state(out / "wakobs_state.env")
        assert state1.get("STOPPED") == "0", state1
        assert state1.get("CLEANUP_VERIFIED") == "no", state1
        err = state1.get("CLEANUP_ERROR", "")
        assert err != "" and "\n" not in err
        assert "instance" in err, err
        assert (root / "kprobe_events").read_text().strip() == ""
        residual = list((root / "instances").iterdir())
        assert len(residual) == 1
        (residual[0] / "trace").write_text("CAPTURED_TRACE\n")
        assert (out / "trace.txt").read_text() == "CAPTURED_TRACE\n"

        proc2 = run_observe(root, "--stop", "--out", str(out))
        assert proc2.returncode == 0, proc2.stdout + proc2.stderr
        assert "cleanup_verified=yes" in proc2.stdout
        state2 = parse_state(out / "wakobs_state.env")
        assert state2.get("STOPPED") == "1", state2
        assert state2.get("CLEANUP_VERIFIED") == "yes", state2
        assert state2.get("CLEANUP_ERROR", "") == "", state2
        assert list((root / "instances").iterdir()) == []
        assert (out / "trace.txt").read_text() == "CAPTURED_TRACE\n"
        assert (root / "kprobe_events").read_text().strip() == ""
    print("PASS f004_stop_instance_removal_failure_retry")


def remove_instance_dir(root):
    inst = next((root / "instances").iterdir())
    if (inst / "events").is_symlink():
        (inst / "events").unlink()
    shutil.rmtree(inst)
    return inst


def test_f006_stop_trace_source_failure_preserves_old_trace_and_retries():
    with tempfile.TemporaryDirectory() as td:
        root, out, _, group = setup_capture(td)
        inst = next((root / "instances").iterdir())
        trace_src = inst / "trace"
        if trace_src.is_file() or trace_src.is_symlink():
            trace_src.unlink()
        else:
            shutil.rmtree(trace_src)
        trace_src.mkdir()
        old_trace = out / "trace.txt"
        old_trace.write_text("OLD_TRACE\n")
        old_trace.chmod(0o600)
        kp_before = (root / "kprobe_events").read_text()
        assert group in kp_before

        proc = run_observe(root, "--stop", "--out", str(out))
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stderr
        assert old_trace.read_text() == "OLD_TRACE\n"
        st = parse_state(out / "wakobs_state.env")
        assert st.get("STOPPED") == "0", st
        assert st.get("CLEANUP_VERIFIED") == "no", st
        assert st.get("TRACE_CAPTURED") == "no", st
        err = st.get("CAPTURE_ERROR", "")
        assert err != "" and "\n" not in err, st
        assert (root / "kprobe_events").read_text() == kp_before
        assert len(list((root / "instances").iterdir())) == 1

        trace_src.rmdir()
        trace_src.write_text("NEW_TRACE\n")
        proc2 = run_observe(root, "--stop", "--out", str(out))
        assert proc2.returncode == 0, proc2.stdout + proc2.stderr
        assert "cleanup_verified=yes" in proc2.stdout
        st2 = parse_state(out / "wakobs_state.env")
        assert st2.get("STOPPED") == "1", st2
        assert st2.get("CLEANUP_VERIFIED") == "yes", st2
        assert st2.get("TRACE_CAPTURED") == "yes", st2
        assert st2.get("CAPTURE_ERROR", "") == "", st2
        assert old_trace.read_text() == "NEW_TRACE\n"
        assert (root / "kprobe_events").read_text().strip() == ""
        assert list((root / "instances").iterdir()) == []
    print("PASS f006_stop_trace_source_failure_preserves_old_trace_and_retries")


def test_f006_stop_rejects_symlink_instance_trace():
    with tempfile.TemporaryDirectory() as td:
        root, out, _, group = setup_capture(td)
        inst = next((root / "instances").iterdir())
        src = inst / "trace"
        victim = Path(td) / "victim"
        victim.write_text("VICTIM\n")
        if src.exists() or src.is_symlink():
            src.unlink()
        src.symlink_to(victim)
        old_trace = out / "trace.txt"
        old_trace.write_text("OLD_TRACE\n")
        old_trace.chmod(0o600)
        kp_before = (root / "kprobe_events").read_text()

        proc = run_observe(root, "--stop", "--out", str(out))
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-observe:" in proc.stderr, proc.stderr
        assert old_trace.read_text() == "OLD_TRACE\n"
        assert victim.read_text() == "VICTIM\n"
        st = parse_state(out / "wakobs_state.env")
        assert st.get("STOPPED") == "0", st
        assert st.get("CLEANUP_VERIFIED") == "no", st
        assert st.get("CAPTURE_ERROR", "") != "", st
        assert (root / "kprobe_events").read_text() == kp_before
        assert len(list((root / "instances").iterdir())) == 1
    print("PASS f006_stop_rejects_symlink_instance_trace")


def test_f006_stop_without_instance_creates_empty_trace_not_captured():
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        remove_instance_dir(root)
        assert not (out / "trace.txt").exists()

        proc = run_observe(root, "--stop", "--out", str(out))
        assert proc.returncode == 0, proc.stdout + proc.stderr
        assert "cleanup_verified=yes" in proc.stdout
        st = parse_state(out / "wakobs_state.env")
        assert st.get("STOPPED") == "1", st
        assert st.get("CLEANUP_VERIFIED") == "yes", st
        assert st.get("TRACE_CAPTURED") == "no", st
        assert st.get("CAPTURE_ERROR", "") == "", st
        trace = out / "trace.txt"
        assert trace.is_file() and not trace.is_symlink()
        assert trace.read_text() == ""
        assert stat.S_IMODE(trace.lstat().st_mode) == 0o600
        assert (root / "kprobe_events").read_text().strip() == ""
        assert list((root / "instances").iterdir()) == []
    print("PASS f006_stop_without_instance_creates_empty_trace_not_captured")


def test_f006_stop_without_instance_preserves_old_trace():
    with tempfile.TemporaryDirectory() as td:
        root, out, _, _ = setup_capture(td)
        remove_instance_dir(root)
        old_trace = out / "trace.txt"
        old_trace.write_text("OLD_TRACE\n")
        old_trace.chmod(0o600)

        proc = run_observe(root, "--stop", "--out", str(out))
        assert proc.returncode == 0, proc.stdout + proc.stderr
        assert "cleanup_verified=yes" in proc.stdout
        st = parse_state(out / "wakobs_state.env")
        assert st.get("STOPPED") == "1", st
        assert st.get("CLEANUP_VERIFIED") == "yes", st
        assert st.get("TRACE_CAPTURED") == "yes", st
        assert st.get("CAPTURE_ERROR", "") == "", st
        assert old_trace.read_text() == "OLD_TRACE\n"
        assert (root / "kprobe_events").read_text().strip() == ""
        assert list((root / "instances").iterdir()) == []
    print("PASS f006_stop_without_instance_preserves_old_trace")


def run_parser(args, timeout=10):
    return subprocess.run(
        [sys.executable, str(PARSER_PATH), *args],
        text=True,
        capture_output=True,
        timeout=timeout,
    )


def write_valid_parser_inputs(td):
    lines = [marker_line(), pm_line(24840, 110.0, 3)]
    lines += ec_line("kworker/0:1", 900, 120.0, 5, 0x79, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.01, 6, 5, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.02, 7, 0, ret=0)
    lines += ec_line("kworker/0:1", 900, 120.03, 4, 0xB5, ret=0)
    lines.append(pm_line(24840, 130.0, 4))
    trace = Path(td) / "trace.txt"
    meta = Path(td) / "meta.txt"
    trace.write_text("\n".join(lines) + "\n")
    meta.write_text(meta_ok() + "\n")
    return trace, meta


def test_f007_parser_rejects_unsafe_inputs():
    mod = load_parser()
    with tempfile.TemporaryDirectory() as td:
        trace, meta = write_valid_parser_inputs(td)

        victim = Path(td) / "victim.txt"
        victim.write_text(trace.read_text())
        trace_link = Path(td) / "trace-link.txt"
        trace_link.symlink_to(victim)
        proc = run_parser(["--trace", str(trace_link), "--meta", str(meta), "--json", "-"])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "symlink" in proc.stderr, proc.stderr
        assert proc.stdout == ""
        assert victim.read_text() == trace.read_text()

        meta_victim = Path(td) / "meta-victim.txt"
        meta_victim.write_text(meta.read_text())
        meta_link = Path(td) / "meta-link.txt"
        meta_link.symlink_to(meta_victim)
        proc = run_parser(["--trace", str(trace), "--meta", str(meta_link)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "symlink" in proc.stderr, proc.stderr
        assert proc.stdout == ""
        assert meta_victim.read_text() == meta.read_text()

        proc = run_parser(["--trace", td, "--meta", str(meta)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "non-regular" in proc.stderr, proc.stderr
        assert proc.stdout == ""

        fifo = Path(td) / "trace.fifo"
        os.mkfifo(fifo)
        proc = run_parser(["--trace", str(fifo), "--meta", str(meta)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "non-regular" in proc.stderr, proc.stderr
        assert proc.stdout == ""

        big_trace = Path(td) / "big-trace.txt"
        with open(big_trace, "wb") as f:
            f.truncate(mod.MAX_TRACE_BYTES + 1)
        proc = run_parser(["--trace", str(big_trace), "--meta", str(meta)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "size limit" in proc.stderr, proc.stderr
        assert proc.stdout == ""

        big_meta = Path(td) / "big-meta.txt"
        with open(big_meta, "wb") as f:
            f.truncate(mod.MAX_META_BYTES + 1)
        proc = run_parser(["--trace", str(trace), "--meta", str(big_meta)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "size limit" in proc.stderr, proc.stderr
        assert proc.stdout == ""
    print("PASS f007_parser_rejects_unsafe_inputs")


def test_f007_parser_json_output_safety():
    with tempfile.TemporaryDirectory() as td:
        trace, meta = write_valid_parser_inputs(td)

        victim = Path(td) / "victim.txt"
        victim.write_text("VICTIM\n")
        link = Path(td) / "out-link.json"
        link.symlink_to(victim)
        proc = run_parser(["--trace", str(trace), "--meta", str(meta), "--json", str(link)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "symlink" in proc.stderr, proc.stderr
        assert victim.read_text() == "VICTIM\n"
        assert list(Path(td).glob(".wak-parse-json.*")) == []

        outdir = Path(td) / "json-dir"
        outdir.mkdir()
        proc = run_parser(["--trace", str(trace), "--meta", str(meta), "--json", str(outdir)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "non-regular" in proc.stderr, proc.stderr
        assert list(Path(td).glob(".wak-parse-json.*")) == []

        existing = Path(td) / "report.json"
        existing.write_text("OLD\n")
        existing.chmod(0o644)
        proc = run_parser(["--trace", str(trace), "--meta", str(meta), "--json", str(existing)])
        assert proc.returncode == 0, proc.stdout + proc.stderr
        data = json.loads(existing.read_text())
        assert data["summary"]["wak_candidates"] == 1
        assert stat.S_IMODE(existing.lstat().st_mode) == 0o600
        assert list(Path(td).glob(".wak-parse-json.*")) == []

        missing = Path(td) / "missing" / "report.json"
        proc = run_parser(["--trace", str(trace), "--meta", str(meta), "--json", str(missing)])
        assert proc.returncode != 0, proc.stdout + proc.stderr
        assert "wak-parse:" in proc.stderr and "parent" in proc.stderr, proc.stderr
        assert proc.stdout == ""
        assert not missing.exists()
        assert list(Path(td).glob(".wak-parse-json.*")) == []
    print("PASS f007_parser_json_output_safety")


def main():
    tests = [
        test_complete_transaction_and_timeline,
        test_er04_anchored_sequences_and_overwritten_incomplete,
        test_incomplete_at_eof_is_preserved,
        test_interleaved_pids_and_daemon_exec_context,
        test_unattributed_outside_resume_window,
        test_multibyte_bits_expansion,
        test_handler_return_quality_and_missing_ret,
        test_timestamp_anomaly_and_clock_mismatch,
        test_non_b5_er04_is_preserved_but_not_a_transaction,
        test_orphan_and_nested_ec_space_returns,
        test_enable_stop_lifecycle_cleans_probes_and_instance,
        test_stop_cleanup_failure_keeps_stopped_zero_and_can_retry,
        test_probe_self_test_in_fake_root_checks_format_and_cleans,
        test_cli_json_output,
        test_dry_run_is_read_only,
        test_f003_enable_rejects_unsafe_out_paths,
        test_f003_new_out_permissions_and_output_files,
        test_f003_enable_rejects_symlink_output_targets,
        test_f003_stop_rejects_tampered_state,
        test_f003_stop_rejects_unsafe_targets,
        test_f003_dry_run_rejects_symlink_out,
        test_f005_normal_mode_rejects_non_tracefs_root,
        test_f005_normal_mode_rejects_unsafe_trace_root,
        test_f005_fake_root_rejects_unsafe_paths,
        test_f004_enable_failure_partial_probe_cleanup_retry,
        test_f004_enable_failure_full_cleanup_marks_verified,
        test_f004_enable_failure_instance_removal_retry,
        test_f004_enable_failure_before_meta_retry,
        test_f004_stop_instance_removal_failure_retry,
        test_f006_stop_trace_source_failure_preserves_old_trace_and_retries,
        test_f006_stop_rejects_symlink_instance_trace,
        test_f006_stop_without_instance_creates_empty_trace_not_captured,
        test_f006_stop_without_instance_preserves_old_trace,
        test_f007_parser_rejects_unsafe_inputs,
        test_f007_parser_json_output_safety,
    ]
    for test in tests:
        test()
    print(f"ALL {len(tests)} WAK PARSER TESTS PASSED")


if __name__ == "__main__":
    main()
