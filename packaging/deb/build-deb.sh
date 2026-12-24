#!/bin/sh
# Development-only offline .deb builder; not shipped in the package.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
VERSION=0.2.0
REVISION=2
OUT=${1:-"$ROOT/ec/evidence/p5/p5-5-sv_${VERSION}-${REVISION}_amd64.deb"}
(
  cd "$ROOT/userspace"
  CARGO_NET_OFFLINE=true cargo build --offline --locked --release
)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
STAGE="$WORK/pkg"
install -D -m 0755 "$ROOT/userspace/target/release/sv" "$STAGE/usr/bin/sv"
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
install -D -m 0644 "$ROOT/systemd/config.toml" "$STAGE/usr/share/doc/sv/config.toml.default"
install -D -m 0644 "$ROOT/packaging/deb/control.in" "$STAGE/DEBIAN/control"
install -D -m 0644 "$ROOT/packaging/deb/conffiles" "$STAGE/DEBIAN/conffiles"
install -D -m 0755 "$ROOT/packaging/deb/preinst.in" "$STAGE/DEBIAN/preinst"
install -D -m 0755 "$ROOT/packaging/deb/postinst.in" "$STAGE/DEBIAN/postinst"
install -D -m 0755 "$ROOT/packaging/deb/prerm.in" "$STAGE/DEBIAN/prerm"
install -D -m 0755 "$ROOT/packaging/deb/postrm.in" "$STAGE/DEBIAN/postrm"
mkdir -p "$(dirname "$OUT")"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT"
