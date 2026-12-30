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
        mod.read_state = lambda: (({"skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
                                  "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                                  "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                                  "ppd_maybe":None,"on_battery":False,"ownership":"managed",
                                  "fan_control_mode":"auto_curve","fan_gate_active":False}, {}), None)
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

    def run_case(state_overrides, expected_reason, label):
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            start_calls = {"n": 0}
            def fake_start_load(workers, seconds):
                start_calls["n"] += 1
                raise AssertionError("start_load must not be called on preflight failure")
            mod.start_load = fake_start_load
            mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
            mod.read_hwmon = lambda hwm: {"pwm1": "0", "pwm1_enable": "2"}
            base = {
                "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
                "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                "ppd_maybe":None,"on_battery":False,"ownership":"managed",
                "fan_control_mode":"auto_curve",
                "fan_gate_active": False,
            }
            base.update(state_overrides)
            mod.read_state = lambda st=base: ((dict(st), {}), None)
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
            assert start_calls["n"] == 0, (label, start_calls)
            assert os.path.exists(out), "result file not written"
            lines = open(out).read().strip().splitlines()
            summary = json.loads(lines[-2].removeprefix("SUMMARY "))
            analysis = json.loads(lines[-1].removeprefix("ANALYSIS "))
            assert summary["stop_reason"] == expected_reason, (label, summary["stop_reason"])
            assert summary["samples"] == 0, (label, summary["samples"])
            assert summary["pgids"] == []
            assert summary["pids"] == []
            assert analysis["samples"] == 0
            print(f"PASS unsafe_control_mode_stops_load {label}")

    bad_modes = ["vendor_exit_pending", "firmware", "error", "stopped", "sensor_loss_cool", None, "unknown", "", "banana"]
    for bad_mode in bad_modes:
        run_case({"fan_control_mode": bad_mode}, f"control_state:fan_control_mode={bad_mode}", f"mode={bad_mode!r}")

    # missing fan_control_mode key entirely (preflight)
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.jsonl")
        start_calls = {"n": 0}
        def fake_start_load(workers, seconds):
            start_calls["n"] += 1
            raise AssertionError("start_load must not be called on preflight failure")
        mod.start_load = fake_start_load
        mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
        mod.read_hwmon = lambda hwm: {"pwm1": "0", "pwm1_enable": "2"}
        st = {
            "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
            "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
            "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
            "ppd_maybe":None,"on_battery":False,"ownership":"managed",
            "fan_gate_active": False,
        }  # fan_control_mode missing
        mod.read_state = lambda: ((dict(st), {}), None)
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
        assert start_calls["n"] == 0
        summary = json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
        assert summary["stop_reason"] == "control_state:fan_control_mode=None"
        assert summary["samples"] == 0
        print("PASS unsafe_control_mode_stops_load mode=<missing>")

    # phase not managed must also stop (even if mode is otherwise benign)
    bad_phases = ["firmware", "error", "stopped", None, "FIRMWARE"]
    for bad_phase in bad_phases:
        run_case({"phase": bad_phase}, f"control_state:phase={bad_phase}", f"phase={bad_phase!r}")

    # ownership not managed
    bad_ownerships = [None, "", "not_managed", "firmware", "vendor"]
    for bad_own in bad_ownerships:
        run_case({"ownership": bad_own}, f"control_state:ownership={bad_own}", f"ownership={bad_own!r}")

    # missing temps on preflight
    run_case({"skin_c": None}, "missing_temps: skin=None vr=45.0 die=60.0", "missing_temps_skin")
    run_case({"vr_c": None}, "missing_temps: skin=40.0 vr=None die=60.0", "missing_temps_vr")
    run_case({"die_c": None}, "missing_temps: skin=40.0 vr=45.0 die=None", "missing_temps_die")

def test_preflight_unsafe_initial_state_does_not_start_load():
    # Explicit prompt-required cases: unsafe initial state => no load start, result written, expected stop_reason.
    mod = load_module()
    cases = [
        ({"fan_control_mode": "vendor_exit_pending"}, "control_state:fan_control_mode=vendor_exit_pending"),
        ({"phase": "firmware"}, "control_state:phase=firmware"),
        ({"ownership": "not_managed"}, "control_state:ownership=not_managed"),
        ({"skin_c": None}, "missing_temps: skin=None vr=45.0 die=60.0"),
        ({"fan_control_mode": None}, "control_state:fan_control_mode=None"),  # missing/null
    ]
    for overrides, expected_reason in cases:
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            start_calls = {"n": 0}
            def fake_start_load(workers, seconds):
                start_calls["n"] += 1
                raise AssertionError("start_load must not be called on preflight failure")
            mod.start_load = fake_start_load
            mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
            mod.read_hwmon = lambda hwm: {"pwm1": "0", "pwm1_enable": "2"}
            base = {
                "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
                "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                "ppd_maybe":None,"on_battery":False,"ownership":"managed",
                "fan_control_mode":"auto_curve",
                "fan_gate_active": False,
            }
            base.update(overrides)
            mod.read_state = lambda st=base: ((dict(st), {}), None)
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
            assert start_calls["n"] == 0, (expected_reason, start_calls)
            lines = open(out).read().strip().splitlines()
            summary = json.loads(lines[-2].removeprefix("SUMMARY "))
            assert summary["stop_reason"] == expected_reason, (expected_reason, summary["stop_reason"])
            assert summary["samples"] == 0
            print(f"PASS preflight_unsafe_initial_state case={expected_reason}")


def test_runtime_unsafe_state_change_stops_and_cleans():
    mod = load_module()
    cases = [
        ({"ownership": "firmware"}, "control_state:ownership=firmware"),
        ({"fan_control_mode": "banana"}, "control_state:fan_control_mode=banana"),
    ]
    for overrides, expected_reason in cases:
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            class FakeProc:
                def __init__(self, pid):
                    self.pid = pid
                def poll(self):
                    return 0
                def wait(self, timeout=None):
                    return 0
            fake_procs = [FakeProc(111), FakeProc(222)]
            fake_pgids = [111, 222]
            start_calls = {"n": 0}
            def fake_start_load(workers, seconds):
                start_calls["n"] += 1
                return list(fake_procs), list(fake_pgids)
            base = {
                "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
                "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                "ppd_maybe":None,"on_battery":False,"ownership":"managed",
                "fan_control_mode":"auto_curve","fan_gate_active": False,
            }
            bad = dict(base)
            bad.update(overrides)
            seq = [dict(base), dict(bad), dict(bad)]  # preflight ok, then bad
            calls = {"i": 0}
            def fake_read_state():
                i = min(calls["i"], len(seq)-1)
                calls["i"] += 1
                return ((dict(seq[i]), {}), None)
            killed = []
            def fake_kill_pgid(pgid):
                killed.append(pgid)
                return []
            mod.start_load = fake_start_load
            mod.read_state = fake_read_state
            mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
            mod.read_hwmon = lambda hwm: {"pwm1": "0", "pwm1_enable": "2"}
            mod.kill_pgid = fake_kill_pgid
            mod.pgid_alive = lambda pgid: False
            real_sleep = time.sleep
            mod.time.sleep = lambda s: None
            old_argv = sys.argv[:]
            sys.argv = ["prog", "--workers", "2", "--seconds", "10", "--out", out, "--tag", "t"]
            try:
                try:
                    mod.main()
                except SystemExit as e:
                    assert e.code == 2, e.code
            finally:
                sys.argv = old_argv
                mod.time.sleep = real_sleep
            assert start_calls["n"] == 1, ("start_load should be called once", start_calls, expected_reason)
            lines = open(out).read().strip().splitlines()
            summary = json.loads(lines[-2].removeprefix("SUMMARY "))
            assert summary["stop_reason"] == expected_reason, (expected_reason, summary["stop_reason"])
            assert summary["samples"] >= 1
            assert summary["pgids"] == fake_pgids
            assert 111 in killed and 222 in killed, ("cleanup not attempted", killed, expected_reason)
            print(f"PASS runtime_unsafe_state_change_stops_and_cleans case={expected_reason}")


def test_invalid_or_overlimit_temps_fail_closed():
    mod = load_module()
    base = {
        "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
        "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
        "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
        "ppd_maybe":None,"on_battery":False,"ownership":"managed",
        "fan_control_mode":"auto_curve","fan_gate_active": False,
    }

    def run_preflight(state_overrides, expected_reason, expected_hard=False):
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            start_calls = {"n": 0}
            def fake_start_load(workers, seconds):
                start_calls["n"] += 1
                raise AssertionError("start_load must not be called")
            mod.start_load = fake_start_load
            mod.discover_hwmon = lambda: ("/fake/hwmonX", None)
            mod.read_hwmon = lambda hwm: {"pwm1": "0", "pwm1_enable": "2"}
            st = dict(base); st.update(state_overrides)
            mod.read_state = lambda s=st: ((dict(s), {}), None)
            real_sleep = time.sleep
            mod.time.sleep = lambda s: None
            old_argv = sys.argv[:]
            sys.argv = ["prog", "--workers", "1", "--seconds", "10", "--out", out, "--tag", "t"]
            try:
                try:
                    mod.main()
                except SystemExit as e:
                    assert e.code == 2
            finally:
                sys.argv = old_argv
                mod.time.sleep = real_sleep
            assert start_calls["n"] == 0, ("start_load called", expected_reason)
            summary = json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
            assert summary["stop_reason"] == expected_reason, (expected_reason, summary["stop_reason"])
            assert summary["samples"] == 0
            assert summary["hard"] is expected_hard, (expected_reason, summary["hard"])
            print(f"PASS invalid_or_overlimit_temps preflight {expected_reason}")

    # NaN/Inf/-Inf/non-number temps rejected before load.
    nan = float('nan')
    inf = float('inf')
    ninf = float('-inf')
    run_preflight({"skin_c": nan}, f"invalid_temps: skin={nan!r} vr=45.0 die=60.0")
    run_preflight({"vr_c": inf}, f"invalid_temps: skin=40.0 vr={inf!r} die=60.0")
    run_preflight({"die_c": ninf}, f"invalid_temps: skin=40.0 vr=45.0 die={ninf!r}")
    run_preflight({"skin_c": "41.0"}, "invalid_temps: skin='41.0' vr=45.0 die=60.0")
    run_preflight({"die_c": -50}, "invalid_temps: skin=40.0 vr=45.0 die=-50")
    run_preflight({"vr_c": 151}, "invalid_temps: skin=40.0 vr=151 die=60.0")

    # Already over limits before load => no load start.
    run_preflight({"vr_c": 52.0}, "hard: skin=40.0 vr=52.0 die=60.0", expected_hard=True)
    run_preflight({"skin_c": 43.0}, "hard: skin=43.0 vr=45.0 die=60.0", expected_hard=True)
    run_preflight({"die_c": 90.0}, "hard: skin=40.0 vr=45.0 die=90.0", expected_hard=True)
    run_preflight({"vr_c": 51.5}, "absolute: skin=40.0 vr=51.5 die=60.0", expected_hard=False)
    run_preflight({"skin_c": 42.5}, "absolute: skin=42.5 vr=45.0 die=60.0", expected_hard=False)

    # Runtime: NaN appears mid-run => stop and cleanup.
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.jsonl")
        class FakeProc:
            def __init__(self, pid): self.pid=pid
            def poll(self): return 0
            def wait(self, timeout=None): return 0
        fake_procs=[FakeProc(111), FakeProc(222)]
        fake_pgids=[111,222]
        start_calls={"n":0}
        def fake_start_load(workers, seconds): start_calls["n"]+=1; return list(fake_procs), list(fake_pgids)
        seq=[dict(base), dict(base, skin_c=float('nan')), dict(base)]
        calls={"i":0}
        def fake_read_state():
            i=min(calls["i"], len(seq)-1); calls["i"]+=1; return ((dict(seq[i]), {}), None)
        killed=[]
        mod.start_load=fake_start_load
        mod.read_state=fake_read_state
        mod.discover_hwmon=lambda: ("/fake/hwmonX", None)
        mod.read_hwmon=lambda hwm: {"pwm1":"0","pwm1_enable":"2"}
        mod.kill_pgid=lambda pgid: (killed.append(pgid), [])[1]
        mod.pgid_alive=lambda pgid: False
        real_sleep=time.sleep; mod.time.sleep=lambda s: None
        old_argv=sys.argv[:]; sys.argv=["prog","--workers","2","--seconds","10","--out",out,"--tag","t"]
        try:
            try: mod.main()
            except SystemExit as e: assert e.code==2
        finally:
            sys.argv=old_argv; mod.time.sleep=real_sleep
        assert start_calls["n"]==1
        summary=json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
        assert summary["stop_reason"].startswith("invalid_temps: skin="), summary["stop_reason"]
        assert "nan" in summary["stop_reason"].lower()
        assert summary["samples"]>=1
        assert 111 in killed and 222 in killed
        print("PASS invalid_or_overlimit_temps runtime_nan_stops_and_cleans")

    # Runtime ordering consistency: bad control state + missing temp => control_state reason (not missing_temps).
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.jsonl")
        class FakeProc:
            def __init__(self, pid): self.pid=pid
            def poll(self): return 0
            def wait(self, timeout=None): return 0
        fake_procs=[FakeProc(111), FakeProc(222)]
        fake_pgids=[111,222]
        start_calls={"n":0}
        def fake_start_load(workers, seconds): start_calls["n"]+=1; return list(fake_procs), list(fake_pgids)
        bad=dict(base); bad["fan_control_mode"]="error"; bad["skin_c"]=None
        seq=[dict(base), bad]
        calls={"i":0}
        def fake_read_state():
            i=min(calls["i"], len(seq)-1); calls["i"]+=1; return ((dict(seq[i]), {}), None)
        killed=[]
        mod.start_load=fake_start_load
        mod.read_state=fake_read_state
        mod.discover_hwmon=lambda: ("/fake/hwmonX", None)
        mod.read_hwmon=lambda hwm: {"pwm1":"0","pwm1_enable":"2"}
        mod.kill_pgid=lambda pgid: (killed.append(pgid), [])[1]
        mod.pgid_alive=lambda pgid: False
        real_sleep=time.sleep; mod.time.sleep=lambda s: None
        old_argv=sys.argv[:]; sys.argv=["prog","--workers","2","--seconds","10","--out",out,"--tag","t"]
        try:
            try: mod.main()
            except SystemExit as e: assert e.code==2
        finally:
            sys.argv=old_argv; mod.time.sleep=real_sleep
        summary=json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
        assert summary["stop_reason"] == "control_state:fan_control_mode=error", summary["stop_reason"]
        assert summary["samples"]>=1
        # row still records missing temp evidence
        lines=open(out).read().strip().splitlines()
        row=json.loads(lines[0])
        assert row.get("error") == "missing_temps"
        assert 111 in killed and 222 in killed
        print("PASS invalid_or_overlimit_temps runtime_ctrl_precedence_over_missing_temp")


def test_preflight_delay_does_not_consume_load_duration():
    mod = load_module()
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.jsonl")
        class FakeProc:
            def __init__(self, pid): self.pid=pid
            def poll(self): return 0
            def wait(self, timeout=None): return 0
        start_calls={"n":0}
        def fake_start_load(workers, seconds):
            start_calls["n"]+=1
            return [FakeProc(111)], [111]
        base = {
            "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
            "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
            "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
            "ppd_maybe":None,"on_battery":False,"ownership":"managed",
            "fan_control_mode":"auto_curve","fan_gate_active": False,
        }
        real_mono=time.monotonic
        real_sleep=time.sleep
        # deterministic clock
        clock={"t": 1000.0}
        def mono():
            clock["t"] += 0.1
            return clock["t"]
        preflight_done={"v": False}
        def fake_read_state():
            if not preflight_done["v"]:
                # simulate slow preflight read: +30s
                clock["t"] += 30.0
                preflight_done["v"] = True
            return ((dict(base), {}), None)
        def fake_start_load_wrap(workers, seconds):
            preflight_done["v"] = True
            start_calls["n"]+=1
            return [FakeProc(111)], [111]
        mod.read_state=fake_read_state
        mod.start_load=fake_start_load_wrap
        mod.discover_hwmon=lambda: ("/fake/hwmonX", None)
        mod.read_hwmon=lambda hwm: {"pwm1":"0","pwm1_enable":"2"}
        mod.kill_pgid=lambda pgid: []
        mod.pgid_alive=lambda pgid: False
        mod.time.monotonic=mono
        mod.time.sleep=lambda s: None
        old_argv=sys.argv[:]
        sys.argv=["prog","--workers","1","--seconds","2","--out",out,"--tag","t"]
        try:
            try: mod.main()
            except SystemExit: pass
        finally:
            sys.argv=old_argv
            mod.time.monotonic=real_mono
            mod.time.sleep=real_sleep
        assert start_calls["n"] == 1
        summary=json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
        assert summary["preflight_elapsed_s"] is not None and summary["preflight_elapsed_s"] >= 29.0, summary["preflight_elapsed_s"]
        assert summary["samples"] > 0, summary["samples"]
        assert summary["requested_duration_s"] == 2
        assert summary["load_elapsed_s"] < 20.0, summary["load_elapsed_s"]
        print(f"PASS preflight_delay_does_not_consume_load_duration preflight={summary['preflight_elapsed_s']} load={summary['load_elapsed_s']} samples={summary['samples']}")


def test_status_timeout_stops_and_cleans():
    mod = load_module()
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.jsonl")
        class FakeProc:
            def __init__(self, pid): self.pid=pid
            def poll(self): return 0
            def wait(self, timeout=None): return 0
        fake_procs=[FakeProc(111), FakeProc(222)]
        fake_pgids=[111,222]
        start_calls={"n":0}
        def fake_start_load(workers, seconds): start_calls["n"]+=1; return list(fake_procs), list(fake_pgids)
        base = {
            "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
            "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
            "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
            "ppd_maybe":None,"on_battery":False,"ownership":"managed",
            "fan_control_mode":"auto_curve","fan_gate_active": False,
        }
        seq=[((dict(base), {}), None)]  # preflight ok
        calls={"i":0}
        def fake_read_state():
            calls["i"]+=1
            if calls["i"] == 1:
                return ((dict(base), {}), None)  # preflight
            return (None, "sv_timeout:2s")      # runtime timeout
        killed=[]
        mod.start_load=fake_start_load
        mod.read_state=fake_read_state
        mod.discover_hwmon=lambda: ("/fake/hwmonX", None)
        mod.read_hwmon=lambda hwm: {"pwm1":"0","pwm1_enable":"2"}
        mod.kill_pgid=lambda pgid: (killed.append(pgid), [])[1]
        mod.pgid_alive=lambda pgid: False
        real_sleep=time.sleep; mod.time.sleep=lambda s: None
        old_argv=sys.argv[:]; sys.argv=["prog","--workers","2","--seconds","10","--out",out,"--tag","t"]
        try:
            try: mod.main()
            except SystemExit as e: assert e.code==2
        finally:
            sys.argv=old_argv; mod.time.sleep=real_sleep
        assert start_calls["n"]==1
        summary=json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
        assert summary["stop_reason"].startswith("state_read_failed:sv_timeout"), summary["stop_reason"]
        assert summary["cleanup_ok"] is True
        assert 111 in killed and 222 in killed
        print(f"PASS status_timeout_stops_and_cleans reason={summary['stop_reason']}")


def test_sample_interval_exceeded_stops_and_cleans():
    mod = load_module()
    with tempfile.TemporaryDirectory() as td:
        out = os.path.join(td, "out.jsonl")
        class FakeProc:
            def __init__(self, pid): self.pid=pid
            def poll(self): return 0
            def wait(self, timeout=None): return 0
        fake_procs=[FakeProc(111)]
        fake_pgids=[111]
        start_calls={"n":0}
        def fake_start_load(workers, seconds): start_calls["n"]+=1; return list(fake_procs), list(fake_pgids)
        base = {
            "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
            "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
            "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
            "ppd_maybe":None,"on_battery":False,"ownership":"managed",
            "fan_control_mode":"auto_curve","fan_gate_active": False,
        }
        calls={"i":0}
        def fake_read_state():
            calls["i"]+=1
            return ((dict(base), {}), None)
        killed=[]
        mod.start_load=fake_start_load
        mod.read_state=fake_read_state
        mod.discover_hwmon=lambda: ("/fake/hwmonX", None)
        mod.read_hwmon=lambda hwm: {"pwm1":"0","pwm1_enable":"2"}
        mod.kill_pgid=lambda pgid: (killed.append(pgid), [])[1]
        mod.pgid_alive=lambda pgid: False
        real_sleep=time.sleep
        real_mono=time.monotonic
        mod.time.sleep=lambda s: None
        # clock jumps forward after first loop iteration to exceed interval
        t={"v": 1000.0}
        def mono():
            t["v"] += 0.01
            # after load started and one sample progressed, create a big gap
            if calls["i"] >= 2 and t["v"] < 2000.0:
                t["v"] = 2000.0
            return t["v"]
        mod.time.monotonic = mono
        mod.MAX_SAMPLE_INTERVAL_S = 5.0
        old_argv=sys.argv[:]; sys.argv=["prog","--workers","1","--seconds","60","--out",out,"--tag","t"]
        try:
            try: mod.main()
            except SystemExit as e: assert e.code==2
        finally:
            sys.argv=old_argv
            mod.time.sleep=real_sleep
            mod.time.monotonic=real_mono
        assert time.monotonic is real_mono, "monotonic not restored"
        assert start_calls["n"]==1
        summary=json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
        assert str(summary["stop_reason"]).startswith("sample_interval_exceeded"), summary["stop_reason"]
        assert summary["cleanup_ok"] is True
        assert 111 in killed
        print(f"PASS sample_interval_exceeded_stops_and_cleans reason={summary['stop_reason']}")


def test_signal_stops_and_cleans():
    mod = load_module()
    for sig, name in [(signal.SIGTERM, "SIGTERM"), (signal.SIGINT, "SIGINT")]:
        with tempfile.TemporaryDirectory() as td:
            out = os.path.join(td, "out.jsonl")
            class FakeProc:
                def __init__(self, pid): self.pid=pid
                def poll(self): return 0
                def wait(self, timeout=None): return 0
            start_calls={"n":0}
            def fake_start_load(workers, seconds):
                start_calls["n"]+=1
                return [FakeProc(111)], [111]
            base = {
                "skin_c":40.0,"vr_c":45.0,"die_c":60.0,"fan_gate":"CLOSED","power_w":10.0,"phase":"managed","fan_duty_pct":0,
                "fan":"auto","fan_target_c":55,"fan_gate_kick_pct":100,"effective_tier":"L0",
                "pl1_w":20,"pl2_w":25,"no_turbo":False,"drift_count":0,"errors":{},
                "ppd_maybe":None,"on_battery":False,"ownership":"managed",
                "fan_control_mode":"auto_curve","fan_gate_active": False,
            }
            calls={"i":0}
            def fake_read_state():
                calls["i"]+=1
                if calls["i"] == 2:  # first runtime sample
                    os.kill(os.getpid(), sig)
                return ((dict(base), {}), None)
            killed=[]
            mod.start_load=fake_start_load
            mod.read_state=fake_read_state
            mod.discover_hwmon=lambda: ("/fake/hwmonX", None)
            mod.read_hwmon=lambda hwm: {"pwm1":"0","pwm1_enable":"2"}
            mod.kill_pgid=lambda pgid: (killed.append(pgid), [])[1]
            mod.pgid_alive=lambda pgid: False
            old_sigterm=signal.getsignal(signal.SIGTERM)
            old_sigint=signal.getsignal(signal.SIGINT)
            real_sleep=time.sleep
            mod.time.sleep=lambda s: None
            old_argv=sys.argv[:]
            sys.argv=["prog","--workers","1","--seconds","60","--out",out,"--tag","t"]
            try:
                try: mod.main()
                except SystemExit as e: assert e.code==2
            finally:
                sys.argv=old_argv
                mod.time.sleep=real_sleep
                signal.signal(signal.SIGTERM, old_sigterm)
                signal.signal(signal.SIGINT, old_sigint)
            assert start_calls["n"]==1
            summary=json.loads(open(out).read().strip().splitlines()[-2].removeprefix("SUMMARY "))
            assert summary["stop_reason"] == "signal", (name, summary["stop_reason"])
            assert summary["cleanup_ok"] is True
            assert 111 in killed
            assert summary["samples"] >= 1
            print(f"PASS signal_stops_and_cleans {name} reason={summary['stop_reason']}")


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
        test_preflight_unsafe_initial_state_does_not_start_load,
        test_runtime_unsafe_state_change_stops_and_cleans,
        test_invalid_or_overlimit_temps_fail_closed,
        test_preflight_delay_does_not_consume_load_duration,
        test_status_timeout_stops_and_cleans,
        test_sample_interval_exceeded_stops_and_cleans,
        test_signal_stops_and_cleans,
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
