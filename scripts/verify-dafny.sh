#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
dafny="${DAFNY:-dafny}"
if [[ "$dafny" == */* ]]; then
    dafny="$(cd "$(dirname "$dafny")" && pwd)/$(basename "$dafny")"
fi
solver=()
if [[ -n "${DAFNY_SOLVER:-}" ]]; then
    solver=(--solver-path "$DAFNY_SOLVER")
fi
"$dafny" verify "${solver[@]}" proof/CertificateVerifier.dfy
