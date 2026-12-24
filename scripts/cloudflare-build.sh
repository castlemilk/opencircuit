#!/usr/bin/env bash
# What Cloudflare runs to build the public site, from the root of a fresh copy of the repo. See docs/deploy.md.
# It fetches what a build machine doesn't have (Rust, protoc, wasm-bindgen), builds both browser engines and puts dist/site together.
set -euo pipefail
cd "$(dirname "$0")/.."

PROTOC_VERSION=29.3
WASM_BINDGEN_VERSION=0.2.130 # the same as in crates/Cargo.lock

if ! command -v cargo >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  . "$HOME/.cargo/env"
fi
rustup target add wasm32-unknown-unknown

if [ -z "${PROTOC:-}" ] || [ ! -x "$PROTOC" ]; then
  if command -v protoc >/dev/null; then
    PROTOC=$(command -v protoc)
  else
    dir=$(mktemp -d)
    curl -sSfL -o "$dir/protoc.zip" "https://github.com/protocolbuffers/protobuf/releases/download/v$PROTOC_VERSION/protoc-$PROTOC_VERSION-linux-x86_64.zip"
    unzip -qo "$dir/protoc.zip" -d "$dir"
    PROTOC=$dir/bin/protoc
  fi
fi
export PROTOC

if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $WASM_BINDGEN_VERSION" ]; then
  cargo install wasm-bindgen-cli --version "$WASM_BINDGEN_VERSION" --locked
fi

out=crates/target/wasm32-unknown-unknown
mkdir -p web/src/wasm web/src/spec-wasm
(cd crates && cargo build --release --target wasm32-unknown-unknown -p opencircuit-wasm)
(cd crates && cargo build --profile page --target wasm32-unknown-unknown -p opencircuit-spec-wasm)
wasm-bindgen --target web --remove-name-section --out-dir web/src/wasm "$out/release/opencircuit_wasm.wasm"
wasm-bindgen --target web --remove-name-section --out-dir web/src/spec-wasm "$out/page/opencircuit_spec_wasm.wasm"
node scripts/build-site.mjs
