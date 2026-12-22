#!/usr/bin/env bash
# Read-only preflight for sv-next M0.
# Prints DMI product name, kernel release and interface existence only.
# It never writes files/devices, never reads /proc/acpi/call, never calls
# ACPI/EC methods, never loads/unloads modules, never touches services.
set -u

printf '%s\n' 'READ-ONLY PREFLIGHT: no writes, no EC/ACPI calls, no module load, no service changes'

product_path=/sys/class/dmi/id/product_name
if [ -r "$product_path" ]; then
  product_name=$(tr -d '\n' < "$product_path")
  printf 'product_name: %s\n' "$product_name"
else
  printf 'product_name: absent (%s)\n' "$product_path"
fi

kernel_release=$(uname -r)
printf 'kernel: %s\n' "$kernel_release"

paths=(
  /sys/class/hwmon
  /sys/class/powercap
  /sys/firmware/acpi/tables/DSDT
  /sys/devices/system/cpu/intel_pstate/no_turbo
  /sys/firmware/acpi/platform_profile
  /sys/module/acpi_call
  /sys/module/ec_sys
  /proc/acpi/call
)

for path in "${paths[@]}"; do
  if [ -e "$path" ]; then
    printf 'present  %s\n' "$path"
  else
    printf 'absent   %s\n' "$path"
  fi
done

exit 0
