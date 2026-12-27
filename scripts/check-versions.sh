#!/usr/bin/env bash
# Offline version-consistency check: single source is packaging/version.env.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "check-versions: FAILED: $*" >&2
  exit 1
}
[ -f "$ROOT/packaging/version.env" ] || fail "packaging/version.env missing"
# shellcheck disable=SC1091
. "$ROOT/packaging/version.env"
[ -n "${VERSION:-}" ] || fail "VERSION missing in packaging/version.env"
[ -n "${REVISION:-}" ] || fail "REVISION missing in packaging/version.env"
[[ "$VERSION" =~ ^[0-9]+(\.[0-9]+)+$ ]] || fail "VERSION is not numeric dotted: $VERSION"
[[ "$REVISION" =~ ^[0-9]+$ ]] || fail "REVISION is not numeric: $REVISION"
EXPECTED="$VERSION"

grep -Fqx "version = \"$VERSION\"" "$ROOT/userspace/Cargo.toml" \
  || fail "userspace/Cargo.toml version != $VERSION"
lock_ver="$(awk '/^name = "sv"$/{f=1;next} f && /^version = /{gsub(/"/,"",$3); print $3; exit}' "$ROOT/userspace/Cargo.lock")"
[ "$lock_ver" = "$VERSION" ] || fail "userspace/Cargo.lock sv version '$lock_ver' != $VERSION"
grep -Fq "VERSION_LINE: &str = \"sv $VERSION\"" "$ROOT/userspace/src/cli.rs" \
  || fail "cli VERSION_LINE != sv $VERSION"
grep -Fq "sv $VERSION" "$ROOT/userspace/tests/p3_cli_read.rs" \
  || fail "CLI version test does not expect sv $VERSION"

grep -Fq "PACKAGE_VERSION=\"$VERSION\"" "$ROOT/packaging/dkms/dkms.conf" \
  || fail "dkms.conf PACKAGE_VERSION != $VERSION"
grep -Fq 'PACKAGE_NAME="panasonic-ec"' "$ROOT/packaging/dkms/dkms.conf" \
  || fail "dkms.conf PACKAGE_NAME mismatch"
grep -Fq 'AUTOINSTALL="yes"' "$ROOT/packaging/dkms/dkms.conf" \
  || fail "dkms.conf AUTOINSTALL != yes"
grep -Fq 'MAKE[0]="make -C /lib/modules/${kernelver}/build' "$ROOT/packaging/dkms/dkms.conf" \
  || fail "dkms.conf MAKE does not use /lib/modules/\${kernelver}/build"
grep -Fq 'CLEAN="make -C /lib/modules/${kernelver}/build' "$ROOT/packaging/dkms/dkms.conf" \
  || fail "dkms.conf CLEAN does not use /lib/modules/\${kernelver}/build"

grep -Fq 'Version: @VERSION@-@REVISION@' "$ROOT/packaging/deb/control.in" \
  || fail "control.in is not templated with @VERSION@-@REVISION@"
grep -Fq 'packaging/version.env' "$ROOT/packaging/deb/build-deb.sh" \
  || fail "build-deb.sh does not read packaging/version.env"
if grep -Eq '^(VERSION|REVISION)=[0-9]' "$ROOT/packaging/deb/build-deb.sh"; then
  fail "build-deb.sh still hardcodes VERSION/REVISION"
fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
bash "$ROOT/packaging/deb/build-deb.sh" --render-dir "$TMP"
grep -Fqx "Version: $VERSION-$REVISION" "$TMP/control" || fail "rendered control Version != $VERSION-$REVISION"
if grep -REn '@(VERSION|REVISION)@' "$TMP" >/dev/null; then
  fail "rendered Debian templates contain unsubstituted placeholders"
fi
for f in preinst postinst prerm postrm; do
  grep -Fq "CURRENT=\"$VERSION\"" "$TMP/$f" || fail "rendered $f CURRENT != $VERSION"
done
grep -Fqx 'Recommends: linux-headers-generic | linux-headers-amd64, mokutil' "$TMP/control" \
  || fail "rendered control Recommends mismatch"
grep -Fqx 'Depends: systemd, dkms' "$TMP/control" || fail "rendered control Depends mismatch"

rpm_ver="$(awk '/^Version:/{print $2; exit}' "$ROOT/packaging/rpm/sv.spec")"
[ "$rpm_ver" = "$VERSION" ] || fail "rpm spec Version '$rpm_ver' != $VERSION"
rpm_rel="$(awk '/^Release:/{print $2; exit}' "$ROOT/packaging/rpm/sv.spec" | sed 's/%{?dist}//')"
[ "$rpm_rel" = "$REVISION" ] || fail "rpm spec Release '$rpm_rel' != $REVISION"
grep -Fq 'Recommends:     kernel-devel' "$ROOT/packaging/rpm/sv.spec" || fail "rpm Recommends kernel-devel missing"
grep -Fq 'Recommends:     mokutil' "$ROOT/packaging/rpm/sv.spec" || fail "rpm Recommends mokutil missing"
grep -Fq 'CURRENT="%{version}"' "$ROOT/packaging/rpm/sv.spec" || fail "rpm scriptlets do not derive version from %{version}"

grep -Fqx "pkgver=$VERSION" "$ROOT/packaging/arch/PKGBUILD" || fail "PKGBUILD pkgver != $VERSION"
grep -Fqx "pkgrel=$REVISION" "$ROOT/packaging/arch/PKGBUILD" || fail "PKGBUILD pkgrel != $REVISION"
grep -Fq "CURRENT=$VERSION" "$ROOT/packaging/arch/sv.install" || fail "sv.install CURRENT != $VERSION"
grep -Fq "linux-headers" "$ROOT/packaging/arch/PKGBUILD" || fail "PKGBUILD optdepends linux-headers missing"
grep -Fq "mokutil" "$ROOT/packaging/arch/PKGBUILD" || fail "PKGBUILD optdepends mokutil missing"

# Templates must use placeholders (no hardcoded version in sources).
grep -Fq 'CURRENT=@VERSION@' "$ROOT/packaging/arch/sv.install.in" || fail "sv.install.in not templated with @VERSION@"
grep -Fqx 'pkgver=@VERSION@' "$ROOT/packaging/arch/PKGBUILD.in" || fail "PKGBUILD.in pkgver not templated"
grep -Fqx 'pkgrel=@REVISION@' "$ROOT/packaging/arch/PKGBUILD.in" || fail "PKGBUILD.in pkgrel not templated"
grep -Fq 'Version:        @VERSION@' "$ROOT/packaging/rpm/sv.spec.in" || fail "sv.spec.in Version not templated"
grep -Fq 'Release:        @REVISION@%{?dist}' "$ROOT/packaging/rpm/sv.spec.in" || fail "sv.spec.in Release not templated"

# Rendered RPM/Arch outputs must match canonical render (shared DKMS blocks + versions).
bash "$ROOT/scripts/render-packaging.sh" --check || fail "render-packaging --check failed"

grep -Fq "EXPECTED_DEB_VERSION=\"$VERSION-$REVISION\"" "$ROOT/scripts/m4-offline-check.sh" \
  || fail "m4 expected deb version != $EXPECTED"

# Current-version declarations in docs must track packaging/version.env
# (anchored to current/top sections only; historical records are not checked).
readme_status="$(grep -F '当前源码/打包版本源' "$ROOT/README.md" || true)"
printf '%s\n' "$readme_status" | grep -Fq "packaging/version.env" \
  || fail "README.md current version source line missing"
printf '%s\n' "$readme_status" | grep -Fq "VERSION=$VERSION" \
  || fail "README.md current VERSION != $VERSION"
printf '%s\n' "$readme_status" | grep -Fq "REVISION=$REVISION" \
  || fail "README.md current REVISION != $REVISION"
printf '%s\n' "$readme_status" | grep -Fq "当前包版本 \`$EXPECTED\`" \
  || fail "README.md current package != $EXPECTED"

pack_top="$(head -n 3 "$ROOT/packaging/README.md")"
printf '%s\n' "$pack_top" | grep -Fq "current version: \`$EXPECTED\`" \
  || fail "packaging/README.md top current version != $EXPECTED"
printf '%s\n' "$pack_top" | grep -Fq "Current version source: \`packaging/version.env\` (\`VERSION=$VERSION\`, \`REVISION=$REVISION\`)" \
  || fail "packaging/README.md top version source != $VERSION-$REVISION"
printf '%s\n' "$pack_top" | grep -Fq "Current package is \`$EXPECTED\`" \
  || fail "packaging/README.md top current package != $EXPECTED"
grep -Fq "ec/evidence/p6/menu-sv_${VERSION}-${REVISION}_amd64.deb" "$ROOT/packaging/README.md" \
  || fail "packaging/README.md current default deb output != menu-sv_${VERSION}-${REVISION}"
grep -Fq "RPM skeleton (\`Version $VERSION\`, \`Release $REVISION\`" "$ROOT/packaging/README.md" \
  || fail "packaging/README.md current RPM skeleton version != $VERSION-$REVISION"
grep -Fq "\`pkgver=$VERSION\`, \`pkgrel=$REVISION\`" "$ROOT/packaging/README.md" \
  || fail "packaging/README.md current Arch skeleton version != $VERSION-$REVISION"

if grep -Rn '0\.1\.0' "$ROOT/packaging/deb" "$ROOT/packaging/rpm" "$ROOT/packaging/arch" "$ROOT/packaging/dkms" >/dev/null; then
  fail "hardcoded old 0.1.0 remains in packaging scripts/templates"
fi
if grep -Rn 'sv-upgrade-restart' "$ROOT/packaging" "$ROOT/README.md" >/dev/null; then
  fail "complex upgrade helper reference remains"
fi
echo "check-versions: OK ($EXPECTED)"
