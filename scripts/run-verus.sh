#!/usr/bin/env bash
#
# Run the Verus contracts in verus/conformal_contracts.rs.
#
# Verus is a separate toolchain (a pinned rustc plus its own z3); the release
# used here needs glibc 2.39, so it runs in an Ubuntu 24.04 container.
#
# Usage: scripts/run-verus.sh
#   VERIFY_TOOLS  directory holding verus-arm64-linux/ and rustup/
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERIFY_TOOLS="${VERIFY_TOOLS:?set VERIFY_TOOLS to the verification tools directory}"
VERUS_TOOLCHAIN="${VERUS_TOOLCHAIN:-1.100.1-aarch64-unknown-linux-gnu}"

if [ ! -d "${VERIFY_TOOLS}/verus-arm64-linux" ]; then
    echo "error: ${VERIFY_TOOLS}/verus-arm64-linux not found (set VERIFY_TOOLS)" >&2
    exit 1
fi

docker run --rm \
    -v "${VERIFY_TOOLS}":/tools \
    -v "${ROOT}":/work \
    ubuntu:24.04 bash -c "
        set -e
        export RUSTUP_HOME=/tools/rustup RUSTUP_TOOLCHAIN=${VERUS_TOOLCHAIN}
        export PATH=/tools/bin:\$PATH
        cd /tools/verus-arm64-linux
        ./verus /work/verus/conformal_contracts.rs
    "
