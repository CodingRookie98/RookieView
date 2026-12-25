#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

LIBRAW_VERSION="0.22.3"
LIBRAW_URL="https://github.com/LibRaw/LibRaw/archive/refs/tags/${LIBRAW_VERSION}.tar.gz"
LIBRAW_SHA256="7edf96c5b70cff88980a02ab0fc8af125cb6a4a377985573c654439d9d02355c"

CMAKE_COMMIT="eb98e4325aef2ce85d2eb031c2ff18640ca616d3"
CMAKE_URL="https://github.com/LibRaw/LibRaw-cmake/archive/${CMAKE_COMMIT}.tar.gz"
CMAKE_SHA256="3cd218bf6d1254de86e27269541277fbfc5bae57a9002ce0b46fbe2a97088b43"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"

OUT_DIR="${REPO_ROOT}/target/native-libraw"
WORK_DIR="${REPO_ROOT}/target/native-libraw-build"
SOURCE_TARBALL=""
CMAKE_TARBALL=""

usage() {
    cat <<EOF
Usage: $0 [--out-dir DIR] [--work-dir DIR] [--source-tarball PATH] [--cmake-tarball PATH]
Builds LibRaw ${LIBRAW_VERSION} (libraw_r.so) from verified upstream source with zero optional third-party library dependencies.
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --out-dir)
            OUT_DIR="$2"
            shift 2
            ;;
        --work-dir)
            WORK_DIR="$2"
            shift 2
            ;;
        --source-tarball)
            SOURCE_TARBALL="$2"
            shift 2
            ;;
        --cmake-tarball)
            CMAKE_TARBALL="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

case "${OUT_DIR}" in
    /*) ;;
    *) OUT_DIR="${REPO_ROOT}/${OUT_DIR}" ;;
esac
case "${WORK_DIR}" in
    /*) ;;
    *) WORK_DIR="${REPO_ROOT}/${WORK_DIR}" ;;
esac

for cmd in cmake tar sha256sum ldd; do
    if ! command -v "${cmd}" >/dev/null 2>&1; then
        echo "Required tool not found on PATH: ${cmd}" >&2
        exit 1
    fi
done

verify_sha256() {
    local file_path="$1"
    local expected="$2"
    local label="$3"
    local actual
    actual="$(sha256sum "${file_path}" | awk '{print tolower($1)}')"
    if [[ "${actual}" != "${expected}" ]]; then
        echo "SHA-256 mismatch for ${label} (${file_path}): expected ${expected}, got ${actual}" >&2
        exit 1
    fi
    echo "==> Verified SHA-256 for ${label}: ${actual}" >&2
}

download_file() {
    local url="$1"
    local dest="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "${dest}" "${url}"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "${dest}" "${url}"
    else
        echo "Neither curl nor wget is available to download ${url}" >&2
        exit 1
    fi
}

resolve_tarball() {
    local explicit_path="$1"
    local cache_path="$2"
    local url="$3"
    local expected_sha="$4"
    local label="$5"

    if [[ -n "${explicit_path}" ]]; then
        if [[ ! -f "${explicit_path}" ]]; then
            echo "Provided tarball for ${label} not found: ${explicit_path}" >&2
            exit 1
        fi
        verify_sha256 "${explicit_path}" "${expected_sha}" "${label}"
        printf '%s\n' "${explicit_path}"
        return 0
    fi

    if [[ -f "${cache_path}" ]]; then
        local actual
        actual="$(sha256sum "${cache_path}" | awk '{print tolower($1)}')"
        if [[ "${actual}" == "${expected_sha}" ]]; then
            echo "==> Reusing cached ${label}: ${cache_path}" >&2
            printf '%s\n' "${cache_path}"
            return 0
        fi
        echo "Cached ${label} failed SHA-256 check; re-downloading." >&2
        rm -f "${cache_path}"
    fi

    mkdir -p "$(dirname "${cache_path}")"
    echo "==> Downloading ${label} from ${url}" >&2
    download_file "${url}" "${cache_path}"
    verify_sha256 "${cache_path}" "${expected_sha}" "${label}"
    printf '%s\n' "${cache_path}"
}

assert_clean_dependencies() {
    local so_path="$1"
    echo "==> Checking shared library dependencies with ldd: ${so_path}"
    local ldd_out
    ldd_out="$(ldd "${so_path}")"
    echo "${ldd_out}"

    if echo "${ldd_out}" | grep -q "not found"; then
        echo "Unresolved dependency in ${so_path}" >&2
        exit 1
    fi

    if echo "${ldd_out}" | grep -Eiq '(lcms|libz\.|zlib|jasper|jpeg|gomp|libomp|rawspeed|xml2|dng)'; then
        echo "Forbidden third-party dependency detected in ${so_path}" >&2
        exit 1
    fi

    local bad_lines=""
    while IFS= read -r line; do
        local trimmed
        trimmed="$(echo "${line}" | sed 's/^[[:space:]]*//')"
        [[ -z "${trimmed}" ]] && continue
        if [[ "${trimmed}" == "statically linked" ]]; then
            continue
        fi
        local lib_name="${trimmed%% *}"
        if [[ "${lib_name}" == *"/"* ]]; then
            lib_name="$(basename "${lib_name}")"
        fi
        case "${lib_name}" in
            linux-vdso.so*|ld-linux-*.so*|libc.so*|libm.so*|libstdc++.so*|libgcc_s.so*|libpthread.so*|libdl.so*)
                ;;
            *)
                bad_lines="${bad_lines}${line}\n"
                ;;
        esac
    done <<< "${ldd_out}"

    if [[ -n "${bad_lines}" ]]; then
        echo -e "Unexpected dependency detected in ${so_path}:\n${bad_lines}" >&2
        exit 1
    fi

    echo "==> Dependency gate passed (system runtime libraries only)."
}

DOWNLOAD_CACHE="${WORK_DIR}/downloads"
SRC_TAR="$(resolve_tarball "${SOURCE_TARBALL}" "${DOWNLOAD_CACHE}/LibRaw-${LIBRAW_VERSION}.tar.gz" "${LIBRAW_URL}" "${LIBRAW_SHA256}" "LibRaw-${LIBRAW_VERSION}.tar.gz")"
CMAKE_TAR="$(resolve_tarball "${CMAKE_TARBALL}" "${DOWNLOAD_CACHE}/LibRaw-cmake-${CMAKE_COMMIT}.tar.gz" "${CMAKE_URL}" "${CMAKE_SHA256}" "LibRaw-cmake-${CMAKE_COMMIT}.tar.gz")"

EXTRACT_ROOT="${WORK_DIR}/src"
BUILD_ROOT="${WORK_DIR}/build"
rm -rf "${EXTRACT_ROOT}" "${BUILD_ROOT}"
mkdir -p "${EXTRACT_ROOT}" "${BUILD_ROOT}" "${OUT_DIR}"

echo "==> Extracting LibRaw ${LIBRAW_VERSION} and LibRaw-cmake"
tar -xzf "${SRC_TAR}" -C "${EXTRACT_ROOT}"
tar -xzf "${CMAKE_TAR}" -C "${EXTRACT_ROOT}"

LIBRAW_SRC="${EXTRACT_ROOT}/LibRaw-${LIBRAW_VERSION}"
CMAKE_SRC="${EXTRACT_ROOT}/LibRaw-cmake-${CMAKE_COMMIT}"

for forbidden_path in demosaic-pack-GPL2 demosaic-pack-GPL3 RawSpeed/Common.cpp; do
    if [[ -e "${LIBRAW_SRC}/${forbidden_path}" ]]; then
        echo "Forbidden optional/GPL pack present in LibRaw source tree: ${forbidden_path}" >&2
        exit 1
    fi
done

cp -f "${CMAKE_SRC}/CMakeLists.txt" "${LIBRAW_SRC}/CMakeLists.txt"
cp -rf "${CMAKE_SRC}/cmake" "${LIBRAW_SRC}/"

echo "==> Configuring LibRaw ${LIBRAW_VERSION} with CMake"
cmake -S "${LIBRAW_SRC}" -B "${BUILD_ROOT}" \
    --no-warn-unused-cli \
    -DCMAKE_BUILD_TYPE=Release \
    -DBUILD_SHARED_LIBS=ON \
    -DENABLE_EXAMPLES=OFF \
    -DENABLE_OPENMP=OFF \
    -DENABLE_LCMS=OFF \
    -DENABLE_JASPER=OFF \
    -DENABLE_RAWSPEED=OFF \
    -DENABLE_DNGSDK=OFF \
    -DENABLE_DCRAW_DEBUG=OFF \
    -DENABLE_X3FTOOLS=OFF \
    -DENABLE_6BY9RPI=OFF \
    -DCMAKE_DISABLE_FIND_PACKAGE_LCMS2=ON \
    -DCMAKE_DISABLE_FIND_PACKAGE_Jasper=ON \
    -DCMAKE_DISABLE_FIND_PACKAGE_ZLIB=ON \
    -DCMAKE_DISABLE_FIND_PACKAGE_JPEG=ON \
    -DLIBRAW_INSTALL=OFF

JOBS="$(nproc 2>/dev/null || echo 4)"
echo "==> Building target raw_r (-j${JOBS})"
cmake --build "${BUILD_ROOT}" --target raw_r -j"${JOBS}"

BUILT_SO="$(find "${BUILD_ROOT}" -maxdepth 3 \( -name 'libraw_r.so' -o -name 'libraw_r.so.*' \) | head -n 1)"
if [[ -z "${BUILT_SO}" || ! -e "${BUILT_SO}" ]]; then
    echo "libraw_r.so was not produced in ${BUILD_ROOT}" >&2
    exit 1
fi

DEST_SO="${OUT_DIR}/libraw_r.so"
cp -L "${BUILT_SO}" "${DEST_SO}"
chmod 755 "${DEST_SO}"
echo "==> Copied ${DEST_SO}"

assert_clean_dependencies "${DEST_SO}"
echo "==> LibRaw ${LIBRAW_VERSION} build complete: ${DEST_SO}"
