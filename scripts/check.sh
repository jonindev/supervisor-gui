#!/usr/bin/env bash
# Ejecuta en local las mismas comprobaciones que .github/workflows/ci.yml.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n\033[1;34m▶ %s\033[0m\n' "$*"; }

step "Rust: formato";  cargo fmt --all --check
step "Rust: clippy";   cargo clippy --workspace --all-targets -- -D warnings
step "Rust: tests";    cargo test -p sv-core
step "Frontend: tipos"; pnpm check
step "Frontend: build"; pnpm build

printf '\n\033[1;32m✔ Todo correcto\033[0m\n'
