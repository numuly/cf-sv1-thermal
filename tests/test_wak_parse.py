#!/usr/bin/env python3
import importlib.util
import json
import os
import platform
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
        env = dict(os.environ, WAK_TRACE_ROOT=str(root))
        proc = subprocess.run(
            ["bash", str(OBSERVE_PATH), "--dry-run", "--out", str(out)],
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
        test_cli_json_output,
        test_dry_run_is_read_only,
    ]
    for test in tests:
        test()
    print(f"ALL {len(tests)} WAK PARSER TESTS PASSED")


if __name__ == "__main__":
    main()
