#!/usr/bin/env python3
import importlib.util, json, os, signal, subprocess, sys, tempfile, time
from pathlib import Path

SRC = Path(__file__).resolve().parents[1] / "ec/evidence/p6/onsite-step6i-load-script.py"

def load_module():
    spec = importlib.util.spec_from_file_location("step6i", SRC)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod

def pgid_alive(pgid):
    try:
        os.killpg(pgid, 0)
        return True
    except ProcessLookupError:
        return False

def test_start_load_cleans_partial_on_popen_failure():
    mod = load_module()
    real_popen = subprocess.Popen
    calls = {"n": 0}
    started = []
    def fake_popen(*a, **kw):
        calls["n"] += 1
        if calls["n"] >= 3:
            raise RuntimeError("injected Popen failure")
        p = real_popen([sys.executable, "-c", "import time; time.sleep(60)"], preexec_fn=os.setsid,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        started.append(p)
        return p
    mod.subprocess.Popen = fake_popen
    try:
        try:
            mod.start_load(5, 10)
            raise AssertionError("start_load should have raised")
        except Exception as e:
            assert "injected Popen failure" in str(e)
            # structured info attached for main() result recording
            assert len(e.start_load_procs) == 2
            assert len(e.start_load_pgids) == 2
            assert isinstance(e.start_load_cleanup_errors, list)
        time.sleep(0.3)
        leaked = []
        for p in started:
            try:
                pgid = os.getpgid(p.pid)
            except Exception:
                pgid = None
            alive_proc = (p.poll() is None)
            alive_pgid = pgid_alive(pgid) if pgid is not None else False
            if alive_proc or alive_pgid:
                leaked.append((p.pid, pgid, alive_proc, alive_pgid))
                try:
                    if pgid is not None: os.killpg(pgid, signal.SIGKILL)
                except Exception:
                    pass
                try:
                    p.kill(); p.wait(timeout=2)
                except Exception:
                    pass
        assert not leaked, f"leaked workers: {leaked}"
        assert len(started) == 2, started
        print("PASS start_load_cleans_partial_on_popen_failure started=", len(started))
    finally:
        mod.subprocess.Popen = real_popen

def test_start_load_cleans_when_getpgid_fails():
    mod = load_module()
    real_popen = subprocess.Popen
    real_getpgid = os.getpgid
    started = []
    def fake_popen(*a, **kw):
        p = real_popen([sys.executable, "-c", "import time; time.sleep(60)"], preexec_fn=os.setsid,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        started.append(p)
        return p
    def fake_getpgid(pid):
        # fail on second worker's getpgid
        if len(started) >= 2 and pid == started[-1].pid:
            raise OSError("injected getpgid failure")
        return real_getpgid(pid)
    mod.subprocess.Popen = fake_popen
    mod.os.getpgid = fake_getpgid
    try:
        try:
            mod.start_load(3, 10)
            raise AssertionError("start_load should have raised")
        except Exception as e:
            assert "injected getpgid failure" in str(e)
            # proc was appended before getpgid failed
            assert len(e.start_load_procs) == 2
            assert len(e.start_load_pgids) == 1
            assert isinstance(e.start_load_cleanup_errors, list)
        time.sleep(0.3)
        leaked = []
        for p in started:
            try:
                pgid = real_getpgid(p.pid)
            except Exception:
                pgid = None
            alive_proc = (p.poll() is None)
            alive_pgid = pgid_alive(pgid) if pgid is not None else False
            if alive_proc or alive_pgid:
                leaked.append((p.pid, pgid, alive_proc, alive_pgid))
                try:
                    if pgid is not None: os.killpg(pgid, signal.SIGKILL)
                except Exception:
                    pass
                try: p.kill(); p.wait(timeout=2)
                except Exception: pass
        assert not leaked, f"leaked workers: {leaked}"
        print("PASS start_load_cleans_when_getpgid_fails started=", len(started))
    finally:
        mod.subprocess.Popen = real_popen
        mod.os.getpgid = real_getpgid

def test_kill_pgid_records_unexpected_error():
    mod = load_module()
    real_killpg = os.killpg
    def fake_killpg(pgid, sig):
        raise PermissionError("injected")
    mod.os.killpg = fake_killpg
    try:
        errs = mod.kill_pgid(999999)
        assert len(errs) == 2, errs  # one per signal
        assert all("PermissionError" in e or "injected" in e for e in errs), errs
        print("PASS kill_pgid_records_unexpected_error errs=", errs)
    finally:
        mod.os.killpg = real_killpg

def test_kill_pgid_ignores_process_lookup():
    mod = load_module()
    real_killpg = os.killpg
    def fake_killpg(pgid, sig):
        raise ProcessLookupError()
    mod.os.killpg = fake_killpg
    try:
        errs = mod.kill_pgid(999999)
        assert errs == [], errs
        print("PASS kill_pgid_ignores_process_lookup")
    finally:
        mod.os.killpg = real_killpg

def test_discover_hwmon_selects_panasonic_ec_by_name():
    mod = load_module()
    with tempfile.TemporaryDirectory() as td:
        # Create several fake hwmon dirs; only one has name panasonic_ec
        d1 = os.path.join(td, "hwmon1"); os.makedirs(d1)
        d2 = os.path.join(td, "hwmon2"); os.makedirs(d2)
        d3 = os.path.join(td, "hwmon3"); os.makedirs(d3)
        open(os.path.join(d1, "name"), "w").write("nvme\n")
        open(os.path.join(d2, "name"), "w").write("panasonic_ec\n")
        open(os.path.join(d3, "name"), "w").write("coretemp\n")
        mod.HWMON_GLOB = os.path.join(td, "hwmon*")
        p, err = mod.discover_hwmon()
        assert p == d2, (p, err)
        assert err is None, err

        # ambiguous: two panasonic_ec
        open(os.path.join(d3, "name"), "w").write("panasonic_ec\n")
        p, err = mod.discover_hwmon()
        assert p is None
        assert err and "ambiguous" in err, err
        assert d2 in err and d3 in err, err

        # none
        open(os.path.join(d2, "name"), "w").write("other\n")
        open(os.path.join(d3, "name"), "w").write("other\n")
        p, err = mod.discover_hwmon()
        assert p is None
        assert err and "not_found" in err, err

        # missing name file is not a match
        os.remove(os.path.join(d2, "name"))
        p, err = mod.discover_hwmon()
        assert p is None
        assert err and "not_found" in err, err
    print("PASS discover_hwmon_selects_panasonic_ec_by_name")

def test_start_failure_writes_result_with_cleanup_info():
    mod = load_module()
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.jsonl")
        # fake procs with pids
        class FakeProc:
            def __init__(self, pid):
                self.pid = pid
            def poll(self):
                return 0
            def wait(self, timeout=None):
                return 0
        fake_procs = [FakeProc(111), FakeProc(222)]
        fake_pgids = [111, 222]
        fake_errs = ["killpg_sig15:111:injected"]

        def fake_start_load(workers, seconds):
            e = RuntimeError("boom")
            e.start_load_procs = list(fake_procs)
            e.start_load_pgids = list(fake_pgids)
            e.start_load_cleanup_errors = list(fake_errs)
            raise e

        mod.start_load = fake_start_load
        mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
        mod.read_state = lambda: (({"skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"IDLE","fan_duty_pct":0,
                                  "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                                  "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                                  "ppd_maybe":None,"on_battery":False,"ownership":None,
                                  "fan_control_mode":"auto","fan_gate_active":False}, {}), None)
        mod.read_hwmon = lambda hwm: {"pwm1": None, "pwm1_enable": None}
        real_sleep = time.sleep
        mod.time.sleep = lambda s: None
        old_argv = sys.argv[:]
        sys.argv = ["prog", "--workers", "2", "--seconds", "5", "--out", out, "--tag", "test"]
        try:
            try:
                mod.main()
            except SystemExit as e:
                # stop_reason is set -> exit(2)
                assert e.code == 2, e.code
        finally:
            sys.argv = old_argv
            mod.time.sleep = real_sleep

        assert os.path.exists(out), "result file not written"
        lines = open(out).read().strip().splitlines()
        assert len(lines) >= 2
        summary = json.loads(lines[-2].removeprefix("SUMMARY "))
        analysis = json.loads(lines[-1].removeprefix("ANALYSIS "))
        assert summary["stop_reason"] == "start_load_failed:boom"
        assert summary["pgids"] == fake_pgids
        assert summary["pids"] == [111, 222]
        assert "killpg_sig15:111:injected" in summary["cleanup_errors"]
        assert summary["samples"] == 0
        assert summary["hwmon_error"] is None
        assert summary["hwmon_path"] == "/fake/hwmonX"
        # control-mode fields present in schema even if no samples
        assert "fan_control_mode_values" in summary
        assert "fan_gate_active_values" in summary
        assert summary["fan_control_mode_counts"] == {}
        assert summary["fan_gate_active_counts"] == {}
        assert "hwmon_path" in summary
        print("PASS start_failure_writes_result_with_cleanup_info")


def test_hwmon_missing_or_ambiguous_does_not_start_load():
    mod = load_module()
    cases = [
        (None, "hwmon_not_found:panasonic_ec:glob=/fake:candidates=[]", "hwmon_not_found"),
        (None, "hwmon_ambiguous:panasonic_ec:matches=['/a','/b']", "hwmon_ambiguous"),
    ]
    for hwm, err, expected_reason in cases:
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            called = {"start_load": 0}
            def fake_start_load(workers, seconds):
                called["start_load"] += 1
                raise AssertionError("start_load must not be called when hwmon is missing/ambiguous")
            mod.start_load = fake_start_load
            mod.discover_hwmon = lambda hwm=hwm, err=err: (hwm, err)
            mod.read_state = lambda: (({"skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
                                      "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                                      "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                                      "ppd_maybe":None,"on_battery":False,"ownership":None,
                                      "fan_control_mode":"auto","fan_gate_active":False}, {}), None)
            mod.read_hwmon = lambda hwm: {"pwm1": None, "pwm1_enable": None}
            real_sleep = time.sleep
            mod.time.sleep = lambda s: None
            old_argv = sys.argv[:]
            sys.argv = ["prog", "--workers", "2", "--seconds", "5", "--out", out, "--tag", "t"]
            try:
                try:
                    mod.main()
                except SystemExit as e:
                    assert e.code == 2, e.code
            finally:
                sys.argv = old_argv
                mod.time.sleep = real_sleep
            assert called["start_load"] == 0, (expected_reason, called)
            assert os.path.exists(out), "result file not written"
            lines = open(out).read().strip().splitlines()
            summary = json.loads(lines[-2].removeprefix("SUMMARY "))
            analysis = json.loads(lines[-1].removeprefix("ANALYSIS "))
            assert summary["stop_reason"] == expected_reason, (expected_reason, summary["stop_reason"])
            assert summary["hwmon_error"] == err
            assert summary["hwmon_path"] == hwm
            assert summary["samples"] == 0
            assert summary["pgids"] == []
            assert summary["pids"] == []
            assert analysis["samples"] == 0
            print(f"PASS hwmon_missing_or_ambiguous_does_not_start_load case={expected_reason}")


def test_unsafe_control_mode_stops_load():
    mod = load_module()
    bad_modes = ["vendor_exit_pending", "firmware", "error", "stopped", "sensor_loss_cool", None, "unknown", ""]
    for bad_mode in bad_modes:
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            class FakeProc:
                def __init__(self, pid): self.pid = pid
                def poll(self): return 0
                def wait(self, timeout=None): return 0
            procs = [FakeProc(333)]
            pgids = [333]
            mod.start_load = lambda workers, seconds, _p=procs, _g=pgids: (list(_p), list(_g))
            mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
            mod.read_hwmon = lambda hwm: {"pwm1": "0", "pwm1_enable": "2"}
            calls = {"n": 0}
            def fake_read_state():
                calls["n"] += 1
                return (({
                    "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
                    "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                    "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                    "ppd_maybe":None,"on_battery":False,"ownership":None,
                    "fan_control_mode": bad_mode,
                    "fan_gate_active": False,
                }, {}), None)
            mod.read_state = fake_read_state
            real_sleep = time.sleep
            mod.time.sleep = lambda s: None
            old_argv = sys.argv[:]
            sys.argv = ["prog", "--workers", "1", "--seconds", "10", "--out", out, "--tag", "t"]
            try:
                try:
                    mod.main()
                except SystemExit as e:
                    assert e.code == 2, e.code
            finally:
                sys.argv = old_argv
                mod.time.sleep = real_sleep
            assert os.path.exists(out), "result file not written"
            lines = open(out).read().strip().splitlines()
            summary = json.loads(lines[-2].removeprefix("SUMMARY "))
            assert summary["stop_reason"].startswith("control_state:"), (bad_mode, summary["stop_reason"])
            assert "fan_control_mode" in summary["stop_reason"] or "phase" in summary["stop_reason"], (bad_mode, summary["stop_reason"])
            # should stop on first sample, not run full duration
            assert summary["samples"] == 1, (bad_mode, summary["samples"])
            # control mode recorded (summary values filter out None by schema)
            if bad_mode is None:
                assert summary["fan_control_mode_values"] == []
            else:
                assert summary["fan_control_mode_values"] == [str(bad_mode)]
            # cleanup was attempted for fake procs (no real processes, but fields present)
            assert summary["pgids"] == [333]
            print(f"PASS unsafe_control_mode_stops_load mode={bad_mode!r}")

    # phase not managed must also stop (even if mode is otherwise benign)
    bad_phases = ["firmware", "error", "stopped", None, "FIRMWARE"]
    for bad_phase in bad_phases:
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            class FakeProc:
                def __init__(self, pid): self.pid = pid
                def poll(self): return 0
                def wait(self, timeout=None): return 0
            procs = [FakeProc(444)]
            pgids = [444]
            mod.start_load = lambda workers, seconds, _p=procs, _g=pgids: (list(_p), list(_g))
            mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
            mod.read_hwmon = lambda hwm: {"pwm1": "0", "pwm1_enable": "2"}
            def fake_read_state():
                return (({
                    "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":bad_phase,"fan_duty_pct":0,
                    "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                    "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                    "ppd_maybe":None,"on_battery":False,"ownership":None,
                    "fan_control_mode":"auto_curve",
                    "fan_gate_active": False,
                }, {}), None)
            mod.read_state = fake_read_state
            real_sleep = time.sleep
            mod.time.sleep = lambda s: None
            old_argv = sys.argv[:]
            sys.argv = ["prog", "--workers", "1", "--seconds", "10", "--out", out, "--tag", "t"]
            try:
                try:
                    mod.main()
                except SystemExit as e:
                    assert e.code == 2, e.code
            finally:
                sys.argv = old_argv
                mod.time.sleep = real_sleep
            lines = open(out).read().strip().splitlines()
            summary = json.loads(lines[-2].removeprefix("SUMMARY "))
            assert summary["stop_reason"] == f"control_state:phase={bad_phase}", (bad_phase, summary["stop_reason"])
            assert summary["samples"] == 1
            print(f"PASS unsafe_control_mode_stops_load phase={bad_phase!r}")

def main():
    tests = [
        test_start_load_cleans_partial_on_popen_failure,
        test_start_load_cleans_when_getpgid_fails,
        test_kill_pgid_records_unexpected_error,
        test_kill_pgid_ignores_process_lookup,
        test_discover_hwmon_selects_panasonic_ec_by_name,
        test_start_failure_writes_result_with_cleanup_info,
        test_hwmon_missing_or_ambiguous_does_not_start_load,
        test_unsafe_control_mode_stops_load,
    ]
    failed = 0
    for t in tests:
        try:
            t()
        except Exception:
            failed += 1
            print("FAIL", t.__name__)
            import traceback; traceback.print_exc()
    if failed:
        print(f"RESULT: {failed}/{len(tests)} FAILED")
        return 1
    print(f"RESULT: {len(tests)}/{len(tests)} PASSED")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
