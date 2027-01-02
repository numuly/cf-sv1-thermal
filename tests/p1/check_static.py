#!/usr/bin/env python3
"""Offline static checks for the P1 controlled panasonic-ec ABI extension."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
K = ROOT / "kernel" / "panasonic-ec"
C = K / "panasonic-ec.c"
H = K / "panasonic-ec-core.h"
ABI = ROOT / "docs" / "abi.md"
SCRIPT_M3 = ROOT / "scripts" / "m3-offline-check.sh"
SCRIPT_M4 = ROOT / "scripts" / "m4-offline-check.sh"

errors = []


def check(cond, msg):
    if not cond:
        errors.append(msg)


def read(p):
    return p.read_text(encoding="utf-8")


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def func_body(text, name):
    m = re.search(r"\b" + re.escape(name) + r"\s*\([^;{]*\)\s*\{", text, re.S)
    if not m:
        return None
    i = m.end() - 1
    depth = 0
    for j in range(i, len(text)):
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                return text[m.start():j + 1]
    return None


c = read(C)
h = read(H)
abi = read(ABI)
m3s = read(SCRIPT_M3)
m4s = read(SCRIPT_M4)
c_code = strip_comments(c)
h_code = strip_comments(h)
h_low = h_code.lower()
c_low = c_code.lower()

# 1) New P1 attributes: exact names, 0664, show/store callbacks and group.
new_attrs = ["panasonic_pl1_w", "panasonic_pl2_w", "panasonic_vendor_perf"]
for attr in new_attrs:
    check(re.search(r"\bDEVICE_ATTR\(" + re.escape(attr) +
                    r",\s*0664,\s*" + re.escape(attr) + r"_show,\s*" +
                    re.escape(attr) + r"_store\)", c) is not None,
          f"{attr} must be DEVICE_ATTR(..., 0664, show, store)")
    check(func_body(c, attr + "_show") is not None,
          f"{attr}_show callback missing")
    check(func_body(c, attr + "_store") is not None,
          f"{attr}_store callback missing")
    check(f"&dev_attr_{attr}.attr" in (re.search(
        r"panasonic_ec_attrs\[\]\s*=\s*\{(.*?)\};", c, re.S).group(1)
        if re.search(r"panasonic_ec_attrs\[\]\s*=\s*\{(.*?)\};", c, re.S)
        else ""),
        f"{attr} not registered in panasonic_ec_attrs")
check("panasonic_ec_attrs_locked" not in c and
      "panasonic_ec_attrs_writable" not in c,
      "old split attribute tables must stay removed")

pl1_show = func_body(c, "panasonic_pl1_w_show") or ""
pl2_show = func_body(c, "panasonic_pl2_w_show") or ""
vendor_show = func_body(c, "panasonic_vendor_perf_show") or ""
cap_show = func_body(c, "power1_cap_show") or ""
check("panasonic_ec_state.pl1_w" in pl1_show and '"%d\\n"' in pl1_show,
      "panasonic_pl1_w read format/state missing")
check("panasonic_ec_state.pl2_w" in pl2_show and '"%d\\n"' in pl2_show,
      "panasonic_pl2_w read format/state missing")
check("panasonic_ec_state.vendor_perf" in vendor_show and
      "panasonic_ec_vendor_perf_name" in vendor_show and
      '"%s\\n"' in vendor_show,
      "panasonic_vendor_perf show must emit on/off via state")
check("panasonic_ec_state.pl1_w" in cap_show and "* 1000000ULL" in cap_show,
      "power1_cap must read pl1_w * 1000000 uW")
check('"on"' in h and '"off"' in h and
      "PANASONIC_EC_VENDOR_ON" in h and "PANASONIC_EC_VENDOR_OFF" in h,
      "vendor on/off names/enum missing")

# 2) Parsing constants and rejection of 0/0xFF/out-of-range.
for name, value in [
        ("PANASONIC_EC_PL_MIN_W", "3"),
        ("PANASONIC_EC_PL_MAX_W", "20"),
        ("PANASONIC_EC_PL_EPLT", "0x0A"),
        ("PANASONIC_EC_PL_HI_ZERO", "0x00"),
        ("PANASONIC_EC_CURVE_REG", "0x79"),
        ("PANASONIC_EC_PL1_REG", "0xCA"),
        ("PANASONIC_EC_PL2_REG", "0xCB")]:
    check(re.search(r"#define\s+" + name + r"\s+" + re.escape(value) + r"\b", h)
          is not None, f"missing/incorrect constant: {name} == {value}")
body_parse_pl = func_body(h, "panasonic_ec_parse_pl_w") or ""
check("panasonic_ec_parse_u64" in body_parse_pl and
      "PANASONIC_EC_PL_MIN_W" in body_parse_pl and
      "PANASONIC_EC_PL_MAX_W" in body_parse_pl and
      "return -1" in body_parse_pl,
      "parse_pl_w must use parse_u64 and reject outside [3,20]")
body_parse_vendor = func_body(h, "panasonic_ec_parse_vendor_perf") or ""
check('panasonic_ec_match(buf, len, "on")' in body_parse_vendor and
      'panasonic_ec_match(buf, len, "off")' in body_parse_vendor and
      "return -1" in body_parse_vendor,
      "parse_vendor_perf must accept only literal on/off")
check('"off-force"' not in body_parse_vendor and
      body_parse_vendor.count("panasonic_ec_match") == 2,
      "parse_vendor_perf must stay literal on/off only (off-force is write-only)")
check("0xFF" not in body_parse_pl and "0x00" not in body_parse_pl,
      "parse_pl_w must not accept 0/0xFF")

# 3) Plans: exact order, no Fsl where forbidden, no 0/0xFF PL write.
body_pl = func_body(h, "panasonic_ec_plan_pl") or ""
check("plan_fsl" not in body_pl,
      "plan_pl must not call Fsl(0)")
pl_order = [body_pl.find(x) for x in
            ["PANASONIC_EC_OP_SEFM", "PANASONIC_EC_OP_SEPL",
             "PANASONIC_EC_CURVE_REG", "PANASONIC_EC_PL1_REG",
             "PANASONIC_EC_PL2_REG"]]
check(all(x >= 0 for x in pl_order) and pl_order == sorted(pl_order),
      "plan_pl order must be SEFM(0)->SEPL(1)->curve->PL1->PL2")
check("PANASONIC_EC_PL_EPLT" in body_pl and
      "PANASONIC_EC_PL_HI_ZERO" in body_pl and
      body_pl.count("PANASONIC_EC_PL_MIN_W") >= 2 and
      body_pl.count("PANASONIC_EC_PL_MAX_W") >= 2,
      "plan_pl must validate both PL values and use EPLT/PL2-hi constants")
check("0xFF" not in body_pl,
      "plan_pl must not reference 0xFF")
body_on = func_body(h, "panasonic_ec_plan_vendor_on") or ""
on_order = [body_on.find(x) for x in
            ["panasonic_ec_plan_fsl(p, 0)", "PANASONIC_EC_OP_SEFM",
             "PANASONIC_EC_OP_SEPL", "PANASONIC_EC_CURVE_REG"]]
check(all(x >= 0 for x in on_order) and on_order == sorted(on_order),
      "vendor on plan must be Fsl(0)->SEFM(0)->SEPL(0)->curve")
check(re.search(r"PANASONIC_EC_OP_SEPL,\s*0", body_on) is not None and
      re.search(r"PANASONIC_EC_OP_SEPL,\s*1", body_on) is None,
      "vendor on plan must write SEPL(0) only")
body_off = func_body(h, "panasonic_ec_plan_vendor_off") or ""
check("plan_fsl" not in body_off,
      "vendor off plan must not call Fsl(0)")
off_order = [body_off.find(x) for x in
             ["PANASONIC_EC_OP_SEFM", "PANASONIC_EC_OP_SEPL",
              "PANASONIC_EC_CURVE_REG", "PANASONIC_EC_PL1_REG",
              "PANASONIC_EC_PL2_REG"]]
check(all(x >= 0 for x in off_order) and off_order == sorted(off_order),
      "vendor off plan order must be SEFM(0)->SEPL(1)->curve->PL1->PL2")
check(re.search(r"PANASONIC_EC_OP_SEPL,\s*1", body_off) is not None and
      "PANASONIC_EC_PL_EPLT" in body_off and
      "PANASONIC_EC_PL_HI_ZERO" in body_off and
      "if (pl1_w != 0 && pl2_w != 0)" in body_off,
      "vendor off plan must write SEPL(1) and append PL only for declared pair")
check("0xFF" not in body_off,
      "vendor off plan must not reference 0xFF")

# 4) New write functions: allow_writes/MANAGED checks, sequence, commit/state.
for fn in ["panasonic_ec_write_pl1", "panasonic_ec_write_pl2",
           "panasonic_ec_write_vendor_perf"]:
    body = func_body(h, fn) or ""
    check("if (!allow_writes || !st)" in body and
          "return PANASONIC_EC_RET_EPERM;" in body,
          f"{fn} must reject allow_writes=0/!st with -EPERM")
    check("st->ownership != PANASONIC_EC_OWNER_MANAGED" in body and
          "return PANASONIC_EC_RET_EPERM;" in body,
          f"{fn} must reject non-MANAGED with -EPERM")
    check("return PANASONIC_EC_RET_EINVAL;" in body,
          f"{fn} must reject invalid input with -EINVAL")
for fn in ["panasonic_ec_write_pl1", "panasonic_ec_write_pl2"]:
    body = func_body(h, fn) or ""
    check("panasonic_ec_parse_pl_w(buf, len)" in body,
          f"{fn} must parse decimals watts [3,20]")
    check("panasonic_ec_plan_pl(" in body and
          "panasonic_ec_exec_plan(" in body,
          f"{fn} must run plan_pl under exec_plan")
    check(body.find("panasonic_ec_exec_plan") < body.find("st->pl1_w =") and
          body.find("panasonic_ec_exec_plan") < body.find("st->pl2_w ="),
          f"{fn} must commit pair only after exec_plan succeeds")
    check("if (ret)\n\t\treturn ret;" in body or
          "if (ret)\n\t\t\treturn ret;" in body,
          f"{fn} must return on failure without committing")
    check("st->last_pl_w =" in body and "st->pl_active = 1;" in body and
          "st->vendor_perf = PANASONIC_EC_VENDOR_OFF;" in body,
          f"{fn} must update last_pl_w/pl_active=1/vendor off on success")
check("pl2 = st->pl2_w ? st->pl2_w : watts;" in
      (func_body(h, "panasonic_ec_write_pl1") or ""),
      "pl1 write must mirror unset pl2 to watts")
check("pl1 = st->pl1_w ? st->pl1_w : watts;" in
      (func_body(h, "panasonic_ec_write_pl2") or ""),
      "pl2 write must mirror unset pl1 to watts")

body_vendor = func_body(h, "panasonic_ec_write_vendor_perf") or ""
check("panasonic_ec_parse_vendor_perf(buf, len)" in body_vendor,
      "vendor write must parse literal on/off")
check(re.search(
    r'panasonic_ec_match\(buf, len, "off-force"\)\)\s*\{\s*'
    r'target = PANASONIC_EC_VENDOR_OFF;\s*force_off = 1;\s*\}\s*else\s*\{\s*'
    r'target = panasonic_ec_parse_vendor_perf\(buf, len\);\s*\}',
    body_vendor, re.S) is not None,
    "vendor write off-force must be an explicit branch mapping only to OFF")
check("if (st->vendor_perf == target && !force_off)" in body_vendor and
      body_vendor.find("st->vendor_perf == target && !force_off") <
      body_vendor.find("panasonic_ec_plan_vendor_on") and
      body_vendor.find("st->vendor_perf == target && !force_off") <
      body_vendor.find("panasonic_ec_plan_vendor_off"),
      "vendor same-state write must be idempotent with zero EC writes; "
      "only off-force bypasses the guard before plans")
check(body_vendor.count("force_off = 1;") == 1 and
      body_vendor.count("!force_off") == 1 and
      "off-force" in body_vendor and
      '"on-force"' not in body_vendor,
      "force flag must only come from off-force and only gate the idempotent guard")
check("panasonic_ec_plan_vendor_on(&plan, st->curve)" in body_vendor and
      "panasonic_ec_plan_vendor_off(&plan, st->curve,\n\t\t\t\t\t st->pl1_w, st->pl2_w)" in body_vendor,
      "vendor write must use frozen on/off plans with current curve/pair")
check("st->vendor_perf = PANASONIC_EC_VENDOR_ON;" in body_vendor and
      "st->pwm_mode = PANASONIC_EC_PWM_AUTO;" in body_vendor and
      "st->override_pct = 0;" in body_vendor and
      "st->pl_active = 0;" in body_vendor,
      "vendor on success state update missing")
check("st->vendor_perf = PANASONIC_EC_VENDOR_OFF;" in body_vendor and
      "st->pl_active = (st->pl1_w != 0 && st->pl2_w != 0) ? 1 : 0;" in body_vendor,
      "vendor off success state update missing")

body_cap = func_body(h, "panasonic_ec_write_power_cap") or ""
check("panasonic_ec_plan_pl(&plan, st->curve, watts, watts)" in body_cap and
      "st->pl1_w = watts;" in body_cap and "st->pl2_w = watts;" in body_cap and
      "st->last_pl_w = watts;" in body_cap,
      "power1_cap must commit (W,W) through the pair plan")
body_owner = func_body(h, "panasonic_ec_write_ownership") or ""
check("st->vendor_perf = PANASONIC_EC_VENDOR_OFF;" in body_owner and
      body_owner.find("st->vendor_perf = PANASONIC_EC_VENDOR_OFF;") <
      body_owner.find("panasonic_ec_mark_firmware(st)"),
      "ownership=managed success branch must set vendor_perf=off")
body_en = func_body(h, "panasonic_ec_write_pwm_enable") or ""
check("st->vendor_perf != PANASONIC_EC_VENDOR_OFF" in body_en and
      "return PANASONIC_EC_RET_EPERM;" in body_en,
      "pwm1_enable=1 must reject vendor on with -EPERM")
check("panasonic_ec_plan_curve(&plan, st->curve)" in body_en and
      "panasonic_ec_plan_handback(&plan)" in body_en,
      "pwm1_enable=2/3 plans must remain")
body_pwm = func_body(h, "panasonic_ec_write_pwm") or ""
check(body_pwm.find("if (pct == 0)") <
      body_pwm.find("st->vendor_perf != PANASONIC_EC_VENDOR_OFF"),
      "pwm1=0 allowed under vendor on; manual 1..100 rejected after")
check("st->pwm_mode != PANASONIC_EC_PWM_MANUAL" in body_pwm,
      "pwm1 manual requires pwm1_enable=1")
body_curve = func_body(h, "panasonic_ec_write_curve") or ""
check("st->vendor_perf" not in body_curve and
      "panasonic_ec_plan_curve(&plan, curve)" in body_curve,
      "panasonic_curve write must be allowed under vendor on")
body_hb = func_body(h, "panasonic_ec_write_heartbeat") or ""
check("st->vendor_perf" not in body_hb,
      "heartbeat write must be allowed under vendor on")

# 5) Fail-safe clears vendor_perf and keeps pair; failure path executes fail-safe.
body_mf = func_body(h, "panasonic_ec_mark_firmware") or ""
check("st->vendor_perf = PANASONIC_EC_VENDOR_OFF;" in body_mf,
      "mark_firmware must clear vendor_perf=off")
check("st->pl1_w" not in body_mf and "st->pl2_w" not in body_mf and
      "st->last_pl_w" not in body_mf,
      "mark_firmware must preserve declared PL pair")
body_ep = func_body(h, "panasonic_ec_exec_plan") or ""
check(body_ep.count("panasonic_ec_fail_safe") == 1 and
      "PANASONIC_EC_REASON_ACPI_FAIL" in body_ep and
      "return PANASONIC_EC_RET_EIO" in body_ep,
      "exec_plan failure must set acpi_fail, run fail-safe once, return -EIO")
for fn in ["panasonic_ec_watchdog_timeout_event", "panasonic_ec_thermal_trip",
           "panasonic_ec_suspend_enter", "panasonic_ec_reboot_event",
           "panasonic_ec_exit_handback", "panasonic_ec_resume_state",
           "panasonic_ec_fail_safe"]:
    body = func_body(h, fn) or ""
    if fn == "panasonic_ec_resume_state":
        check("panasonic_ec_mark_firmware(st)" in body,
              "resume must clear vendor via mark_firmware")
    else:
        check("panasonic_ec_fail_safe" in body or
              "panasonic_ec_mark_firmware" in body,
              f"{fn} must clear vendor through fail-safe/mark_firmware")

# 5a) Stage A suspend-only handback: exact two-step plan/fallback/dispatch.
body_splan = func_body(h_code, "panasonic_ec_plan_suspend_handback") or ""
splan_order = [body_splan.find("panasonic_ec_plan_fsl(p, 0)"),
               body_splan.find("PANASONIC_EC_OP_SEPL")]
check(all(x >= 0 for x in splan_order) and splan_order == sorted(splan_order),
      "Stage A suspend plan must be Fsl(0)->SEPL(1) in order")
check(re.search(r"PANASONIC_EC_OP_SEPL,\s*1\b", body_splan) is not None and
      re.search(r"PANASONIC_EC_OP_SEPL,\s*0\b", body_splan) is None,
      "Stage A suspend plan must write SEPL(1) only")
for bad in ["PANASONIC_EC_OP_SEFM", "PANASONIC_EC_OP_EC88",
            "PANASONIC_EC_CURVE_REG", "PANASONIC_EC_CURVE_COOL",
            "panasonic_ec_plan_ec88", "PANASONIC_EC_PL1_REG",
            "PANASONIC_EC_PL2_REG", "0x79"]:
    check(bad not in body_splan,
          f"Stage A suspend plan must not contain {bad}")

body_shb = func_body(h_code, "panasonic_ec_suspend_handback") or ""
body_shb_body = body_shb.split("{", 1)[1] if "{" in body_shb else ""
check("panasonic_ec_plan_suspend_handback(&plan)" in body_shb,
      "Stage A suspend handback must use two-step plan")
check(body_shb.count("(*errors)++") == 1 and
      body_shb.count("panasonic_ec_fail_safe(st, exec, ctx, errors)") == 2 and
      body_shb.find("(*errors)++") <
      body_shb.rfind("panasonic_ec_fail_safe(st, exec, ctx, errors)"),
      "Stage A suspend failure must count failed op once then run fail-safe once "
      "(plan failure also falls back to fail-safe)")
check(body_shb.count("panasonic_ec_mark_firmware(st)") == 1 and
      body_shb.find("panasonic_ec_mark_firmware(st)") >
      body_shb.find("panasonic_ec_fail_safe(st, exec, ctx, errors)"),
      "Stage A suspend success must mark firmware once after the two-op loop")
for bad in ["panasonic_ec_suspend_handback", "panasonic_ec_suspend_enter",
            "panasonic_ec_plan_handback", "panasonic_ec_exec_plan",
            "PANASONIC_EC_REASON_ACPI_FAIL"]:
    check(bad not in body_shb_body,
          f"Stage A suspend handback must not contain {bad}")

body_se = func_body(h_code, "panasonic_ec_suspend_enter") or ""
check("PANASONIC_EC_REASON_SUSPEND" in body_se and
      body_se.find("PANASONIC_EC_REASON_SUSPEND") <
      body_se.find("PANASONIC_EC_OWNER_MANAGED"),
      "suspend_enter must set reason suspend before dispatch")
dispatch_re = re.compile(
    r"if\s*\(\s*st->ownership\s*==\s*PANASONIC_EC_OWNER_MANAGED\s*\)\s*\{\s*"
    r"if\s*\(\s*st->vendor_perf\s*==\s*PANASONIC_EC_VENDOR_OFF\s*\)\s+"
    r"panasonic_ec_suspend_handback\(\s*st,\s*exec,\s*ctx,\s*errors\s*\);\s*"
    r"else\s+panasonic_ec_fail_safe\(\s*st,\s*exec,\s*ctx,\s*errors\s*\);\s*"
    r"\}\s*else\s*\{\s*panasonic_ec_mark_firmware\(\s*st\s*\);\s*\}\s*"
    r"st->heartbeat_deadline\s*=\s*0;", re.S)
check(dispatch_re.search(body_se) is not None,
      "suspend_enter dispatch must be MANAGED+vendor_off=>two-step, "
      "else MANAGED=>fail-safe, non-MANAGED=>mark_firmware, then clear heartbeat")
check(body_se.count("panasonic_ec_suspend_handback(") == 1 and
      body_se.count("panasonic_ec_fail_safe(") == 1 and
      body_se.count("panasonic_ec_mark_firmware(") == 1,
      "suspend_enter must have one two-step call, one fail-safe call, one firmware mark")
check("panasonic_ec_exec_plan" not in body_se,
      "suspend_enter must not use exec_plan (would overwrite suspend reason)")
body_fs = func_body(h_code, "panasonic_ec_fail_safe") or ""
check("panasonic_ec_plan_handback(&plan)" in body_fs and
      "suspend_handback" not in body_fs and
      "plan_suspend_handback" not in body_fs and
      "last_reason" not in body_fs,
      "shared fail_safe must keep full handback, not recurse into suspend plan, "
      "and preserve last_reason")

# 6) Errors format: first six fields unchanged, additive handback fields appended.
err_body = func_body(c, "panasonic_errors_show") or ""
err_keys = re.findall(r'(?:"|\\n)([a-z_]+)=%', err_body)
check(err_keys == ["acpi_errors", "invalid_temp", "watchdog_timeouts",
                   "thermal_trips", "die_source", "last_reason",
                   "handback_pending", "handback_retries"],
      f"panasonic_errors must keep first six fields unchanged and append "
      f"handback_pending/handback_retries, got {err_keys}")
check("acpi_errors=%llu\\ninvalid_temp=%llu\\nwatchdog_timeouts=%llu\\n"
      "thermal_trips=%llu\\ndie_source=%s\\nlast_reason=%s\\n"
      "handback_pending=%d\\nhandback_retries=%u\\n" in c,
      "panasonic_errors format must keep old six-line prefix and append "
      "handback_pending/handback_retries")
params = re.findall(r"\bmodule_param(?:_named)?\s*\(", c)
check(len(params) == 1, f"only heartbeat_timeout param allowed, got {len(params)}")
check("module_param_named(heartbeat_timeout" in c, "heartbeat_timeout param missing")
for bad in ["module_param_named(pl", "module_param_named(vendor",
            "module_param_named(allow_writes"]:
    check(bad not in c, f"unexpected module parameter: {bad}")
check(c.count("acpi_evaluate_integer") == 5,
      f"expected 5 acpi_evaluate_integer calls, got {c.count('acpi_evaluate_integer')}")
for bad in ["acpi_evaluate_object", "acpi_execute", "acpi_remove",
            "acpi_install", "acpi_walk_namespace", "acpi_call", "ec_sys",
            "/proc/acpi/call", "inb(", "outb(", "inl(", "outl(",
            "ioread", "iowrite", "0x62"]:
    check(bad not in c and bad not in h and bad not in c_code,
          f"forbidden EC/ACPI access token: {bad}")
check(not re.search(r"acpi_evaluate_(?!integer)", c),
      "only acpi_evaluate_integer allowed")
for meth in ['"EC50"', '"CEFM"', '"EPLE"', '"PEN1"', '"PEN2"',
             '"SEFM"', '"SEPL"', '"EC88"']:
    check(meth in c, f"whitelisted AML method missing: {meth}")
for meth in ["EC44", "EC89", "EC87", "EC86", "A21B", "SEFD", "REFM", "REPL"]:
    check(f'"{meth}"' not in c, f"non-whitelisted AML method used: {meth}")
ec88_regs = re.findall(r"panasonic_ec_plan_ec88\(\s*p\s*,\s*([A-Z0-9_]+)",
                       h, re.S)
check(len(ec88_regs) >= 9,
      f"unexpected plan_ec88 call count {len(ec88_regs)}")
for reg in ec88_regs:
    check(reg in ("PANASONIC_EC_CURVE_REG", "PANASONIC_EC_PL1_REG",
                  "PANASONIC_EC_PL2_REG"),
          f"EC88 plan target not whitelisted: {reg!r}")
check("PANASONIC_EC_EC88_CMD_B5" in h and "0xB5" in h and
      "op->arg != PANASONIC_EC_EC88_CMD_B5" in c,
      "EC88 command 0xB5 whitelist missing")
for bad in ["0x77", "platform_profile", "energy_performance_preference"]:
    check(bad not in c_code and bad not in h_code,
          f"forbidden token in module code: {bad}")
check(re.search(r"0xFF(?![0-9A-Fa-f])", c_code) is None and
      re.search(r"0xFF(?![0-9A-Fa-f])", h_code) is None,
      "0xFF literal must not be written by module code")
check(re.search(r"\bepp\b", c_low) is None and
      re.search(r"\bepp\b", h_low) is None,
      "module must not reference EPP")

# 7) Docs: P1 offline status + new attr names + old tokens preserved.
for tok in ["P1", "panasonic_pl1_w", "panasonic_pl2_w",
            "panasonic_vendor_perf", "P1 离线实现", "未真机",
            "未真机加载/验证", "当前活机仍运行", "0.1.0-2"]:
    check(tok in abi, f"docs/abi.md missing P1 token {tok!r}")
if "已真机验证" in abi:
    check("未真机" in abi, "docs/abi.md must not claim P1 real-machine verification")
old_tokens = [
    "M1", "M2", "M3", "M3 真机演练未执行", "不标 M3 通过",
    "panasonic-ec.ko", "panasonic_ec", "CFSV1*", "fail-closed",
    "memory", "skin1", "skin2", "vr", "charger1",
    "panasonic_ownership", "panasonic_cefm", "panasonic_eple",
    "panasonic_pen1", "panasonic_pen2", "panasonic_errors",
    "acpi_errors=", "invalid_temp=", "watchdog_timeouts=", "thermal_trips=",
    "last_reason=", "die_source=degraded", "acpi_fail", "suspend", "resume",
    "reboot", "exit", "FIRMWARE", "MANAGED", "heartbeat_timeout", "5–30",
    "15", "panasonic_heartbeat", "43000", "52000", "90000", "3 次",
    "x86_pkg_temp", "TCPU", "allow_writes", "allow_writes=0",
    "allow_writes=1", "module_param", "0444", "0664", "firmware", "managed",
    "pwm1", "pwm1_enable", "1–100", "power1_cap", "3000000",
    "20000000", "0x0A", "EPLT", "0xFF", "0x00", "cool", "quiet",
    "panasonic_curve", "TFN1._FSL", "_FSL", "SEFM", "SEPL", "EC88", "0xB5",
    "0xFFFFFFFF", "not implemented", "M2+", "-EIO", "-EINVAL",
    "0xFFFF", "0x1088", "0x0AAC", "0x0B10", "millidegC"]
for tok in old_tokens:
    check(tok in abi, f"docs/abi.md lost historical token {tok!r}")
for tok in ["Stage A", "Fsl(0)→SEPL(1)", "SEFM(0)", "0x79",
            "curve=cool", "软件状态", "不证明", "off_pending",
            "observed_vendor_perf", "WAK/resume",
            "PM_SUSPEND_PREPARE", "PM_POST_SUSPEND", "三个窗口"]:
    check(tok in abi, f"docs/abi.md missing Stage A token {tok!r}")

# 8) Offline gate integration and report-only line budgets.
for tok in ["tests/p1/test_panasonic_ec_p1.c", "tests/p1/check_static.py",
            "gcc -std=c11 -Wall -Wextra -Werror",
            "tests/m3/check_static.py", "tests/m3/test_panasonic_ec_m3.c",
            "M3 OFFLINE CHECK: OK", "$tmpdir/p1-selftest"]:
    check(tok in m3s, f"scripts/m3-offline-check.sh missing {tok!r}")
p1c = read(ROOT / "tests" / "p1" / "test_panasonic_ec_p1.c")
check("panasonic-ec P1 selftest: OK" in p1c,
      "P1 host selftest success string missing")
for tok in ["EXPECTED_C_SHA", "EXPECTED_H_SHA", "EXPECTED_INPLACE_KO_SHA",
            "clean-copy", "M4 OFFLINE CHECK: OK", "report only"]:
    check(tok in m4s, f"scripts/m4-offline-check.sh missing {tok!r}")
for bad in ['fail "production line budget exceeded"',
            'fail "combined line budget exceeded"',
            'fail "kernel line budget exceeded"']:
    check(bad not in m4s, f"m4 script still hard-fails line budget: {bad}")
check(m4s.find("EXPECTED_C_SHA=") >= 0 and
      "EXPECTED_C_SHA=\"d4733d9f6a5e8663f2529d2543b5772871749a57bbbfd7ab81f781375e393c66\"" not in m4s,
      "m4 expected kernel C hash must be updated for P1")

c_lines = len(c.splitlines())
h_lines = len(h.splitlines())
total_lines = c_lines + h_lines

if errors:
    print("P1 STATIC CHECKS: FAIL")
    for e in errors:
        print("  -", e)
    sys.exit(1)

print(f"C lines: {c_lines} + header {h_lines} = {total_lines} "
      f"(plan target 1500, report only)")
print("P1 attributes: panasonic_pl1_w/panasonic_pl2_w/panasonic_vendor_perf 0664")
print("PL pair/vendor on/off plans: order, no Fsl where forbidden, no 0/0xFF PL")
print("P1 fail-safe/lifecycle, first-six errors + appended handback fields, whitelist/params: OK")
print("docs/abi.md P1 offline status + historical tokens: OK")
print("P1 STATIC CHECKS: OK")
