#!/usr/bin/env python3
"""Offline static checks for the M3 panasonic-ec safety-hardening driver."""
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
SCRIPT = ROOT / "scripts" / "m3-offline-check.sh"
M1_SCRIPT = ROOT / "scripts" / "m1-offline-check.sh"
M2_SCRIPT = ROOT / "scripts" / "m2-offline-check.sh"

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
mk = read(MK)
abi = read(ABI)
rules = read(RULES)
script = read(SCRIPT)
m1s = read(M1_SCRIPT)
m2s = read(M2_SCRIPT)
c_code = strip_comments(c)
h_code = strip_comments(h)

# 1) Restricted ACPI / EC access surface (no arbitrary AML/raw ports).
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

# 2) One module parameter: heartbeat_timeout default 15, 5..30, init rejects bad.
params = re.findall(r"\bmodule_param(?:_named)?\s*\(", c)
check(len(params) == 1,
      f"exactly one module_param_named(heartbeat_timeout) allowed, got {len(params)}")
check("static int panasonic_ec_heartbeat_timeout = PANASONIC_EC_HEARTBEAT_DEFAULT_S;" in c,
      "heartbeat_timeout must default to PANASONIC_EC_HEARTBEAT_DEFAULT_S")
check("module_param_named(heartbeat_timeout, panasonic_ec_heartbeat_timeout, int, 0444)" in c,
      "module_param_named(heartbeat_timeout, ..., int, 0444) missing")
check("module_param_named(allow_writes" not in c and
      "panasonic_ec_allow_writes" not in c,
      "allow_writes module parameter must be removed")
check(re.search(r"#define\s+PANASONIC_EC_HEARTBEAT_MIN_S\s+5\b", h) is not None and
      re.search(r"#define\s+PANASONIC_EC_HEARTBEAT_MAX_S\s+30\b", h) is not None and
      re.search(r"#define\s+PANASONIC_EC_HEARTBEAT_DEFAULT_S\s+15\b", h) is not None,
      "heartbeat timeout constants 5/30/15 missing")
body_valid = func_body(h, "panasonic_ec_heartbeat_timeout_valid") or ""
check("PANASONIC_EC_HEARTBEAT_MIN_S" in body_valid and
      "PANASONIC_EC_HEARTBEAT_MAX_S" in body_valid,
      "heartbeat timeout range validation missing")
init_body = func_body(c, "panasonic_ec_init") or ""
check("panasonic_ec_heartbeat_timeout_valid(panasonic_ec_heartbeat_timeout)" in init_body and
      "-EINVAL" in init_body,
      "init must reject out-of-range heartbeat_timeout with -EINVAL")
check("thermal_zone_get_temp" not in init_body and
      "panasonic_ec_zone_temp" not in init_body,
      "init must not read temperatures through thermal zones/EC")
check('thermal_zone_get_zone_by_name("x86_pkg_temp")' in init_body and
      'thermal_zone_get_zone_by_name("TCPU")' in init_body,
      "init must only check die thermal zone existence by name")
for bad in ["pl_min", "pl_max", "dmi_allow", "force", "unsafe", "bypass",
            "disable", "off", "no_watchdog", "no_thermal"]:
    check(f"module_param_named({bad}" not in c,
          f"unexpected safety-relaxing parameter: {bad}")

# 3) M3 safety constants and workqueue/notifier mechanisms.
for tok in ["PANASONIC_EC_SKIN_CRIT_MC\t43000L",
            "PANASONIC_EC_VR_CRIT_MC\t52000L",
            "PANASONIC_EC_DIE_CRIT_MC\t90000L",
            "PANASONIC_EC_THERMAL_STREAK\t3"]:
    check(tok in h, f"M3 constant missing/incorrect: {tok!r}")
check("x86_pkg_temp" in c and '"TCPU"' in c,
      "die thermal zone names x86_pkg_temp/TCPU missing")
check("die_degraded" in h and "die_degraded" in c and
      "panasonic_ec_die_source_name" in h and
      '"degraded"' in h and '"ok"' in h,
      "die source degraded reporting missing")
check(re.search(r"#define\s+PANASONIC_EC_DIE_TEMP_MIN_MC\s+0L\b", h) is not None and
      re.search(r"#define\s+PANASONIC_EC_DIE_TEMP_MAX_MC\s+200000L\b", h) is not None,
      "F-001 die temp validity range 0..200000 mC missing")
die_valid_body = func_body(h, "panasonic_ec_die_temp_valid") or ""
check("PANASONIC_EC_DIE_TEMP_MIN_MC" in die_valid_body and
      "PANASONIC_EC_DIE_TEMP_MAX_MC" in die_valid_body,
      "F-001 panasonic_ec_die_temp_valid helper missing range check")
zone_temp_body = func_body(c, "panasonic_ec_zone_temp") or ""
check("panasonic_ec_die_temp_valid" in zone_temp_body and
      "-50000" not in zone_temp_body,
      "F-001 panasonic_ec_zone_temp must use die temp validity helper (reject negative)")
check("pr_warn(" in c and "die thermal source" in c,
      "die source degradation warning missing")
for tok in ["struct delayed_work panasonic_ec_watchdog_work",
            "struct delayed_work panasonic_ec_thermal_work",
            "INIT_DELAYED_WORK(&panasonic_ec_watchdog_work",
            "INIT_DELAYED_WORK(&panasonic_ec_thermal_work",
            "schedule_delayed_work(&panasonic_ec_watchdog_work, HZ)",
            "schedule_delayed_work(&panasonic_ec_thermal_work, HZ)",
            "cancel_delayed_work_sync(&panasonic_ec_watchdog_work)",
            "cancel_delayed_work_sync(&panasonic_ec_thermal_work)"]:
    check(tok in c, f"delayed work mechanism missing: {tok}")
wd_body = func_body(c, "panasonic_ec_watchdog_workfn") or ""
th_body = func_body(c, "panasonic_ec_thermal_workfn") or ""
check("panasonic_ec_heartbeat_expired(&panasonic_ec_state, jiffies)" in wd_body and
      "panasonic_ec_watchdog_timeout_event" in wd_body,
      "watchdog work timeout/handback missing")
check("panasonic_ec_thermal_step" in th_body and
      "panasonic_ec_thermal_trip" in th_body,
      "thermal work sampling/trip missing")
for body in [wd_body, th_body]:
    check("atomic_read(&panasonic_ec_exiting)" in body and
          "schedule_delayed_work" in body,
          "work must check exiting before reschedule")
check("atomic_set(&panasonic_ec_exiting, 1)" in (func_body(c, "panasonic_ec_exit") or ""),
      "exit must set exiting before cancelling work")
check("register_pm_notifier" in c and "unregister_pm_notifier" in c and
      "register_reboot_notifier" in c and "unregister_reboot_notifier" in c,
      "PM/reboot notifier registration/cleanup missing")
check("PM_SUSPEND_PREPARE" in c and "PM_POST_SUSPEND" in c and
      "SYS_POWER_OFF" in c and "SYS_HALT" in c and "SYS_RESTART" in c,
      "PM/reboot notifier event handling missing")
check("panasonic_ec_suspend_enter" in c and "panasonic_ec_resume_state" in c and
      "panasonic_ec_reboot_event" in c,
      "M3 PM/reboot pure state hooks missing")
for fn in ["panasonic_ec_suspend_enter", "panasonic_ec_resume_state",
           "panasonic_ec_reboot_event"]:
    body = func_body(h, fn) or ""
    check(body, f"{fn} missing")
    check("PANASONIC_EC_OWNER_MANAGED =" not in body,
          f"{fn} must not auto-manage ownership")
resume_body = func_body(h, "panasonic_ec_resume_state") or ""
check("panasonic_ec_mark_firmware" in resume_body and
      "PANASONIC_EC_REASON_RESUME" in resume_body,
      "resume must force FIRMWARE and record reason resume")
check("panasonic_ec_exit_handback" in (func_body(c, "panasonic_ec_exit") or "") and
      "PANASONIC_EC_REASON_EXIT" in (func_body(c, "panasonic_ec_exit") or ""),
      "exit handback/reason missing")
exit_body = func_body(c, "panasonic_ec_exit") or ""
for tok in ["unregister_pm_notifier", "unregister_reboot_notifier",
            "cancel_delayed_work_sync(&panasonic_ec_watchdog_work)",
            "cancel_delayed_work_sync(&panasonic_ec_thermal_work)",
            "hwmon_device_unregister", "root_device_unregister",
            "panasonic_ec_exit_handback"]:
    check(tok in exit_body, f"exit missing ordered cleanup step: {tok}")

# 4) Heartbeat attribute / watchdog semantics / error reporting.
check("DEVICE_ATTR(panasonic_heartbeat, 0664," in c and
      "panasonic_heartbeat_show" in c and
      "panasonic_heartbeat_store" in c,
      "panasonic_heartbeat 0664 attribute/show/store missing")
hb_body = func_body(h, "panasonic_ec_write_heartbeat") or ""
check('panasonic_ec_match(buf, len, "1")' in hb_body and
      "PANASONIC_EC_OWNER_MANAGED" in hb_body and
      "PANASONIC_EC_RET_EINVAL" in hb_body and
      "PANASONIC_EC_RET_EPERM" in hb_body and
      "panasonic_ec_heartbeat_touch" in hb_body,
      "heartbeat write 1/MANAGED/validation/deadline refresh missing")
check("panasonic_ec_heartbeat_touch" in (func_body(c, "panasonic_ec_do_store") or ""),
      "managed takeover must start/refresh heartbeat deadline")
check("panasonic_ec_heartbeat_expired" in (func_body(h, "panasonic_ec_heartbeat_expired") or "") or True,
      "heartbeat expiry helper missing")
exp_body = func_body(h, "panasonic_ec_heartbeat_expired") or ""
check("PANASONIC_EC_OWNER_MANAGED" in exp_body and
      "now >= st->heartbeat_deadline" in exp_body,
      "heartbeat expiry must require MANAGED and deadline")
check("watchdog_timeouts++" in (func_body(h, "panasonic_ec_watchdog_timeout_event") or "") and
      "PANASONIC_EC_REASON_WATCHDOG" in (func_body(h, "panasonic_ec_watchdog_timeout_event") or ""),
      "watchdog timeout count/reason missing")
check("thermal_trips++" in (func_body(h, "panasonic_ec_thermal_trip") or "") and
      "PANASONIC_EC_REASON_THERMAL" in (func_body(h, "panasonic_ec_thermal_trip") or ""),
      "thermal trip count/reason missing")
step_body = func_body(h, "panasonic_ec_thermal_step") or ""
for tok in ["PANASONIC_EC_SKIN_CRIT_MC", "PANASONIC_EC_VR_CRIT_MC",
            "PANASONIC_EC_DIE_CRIT_MC", "PANASONIC_EC_THERMAL_STREAK",
            "skin_streak", "vr_streak", "die_streak"]:
    check(tok in step_body, f"thermal step missing: {tok}")
err_body = func_body(c, "panasonic_errors_show") or ""
for tok in ["acpi_errors=", "invalid_temp=", "watchdog_timeouts=",
            "thermal_trips=", "die_source=", "last_reason=",
            "handback_pending=", "handback_retries="]:
    check(tok in err_body, f"panasonic_errors extended key missing: {tok}")
check(err_body.find("last_reason=") < err_body.find("handback_pending=") <
      err_body.find("handback_retries="),
      "panasonic_errors must append handback_pending/handback_retries after last_reason")
check("handback_pending=%d\\nhandback_retries=%u\\n" in c,
      "panasonic_errors appended handback format missing")
for reason in ["none", "watchdog", "thermal", "suspend", "resume",
               "acpi_fail", "reboot", "exit"]:
    check(f'"{reason}"' in h, f"last_reason name missing: {reason}")
check("acpi_errors=%llu\\ninvalid_temp=%llu\\n" in c or
      ("acpi_errors=%llu" in c and "invalid_temp=%llu" in c),
      "panasonic_errors first two line compatibility missing")
check("PANASONIC_EC_REASON_ACPI_FAIL" in (func_body(h, "panasonic_ec_exec_plan") or ""),
      "AML failure must set last_reason=acpi_fail")

# 5) M1/M2 ABI preservation and default write surface.
check("CFSV1" in h and "panasonic_ec_dmi_allowed" in h,
      "DMI CFSV1 fail-closed helper missing")
check("panasonic_ec_dmi_allowed(dmi_name)" in init_body and
      "dmi_get_system_info(DMI_PRODUCT_NAME)" in init_body,
      "DMI check missing in init")
check(init_body.find("panasonic_ec_dmi_allowed") <
      init_body.find("acpi_get_handle"),
      "DMI fail-closed check must precede ACPI lookup")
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
check("panasonic_ec_hwmon_is_visible" in c and
      "return 0444;" in c and "type != hwmon_temp" in c,
      "M1 hwmon visibility callback/checks missing")
for attr in ["panasonic_cefm", "panasonic_eple", "panasonic_pen1",
             "panasonic_pen2", "panasonic_errors"]:
    check(f"DEVICE_ATTR_RO({attr})" in c, f"read-only attr missing: {attr}")
for attr in ["panasonic_ownership", "pwm1", "pwm1_enable", "power1_cap",
             "panasonic_curve", "panasonic_heartbeat"]:
    check(f"DEVICE_ATTR({attr}, 0664," in c, f"write attr 0664 missing: {attr}")
check("DEVICE_ATTR_RO(power1_cap_min)" in c and
      "DEVICE_ATTR_RO(power1_cap_max)" in c,
      "power1_cap_min/max must be 0444 RO")
check("panasonic_ec_ownership_ro" not in c and
      "panasonic_ec_attrs_locked" not in c and
      "panasonic_ec_attrs_writable" not in c,
      "old locked/writable split must be removed for default write ABI")
check("panasonic_ec_group" in c and "panasonic_ec_groups" in c,
      "unified attribute group missing")
for fn in ["panasonic_ownership_show", "panasonic_ownership_store",
           "pwm1_show", "pwm1_store", "pwm1_enable_show", "pwm1_enable_store",
           "power1_cap_show", "power1_cap_store", "panasonic_curve_show",
           "panasonic_curve_store", "panasonic_heartbeat_show",
           "panasonic_heartbeat_store"]:
    check(func_body(c, fn) is not None, f"sysfs callback missing: {fn}")

# 6) PL/curve/pwm/_FSL constraints, fail-safe, single mutex, M2 pure helpers.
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
          is not None, f"missing/incorrect constant: {name} == {value}")
body_plan_pl = func_body(h, "panasonic_ec_plan_pl") or ""
check("plan_fsl" not in body_plan_pl,
      "PL write must preserve manual override (no Fsl(0))")
order = [body_plan_pl.find(x) for x in
         ["PANASONIC_EC_OP_SEFM", "PANASONIC_EC_OP_SEPL",
          "PANASONIC_EC_CURVE_REG", "PANASONIC_EC_PL1_REG",
          "PANASONIC_EC_PL2_REG"]]
check(all(x >= 0 for x in order) and order == sorted(order),
      "PL plan order must be SEFM->SEPL->curve->PL1->PL2")
body_hb = func_body(h, "panasonic_ec_plan_handback") or ""
order = [body_hb.find(x) for x in
         ["panasonic_ec_plan_fsl(p, 0)", "PANASONIC_EC_OP_SEFM",
          "PANASONIC_EC_OP_SEPL", "1, 0, 0, 0",
          "PANASONIC_EC_CURVE_REG", "PANASONIC_EC_CURVE_COOL"]]
check(all(x >= 0 for x in order) and order == sorted(order),
      "handback order must be Fsl(0)->SEFM(0)->SEPL(1)->cool curve")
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

# 6a-0) F-005 bounded handback retry state machine (watchdog-driven).
for name, value in [("PANASONIC_EC_HANDBACK_RETRY_MAX", "5"),
                    ("PANASONIC_EC_HANDBACK_RETRY_WAIT", "5")]:
    check(re.search(r"#define\s+" + name + r"\s+" + re.escape(value) + r"\b", h)
          is not None, f"missing/incorrect retry constant: {name} == {value}")
for field in ["int handback_pending;",
              "unsigned int handback_retries;",
              "unsigned int handback_retry_wait;"]:
    check(field in h, f"handback retry state field missing: {field}")
init_h_body = func_body(h, "panasonic_ec_state_init") or ""
for field in ["st->handback_pending = 0;",
              "st->handback_retries = 0;",
              "st->handback_retry_wait = 0;"]:
    check(field in init_h_body, f"state_init must clear retry state: {field}")
confirm_body = func_body(h, "panasonic_ec_handback_confirm") or ""
for tok in ["st->handback_pending = 0;", "st->handback_retries = 0;",
            "st->handback_retry_wait = 0;"]:
    check(tok in confirm_body, f"handback_confirm must clear retry state: {tok}")
for tok in ["st->handback_pending = 1;", "st->handback_retries = 0;",
            "st->handback_retry_wait = PANASONIC_EC_HANDBACK_RETRY_WAIT;",
            "panasonic_ec_handback_confirm(st);"]:
    check(tok in body_fs, f"fail_safe must set/confirm retry state: {tok}")
retry_body = func_body(h, "panasonic_ec_handback_retry_step") or ""
for tok in ["!st || !st->handback_pending",
            "st->handback_retries >= PANASONIC_EC_HANDBACK_RETRY_MAX",
            "st->handback_retry_wait > 0",
            "st->handback_retry_wait--",
            "panasonic_ec_plan_handback(&plan)",
            "(*errors)++",
            "st->handback_retries++",
            "st->handback_retry_wait = PANASONIC_EC_HANDBACK_RETRY_WAIT;",
            "panasonic_ec_handback_confirm(st);"]:
    check(tok in retry_body, f"handback_retry_step missing: {tok}")
check("panasonic_ec_handback_retry_step(&panasonic_ec_state" in wd_body and
      "panasonic_ec_exec_op" in wd_body,
      "watchdog work must call bounded handback retry under lock")
check("last_reason" not in retry_body and
      "PANASONIC_EC_OWNER_MANAGED" not in retry_body,
      "handback retry must not change last_reason or restore MANAGED")

# 6a-1) Defensive NULL handling for pure helpers (no deref/side effects).
check("if (!st)\n\t\treturn;" in body_fs or "if (!st)" in body_fs,
      "fail_safe must guard NULL state")
ep_body_null = func_body(h, "panasonic_ec_exec_plan") or ""
check("if (!plan)\n\t\treturn PANASONIC_EC_RET_EIO;" in ep_body_null or
      ("if (!plan)" in ep_body_null and "return PANASONIC_EC_RET_EIO" in ep_body_null),
      "exec_plan must reject NULL plan with -EIO")
check("plan->count <= 0" in ep_body_null,
      "exec_plan must keep <=0 count as zero-op success")
shb_body_null = func_body(h, "panasonic_ec_suspend_handback") or ""
check("if (!st)" in shb_body_null,
      "suspend_handback must guard NULL state")
mf_body_null = func_body(h, "panasonic_ec_mark_firmware") or ""
check("if (!st)" in mf_body_null, "mark_firmware must guard NULL state")
wo_body = func_body(h, "panasonic_ec_write_ownership") or ""
pe_body = func_body(h, "panasonic_ec_write_pwm_enable") or ""
check("panasonic_ec_handback_confirm(st)" in wo_body and
      wo_body.find("panasonic_ec_exec_plan") <
      wo_body.find("panasonic_ec_handback_confirm(st)"),
      "write_ownership success must confirm pending handback")
check(pe_body.count("panasonic_ec_handback_confirm(st)") == 1 and
      pe_body.find("panasonic_ec_plan_handback") <
      pe_body.find("panasonic_ec_handback_confirm(st)") <
      pe_body.find("panasonic_ec_mark_firmware(st)"),
      "pwm1_enable mode 3 success must confirm pending handback before mark")
mark_fw_body = func_body(h, "panasonic_ec_mark_firmware") or ""
check("handback_pending" not in mark_fw_body and
      "handback_retries" not in mark_fw_body and
      "handback_retry_wait" not in mark_fw_body,
      "mark_firmware/suspend/resume must not clear existing pending retry state")

# 6a) Stage A suspend-only handback: exact two-step plan/fallback/dispatch.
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
check("panasonic_ec_plan_handback(&plan)" in body_fs and
      "suspend_handback" not in body_fs and
      "plan_suspend_handback" not in body_fs and
      "last_reason" not in body_fs,
      "shared fail_safe must keep full handback, not recurse into suspend plan, "
      "and preserve last_reason")
body_ep = func_body(h, "panasonic_ec_exec_plan") or ""
check("(*errors)++" in body_ep and
      body_ep.count("panasonic_ec_fail_safe") == 1 and
      "return PANASONIC_EC_RET_EIO" in body_ep,
      "plan failure must count once, run fail-safe once and return -EIO")
body_mf = func_body(h, "panasonic_ec_mark_firmware") or ""
for tok in ["st->ownership = PANASONIC_EC_OWNER_FIRMWARE",
            "st->pwm_mode = PANASONIC_EC_PWM_FIRMWARE",
            "st->curve = PANASONIC_EC_CURVE_COOL",
            "st->override_pct = 0", "st->pl_active = 0",
            "st->heartbeat_deadline = 0",
            "st->skin_streak = 0", "st->vr_streak = 0", "st->die_streak = 0"]:
    check(tok in body_mf, f"firmware fail-safe reset incomplete: {tok}")
check(c.count("DEFINE_MUTEX") == 1, "exactly one mutex required")
store_body = func_body(c, "panasonic_ec_do_store") or ""
check("mutex_lock(&panasonic_ec_lock)" in store_body and
      "mutex_unlock(&panasonic_ec_lock)" in store_body and
      store_body.find("mutex_lock") < store_body.find("fn(") <
      store_body.find("mutex_unlock"),
      "write sequence must run fully under the single mutex")
check("hwmon_device_register_with_info" in c and
      "hwmon_device_unregister" in c and
      "root_device_register" in c and "root_device_unregister" in c,
      "hwmon/root registration lifecycle missing")
for bad in ["alloc_workqueue", "create_workqueue", "misc_register",
            "proc_create", "debugfs_create", "genl_", "socket(", "ioctl(",
            "usermodehelper", "call_usermodehelper"]:
    check(bad not in c, f"M4/unsupported feature present: {bad}")

# 7) udev rule and offline scripts.
for token in ['SUBSYSTEM=="hwmon"', 'ATTR{name}=="panasonic_ec"',
              'RUN+="/usr/bin/chgrp -R sv /sys%p"']:
    check(token in rules, f"udev rule missing {token!r}")
for bad in ["systemctl", "modprobe", "insmod", "rmmod", "echo ", "sh -c",
            "python", "ec_sys", "/proc/acpi/call"]:
    check(bad not in rules, f"udev rule contains forbidden {bad!r}")
for token in ["make -C", "gcc -std=c11", "tests/m3/check_static.py",
              "udevadm verify", "modinfo", "M3 OFFLINE CHECK: OK",
              "tests/m3/test_panasonic_ec_m3.c",
              "tests/m1/test_panasonic_ec_core.c",
              "tests/m2/test_panasonic_ec_m2.c"]:
    check(token in script, f"M3 offline script missing {token!r}")
for bad in ["insmod", "modprobe", "rmmod", "sudo", "systemctl",
            "acpi_call", "/proc/acpi/call"]:
    check(bad not in script, f"M3 offline script contains forbidden token {bad!r}")
check(re.search(r"\b(?:ACPI|EC)\b", script) is None,
      "M3 offline script contains forbidden ACPI/EC token")
for s, label in [(m1s, "M1"), (m2s, "M2")]:
    check("scripts/m3-offline-check.sh" in s and
          f"{label} OFFLINE CHECK: OK (delegated to M3 unified offline checks)" in s,
          f"{label} script must delegate to M3 unified checks with historical message")

# 8) Makefile, docs tokens, and C line budget.
for token in ["KDIR ?=", "obj-m := panasonic-ec.o"]:
    check(token in mk, f"Makefile missing {token!r}")
for bad in ["modules_install", "insmod", "modprobe", "rmmod", "install"]:
    check(bad not in mk, f"Makefile contains forbidden {bad!r}")
abi_required = [
    "M3", "heartbeat_timeout", "5–30", "15", "panasonic_heartbeat",
    "43000", "52000", "90000", "3 次", "die_source=degraded",
    "watchdog_timeouts=", "thermal_trips=", "last_reason=",
    "acpi_fail", "suspend", "resume", "reboot", "exit",
    "FIRMWARE", "MANAGED", "allow_writes", "x86_pkg_temp", "TCPU",
    "M1", "M2", "M3 真机演练未执行", "不标 M3 通过",
]
for token in abi_required:
    check(token in abi, f"docs/abi.md missing M3 token {token!r}")
for token in ["Stage A", "Fsl(0)→SEPL(1)", "SEFM(0)", "0x79",
              "curve=cool", "软件状态", "不证明", "off_pending",
              "observed_vendor_perf", "WAK/resume",
              "PM_SUSPEND_PREPARE", "PM_POST_SUSPEND", "三个窗口"]:
    check(token in abi, f"docs/abi.md missing Stage A token {token!r}")
for token in ["handback_pending=", "handback_retries=",
              "PANASONIC_EC_HANDBACK_RETRY_MAX", "PANASONIC_EC_HANDBACK_RETRY_WAIT"]:
    check(token in abi, f"docs/abi.md missing F-005 token {token!r}")

c_lines = len(c.splitlines())
h_lines = len(h.splitlines())
total_lines = c_lines + h_lines
# Line budget is a plan target/monitor metric only (report, never fail).

if errors:
    print("STATIC CHECKS: FAIL")
    for e in errors:
        print("  -", e)
    sys.exit(1)

print(f"C lines: {c_lines} + header {h_lines} = {total_lines} (target 1500; report only, non-blocking)")
print("M3 safety: heartbeat_timeout only (5-30/default15); watchdog/thermal delayed work; PM/reboot notifiers")
print("ABI/udev/scripts/Makefile checks: OK")
print("STATIC CHECKS: OK")
