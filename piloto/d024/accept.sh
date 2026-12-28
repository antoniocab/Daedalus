#!/bin/bash
# Run from the repository root with a populated Cargo registry.
set -euo pipefail

[[ "$(uname -s)-$(uname -m)" == Darwin-arm64 ]] || {
    echo 'Legion acceptance requires macOS arm64.' >&2
    exit 1
}
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export PYTHONOPTIMIZE=0
case "${1:-all}" in
    checks)
        cargo fmt --all --check
        cargo build --workspace --locked
        cargo clippy --workspace --all-targets --locked -- -D warnings
        ;;
    tests)
        cargo test --workspace --locked --no-fail-fast -- --include-ignored --test-threads=1
        ;;
    release)
        cargo build --release --locked -p legion-host -p legion-cli
        ;;
    D-014) python3 piloto/aceptacion_d014.py "$CARGO_TARGET_DIR/release/legion" ;;
    D-015) python3 piloto/aceptacion_d015.py ;;
    D-016) python3 piloto/aceptacion_d016.py ;;
    D-024) python3 piloto/d024/run.py --rounds "${LEGION_ROUNDS:-5}" --facts 20000 ;;
    all)
        for stage in checks tests release D-014 D-015 D-016 D-024; do
            echo "Legion · $stage"
            bash "$0" "$stage"
        done
        ;;
    *) echo "Unknown acceptance stage: $1" >&2; exit 2 ;;
esac
