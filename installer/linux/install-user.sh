#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Rootless user-level installer/uninstaller for RookieView on Linux (XDG directories).

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

BIN_DIR="${XDG_BIN_HOME:-${HOME}/.local/bin}"
CONFIG_HOME="${XDG_CONFIG_HOME:-${HOME}/.config}"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
CACHE_HOME="${XDG_CACHE_HOME:-${HOME}/.cache}"
STATE_HOME="${XDG_STATE_HOME:-${HOME}/.local/state}"
APPS_DIR="${DATA_HOME}/applications"
METAINFO_DIR="${DATA_HOME}/metainfo"
LICENSES_DIR="${DATA_HOME}/licenses/rookieview"
ICONS_DIR="${DATA_HOME}/icons/hicolor"
ICON_SIZES=(16 24 32 48 64 128 256 512)

ACTION="install"
BIN_PATH=""
DRY_RUN=0

usage() {
  cat <<'EOF'
Usage: install-user.sh [--install | --uninstall] [--bin <path>] [--dry-run]

Options:
  --install     Install rookieview binary, desktop entry, AppStream metainfo, hicolor icons, notices, and install guide (default).
  --uninstall   Remove user-installed RookieView program and desktop files (preserves user data by default).
  --bin <path>  Path to the rookieview binary to install.
  --dry-run     Print planned actions without modifying files.
  -h, --help    Show this help message.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --install)
      ACTION="install"
      shift
      ;;
    --uninstall)
      ACTION="uninstall"
      shift
      ;;
    --bin)
      if [[ $# -lt 2 ]]; then
        echo "Error: --bin requires a path argument." >&2
        exit 1
      fi
      BIN_PATH="$2"
      shift 2
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Error: Unknown option '$1'" >&2
      usage >&2
      exit 1
      ;;
  esac
done

run_cmd() {
  if [[ ${DRY_RUN} -eq 1 ]]; then
    printf '[dry-run]'
    printf ' %q' "$@"
    printf '\n'
  else
    "$@"
  fi
}

refresh_desktop_db() {
  if command -v update-desktop-database >/dev/null 2>&1; then
    run_cmd update-desktop-database "${APPS_DIR}" || true
  fi
}

cleanup_desktop_db_after_uninstall() {
  local entry
  for entry in "${APPS_DIR}"/*.desktop; do
    # In --dry-run mode rookieview.desktop is still present, so exclude the entry being
    # uninstalled when deciding whether other applications share this directory.
    if [[ "${entry}" == "${APPS_DIR}/rookieview.desktop" ]]; then
      continue
    fi
    if [[ -e "${entry}" || -L "${entry}" ]]; then
      refresh_desktop_db
      return
    fi
  done
  # No desktop entries remain: update-desktop-database would only recreate an empty
  # `[MIME Cache]` stub. Drop the stale shared cache and the now-unused directory instead.
  if [[ -f "${APPS_DIR}/mimeinfo.cache" ]]; then
    run_cmd rm -f "${APPS_DIR}/mimeinfo.cache"
  fi
  if [[ -d "${APPS_DIR}" ]]; then
    run_cmd rmdir "${APPS_DIR}" 2>/dev/null || true
  fi
}

if [[ "${ACTION}" == "uninstall" ]]; then
  run_cmd rm -f \
    "${BIN_DIR}/rookieview" \
    "${APPS_DIR}/rookieview.desktop" \
    "${METAINFO_DIR}/io.rookieview.RookieView.metainfo.xml"
  for icon_size in "${ICON_SIZES[@]}"; do
    run_cmd rm -f "${ICONS_DIR}/${icon_size}x${icon_size}/apps/io.rookieview.RookieView.png"
  done
  if [[ -d "${LICENSES_DIR}" ]]; then
    run_cmd rm -rf "${LICENSES_DIR}"
  fi
  cleanup_desktop_db_after_uninstall
  echo "RookieView uninstalled from ${BIN_DIR} and ${DATA_HOME}."
  echo "Only the binary, desktop entry, AppStream metainfo, hicolor icons, and installed docs/licenses were removed."
  echo "User data directories are preserved by default:"
  echo "  - Config: ${CONFIG_HOME}/rookieview"
  echo "  - Data:   ${DATA_HOME}/rookieview"
  echo "  - Cache:  ${CACHE_HOME}/rookieview"
  echo "  - Logs:   ${STATE_HOME}/rookieview"
  exit 0
fi

if [[ -z "${BIN_PATH}" ]]; then
  for candidate in \
    "${SCRIPT_DIR}/rookieview" \
    "${REPO_ROOT}/target/release/rookieview" \
    "${REPO_ROOT}/target/release/rv-app"; do
    if [[ -f "${candidate}" ]]; then
      BIN_PATH="${candidate}"
      break
    fi
  done
fi

if [[ -z "${BIN_PATH}" || ! -f "${BIN_PATH}" ]]; then
  echo "Error: rookieview binary not found. Pass --bin <path> after building release." >&2
  exit 1
fi

run_cmd install -d "${BIN_DIR}" "${APPS_DIR}" "${METAINFO_DIR}" "${LICENSES_DIR}"
run_cmd install -m 0755 "${BIN_PATH}" "${BIN_DIR}/rookieview"
run_cmd install -m 0644 "${SCRIPT_DIR}/rookieview.desktop" "${APPS_DIR}/rookieview.desktop"
run_cmd install -m 0644 "${SCRIPT_DIR}/io.rookieview.RookieView.metainfo.xml" "${METAINFO_DIR}/io.rookieview.RookieView.metainfo.xml"

for icon_size in "${ICON_SIZES[@]}"; do
  icon_src="${REPO_ROOT}/assets/icons/hicolor/${icon_size}x${icon_size}/apps/io.rookieview.RookieView.png"
  icon_dst_dir="${ICONS_DIR}/${icon_size}x${icon_size}/apps"
  run_cmd install -d "${icon_dst_dir}"
  run_cmd install -m 0644 "${icon_src}" "${icon_dst_dir}/io.rookieview.RookieView.png"
done

for doc in LICENSE NOTICE THIRD_PARTY_NOTICES.md THIRD_PARTY_LICENSES.txt ATTRIBUTION.md; do
  if [[ -f "${SCRIPT_DIR}/${doc}" ]]; then
    run_cmd install -m 0644 "${SCRIPT_DIR}/${doc}" "${LICENSES_DIR}/${doc}"
  elif [[ -f "${REPO_ROOT}/${doc}" ]]; then
    run_cmd install -m 0644 "${REPO_ROOT}/${doc}" "${LICENSES_DIR}/${doc}"
  fi
done

if [[ -f "${SCRIPT_DIR}/installation-and-data.md" ]]; then
  run_cmd install -m 0644 "${SCRIPT_DIR}/installation-and-data.md" "${LICENSES_DIR}/installation-and-data.md"
elif [[ -f "${REPO_ROOT}/docs/guides/installation-and-data.md" ]]; then
  run_cmd install -m 0644 "${REPO_ROOT}/docs/guides/installation-and-data.md" "${LICENSES_DIR}/installation-and-data.md"
fi

refresh_desktop_db
echo "RookieView installed to ${BIN_DIR}/rookieview."
