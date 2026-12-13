#!/usr/bin/env bash
# Regenerate TypeScript types from Rust (ts-rs) into src/types/bindings.
set -euo pipefail
cd "$(dirname "$0")/.."
rm -rf src/types/bindings
TS_RS_EXPORT_DIR="$(pwd)/src/types/bindings" cargo test -p slate-core --lib export_bindings -q
sed -i "s/\bbigint\b/number/g" src/types/bindings/*.ts  # i64 ids/counters are < 2^53 and arrive as JSON numbers
echo "bindings written to src/types/bindings"
