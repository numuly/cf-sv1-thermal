#!/usr/bin/env bash
# Offline safety tests for packaging render/build scripts:
# - render-packaging.sh / build-deb.sh reject symlink path components,
#   symlink/non-regular output targets and never follow predictable temp names;
# - content is staged in private mktemp dirs and published atomically with the
#   expected modes/placeholder substitution;
# - normal render --render-deb / --render-all / --check / build-deb work in
#   private temporary directories, without touching repo tracked outputs or
#   historical evidence packages.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 PACKAGING SAFETY TESTS: FAIL: $*" >&2
  exit 1
}
RENDER="$ROOT/scripts/render-packaging.sh"
BUILD="$ROOT/packaging/deb/build-deb.sh"
EVID_DEB="$ROOT/ec/evidence/p6/menu-sv_2.1.4_amd64.deb"
if [ -e "$EVID_DEB" ] || [ -L "$EVID_DEB" ]; then
  EVID_DEB_BEFORE="$(sha256sum "$EVID_DEB" | awk '{print $1}')"
  EVID_DEB_EXISTED=1
else
  EVID_DEB_BEFORE=""
  EVID_DEB_EXISTED=0
fi
WORK="$(mktemp -d /tmp/p6-packaging-safety.XXXXXX)"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM

expect_fail() { # NAME PATTERN CMD...
  local name=$1 pat=$2
  shift 2
  local out rc=0
  if out="$("$@" 2>&1)"; then rc=0; else rc=$?; fi
  if [ "$rc" -eq 0 ]; then
    printf '%s\n' "$out"
    fail "$name unexpectedly succeeded"
  fi
  printf '%s\n' "$out" > "$WORK/out-$name.log"
  if ! printf '%s\n' "$out" | grep -Fq -- "$pat"; then
    printf '%s\n' "$out"
    fail "$name missing expected error pattern: $pat"
  fi
  echo "PASS $name (rc=$rc rejected)"
}

expect_ok() { # NAME CMD...
  local name=$1
  shift
  local out rc=0
  if out="$("$@" 2>&1)"; then rc=0; else rc=$?; fi
  if [ "$rc" -ne 0 ]; then
    printf '%s\n' "$out"
    fail "$name failed rc=$rc"
  fi
  printf '%s\n' "$out" > "$WORK/out-$name.log"
  echo "PASS $name (rc=0)"
}

make_mini_repo() { # DEST
  local dest=$1
  mkdir -p "$dest/scripts" "$dest/packaging"
  cp "$ROOT/scripts/render-packaging.sh" "$dest/scripts/"
  cp -a "$ROOT/packaging/version.env" "$dest/packaging/version.env"
  cp -a "$ROOT/packaging/shared" "$ROOT/packaging/deb" "$ROOT/packaging/rpm" "$ROOT/packaging/arch" "$dest/packaging/"
}

# ---------- render-deb: symlink/non-regular output rejections ----------
mkdir -p "$WORK/victim-dir"
printf 'KEEP\n' > "$WORK/victim-dir/keep"
ln -s "$WORK/victim-dir" "$WORK/sym-dir"
expect_fail render-deb-symlink-dir 'refusing symlink' sh "$RENDER" --render-deb "$WORK/sym-dir"
[ -L "$WORK/sym-dir" ] || fail "render-deb-symlink-dir altered symlink"
[ "$(cat "$WORK/victim-dir/keep")" = "KEEP" ] || fail "render-deb-symlink-dir altered victim"
[ ! -e "$WORK/victim-dir/control" ] && [ ! -L "$WORK/victim-dir/control" ] || fail "render-deb-symlink-dir wrote through symlink dir"
[ "$(find "$WORK/victim-dir" -mindepth 1 -maxdepth 1 | wc -l)" -eq 1 ] || fail "render-deb-symlink-dir left files in victim dir"
echo "PASS render-deb-symlink-dir victim untouched"

mkdir -p "$WORK/real-parent"
ln -s "$WORK/real-parent" "$WORK/sym-parent"
expect_fail render-deb-symlink-parent 'refusing symlink path component' sh "$RENDER" --render-deb "$WORK/sym-parent/out"
[ -z "$(ls -A "$WORK/real-parent")" ] || fail "render-deb-symlink-parent wrote through parent symlink"
echo "PASS render-deb-symlink-parent victim parent untouched"

printf 'NOT-A-DIR\n' > "$WORK/out-file"
expect_fail render-deb-nondir 'refusing symlink or non-directory output directory' sh "$RENDER" --render-deb "$WORK/out-file"
[ "$(cat "$WORK/out-file")" = "NOT-A-DIR" ] || fail "render-deb-nondir modified output file"
echo "PASS render-deb-nondir file untouched"

for f in control prerm postinst postrm preinst; do
  d="$WORK/deb-sym-$f"
  mkdir -p "$d"
  victim="$WORK/victim-$f"
  printf 'VICTIM-%s\n' "$f" > "$victim"
  ln -s "$victim" "$d/$f"
  expect_fail "render-deb-symlink-$f" 'refusing symlink' sh "$RENDER" --render-deb "$d"
  [ -L "$d/$f" ] || fail "render-deb-symlink-$f replaced symlink"
  [ "$(cat "$victim")" = "VICTIM-$f" ] || fail "render-deb-symlink-$f modified victim"
  for other in control preinst postinst prerm postrm; do
    [ "$other" = "$f" ] && continue
    [ ! -e "$d/$other" ] && [ ! -L "$d/$other" ] || fail "render-deb-symlink-$f partially wrote $other before failing"
  done
  echo "PASS render-deb-symlink-$f victim untouched/no partial write"
done

mkdir -p "$WORK/deb-nonreg/postinst"
expect_fail render-deb-target-dir 'refusing symlink or non-regular output file' sh "$RENDER" --render-deb "$WORK/deb-nonreg"
[ -d "$WORK/deb-nonreg/postinst" ] || fail "render-deb-target-dir removed target directory"
[ ! -e "$WORK/deb-nonreg/control" ] || fail "render-deb-target-dir partially wrote control"
echo "PASS render-deb-target-dir rejected"

mkdir -p "$WORK/deb-fifo"
mkfifo "$WORK/deb-fifo/prerm"
expect_fail render-deb-target-fifo 'refusing symlink or non-regular output file' sh "$RENDER" --render-deb "$WORK/deb-fifo"
[ -p "$WORK/deb-fifo/prerm" ] || fail "render-deb-target-fifo replaced fifo"
[ ! -e "$WORK/deb-fifo/control" ] || fail "render-deb-target-fifo partially wrote control"
echo "PASS render-deb-target-fifo rejected"

# ---------- render-deb: normal content/modes/overwrite ----------
DEB_OUT="$WORK/deb-normal"
expect_ok render-deb-normal sh "$RENDER" --render-deb "$DEB_OUT"
for f in control preinst postinst prerm postrm; do
  [ -f "$DEB_OUT/$f" ] && [ ! -L "$DEB_OUT/$f" ] || fail "render-deb-normal missing regular $f"
done
[ "$(stat -c '%a' "$DEB_OUT/control")" = "644" ] || fail "render-deb control mode != 644"
for f in preinst postinst prerm postrm; do
  [ "$(stat -c '%a' "$DEB_OUT/$f")" = "755" ] || fail "render-deb $f mode != 755"
done
if grep -REn '@(VERSION|REVISION|SV_DKMS_BLOCK:[a-z_]+)@' "$DEB_OUT" >/dev/null 2>&1; then
  fail "render-deb-normal left unsubstituted placeholders"
fi
grep -Fqx 'Version: 2.2.1' "$DEB_OUT/control" || fail "render-deb control Version mismatch"
grep -Fqx 'Depends: systemd, dkms' "$DEB_OUT/control" || fail "render-deb control Depends mismatch"
grep -Fq 'CURRENT="2.2.1"' "$DEB_OUT/preinst" || fail "render-deb preinst CURRENT mismatch"
grep -Fq 'CURRENT="2.2.1"' "$DEB_OUT/prerm" || fail "render-deb prerm CURRENT mismatch"
grep -Fq 'if ! systemctl stop sv.service; then' "$DEB_OUT/prerm" || fail "render-deb prerm missing fail-closed stop"
grep -Fq 'fresh_install_bootstrap()' "$DEB_OUT/postinst" || fail "render-deb postinst missing fresh bootstrap"
grep -Fq 'cleanup_all_dkms()' "$DEB_OUT/postrm" || fail "render-deb postrm missing cleanup helper"
grep -Fq 'cleanup_old_dkms()' "$DEB_OUT/preinst" || fail "render-deb preinst missing cleanup helper"
[ -z "$(find "$DEB_OUT" -name '.render-*' -print -quit)" ] || fail "render-deb-normal left temp files"
printf 'TAMPERED\n' > "$DEB_OUT/control"
expect_ok render-deb-overwrite-existing sh "$RENDER" --render-deb "$DEB_OUT"
grep -Fqx 'Version: 2.2.1' "$DEB_OUT/control" || fail "render-deb overwrite did not replace existing regular file"
[ -z "$(find "$DEB_OUT" -name '.render-*' -print -quit)" ] || fail "render-deb-overwrite left temp files"
echo "PASS render-deb-normal content/modes/overwrite"

# ---------- render-packaging --check ----------
expect_ok render-check bash "$RENDER" --check
grep -Fq 'render-packaging: OK' "$WORK/out-render-check.log" || fail "render-check missing OK line"

# --check rejects committed symlink/non-regular outputs even when content matches
canonical_spec_before="$(sha256sum "$ROOT/packaging/rpm/sv.spec" | awk '{print $1}')"
REPO_CHK="$WORK/repo-check-symlink"
make_mini_repo "$REPO_CHK"
rm -f "$REPO_CHK/packaging/rpm/sv.spec"
ln -s "$ROOT/packaging/rpm/sv.spec" "$REPO_CHK/packaging/rpm/sv.spec"
expect_fail render-check-committed-symlink 'is missing, symlink or non-regular' sh "$REPO_CHK/scripts/render-packaging.sh" --check
[ -L "$REPO_CHK/packaging/rpm/sv.spec" ] || fail "render-check replaced symlink"
[ "$(sha256sum "$ROOT/packaging/rpm/sv.spec" | awk '{print $1}')" = "$canonical_spec_before" ] || fail "canonical sv.spec changed through symlink"
echo "PASS render-check-committed-symlink rejected"

REPO_CHK_DIR="$WORK/repo-check-dir"
make_mini_repo "$REPO_CHK_DIR"
rm -f "$REPO_CHK_DIR/packaging/arch/PKGBUILD"
mkdir "$REPO_CHK_DIR/packaging/arch/PKGBUILD"
expect_fail render-check-committed-nonregular 'is missing, symlink or non-regular' sh "$REPO_CHK_DIR/scripts/render-packaging.sh" --check
[ -d "$REPO_CHK_DIR/packaging/arch/PKGBUILD" ] || fail "render-check replaced non-regular PKGBUILD"
echo "PASS render-check-committed-nonregular rejected"

# ---------- render-all: normal + symlink target + predictable .tmp ----------
REPO_OK="$WORK/repo-normal"
make_mini_repo "$REPO_OK"
printf 'STALE\n' > "$REPO_OK/packaging/rpm/sv.spec"
printf 'STALE\n' > "$REPO_OK/packaging/arch/sv.install"
printf 'STALE\n' > "$REPO_OK/packaging/arch/PKGBUILD"
expect_ok render-all-normal sh "$REPO_OK/scripts/render-packaging.sh" --render-all
cmp -s "$REPO_OK/packaging/rpm/sv.spec" "$ROOT/packaging/rpm/sv.spec" || fail "render-all rpm output mismatch"
cmp -s "$REPO_OK/packaging/arch/sv.install" "$ROOT/packaging/arch/sv.install" || fail "render-all arch sv.install mismatch"
cmp -s "$REPO_OK/packaging/arch/PKGBUILD" "$ROOT/packaging/arch/PKGBUILD" || fail "render-all PKGBUILD mismatch"
[ -z "$(find "$REPO_OK/packaging" -name '.render-*' -print -quit)" ] || fail "render-all-normal left temp files"
echo "PASS render-all-normal outputs match canonical render"

REPO_TMP="$WORK/repo-predictable-tmp"
make_mini_repo "$REPO_TMP"
printf 'VICTIM-PREDICTABLE-TMP\n' > "$WORK/victim-predictable-tmp"
printf 'VICTIM-PREDICTABLE-V\n' > "$WORK/victim-predictable-v"
ln -s "$WORK/victim-predictable-tmp" "$REPO_TMP/packaging/rpm/sv.spec.tmp"
ln -s "$WORK/victim-predictable-v" "$REPO_TMP/packaging/rpm/sv.spec.v"
printf 'STALE\n' > "$REPO_TMP/packaging/rpm/sv.spec"
expect_ok render-all-predictable-tmp sh "$REPO_TMP/scripts/render-packaging.sh" --render-all
[ "$(cat "$WORK/victim-predictable-tmp")" = "VICTIM-PREDICTABLE-TMP" ] || fail "render-all followed predictable .tmp symlink"
[ "$(cat "$WORK/victim-predictable-v")" = "VICTIM-PREDICTABLE-V" ] || fail "render-all followed predictable .v symlink"
[ -L "$REPO_TMP/packaging/rpm/sv.spec.tmp" ] || fail "render-all modified .tmp symlink"
[ -L "$REPO_TMP/packaging/rpm/sv.spec.v" ] || fail "render-all modified .v symlink"
cmp -s "$REPO_TMP/packaging/rpm/sv.spec" "$ROOT/packaging/rpm/sv.spec" || fail "render-all predictable-tmp output mismatch"
echo "PASS render-all-predictable-tmp victims untouched"

REPO_SYM="$WORK/repo-target-symlink"
make_mini_repo "$REPO_SYM"
printf 'VICTIM-RPM\n' > "$WORK/victim-rpm"
rm -f "$REPO_SYM/packaging/rpm/sv.spec"
ln -s "$WORK/victim-rpm" "$REPO_SYM/packaging/rpm/sv.spec"
printf 'STALE-ARCH\n' > "$REPO_SYM/packaging/arch/sv.install"
expect_fail render-all-target-symlink 'refusing symlink' sh "$REPO_SYM/scripts/render-packaging.sh" --render-all
[ "$(cat "$WORK/victim-rpm")" = "VICTIM-RPM" ] || fail "render-all modified victim through symlink target"
[ -L "$REPO_SYM/packaging/rpm/sv.spec" ] || fail "render-all replaced symlink target"
[ "$(cat "$REPO_SYM/packaging/arch/sv.install")" = "STALE-ARCH" ] || fail "render-all partially published arch before failure"
[ -z "$(find "$REPO_SYM/packaging" -name '.render-*' -print -quit)" ] || fail "render-all-target-symlink left temp files"
echo "PASS render-all-target-symlink rejected/no partial publish"

# ---------- build-deb: rejections and --render-dir ----------
printf 'VICTIM-DEB\n' > "$WORK/victim-deb"
ln -s "$WORK/victim-deb" "$WORK/out-symlink.deb"
expect_fail build-deb-out-symlink 'refusing symlink' bash "$BUILD" "$WORK/out-symlink.deb"
[ "$(cat "$WORK/victim-deb")" = "VICTIM-DEB" ] || fail "build-deb modified victim through symlink OUT"
[ -L "$WORK/out-symlink.deb" ] || fail "build-deb replaced symlink OUT"
echo "PASS build-deb-out-symlink victim untouched"

mkdir "$WORK/out-dir.deb"
expect_fail build-deb-out-dir 'refusing symlink or non-regular output file' bash "$BUILD" "$WORK/out-dir.deb"
[ -d "$WORK/out-dir.deb" ] || fail "build-deb altered directory OUT"
echo "PASS build-deb-out-dir rejected"

mkdir "$WORK/bd-real-parent"
ln -s "$WORK/bd-real-parent" "$WORK/bd-sym-parent"
expect_fail build-deb-symlink-parent 'refusing symlink path component' bash "$BUILD" "$WORK/bd-sym-parent/out.deb"
[ -z "$(ls -A "$WORK/bd-real-parent")" ] || fail "build-deb wrote through symlink parent"
echo "PASS build-deb-symlink-parent rejected"

printf 'FILE-PARENT\n' > "$WORK/bd-file-parent"
expect_fail build-deb-nondir-parent 'refusing symlink or non-directory output directory' bash "$BUILD" "$WORK/bd-file-parent/out.deb"
[ "$(cat "$WORK/bd-file-parent")" = "FILE-PARENT" ] || fail "build-deb altered non-directory parent"
echo "PASS build-deb-nondir-parent rejected"

RD_OUT="$WORK/rd-normal"
expect_ok build-deb-render-dir bash "$BUILD" --render-dir "$RD_OUT"
diff -ru "$DEB_OUT" "$RD_OUT" >/dev/null || fail "build-deb --render-dir output differs from render-deb canonical"
[ -z "$(find "$RD_OUT" -name '.render-*' -print -quit)" ] || fail "build-deb --render-dir left temp files"
echo "PASS build-deb-render-dir matches render-deb"

mkdir -p "$WORK/rd-victim"
printf 'KEEP\n' > "$WORK/rd-victim/keep"
ln -s "$WORK/rd-victim" "$WORK/rd-symlink"
expect_fail build-deb-render-dir-symlink 'refusing symlink' bash "$BUILD" --render-dir "$WORK/rd-symlink"
[ ! -e "$WORK/rd-victim/control" ] && [ ! -L "$WORK/rd-victim/control" ] || fail "build-deb --render-dir wrote through symlink"
[ "$(cat "$WORK/rd-victim/keep")" = "KEEP" ] || fail "build-deb --render-dir altered victim"
echo "PASS build-deb-render-dir-symlink rejected"

# ---------- build-deb: normal build to temp output (overwrite regular OUT) ----------
BD_OUT_DIR="$WORK/bd-out"
mkdir -p "$BD_OUT_DIR"
BD_OUT="$BD_OUT_DIR/menu-sv_2.2.1_amd64.deb"
printf 'OLD-REGULAR\n' > "$BD_OUT"
expect_ok build-deb-normal bash "$BUILD" "$BD_OUT"
[ -f "$BD_OUT" ] && [ ! -L "$BD_OUT" ] || fail "build-deb output missing or symlink"
[ "$(dpkg-deb -f "$BD_OUT" Version)" = "2.2.1" ] || fail "build-deb Version != 2.2.1"
if deb_rel="$(dpkg-deb -f "$BD_OUT" Release 2>/dev/null)"; then :; else deb_rel=""; fi
if [ -n "$deb_rel" ]; then
  [ "$deb_rel" = "1" ] || fail "build-deb Release != 1: $deb_rel"
fi
grep -Fqx 'REVISION=1' "$ROOT/packaging/version.env" || fail "version.env REVISION != 1"
payload_count="$(dpkg-deb -c "$BD_OUT" | grep -c '^-' || true)"
[ "$payload_count" -eq 16 ] || fail "build-deb payload count $payload_count != 16"
BD_CTRL="$WORK/bd-ctrl"
mkdir -p "$BD_CTRL"
dpkg-deb -e "$BD_OUT" "$BD_CTRL"
for f in control preinst postinst prerm postrm; do
  [ -f "$BD_CTRL/$f" ] || fail "build-deb control missing $f"
done
[ "$(stat -c '%a' "$BD_CTRL/prerm")" = "755" ] || fail "build-deb packaged prerm mode != 755"
[ "$(stat -c '%a' "$BD_CTRL/control")" = "644" ] || fail "build-deb packaged control mode != 644"
[ -z "$(find "$BD_OUT_DIR" -name '.sv-deb-build.*' -print -quit)" ] || fail "build-deb left publication temp dir"
echo "PASS build-deb-normal (Version=2.2.1, version.env REVISION=1, control scripts/modes, temp cleanup)"

# Historical evidence package must be untouched.
if [ "$EVID_DEB_EXISTED" = 1 ]; then
  [ -e "$EVID_DEB" ] || fail "historical evidence deb disappeared"
  [ "$(sha256sum "$EVID_DEB" | awk '{print $1}')" = "$EVID_DEB_BEFORE" ] || fail "historical evidence deb changed"
else
  [ ! -e "$EVID_DEB" ] && [ ! -L "$EVID_DEB" ] || fail "test created historical evidence deb path"
fi
echo "PASS historical evidence deb untouched ($EVID_DEB)"

# Mode intent boundary static checks across templates and rendered outputs.
for f in \
  "$ROOT/packaging/deb/postinst.in" "$ROOT/packaging/rpm/sv.spec.in" "$ROOT/packaging/arch/sv.install.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" "$DEB_OUT/postinst"; do
  grep -Fq 'migrate_legacy_mode' "$f" || fail "mode migration missing: $f"
  grep -Fq '/etc/sv/mode' "$f" || fail "/etc/sv/mode path missing: $f"
  grep -Fq 'mktemp -- /etc/sv/.sv-mode.XXXXXX' "$f" || fail "unpredictable mode staging missing: $f"
  grep -Fq 'chown root:root "$msp_tmp"' "$f" || fail "root-only mode staging chown missing: $f"
  grep -Fq 'chmod 0644 -- "$msp_tmp"' "$f" || fail "0644 mode staging chmod missing: $f"
  for bad in 'chown sv:sv-ctl /etc/sv/mode' 'chmod 0664 /etc/sv/mode' 'chown sv:sv-ctl /var/lib/sv/mode' 'chmod 0664 /var/lib/sv/mode'; do
    if grep -Fq "$bad" "$f"; then fail "mode intent still group-writable/legacy in $f: $bad"; fi
  done
done
for f in \
  "$ROOT/packaging/deb/postrm.in" "$ROOT/packaging/rpm/sv.spec.in" "$ROOT/packaging/arch/sv.install.in" \
  "$ROOT/packaging/rpm/sv.spec" "$ROOT/packaging/arch/sv.install" "$DEB_OUT/postrm"; do
  grep -Fq 'rm -f /etc/sv/mode || fail "cannot remove /etc/sv/mode"' "$f" || fail "uninstall mode removal missing: $f"
done
echo "PASS mode intent boundary static checks (templates + rendered outputs)"

# Repo tracked outputs unchanged and no temp leftovers.
bash "$RENDER" --check >/dev/null || fail "repo render-packaging --check failed after tests"
[ -z "$(find "$ROOT/packaging/rpm" "$ROOT/packaging/arch" "$ROOT/packaging/deb" -name '.render-*' -print -quit)" ] || fail "repo packaging dirs have temp leftovers"
echo "PASS repo tracked outputs unchanged (render --check OK, no temp leftovers)"

echo "P6 PACKAGING SAFETY TESTS: OK"
