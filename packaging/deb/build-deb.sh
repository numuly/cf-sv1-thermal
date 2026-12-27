#!/bin/sh
# Development-only offline .deb builder; not shipped in the package.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
# shellcheck disable=SC1091
. "$ROOT/packaging/version.env"
VERSION=${VERSION:?missing VERSION in packaging/version.env}
REVISION=${REVISION:?missing REVISION in packaging/version.env}
OUT=${1:-"$ROOT/ec/evidence/p6/menu-sv_${VERSION}-${REVISION}_amd64.deb"}
RENDER="$ROOT/scripts/render-packaging.sh"

render_template() {
  src=$1
  dst=$2
  sed -e "s/@VERSION@/$VERSION/g" -e "s/@REVISION@/$REVISION/g" "$src" > "$dst"
}

if [ "${1:-}" = "--render-dir" ]; then
  dir=${2:?"usage: build-deb.sh --render-dir DIR"}
  sh "$RENDER" --render-deb "$dir"
  exit 0
fi

(
  cd "$ROOT/userspace"
  CARGO_NET_OFFLINE=true cargo build --offline --locked --release
)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
STAGE="$WORK/pkg"
mkdir -p "$STAGE/DEBIAN"
install -D -m 0755 "$ROOT/userspace/target/release/sv" "$STAGE/usr/bin/sv"
for f in Makefile panasonic-ec.c panasonic-ec-core.h; do
  install -D -m 0644 "$ROOT/kernel/panasonic-ec/$f" "$STAGE/usr/src/panasonic-ec-$VERSION/$f"
done
install -D -m 0644 "$ROOT/packaging/dkms/dkms.conf" "$STAGE/usr/src/panasonic-ec-$VERSION/dkms.conf"
install -D -m 0644 "$ROOT/packaging/dkms/source.sha256" "$STAGE/usr/src/panasonic-ec-$VERSION/source.sha256"
install -D -m 0644 "$ROOT/systemd/sv.service" "$STAGE/usr/lib/systemd/system/sv.service"
install -D -m 0644 "$ROOT/systemd/sv.sysusers.conf" "$STAGE/usr/lib/sysusers.d/sv.conf"
install -D -m 0644 "$ROOT/systemd/sv.tmpfiles.conf" "$STAGE/usr/lib/tmpfiles.d/sv.conf"
install -D -m 0644 "$ROOT/systemd/modules-load.d/panasonic-ec.conf" "$STAGE/usr/lib/modules-load.d/panasonic-ec.conf"
install -D -m 0644 "$ROOT/systemd/70-panasonic-ec.rules" "$STAGE/usr/lib/udev/rules.d/70-panasonic-ec.rules"
install -D -m 0644 "$ROOT/systemd/50-sv.preset" "$STAGE/usr/lib/systemd/system-preset/50-sv.preset"
install -D -m 0644 "$ROOT/packaging/deb/sv.default" "$STAGE/etc/default/sv"
install -D -m 0644 "$ROOT/systemd/config.toml" "$STAGE/etc/sv/config.toml"
install -D -m 0644 "$ROOT/packaging/README.md" "$STAGE/usr/share/doc/sv/README.md"
install -D -m 0644 "$ROOT/systemd/config.toml" "$STAGE/usr/share/doc/sv/config.toml.default"
sh "$RENDER" --render-deb "$STAGE/DEBIAN"
install -D -m 0644 "$ROOT/packaging/deb/conffiles" "$STAGE/DEBIAN/conffiles"
mkdir -p "$(dirname "$OUT")"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT"
