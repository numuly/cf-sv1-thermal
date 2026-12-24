#!/usr/bin/env bash
# Offline tests for generic panasonic-ec DKMS cleanup in Debian preinst/prerm.
# Runs in a private mount namespace with tmpfs over /usr/src and /var/lib/dkms
# and a fake dkms whose status/remove model on-disk DKMS trees.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
fail() {
  echo "P6 VERSION/CLEANUP TESTS: FAIL: $*" >&2
  exit 1
}
[ "$(id -u)" -eq 0 ] || fail "requires root for private mount namespace isolation"
WORK="$(mktemp -d /tmp/p6-cleanup.XXXXXX)"
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
bash "$ROOT/packaging/deb/build-deb.sh" --render-dir "$WORK/render" >/dev/null
KVER="$(uname -r)"
export WORK KVER

FAKE="$WORK/bin"
mkdir -p "$FAKE"
cat > "$FAKE/dkms" <<'EOF'
#!/bin/sh
echo "dkms $*" >> "$CALL_LOG"
case "$1" in
  status)
    pkg=""; ver=""; kver=""
    shift
    while [ "$#" -gt 0 ]; do
      case "$1" in
        -m) shift; pkg=$1 ;;
        -v) shift; ver=$1 ;;
        -k) shift; kver=$1 ;;
      esac
      shift
    done
    [ -n "$pkg" ] || exit 0
    if [ -n "$ver" ]; then
      if [ -d "/var/lib/dkms/$pkg/$ver" ]; then
        echo "$pkg/$ver, ${kver:-$KVER}, x86_64: installed"
      fi
    else
      for d in "/var/lib/dkms/$pkg"/*; do
        [ -d "$d" ] || continue
        n=${d##*/}
        case "$n" in kernel-*) continue ;; esac
        echo "$pkg/$n, $KVER, x86_64: installed"
      done
    fi
    exit 0
    ;;
  remove)
    pkg=""; ver=""
    shift
    while [ "$#" -gt 0 ]; do
      case "$1" in -m) shift; pkg=$1 ;; -v) shift; ver=$1 ;; esac
      shift
    done
    [ -n "$pkg" ] && [ -n "$ver" ] && rm -rf "/var/lib/dkms/$pkg/$ver"
    exit 0
    ;;
  *) exit 0 ;;
esac
EOF
for t in systemctl modprobe rmmod insmod; do
  cat > "$FAKE/$t" <<EOF
#!/bin/sh
echo "TRAP-$t \$*" >> "\$CALL_LOG"
exit 99
EOF
done
chmod 0755 "$FAKE"/*

cat > "$WORK/driver.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
RENDER="$1"; KVER="$2"; FAKE="$3"; WORK="$4"
export WORK KVER FAKE
mount --make-rprivate /
for d in /usr/src /var/lib/dkms; do
  mount -t tmpfs -o mode=0755 tmpfs "$d"
done
fail() { echo "DRIVER FAIL: $*" >&2; exit 1; }
reset_tree() {
  rm -rf /usr/src/* /usr/src/.[!.]* /var/lib/dkms/* /var/lib/dkms/.[!.]* 2>/dev/null || true
  mkdir -p /usr/src/panasonic-ec-0.2.0
  printf 'PACKAGE_NAME="panasonic-ec"\nPACKAGE_VERSION="0.2.0"\n' > /usr/src/panasonic-ec-0.2.0/dkms.conf
  mkdir -p /usr/src/panasonic-ec-0.1.0 /usr/src/panasonic-ec-0.0.9 /usr/src/other-0.1.0 /usr/src/panasonic-ec-extra
  printf 'other\n' > /usr/src/other-0.1.0/other.c
  printf 'extra\n' > /usr/src/panasonic-ec-extra/keep
  mkdir -p "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module"
  printf 'current\n' > "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module/panasonic-ec.ko.zst"
  mkdir -p "/var/lib/dkms/panasonic-ec/0.1.0/$KVER/x86_64/module"
  mkdir -p "/var/lib/dkms/panasonic-ec/0.0.9/$KVER/x86_64/module"
  mkdir -p /var/lib/dkms/panasonic-ec/not-a-version
  printf 'keep\n' > /var/lib/dkms/panasonic-ec/not-a-version/keep
  ln -s "0.2.0/$KVER/x86_64" "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
  mkdir -p /var/lib/dkms/other/0.1.0
  printf 'keep\n' > /var/lib/dkms/other/0.1.0/keep
}
run_script() { # run_script NAME EXPECTED_RC PATH_PREFIX SCRIPT...
  local name=$1 expected=$2 pfx=$3; shift 3
  local log="$WORK/calls-$name.log"
  : > "$log"
  local rc=0 out
  if out="$(env CALL_LOG="$log" PATH="$pfx:/usr/bin:/bin" "$@" 2>&1)"; then rc=0; else rc=$?; fi
  printf '%s\n' "$out" > "$WORK/out-$name.log"
  if [ "$rc" != "$expected" ]; then echo "$out"; fail "$name rc=$rc expected $expected"; fi
  if grep -E 'TRAP-|systemctl|modprobe|rmmod|insmod' "$log" >/dev/null; then
    cat "$log"; fail "$name performed forbidden external action"
  fi
  echo "PASS $name (rc=$rc)"
}
assert_exists() { [ -e "$1" ] || [ -L "$1" ] || fail "expected to exist: $1"; }
assert_absent() { [ ! -e "$1" ] && [ ! -L "$1" ] || fail "expected absent: $1"; }

# 1. normal upgrade preinst: remove old versions, preserve current + others
reset_tree
run_script preinst-normal 0 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists /usr/src/panasonic-ec-0.2.0/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /usr/src/panasonic-ec-0.0.9
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.0.9
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
assert_exists /usr/src/panasonic-ec-extra/keep
assert_exists /var/lib/dkms/panasonic-ec/not-a-version/keep
grep -q 'dkms remove -m panasonic-ec -v 0.1.0 --all' "$WORK/calls-preinst-normal.log" || fail "expected dkms remove 0.1.0"
grep -q 'dkms remove -m panasonic-ec -v 0.0.9 --all' "$WORK/calls-preinst-normal.log" || fail "expected dkms remove 0.0.9"
if grep -q 'dkms remove -m panasonic-ec -v 0.2.0' "$WORK/calls-preinst-normal.log"; then fail "must not dkms remove current 0.2.0"; fi

# 2. idempotent repeated preinst
run_script preinst-repeat 0 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists /usr/src/panasonic-ec-0.2.0/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
if grep -q 'dkms remove -m panasonic-ec -v 0.2.0' "$WORK/calls-preinst-repeat.log"; then fail "repeat removed current"; fi

# 3. broken registration (source missing, tree exists)
reset_tree
rm -rf /usr/src/panasonic-ec-0.1.0
run_script preinst-broken 0 "$FAKE" sh "$RENDER/preinst" upgrade
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/panasonic-ec-0.2.0/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists /usr/src/other-0.1.0/other.c

# 4. missing dkms tool is safe (filesystem cleanup only, current preserved)
reset_tree
if env PATH="/usr/bin:/bin" sh -c 'command -v dkms' >/dev/null 2>&1; then
  fail "dkms unexpectedly present in /usr/bin:/bin"
fi
run_script preinst-no-dkms 0 "/usr/bin:/bin" sh "$RENDER/preinst" upgrade
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/panasonic-ec-0.2.0/dkms.conf
assert_exists "/var/lib/dkms/panasonic-ec/0.2.0/$KVER/x86_64/module/panasonic-ec.ko.zst"
assert_exists /usr/src/other-0.1.0/other.c

# 5. symlink source refused; target untouched
reset_tree
mkdir -p "$WORK/target-src"; printf 'important\n' > "$WORK/target-src/keep"
rm -rf /usr/src/panasonic-ec-0.1.0
ln -s "$WORK/target-src" /usr/src/panasonic-ec-0.1.0
run_script preinst-symlink-src 1 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists "$WORK/target-src/keep"
assert_exists /usr/src/panasonic-ec-0.1.0
assert_exists /usr/src/panasonic-ec-0.2.0/dkms.conf

# 6. symlink dkms tree refused; target untouched
reset_tree
mkdir -p "$WORK/target-tree"; printf 'important\n' > "$WORK/target-tree/keep"
rm -rf /var/lib/dkms/panasonic-ec/0.1.0
ln -s "$WORK/target-tree" /var/lib/dkms/panasonic-ec/0.1.0
run_script preinst-symlink-tree 1 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists "$WORK/target-tree/keep"
assert_exists /var/lib/dkms/panasonic-ec/0.1.0
assert_exists /usr/src/panasonic-ec-0.2.0/dkms.conf

# 7. symlinked DKMS base refused
reset_tree
mv /var/lib/dkms/panasonic-ec "$WORK/real-base"
ln -s "$WORK/real-base" /var/lib/dkms/panasonic-ec
run_script preinst-symlink-base 1 "$FAKE" sh "$RENDER/preinst" upgrade
assert_exists "$WORK/real-base/0.2.0"
rm -f /var/lib/dkms/panasonic-ec

# 8. uninstall prerm remove: all panasonic-ec versions incl current removed, others kept
reset_tree
run_script prerm-remove 0 "$FAKE" sh "$RENDER/prerm" remove
assert_absent /usr/src/panasonic-ec-0.2.0
assert_absent /usr/src/panasonic-ec-0.1.0
assert_absent /usr/src/panasonic-ec-0.0.9
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_absent /var/lib/dkms/panasonic-ec/0.1.0
assert_absent /var/lib/dkms/panasonic-ec/0.0.9
assert_absent "/var/lib/dkms/panasonic-ec/kernel-$KVER-x86_64"
assert_exists /usr/src/other-0.1.0/other.c
assert_exists /var/lib/dkms/other/0.1.0/keep
assert_exists /usr/src/panasonic-ec-extra/keep
assert_exists /var/lib/dkms/panasonic-ec/not-a-version/keep
# idempotent second uninstall
run_script prerm-remove-repeat 0 "$FAKE" sh "$RENDER/prerm" remove
assert_exists /usr/src/other-0.1.0/other.c

# 9. uninstall prerm with missing dkms is safe
reset_tree
run_script prerm-no-dkms 0 "/usr/bin:/bin" sh "$RENDER/prerm" remove
assert_absent /usr/src/panasonic-ec-0.2.0
assert_absent /var/lib/dkms/panasonic-ec/0.2.0
assert_exists /usr/src/other-0.1.0/other.c

echo "DRIVER: all version/cleanup scenarios passed"
EOF
chmod 0755 "$WORK/driver.sh"
FAKE="$FAKE" WORK="$WORK" unshare -m bash "$WORK/driver.sh" "$WORK/render" "$KVER" "$FAKE" "$WORK"
echo "P6 VERSION/CLEANUP TESTS: OK"
