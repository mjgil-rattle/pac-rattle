#!/usr/bin/env bash
#
# Run the Kani harnesses in kani/standalone.rs.
#
# Kani is not a cargo dependency: it is a separate toolchain (kani-driver,
# CBMC and a pinned nightly rustc) that the repository does not vendor. This
# script runs the exact invocation the harnesses were verified with — inside
# an Ubuntu 24.04 container because the kani-compiler needs the nightly's
# librustc_driver and a C preprocessor for CBMC's goto-cc.
#
# Usage: scripts/run-kani.sh
#   VERIFY_TOOLS  directory holding kani-0.68.0/ and rustup/ (required)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERIFY_TOOLS="${VERIFY_TOOLS:?set VERIFY_TOOLS to the verification tools directory}"
KANI="${KANI_VERSION:-kani-0.68.0}"
NIGHTLY="${KANI_NIGHTLY:-nightly-2026-08-21-aarch64-unknown-linux-gnu}"

if [ ! -d "${VERIFY_TOOLS}/${KANI}" ]; then
    echo "error: ${VERIFY_TOOLS}/${KANI} not found (set VERIFY_TOOLS)" >&2
    exit 1
fi

docker run --rm \
    -v "${VERIFY_TOOLS}":/tools \
    -v "${ROOT}":/work \
    -w /work \
    ubuntu:24.04 bash -c "
        set -e
        apt-get update -qq >/dev/null 2>&1
        apt-get install -y -qq gcc libc6-dev >/dev/null 2>&1
        export RUSTUP_HOME=/tools/rustup CARGO_HOME=/tools/cargo
        TC=/tools/rustup/toolchains/${NIGHTLY}
        export PATH=/tools/${KANI}/bin:\$TC/bin:\$PATH
        export LD_LIBRARY_PATH=\$TC/lib
        kani-driver kani/standalone.rs
    "
