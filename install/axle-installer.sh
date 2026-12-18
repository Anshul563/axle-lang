#!/usr/bin/env bash
set -euo pipefail

REPO="${AXLE_REPO:-Anshul563/axle-lang}"
DEFAULT_RELEASE_BASE="https://github.com/${REPO}/releases/download"
DEFAULT_LATEST_URL="https://github.com/${REPO}/releases/latest/download/latest.txt"
RELEASE_BASE_URL="${AXLE_RELEASE_BASE_URL:-$DEFAULT_RELEASE_BASE}"
LATEST_URL="${AXLE_LATEST_URL:-$DEFAULT_LATEST_URL}"
VERSION="${AXLE_VERSION:-}"
PREFIX="${AXLE_INSTALL_DIR:-${HOME:-}/.local/bin}"
ARCHIVE="${AXLE_ARCHIVE:-}"
SHA256_EXPECTED="${AXLE_SHA256:-}"
MODE="auto"
ASSUME_YES="${AXLE_ASSUME_YES:-0}"
MODIFY_PATH=1
TARGET=""
ASSET=""
DOWNLOAD_URL=""
CHECKSUMS_URL=""
GUI_TOOL=""
GUI_ACTIVE=0
GUI_PROGRESS=0
LOG_FILE=""
SUMMARY_FILE=""
TMP_DIR=""

usage() {
  cat <<EOF
Axle compiler installer

Usage:
  axle-installer.sh [options]

Options:
  --gui                 Use graphical dialogs (zenity or kdialog)
  --cli                 Use terminal output and prompts
  --yes, -y             Skip confirmation prompts
  --version <version>   Install a specific release (for example 0.1.0)
  --prefix <dir>        Install directory (default: ~/.local/bin)
  --archive <file>      Install from a local release archive
  --sha256 <digest>     Expected SHA-256 digest for --archive
  --no-path             Do not update shell PATH configuration
  -h, --help            Show this help

Environment:
  AXLE_VERSION, AXLE_INSTALL_DIR, AXLE_ARCHIVE, AXLE_SHA256,
  AXLE_ASSUME_YES, AXLE_RELEASE_BASE_URL, AXLE_LATEST_URL

The installer detects Linux x86_64 (GNU/Linux), downloads the official
release archive, verifies its SHA-256 checksum, installs the axle executable,
and adds the install directory to your shell PATH. QBE and a C compiler are
checked and reported, but must be installed separately for native builds.
EOF
}

cleanup() {
  if [ -n "${TMP_DIR:-}" ] && [ -d "$TMP_DIR" ]; then
    rm -rf "$TMP_DIR"
  fi
}

trap cleanup EXIT

err() {
  printf 'axle-installer: %s\n' "$*" >&2
  if [ -n "${LOG_FILE:-}" ]; then
    printf '%s\n' "$*" >>"$LOG_FILE"
  fi
}

die() {
  err "$*"
  exit 1
}

say() {
  if [ -n "${LOG_FILE:-}" ]; then
    printf '%s\n' "$*" >>"$LOG_FILE"
  fi
  if [ "$GUI_PROGRESS" = 1 ]; then
    printf '# %s\n' "$*"
  else
    printf '%s\n' "$*"
  fi
}

normalize_version() {
  local version="${1#v}"
  if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
    die "invalid release version '$1' (expected something like 0.1.0)"
  fi
  printf '%s\n' "$version"
}

normalize_prefix() {
  local value="$1"
  case "$value" in
    "~") value="$HOME" ;;
    "~/"*) value="$HOME/${value#\~/}" ;;
  esac
  if [ -z "$value" ]; then
    die "install folder cannot be empty"
  fi
  if [ "$value" != "/" ]; then
    value="${value%/}"
  fi
  case "$value" in
    /*) ;;
    *) value="$PWD/$value" ;;
  esac
  printf '%s\n' "$value"
}

detect_target() {
  local os arch
  os="$(uname -s 2>/dev/null || printf unknown)"
  arch="$(uname -m 2>/dev/null || printf unknown)"
  case "$os:$arch" in
    Linux:x86_64|Linux:amd64)
      printf '%s\n' "linux-x86_64-gnu"
      ;;
    *)
      return 1
      ;;
  esac
}

detect_gui_tool() {
  if command -v zenity >/dev/null 2>&1; then
    GUI_TOOL="zenity"
  elif command -v kdialog >/dev/null 2>&1; then
    GUI_TOOL="kdialog"
  else
    GUI_TOOL=""
  fi
}

has_display() {
  [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]
}

resolve_mode() {
  case "$MODE" in
    cli)
      GUI_ACTIVE=0
      ;;
    gui)
      detect_gui_tool
      [ -n "$GUI_TOOL" ] || die "--gui requires zenity or kdialog on PATH"
      has_display || die "--gui requires a graphical session (DISPLAY or WAYLAND_DISPLAY)"
      GUI_ACTIVE=1
      ;;
    auto)
      detect_gui_tool
      if [ -n "$GUI_TOOL" ] && has_display; then
        GUI_ACTIVE=1
      else
        GUI_ACTIVE=0
      fi
      ;;
    *)
      die "unknown install mode '$MODE'"
      ;;
  esac
}

fetch_to_file() {
  local url="$1" destination="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 --connect-timeout 20 -o "$destination" "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -q --timeout=20 --tries=3 -O "$destination" "$url"
  else
    die "curl or wget is required to download Axle"
  fi
}

fetch_stdout() {
  local url="$1"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 --connect-timeout 20 "$url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO- --timeout=20 --tries=3 "$url"
  else
    die "curl or wget is required to download Axle"
  fi
}

sha256_file() {
  local file="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$file" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$file" | awk '{print $1}'
  elif command -v openssl >/dev/null 2>&1; then
    openssl dgst -sha256 "$file" | awk '{print $NF}'
  else
    die "sha256sum, shasum, or openssl is required to verify downloads"
  fi
}

verify_sha256() {
  local file="$1" expected="$2" actual
  actual="$(sha256_file "$file" | tr 'A-F' 'a-f')" || die "could not compute SHA-256 for $file"
  expected="$(printf '%s' "$expected" | tr 'A-F' 'a-f')"
  if [ "$actual" != "$expected" ]; then
    die "SHA-256 mismatch for $(basename "$file"): expected $expected, got $actual"
  fi
  say "Verified SHA-256 checksum"
}

checksum_from_file() {
  local file="$1" asset="$2"
  awk -v asset="$asset" '
    $2 == asset || $2 == ("*" asset) { print $1; exit }
  ' "$file"
}

resolve_release() {
  local manifest=""
  if [ -n "$ARCHIVE" ]; then
    return 0
  fi
  if [ -z "$VERSION" ]; then
    say "Resolving latest Axle release..."
    manifest="$(fetch_stdout "$LATEST_URL")" || die "could not fetch release metadata from $LATEST_URL"
    VERSION="$(printf '%s\n' "$manifest" | sed -n 's/^version=//p' | head -n 1)"
    if [ -z "$VERSION" ]; then
      die "release metadata did not include a version"
    fi
    VERSION="$(normalize_version "$VERSION")" || exit 1
  fi

  ASSET="$(printf '%s\n' "$manifest" | sed -n "s/^${TARGET}=//p" | head -n 1)"
  if [ -z "$ASSET" ]; then
    ASSET="axle-${VERSION}-${TARGET}.tar.gz"
  fi
  case "$ASSET" in
    */*|.*|"")
      die "release metadata contained an invalid archive name"
      ;;
  esac
  DOWNLOAD_URL="${RELEASE_BASE_URL}/v${VERSION}/${ASSET}"
  CHECKSUMS_URL="${RELEASE_BASE_URL}/v${VERSION}/SHA256SUMS"
}

shell_double_quote() {
  printf '"%s"' "$(printf '%s' "$1" | sed 's/[\\"$`]/\\&/g')"
}

configure_path() {
  local prefix="$1" shell_name rc_file quoted
  shell_name="$(basename "${SHELL:-}")"
  case "$shell_name" in
    fish) rc_file="$HOME/.config/fish/config.fish" ;;
    zsh) rc_file="$HOME/.zshrc" ;;
    bash) rc_file="$HOME/.bashrc" ;;
    *) rc_file="$HOME/.profile" ;;
  esac

  if grep -Fq ">>> Axle PATH >>>" "$rc_file" 2>/dev/null; then
    say "PATH configuration already present in ${rc_file}"
    printf 'PATH: already configured in %s\n' "$rc_file" >>"$SUMMARY_FILE"
    return 0
  fi

  mkdir -p "$(dirname "$rc_file")" || die "could not create config folder for ${rc_file}"
  quoted="$(shell_double_quote "$prefix")"
  {
    printf '\n# >>> Axle PATH >>>\n'
    if [ "$shell_name" = "fish" ]; then
      printf 'fish_add_path %s\n' "$quoted"
    else
      printf 'export PATH=%s:"$PATH"\n' "$quoted"
    fi
    printf '# <<< Axle PATH <<<\n'
  } >>"$rc_file" || die "could not update ${rc_file}"

  say "Added ${prefix} to PATH in ${rc_file}"
  printf 'PATH: updated in %s\n' "$rc_file" >>"$SUMMARY_FILE"
}

toolchain_summary() {
  local c_compiler="${AXLE_CC:-${CC:-cc}}" tools=""
  if command -v qbe >/dev/null 2>&1; then
    tools="qbe: found"
  else
    tools="qbe: not found (required for 'axle build')"
  fi
  if command -v "$c_compiler" >/dev/null 2>&1; then
    tools="${tools}; C compiler (${c_compiler}): found"
  else
    tools="${tools}; C compiler (${c_compiler}): not found (required for 'axle build')"
  fi
  printf '%s\n' "$tools"
}

perform_install() {
  local workdir archive_path expected extract_dir binary installed_version
  local staged summary

  resolve_release

  if [ -n "$ARCHIVE" ]; then
    if [ -n "$VERSION" ]; then
      say "Installing Axle ${VERSION} from local archive"
    else
      say "Installing Axle from local archive"
    fi
  else
    say "Installing Axle ${VERSION} for ${TARGET}"
  fi

  workdir="${TMP_DIR}/work"
  mkdir -p "$workdir" || die "could not create temporary work directory"

  if [ -n "$ARCHIVE" ]; then
    [ -f "$ARCHIVE" ] || die "archive not found: $ARCHIVE"
    archive_path="$ARCHIVE"
    if [ -n "$SHA256_EXPECTED" ]; then
      say "Verifying archive checksum..."
      verify_sha256 "$archive_path" "$SHA256_EXPECTED"
    else
      say "Using local archive ${archive_path} (no checksum provided)"
    fi
  else
    archive_path="${workdir}/${ASSET}"
    say "Downloading ${ASSET}..."
    fetch_to_file "$DOWNLOAD_URL" "$archive_path" || die "failed to download ${DOWNLOAD_URL}"
    say "Downloading checksums..."
    fetch_to_file "$CHECKSUMS_URL" "${workdir}/SHA256SUMS" || die "failed to download ${CHECKSUMS_URL}"
    expected="$(checksum_from_file "${workdir}/SHA256SUMS" "$ASSET")"
    if [ -z "$expected" ]; then
      die "SHA256SUMS does not contain an entry for ${ASSET}"
    fi
    verify_sha256 "$archive_path" "$expected"
  fi

  say "Extracting archive..."
  extract_dir="${workdir}/extract"
  mkdir -p "$extract_dir" || die "could not create extraction directory"
  tar -xzf "$archive_path" -C "$extract_dir" || die "could not extract $(basename "$archive_path")"
  binary="$(find "$extract_dir" -type f -name axle -print -quit)"
  if [ -z "$binary" ]; then
    die "release archive does not contain an axle executable"
  fi
  chmod +x "$binary" || die "could not mark extracted axle executable as runnable"

  say "Checking compiler executable..."
  installed_version="$("$binary" --version 2>/dev/null)" || die "downloaded axle executable failed to run"
  case "$installed_version" in
    *"Axle compiler"*) ;;
    *) die "unexpected version output from downloaded axle: ${installed_version}" ;;
  esac

  say "Installing to ${PREFIX}..."
  mkdir -p "$PREFIX" || die "could not create install folder ${PREFIX}"
  staged="${PREFIX}/.axle-stage.$$"
  cp "$binary" "$staged" || die "could not stage axle in ${PREFIX}"
  chmod 755 "$staged" || {
    rm -f "$staged"
    die "could not make staged axle executable"
  }
  mv -f "$staged" "${PREFIX}/axle" || {
    rm -f "$staged"
    die "could not install axle to ${PREFIX}"
  }

  installed_version="$("${PREFIX}/axle" --version)" || die "installed axle failed to run"
  say "Installed ${PREFIX}/axle (${installed_version})"
  {
    printf 'Executable: %s\n' "${PREFIX}/axle"
    printf 'Version: %s\n' "$installed_version"
  } >>"$SUMMARY_FILE"

  if [ "$MODIFY_PATH" = 1 ]; then
    configure_path "$PREFIX"
  else
    say "Skipped shell PATH update; add ${PREFIX} to PATH manually."
    printf 'PATH: not modified (--no-path)\n' >>"$SUMMARY_FILE"
    printf 'Add manually: export PATH="%s:$PATH"\n' "$PREFIX" >>"$SUMMARY_FILE"
  fi

  summary="$(toolchain_summary)"
  say "Toolchain: ${summary}"
  printf 'Toolchain: %s\n' "$summary" >>"$SUMMARY_FILE"
  say "Axle installation complete."
}

gui_message() {
  local kind="$1" title="$2" text="$3"
  case "$GUI_TOOL" in
    zenity)
      case "$kind" in
        error) zenity --title="$title" --width=460 --error --text="$text" 2>/dev/null || true ;;
        warning) zenity --title="$title" --width=460 --warning --text="$text" 2>/dev/null || true ;;
        *) zenity --title="$title" --width=460 --info --text="$text" 2>/dev/null || true ;;
      esac
      ;;
    kdialog)
      case "$kind" in
        error) kdialog --title "$title" --error "$text" 2>/dev/null || true ;;
        warning) kdialog --title "$title" --sorry "$text" 2>/dev/null || true ;;
        *) kdialog --title "$title" --msgbox "$text" 2>/dev/null || true ;;
      esac
      ;;
  esac
}

gui_confirm_install() {
  local text
  text="Install Axle ${VERSION:-latest} for ${TARGET}?

Install folder: ${PREFIX}

The installer downloads the official release, verifies its SHA-256 checksum, installs the axle executable, and updates your shell PATH. QBE and a C compiler are checked but not installed."
  case "$GUI_TOOL" in
    zenity)
      zenity --title="Axle Installer" --width=460 --question \
        --ok-label="Install" --cancel-label="Cancel" --text="$text"
      ;;
    kdialog)
      kdialog --title "Axle Installer" --yesno "$text" \
        --yes-label "Install" --no-label "Cancel"
      ;;
  esac
}

gui_prompt_prefix() {
  local default_prefix="$1"
  case "$GUI_TOOL" in
    zenity)
      zenity --title="Axle Installer" --width=460 --entry \
        --text="Install folder:" --entry-text="$default_prefix" 2>/dev/null
      ;;
    kdialog)
      kdialog --title "Axle Installer" --inputbox "Install folder:" \
        "$default_prefix" 2>/dev/null
      ;;
  esac
}

run_gui_progress() {
  local statuses

  if [ "$GUI_TOOL" = "zenity" ]; then
    set +e
    GUI_PROGRESS=1
    perform_install 2>/dev/null | zenity --title="Installing Axle" --width=460 \
      --progress --pulsate --auto-close --no-cancel \
      --text="Starting installation..."
    statuses=("${PIPESTATUS[@]}")
    GUI_PROGRESS=0
    set -e
    return "${statuses[0]}"
  fi

  kdialog --title "Axle Installer" --passivepopup "Installing Axle..." 3 >/dev/null 2>&1 &
  set +e
  perform_install >/dev/null 2>&1
  local status=$?
  set -e
  return "$status"
}

show_gui_failure() {
  local detail
  detail="$(tail -n 12 "$LOG_FILE" 2>/dev/null || true)"
  if [ -z "$detail" ]; then
    detail="The installer failed. Run with --cli for full terminal output."
  fi
  gui_message error "Axle installation failed" "Axle could not be installed.

${detail}"
}

show_gui_success() {
  local summary
  summary="$(cat "$SUMMARY_FILE" 2>/dev/null || true)"
  gui_message info "Axle installed" "Axle installation complete.

${summary}

Open a new terminal to use axle. Verify the toolchain with:
  command -v axle
  command -v qbe
  command -v cc"
}

while [ $# -gt 0 ]; do
  case "$1" in
    --gui)
      MODE="gui"
      ;;
    --cli)
      MODE="cli"
      ;;
    --yes|-y)
      ASSUME_YES=1
      ;;
    --version)
      [ $# -ge 2 ] || die "--version requires a value"
      VERSION="$2"
      shift
      ;;
    --version=*)
      VERSION="${1#*=}"
      ;;
    --prefix)
      [ $# -ge 2 ] || die "--prefix requires a value"
      PREFIX="$2"
      shift
      ;;
    --prefix=*)
      PREFIX="${1#*=}"
      ;;
    --archive)
      [ $# -ge 2 ] || die "--archive requires a value"
      ARCHIVE="$2"
      shift
      ;;
    --archive=*)
      ARCHIVE="${1#*=}"
      ;;
    --sha256)
      [ $# -ge 2 ] || die "--sha256 requires a value"
      SHA256_EXPECTED="$2"
      shift
      ;;
    --sha256=*)
      SHA256_EXPECTED="${1#*=}"
      ;;
    --no-path)
      MODIFY_PATH=0
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die "unknown option: $1 (run with --help for usage)"
      ;;
  esac
  shift
done

if [ -z "${HOME:-}" ]; then
  die "HOME must be set"
fi

if [ -n "$VERSION" ]; then
  VERSION="$(normalize_version "$VERSION")" || exit 1
fi
PREFIX="$(normalize_prefix "$PREFIX")" || exit 1
resolve_mode

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/axle-installer.XXXXXX")" || die "could not create temporary directory"
LOG_FILE="${TMP_DIR}/install.log"
SUMMARY_FILE="${TMP_DIR}/summary.txt"
: >"$LOG_FILE"
: >"$SUMMARY_FILE"

if ! TARGET="$(detect_target)"; then
  host_os="$(uname -s 2>/dev/null || printf unknown)"
  host_arch="$(uname -m 2>/dev/null || printf unknown)"
  unsupported_message="no prebuilt installer for ${host_os} ${host_arch}. Axle releases currently support Linux x86_64 (GNU/Linux). Build from source: https://github.com/${REPO}#quick-start"
  if [ "$GUI_ACTIVE" = 1 ]; then
    gui_message error "Axle Installer" "$unsupported_message"
  fi
  die "$unsupported_message"
fi

if [ "$GUI_ACTIVE" = 1 ]; then
  if [ "$ASSUME_YES" != 1 ]; then
    if ! gui_confirm_install; then
      exit 0
    fi
    if ! entered_prefix="$(gui_prompt_prefix "$PREFIX")"; then
      exit 0
    fi
    PREFIX="$(normalize_prefix "$entered_prefix")" || exit 1
  fi

  if run_gui_progress; then
    show_gui_success
    exit 0
  else
    show_gui_failure
    exit 1
  fi
fi

if [ "$ASSUME_YES" != 1 ] && [ -t 0 ]; then
  printf 'Install Axle %s for %s to %s? [Y/n] ' "${VERSION:-latest}" "$TARGET" "$PREFIX"
  if ! IFS= read -r answer; then
    answer=""
  fi
  case "$answer" in
    ""|y|Y|yes|YES) ;;
    *)
      printf 'Installation cancelled.\n'
      exit 0
      ;;
  esac
fi

perform_install
