#!/usr/bin/env bash
# M4 pure-offline check: M3 regression, userspace cargo checks, line/static
# gates, systemd/udev verification, offline .deb build/inspect.
# No system writes, no installs, no module load, no daemon run, no network.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export CARGO_NET_OFFLINE=true
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
EXPECTED_C_SHA="0d34ebce2545098fbc1655c3ff4ed2979e6870acf33a8c218c35125a5f3f442e"
EXPECTED_H_SHA="9dfc782c62251890dc7a05d155f281466b4e1f13848fac4fa50274433a03ea20"
EXPECTED_INPLACE_KO_SHA="6db25e53c8390acef61a33078fb102c20c1f81e9e17d2f22be2ecb952d5b86a4"
EXPECTED_DEB_VERSION="2.1.4"
fail() {
  echo "M4 OFFLINE CHECK: FAILED: $*" >&2
  exit 1
}
deb_prerm_stop_bad() {
  awk '
    /^[ \t]*remove[|]deconfigure[)]/ { branch=1; next }
    branch && /^[ \t]*;;/ { branch=0 }
    branch && /^[ \t]*esac/ { branch=0 }
    /systemctl[ \t]+(stop|disable)/ {
      if (!branch || (index($0, "systemctl stop sv.service") == 0 && index($0, "systemctl disable sv.service") == 0)) print FNR ":" $0
    }
  ' "$1"
}
echo "== M4 offline check =="
echo "root=$ROOT cwd=$(pwd)"
echo "kernel=$(uname -r) cargo_offline=$CARGO_NET_OFFLINE"
echo "tools:"
for tool in cargo rustc dpkg-deb systemd-analyze udevadm modinfo systemd-sysusers systemd-tmpfiles; do
  if command -v "$tool" >/dev/null 2>&1; then
    echo "  $(command -v "$tool")"
  else
    fail "required tool missing: $tool"
  fi
done
for tool in rpmbuild makepkg; do
  if command -v "$tool" >/dev/null 2>&1; then
    echo "  optional tool present: $tool -> $(command -v "$tool")"
  else
    echo "  optional tool missing (record only): $tool"
  fi
done
echo "  cargo: $(cargo --version)"
echo "  rustc: $(rustc --version)"
echo "  dpkg-deb: $(dpkg-deb --version | head -n 1)"
echo "  systemd-analyze: $(systemd-analyze --version | head -n 1)"
echo "  udevadm: $(udevadm --version)"
echo "  modinfo: $(modinfo -V | head -n 1)"

echo "== 1. M3 offline regression =="
M3_LOG="$TMP/m3.log"
if ! bash "$ROOT/scripts/m3-offline-check.sh" >"$M3_LOG" 2>&1; then
  cat "$M3_LOG"
  fail "m3-offline-check.sh failed"
fi
cat "$M3_LOG"
[ "$(tail -n 1 "$M3_LOG")" = "M3 OFFLINE CHECK: OK" ] || fail "M3 last line mismatch"

echo "== 2. userspace cargo test/clippy/build (offline locked) =="
(
  cd "$ROOT/userspace"
  cargo test --offline --locked
  cargo clippy --offline --locked --all-targets -- -D warnings
  cargo build --offline --locked --release
)

echo "== 3. line budgets (report only) and module hash =="
prod_lines="$(find "$ROOT/userspace/src" -type f -name '*.rs' -exec wc -l {} + | awk 'END {print $1}')"
test_lines="$(find "$ROOT/userspace/tests" -type f -name '*.rs' -exec wc -l {} + | awk 'END {print $1}')"
total_lines=$((prod_lines + test_lines))
echo "production Rust lines: $prod_lines (plan target 2500, report only)"
echo "test Rust lines: $test_lines; combined: $total_lines (plan target 6000, report only)"
[ "$prod_lines" -le 2500 ] || echo "  line report: production Rust above target, non-blocking"
[ "$total_lines" -le 6000 ] || echo "  line report: combined Rust above target, non-blocking"
c_lines="$(wc -l < "$ROOT/kernel/panasonic-ec/panasonic-ec.c")"
h_lines="$(wc -l < "$ROOT/kernel/panasonic-ec/panasonic-ec-core.h")"
k_total=$((c_lines + h_lines))
echo "kernel C+header lines: $c_lines + $h_lines = $k_total (plan target 1500, report only)"
[ "$k_total" -le 1500 ] || echo "  line report: kernel C+header above target, non-blocking"
actual_c="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec.c" | awk '{print $1}')"
actual_h="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec-core.h" | awk '{print $1}')"
echo "kernel source sha256: panasonic-ec.c=$actual_c panasonic-ec-core.h=$actual_h"
[ "$actual_c" = "$EXPECTED_C_SHA" ] || fail "kernel C source sha256 mismatch: $actual_c"
[ "$actual_h" = "$EXPECTED_H_SHA" ] || fail "kernel header sha256 mismatch: $actual_h"
actual_sha="$(sha256sum "$ROOT/kernel/panasonic-ec/panasonic-ec.ko" | awk '{print $1}')"
if [ "$ROOT" = "/root/sv-next" ]; then
  echo "in-place module sha256: $actual_sha"
  [ "$actual_sha" = "$EXPECTED_INPLACE_KO_SHA" ] || fail "in-place module sha256 mismatch: $actual_sha"
else
  echo "clean-copy module sha256 (path-dependent exact check skipped): $actual_sha"
fi

echo "== 4. static safety checks =="
if grep -Eq '^[[:space:]]*\[[^]]*dependencies[^]]*\]' "$ROOT/userspace/Cargo.toml"; then
  fail "Cargo.toml has a dependencies section"
fi
lock_pkgs="$(grep -c '^\[\[package\]\]' "$ROOT/userspace/Cargo.lock" || true)"
[ "$lock_pkgs" -eq 1 ] || fail "Cargo.lock has unexpected package count: $lock_pkgs"
[ "$(grep '^name = ' "$ROOT/userspace/Cargo.lock" || true)" = 'name = "sv"' ] || fail "Cargo.lock package is not sv only"
if grep -Eq '^dependencies[[:space:]]*=' "$ROOT/userspace/Cargo.lock"; then fail "Cargo.lock has dependencies"; fi
if grep -RnE '\b(serde|toml_edit|libc)\b' "$ROOT/userspace/src" "$ROOT/userspace/tests" "$ROOT/userspace/Cargo.toml"; then
  fail "external crate token found in userspace"
fi
echo "  crate dependencies: none (std-only, Cargo.lock only sv)"
if grep -RnE 'std::net|UnixListener|TcpListener|UdpSocket|TcpStream|UnixStream|socket\(' "$ROOT/userspace/src" "$ROOT/userspace/tests"; then
  fail "network/socket token found in userspace"
fi
echo "  network/socket APIs: none"
cmd_hits="$(grep -Rn 'Command::new' "$ROOT/userspace/src" "$ROOT/userspace/tests" || true)"
if [ -z "$cmd_hits" ] || [ "$(printf '%s\n' "$cmd_hits" | wc -l)" -ne 1 ] || ! grep -Fq -- 'Command::new("systemctl")' <<< "$cmd_hits" || ! grep -Fq -- '/userspace/src/service.rs:' <<< "$cmd_hits"; then
  fail "Command::new must be only systemctl in userspace/src/service.rs"
fi
echo "  external command: only $cmd_hits (controlled userspace/src/service.rs)"
noexec_re='py''thon|/bin/s''h'
if grep -RnE "$noexec_re" "$ROOT/userspace/src" "$ROOT/userspace/tests"; then
  fail "script command token found in userspace"
fi
bash_hits="$(grep -RnE '\bbash\b' "$ROOT/userspace/src" "$ROOT/userspace/tests" || true)"
if [ -n "$bash_hits" ] && printf '%s\n' "$bash_hits" | grep -vE '^.*/userspace/src/completions\.rs:[0-9]+:'; then
  fail "bash token outside controlled completions module"
fi
echo "  script command tokens: none (bash literal only in src/completions.rs completion data)"
acpi_re='/proc/a''cpi|acpi_''call|/dev/port|ioperm|outb\(|inb\(|ec_sys'
if grep -RnE "$acpi_re" "$ROOT/userspace/src" "$ROOT/userspace/tests"; then
  fail "ACPI/EC direct access token found in userspace"
fi
echo "  ACPI/EC direct access tokens: none"
ppd_ok="$(grep -Rn 'platform_profile' "$ROOT/userspace/src" "$ROOT/userspace/tests" || true)"
if [ -z "$ppd_ok" ] || printf '%s\n' "$ppd_ok" | grep -v 'pub const PPD_PROFILE' | grep -v 'backend.exists(PPD_PID) || backend.exists(PPD_PROFILE)'; then
  fail "platform_profile must only be the read-only PPD existence check"
fi
epp_hits="$(grep -RniE '\bepp\b|energy_performance_preference' "$ROOT/userspace/src" "$ROOT/userspace/tests" || true)"
if [ -n "$epp_hits" ]; then
  if printf '%s\n' "$epp_hits" \
    | grep -vE '^.*/userspace/(src/epp\.rs|tests/p2_epp\.rs):[0-9]+:' \
    | grep -vE '^.*/userspace/src/lib\.rs:[0-9]+:pub mod epp;$' \
    | grep -vE '^.*/userspace/src/(daemon|intent)\.rs:[0-9]+:(use crate::epp::|.*epp::| *// .*EPP)'; then
    fail "EPP token outside controlled epp module/daemon/intent wiring/tests"
  fi
fi
echo "  PPD platform_profile: existence check only; EPP: controlled epp.rs/daemon wiring/tests only"
unsafe_hits="$(grep -Rn '\bunsafe\b' "$ROOT/userspace/src" "$ROOT/userspace/tests" || true)"
if [ -n "$unsafe_hits" ]; then
  if printf '%s\n' "$unsafe_hits" \
    | grep -vE '^.*/userspace/src/main\.rs:[0-9]+:' \
    | grep -vE '^.*/userspace/src/tty\.rs:[0-9]+:(unsafe extern "C" \{|[[:space:]]*let rc = unsafe \{ ioctl\(0, TIOCGWINSZ, &mut ws as \*mut WinSize\) \};)$' \
    | grep -vE '^.*/userspace/tests/broken_pipe\.rs:[0-9]+:(unsafe extern "C" \{|[[:space:]]*let rc = unsafe \{ (pipe\(fds\.as_mut_ptr\(\)\)|close\(fds\[0\]\)) \};|[[:space:]]*let write_end = unsafe \{ OwnedFd::from_raw_fd\(fds\[1\]\) \};)$' \
    | grep -vE '^.*/userspace/tests/f002_safe_read\.rs:[0-9]+:(unsafe extern "C" \{|[[:space:]]*let rc = unsafe \{ mkfifo\(c\.as_ptr\(\), 0o600\) \};)$'; then
    fail "unsafe outside the main.rs signal / tty.rs ioctl / broken_pipe test / f002_safe_read test allowlist"
  fi
fi
echo "  unsafe: main.rs (signal/timerfd/poll/read/close FFI allowlist), tty.rs read-only ioctl allowlist, broken_pipe test pipe/close FFI and f002_safe_read test mkfifo FFI only"
# systemd unit/rule safety and sysusers/tmpfiles/modules-load config
for needle in \
  'After=systemd-modules-load.service systemd-sysusers.service systemd-tmpfiles-setup.service' \
  'User=sv' 'Group=sv' \
  'ExecStart=/usr/bin/sv daemon' 'ExecReload=/bin/kill -HUP $MAINPID' \
  'Restart=on-failure' 'RestartPreventExitStatus=2' 'ProtectSystem=strict' \
  'ReadWritePaths=/run/sv /var/lib/sv' 'NoNewPrivileges=yes' 'CapabilityBoundingSet=' \
  'ProtectKernelModules=yes' 'SystemCallArchitectures=native'; do
  grep -Fqx "$needle" "$ROOT/systemd/sv.service" || fail "missing unit directive: $needle"
done
if grep -Eq '^[[:space:]]*ExecStartPre=' "$ROOT/systemd/sv.service"; then
  fail "sv.service must not use ExecStartPre (RestartPreventExitStatus applies to the main process only)"
fi
if grep -Eq '^[[:space:]]*ProtectKernelTunables=' "$ROOT/systemd/sv.service"; then
  fail "ProtectKernelTunables must not be enabled"
fi
if grep -Eq '^[[:space:]]*ConditionPathExists=' "$ROOT/systemd/sv.service"; then
  fail "sv.service must not silently skip with ConditionPathExists"
fi
grep -Fq 'precheck runs inside the main process' "$ROOT/systemd/sv.service" || fail "unit comment does not document main-process precheck semantics"
echo "  sv.service directives: required set present; no ExecStartPre (main-process daemon precheck + RestartPreventExitStatus=2); no silence Condition; ProtectKernelTunables absent"
active_rules="$(grep -v '^[[:space:]]*#' "$ROOT/systemd/70-panasonic-ec.rules" | grep -v '^[[:space:]]*$')"
if grep -Eq 'ATTR\{[^}]+\}=([^=]|$)' <<< "$active_rules"; then
  fail "udev rule contains an ATTR value write"
fi
if grep -Eq 'PROGRAM|IMPORT|ENV\{|ENV\+=|RUN\+="[^"]*(/bin/sh|ba''sh|py''thon|systemctl|acpi|/proc)' <<< "$active_rules"; then
  fail "udev rule contains forbidden script/service/EC action"
fi
while IFS= read -r run_cmd; do
  [ -n "$run_cmd" ] || continue
  case "$run_cmd" in
    "/usr/bin/chgrp "*|"/usr/bin/chmod "*) ;;
    *) fail "unexpected udev RUN command: $run_cmd" ;;
  esac
done < <(printf '%s\n' "$active_rules" | grep -o 'RUN+="[^"]*"' | sed 's/^RUN+="//; s/"$//')
epp_rule="$(printf '%s\n' "$active_rules" | grep -F 'cpufreq/energy_performance_preference')"
[ -n "$epp_rule" ] || fail "EPP permission rule missing from udev rules"
grep -Fq -- 'SUBSYSTEM=="cpu"' <<< "$epp_rule" || fail "EPP rule subsystem mismatch"
grep -Fq -- 'ACTION=="add|change"' <<< "$epp_rule" || fail "EPP rule action mismatch"
grep -Fq -- 'KERNEL=="cpu[0-9]*"' <<< "$epp_rule" || fail "EPP rule glob must be cpu[0-9]*"
grep -Fq -- 'RUN+="/usr/bin/chgrp sv /sys/devices/system/cpu/%k/cpufreq/energy_performance_preference"' <<< "$epp_rule" || fail "EPP rule missing chgrp sv RUN"
grep -Fq -- 'RUN+="/usr/bin/chmod 0664 /sys/devices/system/cpu/%k/cpufreq/energy_performance_preference"' <<< "$epp_rule" || fail "EPP rule missing chmod 0664 RUN"
if grep -Eq 'ATTR\{|TEST|PROGRAM|IMPORT|ENV\{|/bin/sh|py''thon|systemctl' <<< "$epp_rule"; then
  fail "EPP rule contains forbidden value write/test/script/service"
fi
if grep -REn 'energy_performance_preference' "$ROOT/systemd" | grep -Eq 'ATTR\{[^}]*\}[[:space:]]*(=|!=)|TEST[[:space:]]*=='; then
  fail "udev systemd tree contains an EPP value write or TEST guard"
fi
if grep -RnE 'platform_''profile' "$ROOT/systemd"; then
  fail "systemd tree contains platform_profile token"
fi
echo "  udev rules active audit: permission-only chgrp/chmod, no value write/script/EC; EPP glob/cpu[0-9]* and paths verified"
tmp_active="$(grep -v '^[[:space:]]*#' "$ROOT/systemd/sv.tmpfiles.conf" | grep -v '^[[:space:]]*$')"
expected_tmp="$(printf 'd /run/sv 0755 sv sv -\nd /etc/sv 0755 root root -\nd /var/lib/sv 2775 sv sv-ctl -\nd /run/sv-sentinel 2775 sv sv-ctl -')"
[ "$tmp_active" = "$expected_tmp" ] || fail "sv.tmpfiles.conf content mismatch"
grep -Fqx 'g sv -' "$ROOT/systemd/sv.sysusers.conf" || fail "sysusers missing group sv"
grep -Fqx 'g sv-ctl -' "$ROOT/systemd/sv.sysusers.conf" || fail "sysusers missing group sv-ctl"
grep -Eq '^u sv - ' "$ROOT/systemd/sv.sysusers.conf" || fail "sysusers missing user sv"
grep -Fqx 'panasonic-ec' "$ROOT/systemd/modules-load.d/panasonic-ec.conf" || fail "modules-load entry missing"
grep -Fq 'modinfo name is' "$ROOT/systemd/modules-load.d/panasonic-ec.conf" || fail "modules-load naming comment missing"
echo "  tmpfiles/sysusers/modules-load config: OK"
cat > "$TMP/expected-config.toml" <<'CFG'
[sv]
version = 1
firmware_handback = false

[governor]
tier = "auto"

[fan]
mode = "pi"

[pl]
mode = "auto"
vendor_perf = false

[turbo]
mode = "auto"
CFG
cmp -s "$ROOT/systemd/config.toml" "$TMP/expected-config.toml" || fail "systemd/config.toml differs from Config::default() to_toml output"
echo "  systemd/config.toml default-config roundtrip: OK"
pack_forbidden='py''thon|acpi_''call|/proc/a''cpi|platform_''profile|ins''mod|su''do|dpkg[[:space:]]+-i|cu''rl|wg''et|https?://'
if grep -RniE "$pack_forbidden" "$ROOT/packaging"; then
  fail "forbidden token found in packaging tree"
fi
# Module load/unload/hot-swap is forbidden in packaging: no rmmod/insmod and
# no modprobe anywhere in packaging scripts (fresh install only enables and
# requires a reboot; upgrade try-restart only restarts userspace).
if grep -RniE 'rm''mod' "$ROOT/packaging"; then
  fail "rmmod token found in packaging tree"
fi
if grep -RniE 'mod''probe' "$ROOT/packaging" --exclude=README.md; then
  fail "modprobe token found in packaging scripts (fresh install must not load modules; reboot required)"
fi
grep -Fq 'if [ "$is_upgrade" = 1 ]; then' "$ROOT/packaging/deb/postinst.in" || fail "postinst missing upgrade/fresh split around fresh bootstrap"
fresh_block="$(awk '/^fresh_install_bootstrap\(\)/{f=1} /^case "\$1" in/{f=0} f' "$ROOT/packaging/deb/postinst.in")"
[ -n "$fresh_block" ] || fail "postinst missing fresh_install_bootstrap"
if grep -Eq 'systemctl[[:space:]]+(start|stop|is-active)([[:space:]]|$)|"phase":"managed"|/run/sv/state\.json|(^|[;&|[:space:]])mod''probe([[:space:]]|$)' <<< "$fresh_block"; then
  fail "fresh_install_bootstrap must not load modules, start/stop service, or poll active/managed state (enable + reboot required only)"
fi
for needle in 'systemctl preset sv.service' 'systemctl enable sv.service' 'reboot required' 'fresh install complete: sv.service enabled; reboot required'; do
  grep -Fq -- "$needle" <<< "$fresh_block" || fail "fresh_install_bootstrap missing required reboot-only logic: $needle"
done
if grep -RnE 'systemctl[[:space:]]+start([[:space:]]|$)' \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" "$ROOT/packaging/deb/preinst.in" "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/deb/prerm.in" "$ROOT/packaging/deb/postrm.in"; then
  fail "systemctl start is not allowed in packaging scripts (fresh install only enables + reboot required; upgrade uses try-restart in post handlers)"
fi
if grep -RnE 'systemctl[[:space:]]+(stop|disable)([[:space:]]|$)' \
  "$ROOT/packaging/deb/preinst.in" "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/deb/postrm.in"; then
  fail "systemctl stop/disable is only allowed in deb prerm, rpm %preun uninstall and arch pre_remove"
fi
deb_prerm_bad="$(deb_prerm_stop_bad "$ROOT/packaging/deb/prerm.in")"
if [ -n "$deb_prerm_bad" ]; then
  printf '%s\n' "$deb_prerm_bad"
  fail "only uninstall-time 'systemctl stop/disable sv.service' inside remove|deconfigure is allowed in deb prerm"
fi
rpm_stop_bad="$(awk '
  /^%[a-z]+ / { sec=$1 }
  /systemctl[ \t]+(stop|disable)/ {
    if (sec != "%preun" || (index($0, "systemctl stop sv.service") == 0 && index($0, "systemctl disable sv.service") == 0)) print FNR ":" $0
  }
' "$ROOT/packaging/rpm/sv.spec")"
if [ -n "$rpm_stop_bad" ]; then
  printf '%s\n' "$rpm_stop_bad"
  fail "only 'systemctl stop/disable sv.service' is allowed inside RPM %preun"
fi
arch_stop_bad="$(awk '
  /^pre_remove\(\)[ \t]*\{/ { fn=1; next }
  fn && /^\}/ { fn=0 }
  /systemctl[ \t]+(stop|disable)/ {
    if (!fn || (index($0, "systemctl stop sv.service") == 0 && index($0, "systemctl disable sv.service") == 0)) print FNR ":" $0
  }
' "$ROOT/packaging/arch/sv.install")"
if [ -n "$arch_stop_bad" ]; then
  printf '%s\n' "$arch_stop_bad"
  fail "only 'systemctl stop/disable sv.service' is allowed inside arch pre_remove"
fi
# item 11: rpm/arch fresh-install bootstrap may use preset/is-enabled/enable (same as debian postinst), never start/stop.
for f in "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install"; do
  bad="$(grep -nE 'systemctl[[:space:]]+(preset|is-enabled|enable)([[:space:]]|$)' "$f" | grep -v 'for tool in' || true)"
  if [ -n "$bad" ]; then
    # allowed only as preset/is-enabled/enable for sv.service
    bad2="$(printf '%s\n' "$bad" | grep -Ev 'systemctl (preset sv\.service|is-enabled --quiet sv\.service|enable sv\.service)' || true)"
    if [ -n "$bad2" ]; then
      printf '%s\n' "$bad2"
      fail "disallowed systemctl action in $(basename "$f")"
    fi
  fi
done
sysctl_re='sys''temctl|udev''adm'
sys_udev_hits="$(grep -RniE "$sysctl_re" "$ROOT/packaging" --exclude=README.md || true)"
if [ -n "$sys_udev_hits" ]; then
  sys_udev_bad="$(printf '%s\n' "$sys_udev_hits" | grep -Ev \
    'command -v|for tool in|systemctl daemon-reload|systemctl stop sv\.service|systemctl disable sv\.service|udevadm control --reload-rules|systemctl is-active --quiet sv\.service|systemctl try-restart sv\.service|systemctl preset sv\.service|systemctl is-enabled --quiet sv\.service|systemctl enable sv\.service' || true)"
  if [ -n "$sys_udev_bad" ]; then
    printf '%s\n' "$sys_udev_bad"
    fail "packaging contains a disallowed service/udev command"
  fi
fi
# Allowed systemctl actions: daemon-reload, active-gated try-restart
# (upgrade), uninstall-only stop/disable sv.service, and Debian fresh-install
# preset/is-enabled/enable only. Fresh install never starts/stops/polls
# active/managed (reboot required). Any other action
# (restart/reload/reset-failed/mask/...) is forbidden.
sys_actions="$(grep -RhnE 'systemctl[[:space:]]+' \
  "$ROOT/packaging/deb/preinst.in" "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/deb/prerm.in" "$ROOT/packaging/deb/postrm.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" | grep -v 'for tool in' || true)"
bad_sys_actions="$(printf '%s\n' "$sys_actions" | grep -Ev 'systemctl (daemon-reload|stop sv\.service|disable sv\.service|is-active --quiet sv\.service|try-restart sv\.service|preset sv\.service|is-enabled --quiet sv\.service|enable sv\.service)' || true)"
if [ -n "$bad_sys_actions" ]; then
  printf '%s\n' "$bad_sys_actions"
  fail "packaging contains a disallowed systemctl service action"
fi
if grep -RnE 'systemctl[[:space:]]+(restart|reload|reset-failed|mask|unmask|isolate|kill|status|show)([[:space:]]|$)' \
  "$ROOT/packaging/deb/preinst.in" "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/deb/prerm.in" "$ROOT/packaging/deb/postrm.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install"; then
  fail "packaging contains forbidden systemctl verb"
fi
if grep -RFn 'sv-upgrade-restart' "$ROOT/packaging/deb" "$ROOT/packaging/rpm" "$ROOT/packaging/arch" >/dev/null; then
  fail "packaging contains complex upgrade helper reference"
fi
if grep -REn '\|\|[[:space:]]*(true|:)([[:space:]]|$)' "$ROOT/packaging/deb/preinst.in" "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/deb/prerm.in" "$ROOT/packaging/deb/postrm.in" "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" "$ROOT/packaging/shared/dkms-cleanup.sh.in"; then
  fail "packaging maintainer/scriptlet silently ignores failures (|| true / || :)"
fi
for f in "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/PKGBUILD"; do
  grep -Fq 'config.toml.default' "$f" || fail "packaging file missing default config: $f"
done
grep -Fq 'panasonic-ec-%{version}' "$ROOT/packaging/rpm/sv.spec" || fail "rpm spec lacks %{version} DKMS path"
grep -Fq 'panasonic-ec-$pkgver' "$ROOT/packaging/arch/PKGBUILD" || fail "PKGBUILD lacks \$pkgver DKMS path"
grep -Fq 'optdepends=' "$ROOT/packaging/arch/PKGBUILD" || fail "PKGBUILD missing optdepends"
grep -Fq 'Recommends:     kernel-devel' "$ROOT/packaging/rpm/sv.spec" || fail "rpm Recommends kernel-devel missing"
grep -Fq 'Recommends:     mokutil' "$ROOT/packaging/rpm/sv.spec" || fail "rpm Recommends mokutil missing"
grep -Fq 'Version: @VERSION@' "$ROOT/packaging/deb/control.in" || fail "control.in not templated"
grep -Fq 'Recommends: linux-headers-generic | linux-headers-amd64, mokutil' "$ROOT/packaging/deb/control.in" || fail "control.in Recommends missing"
for f in "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install"; do
  for needle in 'valid_version()' 'assert_no_stale' 'command -v dkms' 'refusing to clean unexpected' 'kernel-*)' '-L "$tree"' 'rm -rf -- "$tree"' 'rm -rf -- "$src"'; do
    grep -Fq -- "$needle" "$f" || fail "packaging cleanup logic missing in $f: $needle"
  done
  grep -Fq 'chown sv:sv-ctl /var/lib/sv' "$f" || fail "scriptlet missing chown /var/lib/sv: $f"
  grep -Fq 'chmod 2775 /var/lib/sv' "$f" || fail "scriptlet missing chmod /var/lib/sv: $f"
  grep -Fq '/usr/bin/sv config migrate --from "$old" --to "$tmp"' "$f" || fail "scriptlet missing config migration: $f"
  grep -Fq 'groupdel sv-ctl' "$f" || fail "scriptlet missing sv-ctl groupdel: $f"
  grep -Fq 'migrate_legacy_mode' "$f" || fail "scriptlet missing legacy mode migration: $f"
  grep -Fq '/etc/sv/mode' "$f" || fail "scriptlet missing /etc/sv/mode boundary: $f"
  grep -Fq 'rm -f /etc/sv/mode || fail "cannot remove /etc/sv/mode"' "$f" || fail "uninstall scriptlet missing /etc/sv/mode removal: $f"
done
for f in \
  "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/rpm/sv.spec.in" "$ROOT/packaging/arch/sv.install.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install"; do
  grep -Fq 'migrate_legacy_mode' "$f" || fail "mode migration missing in $f"
  grep -Fq 'mode_quarantine_parent_ok' "$f" || fail "legacy quarantine parent validation missing in $f"
  grep -Fq 'mktemp -d -- /var/lib/.sv-mode-quarantine.XXXXXX' "$f" || fail "legacy mode quarantine dir missing in $f"
  grep -Fq 'mv -T -- "$ml_legacy" "$ml_qdir/mode"' "$f" || fail "atomic legacy quarantine move missing in $f"
  grep -Fq 'mode_quarantine_restore' "$f" || fail "legacy quarantine restore path missing in $f"
  grep -Fq 'mode_quarantine_discard' "$f" || fail "legacy quarantine discard path missing in $f"
  if grep -Eq '(^|[^[:alnum:]_])(stat|cat|head|dd)[^#]*\$ml_legacy' "$f"; then
    fail "mode migration still stats/reads legacy path in group-writable dir: $f"
  fi
  grep -Fq 'mktemp -- /etc/sv/.sv-mode.XXXXXX' "$f" || fail "unpredictable /etc/sv mode staging missing in $f"
  grep -Fq 'chown root:root "$msp_tmp"' "$f" || fail "root:root mode staging chown missing in $f"
  grep -Fq 'chmod 0644 -- "$msp_tmp"' "$f" || fail "0644 mode staging chmod missing in $f"
  if grep -Fq 'chown sv:sv-ctl /etc/sv/mode' "$f" || grep -Fq 'chmod 0664 /etc/sv/mode' "$f" \
    || grep -Fq 'chown sv:sv-ctl /var/lib/sv/mode' "$f" || grep -Fq 'chmod 0664 /var/lib/sv/mode' "$f"; then
    fail "packaging script grants sv-ctl/0664 write access to mode intent: $f"
  fi
done
for f in "$ROOT/packaging/deb/preinst.in" "$ROOT/packaging/deb/prerm.in" "$ROOT/packaging/deb/postrm.in" "$ROOT/packaging/deb/postinst.in"; do
  grep -Fq '@SV_DKMS_BLOCK:' "$f" || fail "deb maintainer missing shared DKMS block marker: $f"
done
for needle in 'valid_version()' 'assert_no_stale()' 'cleanup_old_dkms()' 'cleanup_all_dkms()' 'command -v dkms' 'refusing to clean unexpected' 'kernel-*)' '-L "$tree"' 'rm -rf -- "$tree"' 'rm -rf -- "$src"'; do
  grep -Fq -- "$needle" "$ROOT/packaging/shared/dkms-cleanup.sh.in" || fail "shared DKMS template missing: $needle"
done
grep -Fq 'cleanup_old_dkms' "$ROOT/packaging/rpm/sv.spec" || fail "rpm %pre cleanup_old_dkms missing"
grep -Fq 'cleanup_old_dkms' "$ROOT/packaging/arch/sv.install" || fail "arch cleanup_old_dkms missing"
grep -Fq 'cleanup_all_dkms' "$ROOT/packaging/deb/prerm.in" || fail "deb prerm cleanup_all_dkms missing"
grep -Fq 'cleanup_all_dkms' "$ROOT/packaging/deb/postrm.in" || fail "deb postrm cleanup_all_dkms missing"
grep -Fq 'upgrade_try_restart' "$ROOT/packaging/deb/postinst.in" || fail "deb postinst upgrade_try_restart missing"
grep -Fq 'upgrade_try_restart' "$ROOT/packaging/rpm/sv.spec" || fail "rpm %post upgrade_try_restart missing"
grep -Fq 'upgrade_try_restart' "$ROOT/packaging/arch/sv.install" || fail "arch post_upgrade upgrade_try_restart missing"
grep -Fq 'if [ -n "${2:-}" ]; then' "$ROOT/packaging/deb/postinst.in" || fail "deb postinst upgrade-only guard missing"
grep -Fq 'if [ "${1:-1}" -ge 2 ]; then' "$ROOT/packaging/rpm/sv.spec" || fail "rpm %post upgrade-only guard missing"
if grep -Fq -- 'upgrade_try_restart' <<< "$(awk '/^post_install\(\)/{f=1} /^post_upgrade\(\)/{f=0} f' "$ROOT/packaging/arch/sv.install")"; then
  fail "arch post_install must not try-restart (upgrade-only)"
fi
grep -Fq -- 'upgrade_try_restart' <<< "$(awk '/^post_upgrade\(\)/{f=1} /^pre_remove\(\)/{f=0} f' "$ROOT/packaging/arch/sv.install")" || fail "arch post_upgrade missing try-restart"
if grep -RFn 'sv-upgrade-restart' "$ROOT/packaging"; then
  fail "complex upgrade helper reference present in packaging"
fi
if grep -Rn '0\.1\.0' "$ROOT/packaging/deb" "$ROOT/packaging/rpm" "$ROOT/packaging/arch" "$ROOT/packaging/dkms"; then
  fail "hardcoded old 0.1.0 remains in packaging scripts/templates"
fi
echo "  packaging static scan: no forbidden runtime/system-write tokens; no modprobe/rmmod in packaging scripts; fresh bootstrap has no start/stop/active/managed polling; no silent || true/|| :; generic DKMS cleanup/templates; try-restart only in active-checked upgrade path; no complex helper"

echo "== 5. udev / systemd verify =="
udevadm verify "$ROOT/systemd/70-panasonic-ec.rules"
echo "udev verify OK"
SYSD_ROOT="$TMP/sysd-root"
mkdir -p "$SYSD_ROOT/usr/bin" "$SYSD_ROOT/bin" "$SYSD_ROOT/etc/systemd/system" "$SYSD_ROOT/usr/lib/systemd"
install -m 0755 "$ROOT/userspace/target/release/sv" "$SYSD_ROOT/usr/bin/sv"
install -m 0755 /bin/kill "$SYSD_ROOT/bin/kill"
install -m 0644 "$ROOT/systemd/sv.service" "$SYSD_ROOT/etc/systemd/system/sv.service"
ln -s /usr/lib/systemd/system "$SYSD_ROOT/usr/lib/systemd/system"
VERIFY_OUT="$TMP/systemd-verify.out"
if ! systemd-analyze verify --root="$SYSD_ROOT" sv.service >"$VERIFY_OUT" 2>&1; then
  cat "$VERIFY_OUT"
  fail "systemd-analyze verify failed"
fi
cat "$VERIFY_OUT"
if grep -q 'sv\.service:' "$VERIFY_OUT"; then
  fail "systemd-analyze verify reported an sv.service error"
fi
echo "systemd-analyze verify OK (temporary root; symlink warnings from host standard units are non-sv)"
SYS_ROOT="$TMP/sysusers-root"
mkdir -p "$SYS_ROOT/usr/lib/sysusers.d"
install -m 0644 "$ROOT/systemd/sv.sysusers.conf" "$SYS_ROOT/usr/lib/sysusers.d/sv.conf"
before_pw="$(sha256sum /etc/passwd | awk '{print $1}')"
before_gr="$(sha256sum /etc/group | awk '{print $1}')"
SYS_OUT="$TMP/sysusers.out"
if ! systemd-sysusers --root="$SYS_ROOT" --dry-run >"$SYS_OUT" 2>&1; then
  cat "$SYS_OUT"
  fail "systemd-sysusers dry-run failed"
fi
cat "$SYS_OUT"
grep -Fq "Creating group 'sv'" "$SYS_OUT" || fail "sysusers dry-run did not create group sv"
grep -Fq "Creating user 'sv'" "$SYS_OUT" || fail "sysusers dry-run did not create user sv"
grep -Fq "Creating group 'sv-ctl'" "$SYS_OUT" || fail "sysusers dry-run did not create group sv-ctl"
[ "$before_pw" = "$(sha256sum /etc/passwd | awk '{print $1}')" ] || fail "real /etc/passwd changed"
[ "$before_gr" = "$(sha256sum /etc/group | awk '{print $1}')" ] || fail "real /etc/group changed"
echo "systemd-sysusers dry-run OK (temporary root; real /etc/passwd|group hashes unchanged; preexisting sv account from deployed stack is not modified)"
TMP_ROOT="$TMP/tmpfiles-root"
mkdir -p "$TMP_ROOT/usr/lib/tmpfiles.d"
install -m 0644 "$ROOT/systemd/sv.tmpfiles.conf" "$TMP_ROOT/usr/lib/tmpfiles.d/sv.conf"
TMPF_OUT="$TMP/tmpfiles.out"
if ! systemd-tmpfiles --root="$TMP_ROOT" --cat-config /usr/lib/tmpfiles.d/sv.conf >"$TMPF_OUT" 2>&1; then
  cat "$TMPF_OUT"
  fail "systemd-tmpfiles --cat-config failed"
fi
cat "$TMPF_OUT"
for line in \
  'd /run/sv 0755 sv sv -' \
  'd /etc/sv 0755 root root -' \
  'd /var/lib/sv 2775 sv sv-ctl -' \
  'd /run/sv-sentinel 2775 sv sv-ctl -'; do
  grep -Fqx "$line" "$TMPF_OUT" || fail "tmpfiles output missing line: $line"
done
if grep -Eq '^f .*manual-fan' "$TMPF_OUT"; then
  fail "tmpfiles output must not pre-create manual-fan"
fi
[ "$(grep -Ec '^(d|f) ' "$TMPF_OUT")" -eq 4 ] || fail "tmpfiles output unexpected active line count"
echo "systemd-tmpfiles cat-config OK (temporary root)"
echo "NOTE: systemd-analyze security not executed (requires running/system state; unverified in this offline gate)"

echo "== 6. packaging syntax and offline .deb =="
bash "$ROOT/scripts/check-versions.sh"
UPSTREAM_VERSION="$(awk -F= '$1=="VERSION"{print $2}' "$ROOT/packaging/version.env")"
[ -n "$UPSTREAM_VERSION" ] || fail "cannot read VERSION from packaging/version.env"
bash -n "$ROOT/packaging/deb/build-deb.sh" "$ROOT/packaging/arch/PKGBUILD" "$ROOT/packaging/arch/sv.install"
sh -n "$ROOT/packaging/deb/preinst.in" "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/deb/prerm.in" "$ROOT/packaging/deb/postrm.in"
echo "packaging syntax checks OK (bash -n / sh -n)"
for tool in rpmbuild makepkg; do
  if command -v "$tool" >/dev/null 2>&1; then
    echo "  $tool present: $(command -v "$tool") (not built in this gate)"
  else
    echo "  $tool missing: recorded, static checks only, no build claimed"
  fi
done
DEB="$TMP/m4-sv_${EXPECTED_DEB_VERSION}_amd64.deb"
if grep -q 'panasonic-ec-0\.1\.0' "$ROOT/packaging/deb/build-deb.sh"; then
  fail "build-deb.sh still references 0.1.0 DKMS path"
fi
grep -Fq 'packaging/version.env' "$ROOT/packaging/deb/build-deb.sh" || fail "build-deb.sh does not read packaging/version.env"
grep -Fq 'render_template' "$ROOT/packaging/deb/build-deb.sh" || fail "build-deb.sh does not render templates"
grep -Fq 'sh "$RENDER" --render-deb "$STAGE/DEBIAN"' "$ROOT/packaging/deb/build-deb.sh" || fail "build-deb.sh does not render/install maintainer scripts via render-packaging.sh"
bash "$ROOT/packaging/deb/build-deb.sh" "$DEB"
[ -f "$DEB" ] || fail ".deb output missing: $DEB"
deb_version="$(dpkg-deb -f "$DEB" Version)"
[ "$deb_version" = "$EXPECTED_DEB_VERSION" ] || fail "unexpected .deb Version: $deb_version (expected $EXPECTED_DEB_VERSION)"
echo "deb Version: $deb_version"
deps="$(dpkg-deb -f "$DEB" Depends)"
[ "$deps" = "systemd, dkms" ] || fail "unexpected .deb Depends: $deps"
echo "deb Depends: $deps"
recs="$(dpkg-deb -f "$DEB" Recommends)"
[ "$recs" = "linux-headers-generic | linux-headers-amd64, mokutil" ] || fail "unexpected .deb Recommends: $recs"
echo "deb Recommends: $recs"
deb_list="$(dpkg-deb -c "$DEB")"
for path in \
  "./usr/bin/sv" \
  "./usr/src/panasonic-ec-$UPSTREAM_VERSION/Makefile" \
  "./usr/src/panasonic-ec-$UPSTREAM_VERSION/panasonic-ec.c" \
  "./usr/src/panasonic-ec-$UPSTREAM_VERSION/panasonic-ec-core.h" \
  "./usr/src/panasonic-ec-$UPSTREAM_VERSION/dkms.conf" \
  "./usr/src/panasonic-ec-$UPSTREAM_VERSION/source.sha256" \
  "./usr/lib/systemd/system/sv.service" \
  "./usr/lib/systemd/system-preset/50-sv.preset" \
  "./usr/lib/sysusers.d/sv.conf" \
  "./usr/lib/tmpfiles.d/sv.conf" \
  "./usr/lib/modules-load.d/panasonic-ec.conf" \
  "./usr/lib/udev/rules.d/70-panasonic-ec.rules" \
  "./etc/default/sv" \
  "./etc/sv/config.toml" \
  "./usr/share/doc/sv/README.md" \
  "./usr/share/doc/sv/config.toml.default"; do
  grep -Fq -- "$path" <<< "$deb_list" || fail "deb missing payload file: $path"
done
if grep -Eq 'panasonic-ec-0\.1\.0|0\.1\.0' <<< "$deb_list"; then
  fail "deb payload still references 0.1.0"
fi
if grep -Eq 'sv-upgrade-restart|/usr/lib/sv/|\./lib/modules|extra/panasonic-ec\.ko|\.ko($|\.zst)' <<< "$deb_list"; then
  fail "deb contains static kernel module or complex upgrade helper payload"
fi
payload_count="$(printf '%s\n' "$deb_list" | grep -c '^-' || true)"
[ "$payload_count" -eq 16 ] || fail "unexpected deb payload file count: $payload_count (expected 16)"
if printf '%s\n' "$deb_list" | awk '{print $NF}' | grep -E '^\./(scripts|tests|evidence|target|\.git)(/|$)|\.(py|sh)$'; then
  fail "deb contains forbidden payload path"
fi
echo "deb payload manifest: 16 files (incl. source.sha256, /etc/default/sv, 50-sv.preset), no static module, DKMS $UPSTREAM_VERSION source + default config present, no complex helper/scripts/tests/evidence/target/.git"
DEB_ROOT="$TMP/deb-root"
DEB_CTRL="$TMP/deb-ctrl"
mkdir -p "$DEB_ROOT" "$DEB_CTRL"
dpkg-deb -x "$DEB" "$DEB_ROOT"
dpkg-deb -e "$DEB" "$DEB_CTRL"
[ -x "$DEB_ROOT/usr/bin/sv" ] || fail "deb /usr/bin/sv not executable"
[ "$(stat -c '%a' "$DEB_ROOT/usr/bin/sv")" = "755" ] || fail "deb /usr/bin/sv mode not 755"
[ "$(stat -c '%a' "$DEB_ROOT/etc/sv/config.toml")" = "644" ] || fail "deb config mode not 644"
[ "$(stat -c '%a' "$DEB_ROOT/usr/share/doc/sv/config.toml.default")" = "644" ] || fail "deb default config mode not 644"
[ ! -e "$DEB_ROOT/usr/lib/sv" ] || fail "deb contains /usr/lib/sv complex helper directory"
for f in Makefile panasonic-ec.c panasonic-ec-core.h; do
  cmp -s "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/$f" "$ROOT/kernel/panasonic-ec/$f" || fail "deb DKMS source differs from repo: $f"
done
cmp -s "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/dkms.conf" "$ROOT/packaging/dkms/dkms.conf" || fail "deb dkms.conf differs from repo"
grep -Fq "PACKAGE_VERSION=\"$UPSTREAM_VERSION\"" "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/dkms.conf" || fail "dkms.conf PACKAGE_VERSION mismatch"
grep -Fq 'PACKAGE_NAME="panasonic-ec"' "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/dkms.conf" || fail "dkms.conf PACKAGE_NAME mismatch"
grep -Fq 'AUTOINSTALL="yes"' "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/dkms.conf" || fail "dkms.conf AUTOINSTALL not yes"
cmp -s "$DEB_ROOT/usr/share/doc/sv/config.toml.default" "$ROOT/systemd/config.toml" || fail "deb config.toml.default differs from systemd/config.toml"
cmp -s "$DEB_ROOT/etc/sv/config.toml" "$ROOT/systemd/config.toml" || fail "deb config.toml differs from systemd/config.toml"
cmp -s "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/source.sha256" "$ROOT/packaging/dkms/source.sha256" || fail "deb source.sha256 differs from repo packaging/dkms/source.sha256"
( cd "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION" && sha256sum -c --quiet source.sha256 ) || fail "deb DKMS source does not match packaged source.sha256"
cmp -s "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/source.sha256" "$ROOT/packaging/dkms/source.sha256" || fail "source.sha256 repo mismatch"
grep -Fqx 'AUTO_ENABLE_CLOSED_LOOP=yes' "$DEB_ROOT/etc/default/sv" || fail "deb /etc/default/sv default AUTO_ENABLE_CLOSED_LOOP=yes missing"
grep -Fq 'AUTO_ENABLE_CLOSED_LOOP' "$DEB_ROOT/etc/default/sv" || fail "/etc/default/sv missing AUTO_ENABLE_CLOSED_LOOP"
grep -Fqx 'enable sv.service' "$DEB_ROOT/usr/lib/systemd/system-preset/50-sv.preset" || fail "deb preset must enable sv.service"
grep -Fqx '/etc/sv/config.toml' "$DEB_CTRL/conffiles" || fail "conffiles missing /etc/sv/config.toml"
grep -Fqx '/etc/default/sv' "$DEB_CTRL/conffiles" || fail "conffiles missing /etc/default/sv"
[ "$(stat -c '%a' "$DEB_ROOT/etc/default/sv")" = "644" ] || fail "deb /etc/default/sv mode not 644"
[ "$(stat -c '%a' "$DEB_ROOT/usr/lib/systemd/system-preset/50-sv.preset")" = "644" ] || fail "deb preset mode not 644"
[ "$(stat -c '%a' "$DEB_ROOT/usr/src/panasonic-ec-$UPSTREAM_VERSION/source.sha256")" = "644" ] || fail "deb source.sha256 mode not 644"
echo "deb DKMS $UPSTREAM_VERSION source/dkms.conf/default config/source.sha256/preset//etc/default/sv match repo"
grep -Fqx 'ExecStart=/usr/bin/sv daemon' "$DEB_ROOT/usr/lib/systemd/system/sv.service" || fail "deb unit missing ExecStart"
grep -Fqx 'Restart=on-failure' "$DEB_ROOT/usr/lib/systemd/system/sv.service" || fail "deb unit missing Restart=on-failure"
grep -Fqx 'RestartPreventExitStatus=2' "$DEB_ROOT/usr/lib/systemd/system/sv.service" || fail "deb unit missing RestartPreventExitStatus=2"
if grep -Eq '^[[:space:]]*ExecStartPre=' "$DEB_ROOT/usr/lib/systemd/system/sv.service"; then
  fail "deb unit must not use ExecStartPre (main process precheck only)"
fi
if grep -Eq '^[[:space:]]*ConditionPathExists=' "$DEB_ROOT/usr/lib/systemd/system/sv.service"; then
  fail "deb unit still has silent ConditionPathExists"
fi
deb_version_out="$("$DEB_ROOT/usr/bin/sv" --version)"
[ "$deb_version_out" = "sv $UPSTREAM_VERSION" ] || fail "unpacked sv --version mismatch: $deb_version_out"
echo "unpacked sv --version: $deb_version_out"
for script in preinst postinst prerm postrm; do
  [ -f "$DEB_CTRL/$script" ] || fail "deb control script missing: $script"
  [ -x "$DEB_CTRL/$script" ] || fail "deb control script not executable: $script"
  sh -n "$DEB_CTRL/$script" || fail "deb control script syntax error: $script"
done
for needle in \
  'upgrade_try_restart' \
  'fresh_install_bootstrap' \
  'if [ -n "${2:-}" ]; then' \
  'if [ "$is_upgrade" = 1 ]; then' \
  'systemctl is-active --quiet sv.service' \
  'systemctl try-restart sv.service' \
  'loaded panasonic_ec module (srcversion=' \
  'reboot required' \
  'dkms_source_matches' \
  'sha256sum -c --quiet source.sha256' \
  'PACKAGE_VERSION=\"$CURRENT\"' \
  'dkms add -m "$DKMS_PKG" -v "$CURRENT"' \
  'dkms build -m "$DKMS_PKG" -v "$CURRENT"' \
  'dkms install -m "$DKMS_PKG" -v "$CURRENT"' \
  'assert_no_stale 1' \
  'systemd-sysusers /usr/lib/sysusers.d/sv.conf' \
  'systemd-tmpfiles --create /usr/lib/tmpfiles.d/sv.conf' \
  'chown sv:sv-ctl /var/lib/sv' \
  'chmod 2775 /var/lib/sv' \
  '/usr/bin/sv config migrate --from "$old" --to "$tmp"' \
  'cmp -s "$new" "$default"' \
  '/usr/share/doc/sv/config.toml.default' \
  'mv -fT -- "$tmp" "$new"' \
  'usermod -aG sv-ctl' \
  'read_auto_enable' \
  'export[[:space:]]*)' \
  'AUTO_ENABLE_CLOSED_LOOP' \
  '/sys/class/dmi/id/product_name' \
  'CFSV1*' \
  '/var/lib/sv/mode' \
  '/etc/sv/mode' \
  'migrate_legacy_mode' \
  'mode_quarantine_parent_ok' \
  'mode_quarantine_restore' \
  'mode_quarantine_discard' \
  'mktemp -d -- /var/lib/.sv-mode-quarantine.XXXXXX' \
  'mv -T -- "$ml_legacy" "$ml_qdir/mode"' \
  "stat -c '%u' \"\$ml_qfile\"" \
  'cat -- "$ml_qfile"' \
  'mode_stage_publish' \
  'mktemp -- /etc/sv/.sv-mode.XXXXXX' \
  'chown root:root "$msp_tmp"' \
  'chmod 0644 -- "$msp_tmp"' \
  'systemctl preset sv.service' \
  'systemctl is-enabled --quiet sv.service' \
  'systemctl enable sv.service' \
  'fresh install complete: sv.service enabled; reboot required'; do
  grep -Fq "$needle" "$DEB_CTRL/postinst" || fail "postinst missing required logic: $needle"
done
for bad in \
  'chown sv:sv-ctl /etc/sv/mode' \
  'chmod 0664 /etc/sv/mode' \
  'chown sv:sv-ctl /var/lib/sv/mode' \
  'chmod 0664 /var/lib/sv/mode'; do
  if grep -Fq "$bad" "$DEB_CTRL/postinst"; then
    fail "rendered postinst still grants sv-ctl/0664 mode write: $bad"
  fi
done
if grep -Eq '(^|[^[:alnum:]_])(stat|cat|head|dd)[^#]*\$ml_legacy' "$DEB_CTRL/postinst"; then
  fail "rendered postinst stats/reads legacy mode path before quarantining"
fi
if ! grep -Fq 'mode_quarantine_parent_ok' "$DEB_CTRL/postinst" || ! grep -Fq 'mktemp -d -- /var/lib/.sv-mode-quarantine.XXXXXX' "$DEB_CTRL/postinst" || ! grep -Fq 'mv -T -- "$ml_legacy" "$ml_qdir/mode"' "$DEB_CTRL/postinst" || ! grep -Fq "stat -c '%u' \"\$ml_qfile\"" "$DEB_CTRL/postinst" || ! grep -Fq 'cat -- "$ml_qfile"' "$DEB_CTRL/postinst"; then
  fail "rendered postinst missing quarantine-before-validation migration checks"
fi
deb_fresh="$(awk '/^fresh_install_bootstrap\(\)/{f=1} /^case "\$1" in/{f=0} f' "$DEB_CTRL/postinst")"
[ -n "$deb_fresh" ] || fail "rendered postinst missing fresh_install_bootstrap"
if grep -Eq 'systemctl[[:space:]]+(start|stop|is-active)([[:space:]]|$)|"phase":"managed"|/run/sv/state\.json|(^|[;&|[:space:]])mod''probe([[:space:]]|$)' <<< "$deb_fresh"; then
  fail "rendered fresh_install_bootstrap must not load modules/start/stop/poll active/managed (reboot required only)"
fi
if grep -Fq 'systemctl reset-failed' "$DEB_CTRL/postinst"; then
  fail "postinst must not reset-failed loop"
fi
for needle in \
  'valid_version()' \
  'assert_no_stale' \
  "CURRENT=\"$UPSTREAM_VERSION\"" \
  'cleanup_old_dkms' \
  'command -v dkms' \
  'refusing to clean unexpected' \
  '-L "$tree"' \
  'rm -rf -- "$tree"' \
  'rm -rf -- "$src"' \
  'kernel-*)'; do
  grep -Fq -- "$needle" "$DEB_CTRL/preinst" || fail "preinst missing generic cleanup logic: $needle"
done
if grep -Fq 'systemctl' "$DEB_CTRL/preinst"; then
  fail "preinst must not run systemctl"
fi
grep -Fq 'cleanup_all_dkms' "$DEB_CTRL/prerm" || fail "prerm missing generic DKMS cleanup"
grep -Fq 'cleanup_all_dkms' "$DEB_CTRL/postrm" || fail "postrm missing generic DKMS fallback cleanup"
for needle in \
  'userdel sv' 'groupdel sv' 'groupdel sv-ctl' \
  'for f in tier mode turbo' '/var/lib/sv' \
  'rm -f /etc/sv/mode || fail "cannot remove /etc/sv/mode"' \
  '/run/sv-sentinel/manual-fan'; do
  grep -Fq "$needle" "$DEB_CTRL/postrm" || fail "postrm missing required logic: $needle"
done
if grep -REn 'insmod|rmmod|acpi_call|/proc/acpi/call' "$DEB_CTRL" "$DEB_ROOT/usr/src" "$DEB_ROOT/usr/lib" "$DEB_ROOT/usr/bin" "$DEB_ROOT/etc" 2>/dev/null; then
  fail "deb payload/control contains forbidden module-load/ACPI token"
fi
if grep -REnI 'mod''probe' "$DEB_CTRL" "$DEB_ROOT/usr/src" "$DEB_ROOT/usr/lib" "$DEB_ROOT/usr/bin" "$DEB_ROOT/etc" 2>/dev/null; then
  fail "deb payload/control contains modprobe (fresh install must not load modules; reboot required)"
fi
if grep -REn 'systemctl[[:space:]]+(restart|reload|reset-failed|mask|unmask|isolate|kill)|dkms[[:space:]]+(unload|load)|rm[[:space:]][^#]*/etc/sv\.conf' "$DEB_CTRL" 2>/dev/null; then
  fail "deb control scripts contain forbidden service/account/file-delete actions"
fi
if grep -REn 'systemctl[[:space:]]+restart' "$DEB_CTRL" 2>/dev/null; then
  fail "deb control scripts must use active-gated try-restart / fresh-install fixed actions only"
fi
for f in preinst postinst postrm; do
  if grep -qE 'systemctl[[:space:]]+(stop|disable)([[:space:]]|$)' "$DEB_CTRL/$f"; then
    fail "rendered deb $f must not stop/disable sv.service"
  fi
done
deb_prerm_bad="$(deb_prerm_stop_bad "$DEB_CTRL/prerm")"
if [ -n "$deb_prerm_bad" ]; then
  printf '%s\n' "$deb_prerm_bad"
  fail "rendered deb prerm may only use 'systemctl stop/disable sv.service' inside remove|deconfigure"
fi
deb_actions="$(grep -RhnE 'systemctl[[:space:]]+' "$DEB_CTRL" | grep -v 'for tool in' || true)"
deb_bad_actions="$(printf '%s\n' "$deb_actions" | grep -Ev 'systemctl (daemon-reload|stop sv\.service|disable sv\.service|is-active --quiet sv\.service|try-restart sv\.service|preset sv\.service|is-enabled --quiet sv\.service|enable sv\.service)' || true)"
if [ -n "$deb_bad_actions" ]; then
  printf '%s\n' "$deb_bad_actions"
  fail "deb control scripts contain a disallowed systemctl action"
fi
if grep -RFn 'sv-upgrade-restart' "$DEB_CTRL" "$DEB_ROOT/usr/lib" "$DEB_ROOT/usr/bin" >/dev/null; then
  fail "deb contains complex upgrade helper"
fi
if grep -REn 'systemctl[[:space:]]+try-restart' "$DEB_CTRL/postinst" >/dev/null; then
  grep -Fq 'if ! systemctl is-active --quiet sv.service; then' "$DEB_CTRL/postinst" || fail "try-restart not guarded by is-active check"
fi
echo "deb control scripts: preinst/postinst/prerm/postrm executable, sh -n OK; generic DKMS cleanup; active-gated upgrade try-restart + preset/enable only on fresh (no start/stop/active/managed polling, reboot required); sysusers/tmpfiles/chown/chmod/config migration present; no modprobe/rmmod/complex helper"
execs="$(find "$DEB_ROOT" -type f -perm /111)"
[ "$execs" = "$DEB_ROOT/usr/bin/sv" ] || fail "deb contains unexpected executable files: $execs"
if find "$DEB_ROOT" -type f \( -name '*.py' -o -name '*.sh' \) | grep -q .; then
  fail "deb contains Python/Bash runtime files"
fi
echo "deb payload modes/no runtime OK"
echo "deb sha256: $(sha256sum "$DEB" | awk '{print $1}')"

echo "M4 OFFLINE CHECK: OK"
