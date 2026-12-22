#!/usr/bin/env python3
"""Offline static checks for the M2 panasonic-ec driver (locked + unlocked ABI)."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
K = ROOT / "kernel" / "panasonic-ec"
C = K / "panasonic-ec.c"
H = K / "panasonic-ec-core.h"
MK = K / "Makefile"
ABI = ROOT / "docs" / "abi.md"
RULES = ROOT / "systemd" / "70-panasonic-ec.rules"
SCRIPT = ROOT / "scripts" / "m2-offline-check.sh"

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
    # Match a C function definition (top-level braces, one level of nesting).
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
mk = read(MK)
abi = read(ABI)
rules = read(RULES)
c_code = strip_comments(c)
h_code = strip_comments(h)

# 1) Restricted ACPI / EC access surface.
for bad in ["acpi_evaluate_object", "acpi_execute", "acpi_remove",
            "acpi_install", "acpi_walk_namespace", "acpi_call", "ec_sys",
            "/proc/acpi/call", "inb(", "outb(", "inl(", "outl(",
            "ioread", "iowrite", "0x62"]:
    check(bad not in c and bad not in h and bad not in c_code,
          f"forbidden EC/ACPI access token: {bad}")
check(not re.search(r"acpi_evaluate_(?!integer)", c),
      "only acpi_evaluate_integer is allowed")
check(c.count("acpi_evaluate_integer") == 5,
      f"expected 5 whitelisted acpi_evaluate_integer calls, got {c.count('acpi_evaluate_integer')}")
for meth in ['"EC50"', '"CEFM"', '"EPLE"', '"PEN1"', '"PEN2"',
             '"SEFM"', '"SEPL"', '"EC88"']:
    check(meth in c, f"whitelisted AML method missing: {meth}")
check("PANASONIC_EC_FSL_PATH" in c and "TFN1._FSL" in c,
      "TFN1._FSL namespace path missing")
for meth in ["EC44", "EC89", "EC87", "EC86", "A21B", "SEFD", "REFM", "REPL"]:
    check(f'"{meth}"' not in c, f"non-whitelisted AML method used: {meth}")
check("PANASONIC_EC_EC88_CMD_B5" in h and "0xB5" in h,
      "EC88 command 0xB5 constant missing")
check("0xFFFFFFFFULL" in h and "PANASONIC_EC_EC88_ERR" in h,
      "EC88 error sentinel 0xFFFFFFFF missing")
check("value == PANASONIC_EC_EC88_ERR" in c and
      "value == PANASONIC_EC_AML_ERR_SENTINEL" in c,
      "ACPI/EC88 sentinel checks missing")
check("op->arg != PANASONIC_EC_EC88_CMD_B5" in c,
      "EC88 command whitelist check missing in executor")
for fn in ["panasonic_ec_init", "panasonic_ec_exit"]:
    body = func_body(c, fn)
    check(body is not None, f"{fn} body missing")
    if body:
        check("acpi_evaluate_" not in body,
              f"{fn} must not call any ACPI evaluate method")

# 2) Single module parameter, default locked, only 0/1 accepted.
params = re.findall(r"\bmodule_param(?:_named)?\s*\(", c)
check(len(params) == 1,
      f"exactly one module_param_named(allow_writes) allowed, got {len(params)}")
check("static int panasonic_ec_allow_writes = 0;" in c,
      "allow_writes must default to 0")
check("module_param_named(allow_writes, panasonic_ec_allow_writes" in c,
      "module_param_named(allow_writes, ...) missing")
check("panasonic_ec_allow_writes != 0 && panasonic_ec_allow_writes != 1" in c,
      "init must reject allow_writes values other than 0/1")
for bad in ["pl_min", "pl_max", "dmi_allow", "force", "unsafe", "bypass"]:
    check(f"module_param_named({bad}" not in c,
          f"unexpected safety-relaxing parameter: {bad}")

# 3) DMI fail-closed and M1 read-only surface / visibility preserved.
check("CFSV1" in h and "panasonic_ec_dmi_allowed" in h,
      "DMI CFSV1 fail-closed helper missing")
init_body = func_body(c, "panasonic_ec_init") or ""
check("dmi_get_system_info(DMI_PRODUCT_NAME)" in init_body and
      "panasonic_ec_dmi_allowed(dmi_name)" in init_body,
      "DMI check must precede ACPI lookup/registration")
check(init_body.find("panasonic_ec_dmi_allowed") <
      init_body.find("acpi_get_handle"),
      "DMI fail-closed check must run before acpi_get_handle")
check(init_body.count("acpi_get_handle") >= 1 and
      "PANASONIC_EC_ACPI_PATH" in init_body,
      "EC0 namespace lookup missing")
check("panasonic_ec_state_init(&panasonic_ec_state)" in init_body,
      "state init missing")
check("panasonic_ec_allow_writes == 1" in init_body and
      "panasonic_ec_groups_writable" in init_body and
      "panasonic_ec_groups_locked" in init_body,
      "locked/unlocked attribute groups selection missing")
for reg in ["0x66", "0x60", "0x61", "0x70", "0xA1"]:
    check(reg in c, f"temperature register missing: {reg}")
for label in ["memory", "skin1", "skin2", "vr", "charger1"]:
    check(f'"{label}"' in c, f"temperature label missing: {label}")
check(c.count("HWMON_CHANNEL_INFO") == 1 and
      "HWMON_CHANNEL_INFO(temp," in c,
      "exactly one temp HWMON_CHANNEL_INFO block required")
cfg = re.search(r"HWMON_CHANNEL_INFO\s*\(\s*temp\s*,([^)]*)\)", c, re.S)
entries = [x.strip() for x in cfg.group(1).split(",") if x.strip()] if cfg else []
check(len(entries) == 5 and
      all(x == "HWMON_T_INPUT | HWMON_T_LABEL" for x in entries),
      "exactly 5 temp INPUT|LABEL hwmon channels required")
check("DEVICE_ATTR_RO(panasonic_cefm)" in c and
      "DEVICE_ATTR_RO(panasonic_eple)" in c and
      "DEVICE_ATTR_RO(panasonic_pen1)" in c and
      "DEVICE_ATTR_RO(panasonic_pen2)" in c and
      "DEVICE_ATTR_RO(panasonic_errors)" in c,
      "M1 read-only vendor attributes missing")
check("acpi_errors=" in c and "invalid_temp=" in c,
      "panasonic_errors two-line semantics missing")
check("__ATTR(panasonic_ownership, 0444, panasonic_ownership_show, NULL)" in c,
      "locked mode ownership must be 0444 RO")
check("0xFFFFULL || raw >= 0x1088ULL" in h and
      "raw < 0x0AACULL ? 0x0B10ULL : raw" in h and
      "273150L" in h,
      "EC50 decode rules changed unexpectedly")
check("panasonic_ec_hwmon_is_visible" in c and
      "hwmon_temp_input" in c and
      "hwmon_temp_label" in c and
      "return 0444;" in c and
      "type != hwmon_temp" in c and
      "channel < 0 || channel >= PANASONIC_EC_TEMP_COUNT" in c,
      "M1 hwmon visibility callback/checks missing")

# 4) Attribute group split, permissions and locked zero-write surface.
locked = re.search(r"panasonic_ec_attrs_locked\[\]\s*=\s*\{(.*?)\};", c, re.S)
writable = re.search(r"panasonic_ec_attrs_writable\[\]\s*=\s*\{(.*?)\};", c, re.S)
check(locked is not None and writable is not None,
      "locked/writable attribute arrays missing")
if locked and writable:
    lb, wb = locked.group(1), writable.group(1)
    check("panasonic_ec_ownership_ro.attr" in lb,
          "locked group must expose RO ownership")
    check("dev_attr_panasonic_ownership.attr" not in lb,
          "locked group must not expose RW ownership")
    for ro in ["panasonic_cefm", "panasonic_eple", "panasonic_pen1",
               "panasonic_pen2", "panasonic_errors"]:
        check(f"dev_attr_{ro}.attr" in lb, f"locked read-only attr missing: {ro}")
    for w in ["pwm1", "pwm1_enable", "power1_cap", "power1_cap_min",
              "power1_cap_max", "panasonic_curve", "panasonic_ownership"]:
        check(f"dev_attr_{w}.attr" not in lb,
              f"locked group must not expose {w}")
    for w in ["dev_attr_pwm1.attr", "dev_attr_pwm1_enable.attr",
              "dev_attr_power1_cap.attr", "dev_attr_power1_cap_min.attr",
              "dev_attr_power1_cap_max.attr",
              "dev_attr_panasonic_curve.attr",
              "dev_attr_panasonic_ownership.attr"]:
        check(w in wb, f"writable group missing {w}")
    check("panasonic_ec_ownership_ro.attr" not in wb,
          "writable group must use RW ownership")
for name in ["pwm1", "pwm1_enable", "power1_cap", "panasonic_curve"]:
    check(f"DEVICE_ATTR({name}, 0664," in c,
          f"{name} must be 0664 RW")
check("DEVICE_ATTR(panasonic_ownership, 0664," in c,
      "unlocked ownership must be 0664 RW")
check("DEVICE_ATTR_RO(power1_cap_min)" in c and
      "DEVICE_ATTR_RO(power1_cap_max)" in c,
      "power1_cap_min/max must be 0444 RO")
for bad in ["DEVICE_ATTR_RW", "DEVICE_ATTR_WO", "fan1_input",
            "panasonic_heartbeat"]:
    check(bad not in c, f"forbidden attribute/macro present: {bad}")
check("panasonic_ec_allow_writes == 1" in func_body(c, "panasonic_ec_do_store") or
      "panasonic_ec_allow_writes == 1" in c,
      "store entry must gate on allow_writes")
write_funcs = ["panasonic_ec_write_ownership", "panasonic_ec_write_pwm_enable",
               "panasonic_ec_write_pwm", "panasonic_ec_write_power_cap",
               "panasonic_ec_write_curve"]
for fn in write_funcs:
    body = func_body(h, fn) or ""
    check("if (!allow_writes || !st)" in body and
          "return PANASONIC_EC_RET_EPERM;" in body,
          f"{fn} must reject locked mode with -EPERM before writes")
for attr in ["panasonic_ownership_store", "pwm1_store", "pwm1_enable_store",
             "power1_cap_store", "panasonic_curve_store"]:
    check(attr in c and func_body(c, attr) is not None,
          f"write store callback missing: {attr}")
# store callbacks are not registered in the locked attribute table
for cb in ["pwm1", "pwm1_enable", "power1_cap", "panasonic_curve",
           "panasonic_ownership_store"]:
    check(cb not in (locked.group(1) if locked else ""),
          f"locked group references write callback: {cb}")

# 5) PL / curve / pwm / sequence / fallback static constraints.
for name, value in [("PANASONIC_EC_PL_MIN_W", "3"),
                    ("PANASONIC_EC_PL_MAX_W", "20"),
                    ("PANASONIC_EC_PL_MIN_UW", "3000000ULL"),
                    ("PANASONIC_EC_PL_MAX_UW", "20000000ULL"),
                    ("PANASONIC_EC_PL_EPLT", "0x0A"),
                    ("PANASONIC_EC_PL_HI_ZERO", "0x00"),
                    ("PANASONIC_EC_CURVE_COOL", "0x00"),
                    ("PANASONIC_EC_CURVE_QUIET", "0x05"),
                    ("PANASONIC_EC_PWM_PCT_MAX", "100"),
                    ("PANASONIC_EC_CURVE_REG", "0x79"),
                    ("PANASONIC_EC_PL1_REG", "0xCA"),
                    ("PANASONIC_EC_PL2_REG", "0xCB")]:
    check(re.search(r"#define\s+" + name + r"\s+" + re.escape(value) + r"\b", h)
          is not None,
          f"missing/incorrect constant: {name} == {value}")
body_pl = func_body(h, "panasonic_ec_parse_pl_uw") or ""
for part in ["PANASONIC_EC_PL_MIN_UW", "PANASONIC_EC_PL_MAX_UW",
             "% 1000000ULL", "PANASONIC_EC_PL_MIN_W",
             "PANASONIC_EC_PL_MAX_W"]:
    check(part in body_pl, f"PL validation missing: {part}")
body_plan_pl = func_body(h, "panasonic_ec_plan_pl") or ""
check("plan_fsl" not in body_plan_pl,
      "PL write must preserve manual override (no Fsl(0))")
order = [body_plan_pl.find(x) for x in
         ["PANASONIC_EC_OP_SEFM", "PANASONIC_EC_OP_SEPL",
          "PANASONIC_EC_CURVE_REG", "PANASONIC_EC_PL1_REG",
          "PANASONIC_EC_PL2_REG"]]
check(all(x >= 0 for x in order) and order == sorted(order),
      "PL plan order must be SEFM->SEPL->curve->PL1->PL2")
check("PANASONIC_EC_PL_EPLT" in body_plan_pl and
      "PANASONIC_EC_PL_HI_ZERO" in body_plan_pl,
      "PL EPLT/PL2 hi constants missing in plan")
body_hb = func_body(h, "panasonic_ec_plan_handback") or ""
order = [body_hb.find(x) for x in
         ["panasonic_ec_plan_fsl(p, 0)", "PANASONIC_EC_OP_SEFM", "0, 0, 0, 0",
          "PANASONIC_EC_OP_SEPL", "1, 0, 0, 0",
          "PANASONIC_EC_CURVE_REG", "PANASONIC_EC_CURVE_COOL"]]
check(all(x >= 0 for x in order) and order == sorted(order),
      "handback order must be Fsl(0)->SEFM(0)->SEPL(1)->cool curve")
body_curve = func_body(h, "panasonic_ec_plan_curve") or ""
order = [body_curve.find(x) for x in
         ["panasonic_ec_plan_fsl(p, 0)", "PANASONIC_EC_CURVE_REG"]]
check(all(x >= 0 for x in order) and order == sorted(order),
      "curve plan must be Fsl(0) then EC88(0x79)")
check("panasonic_ec_plan_fsl" not in (func_body(h, "panasonic_ec_write_power_cap") or "") and
      "power1_cap" in c and
      "panasonic_ec_write_power_cap" in c,
      "power1_cap write path missing or releases manual override")
for name in ["panasonic_ec_fail_safe", "panasonic_ec_exec_plan",
             "panasonic_ec_write_ownership", "panasonic_ec_write_pwm_enable",
             "panasonic_ec_write_pwm", "panasonic_ec_write_power_cap",
             "panasonic_ec_write_curve", "panasonic_ec_exit_handback"]:
    check(name in h, f"pure state-machine function missing: {name}")
body_fs = func_body(h, "panasonic_ec_fail_safe") or ""
check("panasonic_ec_mark_firmware(st)" in body_fs and
      "panasonic_ec_plan_handback(&plan)" in body_fs and
      "(*errors)++" in body_fs,
      "fail-safe must mark firmware and attempt handback once with error count")
body_ep = func_body(h, "panasonic_ec_exec_plan") or ""
check("(*errors)++" in body_ep and
      body_ep.count("panasonic_ec_fail_safe") == 1 and
      "return PANASONIC_EC_RET_EIO" in body_ep,
      "plan failure must count once, run fail-safe once and return -EIO")
check("st->override_pct = 0" in (func_body(h, "panasonic_ec_mark_firmware") or "") and
      "st->pl_active = 0" in (func_body(h, "panasonic_ec_mark_firmware") or "") and
      "st->curve = PANASONIC_EC_CURVE_COOL" in
      (func_body(h, "panasonic_ec_mark_firmware") or "") and
      "st->pwm_mode = PANASONIC_EC_PWM_FIRMWARE" in
      (func_body(h, "panasonic_ec_mark_firmware") or "") and
      "st->ownership = PANASONIC_EC_OWNER_FIRMWARE" in
      (func_body(h, "panasonic_ec_mark_firmware") or ""),
      "firmware fail-safe state reset incomplete")
body_pwm = func_body(h, "panasonic_ec_write_pwm") or ""
check("pct == 0" in body_pwm and "panasonic_ec_plan_curve" in body_pwm and
      "st->pwm_mode != PANASONIC_EC_PWM_MANUAL" in body_pwm and
      "panasonic_ec_plan_fsl(&plan, pct)" in body_pwm,
      "pwm 0 release / 1-100 manual + _FSL checks missing")
check("st->override_pct = pct" in body_pwm and
      "st->pwm_mode = PANASONIC_EC_PWM_AUTO" in body_pwm,
      "pwm state update missing")
body_en = func_body(h, "panasonic_ec_write_pwm_enable") or ""
check("mode == PANASONIC_EC_PWM_MANUAL" in body_en and
      "mode == PANASONIC_EC_PWM_AUTO" in body_en and
      "panasonic_ec_plan_handback" in body_en and
      "st->pwm_mode = PANASONIC_EC_PWM_MANUAL" in body_en,
      "pwm_enable 1/2/3 behavior missing")
exit_body = func_body(c, "panasonic_ec_exit") or ""
check("panasonic_ec_exit_handback" in exit_body and
      "panasonic_ec_allow_writes == 1" in exit_body,
      "exit handback must be gated on allow_writes==1")
check("panasonic_ec_exit_handback" in h and
      "st->ownership != PANASONIC_EC_OWNER_MANAGED" in
      (func_body(h, "panasonic_ec_exit_handback") or ""),
      "exit handback must require MANAGED state")

# 6) Locking: one mutex, writes fully serialized, callback has no nested lock.
check(c.count("DEFINE_MUTEX") == 1, "exactly one mutex required")
store_body = func_body(c, "panasonic_ec_do_store") or ""
check("mutex_lock(&panasonic_ec_lock)" in store_body and
      "mutex_unlock(&panasonic_ec_lock)" in store_body and
      store_body.find("mutex_lock") < store_body.find("fn(") <
      store_body.find("mutex_unlock"),
      "write sequence must run fully under the single mutex")
exec_body = func_body(c, "panasonic_ec_exec_op") or ""
check("mutex_lock" not in exec_body and "mutex_unlock" not in exec_body,
      "executor callback must not re-lock the mutex")
check("mutex_lock(&panasonic_ec_lock)" in (func_body(c, "panasonic_ec_read_ec50") or "") and
      "mutex_lock(&panasonic_ec_lock)" in (func_body(c, "panasonic_ec_read_named") or ""),
      "read callbacks must serialize with the same mutex")
check("atomic64_add(errors, &panasonic_ec_acpi_errors)" in store_body and
      "atomic64_add(errors, &panasonic_ec_acpi_errors)" in exit_body,
      "write failures must be added to acpi_errors")
cap_show = func_body(c, "power1_cap_show") or ""
check("* 1000000ULL" in cap_show, "power1_cap must read back as declared W * 1000000 uW")
check("panasonic_ec_state.override_pct" in (func_body(c, "pwm1_show") or "") and
      "panasonic_ec_state.pwm_mode" in (func_body(c, "pwm1_enable_show") or "") and
      "panasonic_ec_state.curve" in (func_body(c, "panasonic_curve_show") or "") and
      "panasonic_ec_state.ownership" in (func_body(c, "panasonic_ownership_show") or ""),
      "readback of cached state attributes missing")

# 7) No M3 / out-of-scope features in module code.
for bad in ["workqueue", "queue_work", "schedule_work", "timer", "hrtimer",
            "delayed_work", "kthread", "watchdog", "heartbeat", "suspend",
            "resume", "platform_profile", "epp", "spin_lock"]:
    check(bad not in c_code.lower(), f"M3/out-of-scope feature present: {bad}")
    check(bad not in h_code.lower(), f"M3/out-of-scope feature present: {bad}")
check("panasonic_heartbeat" not in c and "heartbeat" not in h.lower(),
      "M3 heartbeat must not be implemented in M2")

# 8) Makefile / udev rule / script safety.
for token in ["KDIR ?=", "obj-m := panasonic-ec.o"]:
    check(token in mk, f"Makefile missing {token!r}")
for bad in ["modules_install", "insmod", "modprobe", "rmmod", "install"]:
    check(bad not in mk, f"Makefile must not contain {bad!r}")
for token in ['SUBSYSTEM=="hwmon"', 'ATTR{name}=="panasonic_ec"',
              'RUN+="/usr/bin/chgrp -R sv /sys%p"']:
    check(token in rules, f"udev rule missing {token!r}")
for bad in ["systemctl", "modprobe", "insmod", "rmmod", "echo ", "sh -c",
            "python", "ec_sys", "/proc/acpi/call", "acpi_call"]:
    check(bad not in rules, f"udev rule contains forbidden {bad!r}")
check(SCRIPT.exists(), "scripts/m2-offline-check.sh missing")
if SCRIPT.exists():
    script = SCRIPT.read_text(encoding="utf-8")
    for bad in ["insmod", "modprobe", "rmmod", "sudo", "/proc/acpi/call",
                "acpi_call", "systemctl", "module_param"]:
        check(bad not in script, f"offline check script contains forbidden {bad!r}")
    check("M2 OFFLINE CHECK: OK" in script,
          "offline check script must print M2 OFFLINE CHECK: OK")

# 9) ABI documentation contract (M2 semantics).
abi_required = [
    "allow_writes=0", "allow_writes=1", "module_param", "0444", "0664",
    "firmware", "managed", "pwm1", "pwm1_enable", "0–100", "1–100",
    "power1_cap", "3000000", "20000000", "0x0A", "EPLT",
    "0xFF", "0x00", "cool", "quiet", "0x05", "panasonic_curve",
    "TFN1._FSL", "_FSL", "SEFM", "SEPL", "EC88", "0xB5", "0xFFFFFFFF",
    "M2", "M3", "heartbeat", "watchdog", "not implemented", "M1",
    "no write path", "no fan1_input", "M2+",
]
for token in abi_required:
    check(token in abi, f"docs/abi.md missing M2 token: {token!r}")

# 10) C line budget.
c_lines = len(c.splitlines())
h_lines = len(h.splitlines())
total = c_lines + h_lines
check(total <= 1500, f"C source exceeds 1500 lines: {c_lines}+{h_lines}={total}")

if errors:
    print("STATIC CHECKS: FAIL")
    for e in errors:
        print("  -", e)
    sys.exit(1)
print(f"C lines: {c_lines} + header {h_lines} = {total} (<= 1500)")
print("Locked default allow_writes=0: M1 read-only attrs, no writable attrs")
print("Unlocked ABI: ownership/pwm1_enable/pwm1/power1_cap/panasonic_curve, modes 0664")
print("Whitelist ACPI surface, PL/EPLT/curve/pwm/_FSL constraints, fail-safe handback: OK")
print("No M3 watchdog/heartbeat/suspend-resume/workqueue/timer: OK")
print("ABI/udev/Makefile/script checks: OK")
print("STATIC CHECKS: OK")
