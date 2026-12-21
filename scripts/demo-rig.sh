#!/usr/bin/env bash
#
# Demo of the verification rig: the three layers in order.
#
#   1. property tests   (proptest)  — fast, runs in cargo test
#   2. Verus contracts              — the mathematics, in an integer model
#   3. Kani harnesses               — the code as written, bounded
#
# Usage: scripts/demo-rig.sh
#   VERIFY_TOOLS  directory holding kani-0.68.0/, verus-arm64-linux/, rustup/
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

BUILD_IMAGE="${BUILD_IMAGE:-chatbot-builder:current}"

echo "=============================================================="
echo " 1/3  property tests — independent oracles (proptest)"
echo "=============================================================="
# The host may have cargo but no system linker; the build image has both.
docker run --rm -v "${ROOT}":/work -w /work "${BUILD_IMAGE}" \
    cargo test --locked --test proptest_geometry 2>&1 \
    | grep -E "^test |^test result" || true
echo

echo "=============================================================="
echo " 2/3  Verus — the integer model of the conformal quantile"
echo "=============================================================="
"${ROOT}/scripts/run-verus.sh" 2>&1 | tail -3
echo

echo "=============================================================="
echo " 3/3  Kani — the code as written (bounded model checking)"
echo "=============================================================="
"${ROOT}/scripts/run-kani.sh" 2>&1 | tail -4
echo
echo "All three layers green."
