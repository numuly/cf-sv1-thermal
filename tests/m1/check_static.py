#!/usr/bin/env python3
"""Offline static checks for the M1 read-only panasonic-ec module."""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
KDIR = ROOT / "kernel" / "panasonic-ec"
C_FILE = KDIR / "panasonic-ec.c"
H_FILE = KDIR / "panasonic-ec-core.h"
MAKEFILE = KDIR / "Makefile"
ABI = ROOT / "docs" / "abi.md"
RULES = ROOT / "systemd" / "70-panasonic-ec.rules"

errors = []


def check(cond, msg):
    if not cond:
        errors.append(msg)


def read(path):
    return path.read_text(encoding="utf-8")


c_text = read(C_FILE)
h_text = read(H_FILE)
make_text = read(MAKEFILE)
abi_text = read(ABI)
rules_text = read(RULES)

# 1) No forbidden write/control/loading patterns in kernel C sources.
forbidden = [
    "sefm", "sepl", "sefd", "ec88", "_fsl",
    "0xca", "0xcb", "0x77", "0x79",
    "fan_profile", "power_limit", "pwm1", "power1_cap",
    "module_param", "device_attr_rw", "device_attr_wo",
    ".store", ".write", "acpi_evaluate_object", "workqueue", "timer",
    "device_attr_wo", "device_attr_rw",
]
for label, text in [("panasonic-ec.c", c_text), ("panasonic-ec-core.h", h_text)]:
    low = text.lower()
    for token in forbidden:
        check(token not in low, f"{label}: forbidden token {token!r}")

check(".write" not in c_text and ".store" not in c_text,
      "panasonic-ec.c must not define write/store callbacks")
check("acpi_evaluate_integer" in c_text, "acpi_evaluate_integer missing")
check("acpi_evaluate_backend" not in c_text, "unexpected backend")
# Only the two read-only ACPI helpers may call acpi_evaluate_integer.
check(c_text.count("acpi_evaluate_integer") == 2,
      f"expected exactly 2 acpi_evaluate_integer calls, got {c_text.count('acpi_evaluate_integer')}")
for bad in ["acpi_evaluate_", "acpi_execute", "acpi_remove", "acpi_install"]:
    if bad == "acpi_evaluate_":
        check(not re.search(r"acpi_evaluate_(?!integer)", c_text),
              "unexpected acpi_evaluate_* call")
    else:
        check(bad not in c_text, f"forbidden ACPI helper {bad}")

# 2) Required read-only declarations.
check("panasonic_ec" in c_text, "hwmon/device name panasonic_ec missing")
check('"\\\\_SB.PC00.LPCB.EC0"' in c_text, "EC ACPI path missing")
check("dmi_get_system_info(DMI_PRODUCT_NAME)" in c_text, "DMI_PRODUCT_NAME read missing")
check("CFSV1" in h_text, "DMI prefix CFSV1 missing")
check("root_device_register" in c_text and "root_device_unregister" in c_text,
      "root device register/unregister missing")
check("hwmon_device_register_with_info" in c_text and
      "hwmon_device_unregister" in c_text,
      "hwmon register/unregister missing")
check("DEFINE_MUTEX" in c_text and "mutex_lock" in c_text and
      "mutex_unlock" in c_text, "ACPI serialization mutex missing")
check("atomic64_inc" in c_text and "atomic64_read" in c_text,
      "atomic error counters missing")
check('"EC50"' in c_text, "EC50 read missing")
for name in ("CEFM", "EPLE", "PEN1", "PEN2"):
    check(f'"{name}"' in c_text, f"AML state name {name} missing")

regs = ["0x66", "0x60", "0x61", "0x70", "0xA1"]
labels = ["memory", "skin1", "skin2", "vr", "charger1"]
positions = [c_text.find(r) for r in regs]
check(all(p >= 0 for p in positions) and positions == sorted(positions),
      "temperature register order mismatch")
lpos = [c_text.find(f'"{x}"') for x in labels]
check(all(p >= 0 for p in lpos) and lpos == sorted(lpos),
      "temperature label order mismatch")

for attr in ["panasonic_ownership", "panasonic_cefm", "panasonic_eple",
             "panasonic_pen1", "panasonic_pen2", "panasonic_errors"]:
    check(f"DEVICE_ATTR_RO({attr})" in c_text, f"read-only attr missing: {attr}")
check("acpi_errors=" in c_text and "invalid_temp=" in c_text,
      "panasonic_errors keys missing")
check('panasonic_ownership_show' in c_text and '"firmware\\n"' in c_text,
      "ownership firmware output missing")
check("0x%llx\\n" in c_text, "hex state output format missing")

# 3) No write path / no module parameters in the C source.
for bad in ["DEVICE_ATTR_RW", "DEVICE_ATTR_WO", "DEVICE_ATTR(",
            "pwm1_enable", "power1_cap_min", "platform_profile"]:
    check(bad not in c_text, f"write/M2-only symbol present: {bad}")

# 4) ABI document contract checks.
abi_required = [
    "panasonic-ec.ko", "panasonic_ec", "CFSV1*", "fail-closed",
    "temp1_input", "temp2_input", "temp3_input", "temp4_input", "temp5_input",
    "memory", "skin1", "skin2", "vr", "charger1",
    "panasonic_ownership", "panasonic_cefm", "panasonic_eple",
    "panasonic_pen1", "panasonic_pen2", "panasonic_errors",
    "acpi_errors=", "invalid_temp=",
    "0xFFFF", "0x1088", "0x0AAC", "0x0B10",
    "raw*100 - 273150", "millidegC", "M1", "M2",
    "pwm1", "pwm1_enable", "power1_cap", "power1_cap_min", "power1_cap_max",
    "3000000", "20000000", "panasonic_curve", "panasonic_heartbeat",
    "firmware", "managed", "no fan1_input", "no write path",
    "M1 hwmon", "M1 vendor", "M2+", "0444", "-EIO", "-EINVAL",
    "70-panasonic-ec.rules", "chgrp -R sv /sys%p",
]
for token in abi_required:
    check(token in abi_text, f"docs/abi.md missing token {token!r}")

# 5) udev rule checks.
for token in ['SUBSYSTEM=="hwmon"', 'ATTR{name}=="panasonic_ec"',
              'RUN+="/usr/bin/chgrp -R sv /sys%p"']:
    check(token in rules_text, f"udev rule missing {token!r}")
for bad in ["systemctl", "modprobe", "insmod", "rmmod", "echo ", "sh -c",
            "python", "ec_sys", "/proc/acpi/call"]:
    check(bad not in rules_text, f"udev rule contains forbidden {bad!r}")

# 6) Makefile and size budget.
for token in ["KDIR ?=", "obj-m := panasonic-ec.o"]:
    check(token in make_text, f"Makefile missing {token!r}")
for bad in ["modules_install", "insmod", "modprobe", "rmmod", "install"]:
    check(bad not in make_text, f"Makefile contains forbidden {bad!r}")

c_lines = len(c_text.splitlines())
h_lines = len(h_text.splitlines())
total_lines = c_lines + h_lines
check(total_lines <= 1500, f"C source exceeds 1500 lines: {total_lines}")

if errors:
    print("STATIC CHECKS: FAIL")
    for e in errors:
        print("  -", e)
    sys.exit(1)

print(f"C lines: {c_lines} + header {h_lines} = {total_lines} (<= 1500)")
print("No write attributes/paths, no module parameters, only read-only ACPI integer calls")
print("ABI/udev/Makefile checks: OK")
print("STATIC CHECKS: OK")
