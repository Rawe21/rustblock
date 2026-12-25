#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="$ROOT/target/release/rustblock"
OUT="$ROOT/examples/out"
mkdir -p "$OUT"

echo "=== Building Sovereign Spear v2 ==="
time "$BIN" build "$ROOT/examples/sovereign_spear_v2.toml" --out-dir "$OUT/sovereign_spear_v2"

echo "=== Building Eclipse Blade v2 (3-Stage Morphing Twin-Fang) ==="
time "$BIN" build "$ROOT/examples/eclipse_blade_v2.toml" --out-dir "$OUT/eclipse_blade_v2"

echo "=== Building Infernal Monarch Greatsword ==="
time "$BIN" build "$ROOT/examples/infernal_monarch_greatsword.toml" --out-dir "$OUT/infernal_monarch_greatsword"

echo "=== Validating all 3 exported .bbmodel files ==="
"$BIN" validate "$OUT/sovereign_spear_v2/sovereign_spear_v2.bbmodel"
"$BIN" validate "$OUT/eclipse_blade_v2/eclipse_blade_v2.bbmodel"
"$BIN" validate "$OUT/infernal_monarch_greatsword/infernal_monarch_greatsword.bbmodel"
