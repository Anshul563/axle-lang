#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INSTALLER="${SCRIPT_DIR}/axle-installer.sh"
ROOT="$(mktemp -d "${TMPDIR:-/tmp}/axle-installer-test.XXXXXX")"
trap 'rm -rf "$ROOT"' EXIT

PASSED=0

pass() {
  PASSED=$((PASSED + 1))
  printf 'ok %d - %s\n' "$PASSED" "$1"
}

fail() {
  printf 'not ok - %s\n' "$1" >&2
  exit 1
}

assert_contains() {
  local file="$1" needle="$2" label="$3"
  if ! grep -Fq -- "$needle" "$file"; then
    printf 'missing expected text in %s: %s\n' "$file" "$needle" >&2
    sed -n '1,80p' "$file" >&2 || true
    fail "$label"
  fi
}

make_fixture() {
  local package="$ROOT/package"
  mkdir -p "$package"
  cat >"$package/axle" <<'EOF'
#!/bin/sh
if [ "${1:-}" = "--version" ]; then
  echo "Axle compiler 0.1.0"
  exit 0
fi
echo "unexpected arguments" >&2
exit 1
EOF
  chmod +x "$package/axle"
  ARCHIVE="$ROOT/axle-0.1.0-linux-x86_64-gnu.tar.gz"
  tar -czf "$ARCHIVE" -C "$package" .
  if command -v sha256sum >/dev/null 2>&1; then
    DIGEST="$(sha256sum "$ARCHIVE" | awk '{print $1}')"
  else
    DIGEST="$(shasum -a 256 "$ARCHIVE" | awk '{print $1}')"
  fi
}

make_home() {
  local home="$1"
  mkdir -p "$home"
}

make_fixture

bash "$INSTALLER" --help >"$ROOT/help.txt"
assert_contains "$ROOT/help.txt" "--prefix <dir>" "help lists installer options"
assert_contains "$ROOT/help.txt" "Linux x86_64" "help documents supported target"
pass "help documents options and supported platform"

HOME_DIR="$ROOT/home-local"
LOG="$ROOT/local-install.log"
make_home "$HOME_DIR"
HOME="$HOME_DIR" SHELL=/bin/bash AXLE_LATEST_URL="file://$ROOT/does-not-exist" \
  bash "$INSTALLER" --cli --yes --archive "$ARCHIVE" --sha256 "$DIGEST" \
  --prefix "$HOME_DIR/.local/bin" --no-path >"$LOG"
assert_contains "$LOG" "Verified SHA-256 checksum" "local install verifies checksum"
assert_contains "$LOG" "Installed $HOME_DIR/.local/bin/axle" "local install reports binary"
assert_contains "$LOG" "Skipped shell PATH update" "no-path skips PATH changes"
[ -x "$HOME_DIR/.local/bin/axle" ] || fail "installed binary is executable"
[ "$("$HOME_DIR/.local/bin/axle" --version)" = "Axle compiler 0.1.0" ] || fail "installed binary runs"
[ ! -e "$HOME_DIR/.bashrc" ] || fail "--no-path should not create shell config"
pass "installs a local archive offline with checksum verification"

HOME_DIR="$ROOT/home-path"
LOG="$ROOT/path-install.log"
make_home "$HOME_DIR"
for run in first second; do
  HOME="$HOME_DIR" SHELL=/bin/bash bash "$INSTALLER" --cli --yes \
    --version 0.1.0 --archive "$ARCHIVE" --sha256 "$DIGEST" \
    --prefix "$HOME_DIR/.local/bin" >"$LOG"
done
assert_contains "$LOG" "PATH configuration already present" "second run detects PATH block"
assert_contains "$HOME_DIR/.bashrc" "# >>> Axle PATH >>>" "updates shell rc"
assert_contains "$HOME_DIR/.bashrc" "export PATH=\"$HOME_DIR/.local/bin\":\"\$PATH\"" "exports installed prefix"
[ "$(grep -Fc '# >>> Axle PATH >>>' "$HOME_DIR/.bashrc")" = "1" ] || fail "PATH block is idempotent"
[ -x "$HOME_DIR/.local/bin/axle" ] || fail "binary installed with PATH update"
pass "updates shell PATH idempotently"

HOME_DIR="$ROOT/home-mismatch"
LOG="$ROOT/mismatch.log"
make_home "$HOME_DIR"
if HOME="$HOME_DIR" SHELL=/bin/bash bash "$INSTALLER" --cli --yes \
  --archive "$ARCHIVE" --sha256 "0000000000000000000000000000000000000000000000000000000000000000" \
  --prefix "$HOME_DIR/.local/bin" --no-path >"$LOG" 2>&1; then
  fail "checksum mismatch should fail installation"
fi
assert_contains "$LOG" "SHA-256 mismatch" "checksum mismatch is reported"
[ ! -e "$HOME_DIR/.local/bin/axle" ] || fail "checksum mismatch must not install binary"
pass "rejects archives with an invalid SHA-256 checksum"

FAKE_BIN="$ROOT/fake-bin"
mkdir -p "$FAKE_BIN"
cat >"$FAKE_BIN/uname" <<'EOF'
#!/bin/sh
case "${1:-}" in
  -s) echo Darwin ;;
  -m) echo arm64 ;;
  *) exec /usr/bin/uname "$@" ;;
esac
EOF
chmod +x "$FAKE_BIN/uname"
LOG="$ROOT/unsupported.log"
if PATH="$FAKE_BIN:$PATH" HOME="$ROOT/home-unsupported" bash "$INSTALLER" \
  --cli --yes --archive "$ARCHIVE" --prefix "$ROOT/unsupported-bin" --no-path >"$LOG" 2>&1; then
  fail "unsupported platform should fail"
fi
assert_contains "$LOG" "no prebuilt installer for Darwin arm64" "unsupported OS/arch is reported"
assert_contains "$LOG" "support Linux x86_64" "unsupported message names supported platform"
pass "rejects unsupported operating systems and architectures"

RELEASE_ROOT="$ROOT/releases"
mkdir -p "$RELEASE_ROOT/download/v0.1.0" "$RELEASE_ROOT/latest/download"
cp "$ARCHIVE" "$RELEASE_ROOT/download/v0.1.0/axle-0.1.0-linux-x86_64-gnu.tar.gz"
cat >"$RELEASE_ROOT/download/v0.1.0/SHA256SUMS" <<EOF
$DIGEST  axle-0.1.0-linux-x86_64-gnu.tar.gz
EOF
cat >"$RELEASE_ROOT/latest/download/latest.txt" <<'EOF'
version=0.1.0
linux-x86_64-gnu=axle-0.1.0-linux-x86_64-gnu.tar.gz
EOF
HOME_DIR="$ROOT/home-latest"
LOG="$ROOT/latest-install.log"
make_home "$HOME_DIR"
HOME="$HOME_DIR" SHELL=/bin/bash \
  AXLE_RELEASE_BASE_URL="file://$RELEASE_ROOT/download" \
  AXLE_LATEST_URL="file://$RELEASE_ROOT/latest/download/latest.txt" \
  bash "$INSTALLER" --cli --yes --prefix "$HOME_DIR/.local/bin" --no-path >"$LOG"
assert_contains "$LOG" "Resolving latest Axle release" "latest manifest is resolved"
assert_contains "$LOG" "Downloading axle-0.1.0-linux-x86_64-gnu.tar.gz" "manifest selects target archive"
assert_contains "$LOG" "Verified SHA-256 checksum" "remote download checksum is verified"
[ -x "$HOME_DIR/.local/bin/axle" ] || fail "latest release binary installed"
pass "resolves latest manifest, downloads target archive, and verifies checksums"

LOG="$ROOT/invalid-version.log"
if HOME="$ROOT/home-invalid" bash "$INSTALLER" --cli --yes --version "../bad" \
  --archive "$ARCHIVE" --no-path >"$LOG" 2>&1; then
  fail "invalid version should fail"
fi
assert_contains "$LOG" "invalid release version" "invalid version is reported"
pass "rejects unsafe version strings"

GUI_BIN="$ROOT/gui-bin"
mkdir -p "$GUI_BIN"
cat >"$GUI_BIN/zenity" <<'EOF'
#!/bin/sh
case " $* " in
  *" --question "*) exit 0 ;;
  *" --entry "*)
    printf '%s\n' "$FAKE_AXLE_PREFIX"
    exit 0
    ;;
  *" --progress "*)
    cat >/dev/null
    exit 0
    ;;
  *" --info "*)
    printf '%s\n' "$*" >>"$FAKE_AXLE_DIALOG_LOG"
    exit 0
    ;;
  *)
    exit 1
    ;;
esac
EOF
chmod +x "$GUI_BIN/zenity"
HOME_DIR="$ROOT/home-gui"
DIALOG_LOG="$ROOT/gui-dialogs.log"
GLOG="$ROOT/gui-install.log"
make_home "$HOME_DIR"
PATH="$GUI_BIN:$PATH" DISPLAY=:99 FAKE_AXLE_PREFIX="$HOME_DIR/.local/bin" \
  FAKE_AXLE_DIALOG_LOG="$DIALOG_LOG" HOME="$HOME_DIR" SHELL=/bin/bash \
  bash "$INSTALLER" --gui --version 0.1.0 --archive "$ARCHIVE" --sha256 "$DIGEST" >"$GLOG"
assert_contains "$DIALOG_LOG" "Axle installation complete" "GUI success dialog is shown"
assert_contains "$DIALOG_LOG" "Executable: $HOME_DIR/.local/bin/axle" "GUI dialog includes install path"
[ -x "$HOME_DIR/.local/bin/axle" ] || fail "GUI install creates binary"
assert_contains "$HOME_DIR/.bashrc" "# >>> Axle PATH >>>" "GUI install updates PATH"
pass "runs the graphical wizard flow through zenity"

printf '1..%d\n' "$PASSED"
