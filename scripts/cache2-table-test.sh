#!/usr/bin/env bash
# Runs the tests of crates/victory-gpu/src/cache2/table.rs on any machine: that
# file is plain Rust with nothing of Windows, so it is compiled alone here.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/src"
cat > "$work/Cargo.toml" <<TOML
[package]
name = "cache2-table-test"
version = "0.0.0"
edition = "2024"
[lib]
path = "src/lib.rs"
TOML
printf '#[path = "%s"]\n#[allow(dead_code)]\nmod table;\n#[path = "%s"]\n#[allow(dead_code)]\nmod lazy;\n' "$here/crates/victory-gpu/src/cache2/table.rs" "$here/crates/victory-gpu/src/cache2/lazy.rs" > "$work/src/lib.rs"
cd "$work" && cargo test --quiet -- --test-threads=4 "$@"
