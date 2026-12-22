#!/bin/sh
# Development-only offline .deb builder; not shipped in the package.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
VERSION=0.1.0
KVER=${KVER:-$(uname -r)}
OUT=${1:-"$ROOT/ec/evidence/m4/m4-5-sv_${VERSION}-1_amd64.deb"}
if [ ! -f "$ROOT/kernel/panasonic-ec/panasonic-ec.ko" ]; then
  echo "error: missing kernel/panasonic-ec/panasonic-ec.ko; run: bash scripts/m3-offline-check.sh" >&2
  exit 1
fi
(
  cd "$ROOT/userspace"
  CARGO_NET_OFFLINE=true cargo build --offline --locked --release
)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
STAGE="$WORK/pkg"
install -D -m 0755 "$ROOT/userspace/target/release/sv" "$STAGE/usr/bin/sv"
install -D -m 0644 "$ROOT/kernel/panasonic-ec/panasonic-ec.ko" "$STAGE/lib/modules/$KVER/extra/panasonic-ec.ko"
for f in Makefile panasonic-ec.c panasonic-ec-core.h; do
  install -D -m 0644 "$ROOT/kernel/panasonic-ec/$f" "$STAGE/usr/src/panasonic-ec-$VERSION/$f"
done
install -D -m 0644 "$ROOT/packaging/dkms/dkms.conf" "$STAGE/usr/src/panasonic-ec-$VERSION/dkms.conf"
install -D -m 0644 "$ROOT/systemd/sv.service" "$STAGE/usr/lib/systemd/system/sv.service"
install -D -m 0644 "$ROOT/systemd/sv.sysusers.conf" "$STAGE/usr/lib/sysusers.d/sv.conf"
install -D -m 0644 "$ROOT/systemd/sv.tmpfiles.conf" "$STAGE/usr/lib/tmpfiles.d/sv.conf"
install -D -m 0644 "$ROOT/systemd/modules-load.d/panasonic-ec.conf" "$STAGE/usr/lib/modules-load.d/panasonic-ec.conf"
install -D -m 0644 "$ROOT/systemd/70-panasonic-ec.rules" "$STAGE/usr/lib/udev/rules.d/70-panasonic-ec.rules"
install -D -m 0644 "$ROOT/systemd/config.toml" "$STAGE/etc/sv/config.toml"
install -D -m 0644 "$ROOT/packaging/README.md" "$STAGE/usr/share/doc/sv/README.md"
install -D -m 0644 "$ROOT/packaging/deb/control.in" "$STAGE/DEBIAN/control"
install -D -m 0644 "$ROOT/packaging/deb/conffiles" "$STAGE/DEBIAN/conffiles"
install -D -m 0755 "$ROOT/packaging/deb/postinst.in" "$STAGE/DEBIAN/postinst"
install -D -m 0755 "$ROOT/packaging/deb/postrm.in" "$STAGE/DEBIAN/postrm"
mkdir -p "$(dirname "$OUT")"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT"
