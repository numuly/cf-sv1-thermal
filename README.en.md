# CF-SV1 Thermal

<p align="center"><a href="README.md">简体中文</a> | <a href="README.en.md">English</a> | <a href="README.ja.md">日本語</a></p>

A **Linux thermal and performance management tool** for the Panasonic CF-SV1: it reverse-engineers all of the machine's fan and power EC parameters and fully controls its fan and power settings on Linux through an out-of-tree `panasonic_ec` hwmon kernel module.

It adjusts automatically from temperature and system load, and also allows manual control of the fan, CPU performance and power limits, switching between quiet, cool, fast and power-saving.

The current 2.x mainline uses an out-of-tree `panasonic_ec` hwmon kernel module + a single std-only Rust `sv` binary (daemon + CLI) + systemd/udev integration. `acpi_call`, `sv-hw`, sentinel/timer, `sv-acpi-guard` and `sv-tray` are no longer used; userspace controls the module via sysfs only. Historical sources and docs remain in `CF-SV1 Thermal old/` for reference only and are not part of current builds or releases.

## Platform support

- **Only `CFSV1*` is supported**: EC registers, command bytes, thermal tables and the sysfs ABI are CF-SV1 constants; configuration only selects policy and fan profile names and cannot add new models, see `docs/contract.md` / `docs/abi.md`.
- Read-only/observation commands can run on non-target machines against whatever sysfs is visible; taking control requires the `panasonic_ec` module and the matching hardware ABI.

## Installation

```sh
sudo apt install ./sv_*.deb
sudo dnf install ./sv-*.rpm
sudo pacman -U sv-*.pkg.tar.zst
```

Requires `systemd` and `dkms` (kernel headers and `mokutil` are recommended); `acpi_call` is no longer needed. On supported hardware a fresh install enables `sv.service` and asks for a reboot; after reboot `modules-load.d` loads the module and `sv.service` starts. See `packaging/README.md` for dependencies, offline preflight and Secure Boot/MOK details; upgrading sv rebuilds `panasonic_ec` when needed and briefly hands control back to firmware under safe conditions.

## Common commands

Details are authoritative in `sv --help` / `sv help <command>`; options follow the actual output.

```sh
sv status                  # config/telemetry/daemon summary
sv sensors                 # read-only temperature/power/fan/PL/error sensors
sv policy --kv             # effective policy/intent/desired lever (supports --json/--kv)
sv doctor [--all|--json]   # read-only health checks; exits 1 when unhealthy
sv tier [auto|power-saver|balanced|performance]  # auto: enters performance on AC after 10 s all-cores busy, returns to balanced after 60 s no longer all-cores busy; battery (or unknown power state) forces power-saver
sv turbo [auto|on|off]     # turbo policy; guarded by temperature/fault/battery checks
sv firmware [on|off]       # on hands fan/PL/EPP back to firmware, off returns to closed-loop sv
sv pl [auto|N [M]|--reset|--clear]  # set PL limits (each 3..=20 W) or restore auto
sv fan-profile [quiet|cool|list]  # read or select fan profile
sv restore                 # reset config and intents to defaults (firmware handback); does not stop the service or change autostart
sv off / sv on             # stop/start sv.service (off leaves turbo unchanged; autostart untouched)
sv menu                    # interactive menu (rich TTY UI; linear mode on pipes/TERM=dumb)
```

`sv mode` / `sv intent` are only **compatibility aliases**, not primary entry points; `--dry-run` plans every command without writing; safety-related writes (`firmware`/`restore`/`off`/`on`/`autostart`, etc.) require root.

## Machine-readable output and exit codes

- On success `--json` outputs `{"schema_version":1,"ok":true,"command":"…","data":{…}}`; on failure stdout is exactly one `{"schema_version":1,"ok":false,"command":"…","error":{"code":"…","message":"…"}}`.
- `--kv` prints flat `key=value` lines; combining `--json` and `--kv` is a usage error (exit 2).
- Exit codes: `0` success, `1` `sv doctor` unhealthy, `2` usage/config error, `3` IO/service failure or degraded sensor data.

## Safety / fail-safe

The baseline is cool: after any component crashes the machine is never hotter than cool. The `panasonic_ec` kernel module is the sole EC/ACPI executor and accepts only whitelisted methods and value ranges; the `sv` daemon runs unprivileged as `sv:sv` (systemd hardening, no capabilities) and controls the module only through hwmon sysfs, never accessing EC/ACPI directly. `acpi_call`, `sv-hw`, the separate sentinel/timer and `sv-acpi-guard` are no longer needed.

Kernel-side protections are independent: heartbeat watchdog and critical-temperature thermal trip (forcing cool/hand-back in any ownership); suspend/resume/reboot/ACPI failures keep or return to firmware hand-back and never automatically retake control. Userspace config parsing is strict and fail-closed: at startup/reload invalid config, non-zero error counters, unsafe temperatures or missing sensors leave/return control to firmware; an explicit `sv firmware off` (or `systemctl reload sv` after fixing the cause) is required to retake control. The control intent `/etc/sv/mode` is root-only (`0644 root:root`); the `sv-ctl` group can only write `/var/lib/sv/{tier,turbo}` and the manual fan marker with the existing permissions.

## Deploy / rollback

Fresh installs, upgrades and rollbacks all use distribution packages; upgrades preserve `/etc/sv/config.toml`, intents and `/etc/default/sv`, rebuild the DKMS module as needed and restart the service safely when applicable.

To roll back, reinstall the previous version's package and verify with `sv doctor`. See `packaging/README.md` for install/upgrade/uninstall scripts, DKMS auto-rebuild, MOK and rollback details.

## Tests

```sh
cd userspace
cargo test --offline --locked
cargo clippy --offline --locked --all-targets -- -D warnings
cd ..
bash scripts/check-versions.sh
bash scripts/m4-offline-check.sh   # includes m3 kernel build/selftests, userspace tests and offline packaging checks
```

The last line of `scripts/m4-offline-check.sh` must be `M4 OFFLINE CHECK: OK`; offline gates do not load modules, write EC or modify the system. Real-machine/deployment/thermal evidence is recorded under `ec/evidence/` per the contract; this README does not claim unverified items passed.

## Documentation

- Packaging/upgrade/rollback: [packaging/README.md](packaging/README.md)
- Design baseline: [design.md](design.md)
- Contract/ABI: [docs/contract.md](docs/contract.md), [docs/abi.md](docs/abi.md)
- daemon/CLI: [docs/daemon.md](docs/daemon.md), [docs/cli.md](docs/cli.md)
- Gates/test report: [docs/gates.md](docs/gates.md), [docs/test-report.md](docs/test-report.md)
- Refactor plan and decisions: [docs/refactor-plan.md](docs/refactor-plan.md), `docs/decisions/`
- Development/operation rules: [AGENTS.md](AGENTS.md)

License: MIT, see [LICENSE](LICENSE); repository `numuly/cf-sv1-thermal`.
