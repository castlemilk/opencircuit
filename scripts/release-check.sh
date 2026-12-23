#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VER="$(tr -d '[:space:]' < VERSION)"
echo "◈ OpenCircuit Release Gate Verification (v${VER})"
echo "────────────────────────────────────────────────────────────────────────"

# 1. Verify single-source-of-truth version alignment & frozen spec SHA-256 digests
node -e '
const fs = require("fs");
const crypto = require("crypto");
const assert = require("assert");

const ver = fs.readFileSync("VERSION", "utf8").trim();
// Map SemVer pre-release tags (-alpha.N / -beta.N / -rc.N) to PEP 440 (aN / bN / rcN) for Python pyproject.toml
const pep440Ver = ver
  .replace(/-alpha\.(\d+)/, "a$1")
  .replace(/-beta\.(\d+)/, "b$1")
  .replace(/-rc\.(\d+)/, "rc$1");
const cargoToml = fs.readFileSync("crates/Cargo.toml", "utf8");
const tsPkg = JSON.parse(fs.readFileSync("sdks/typescript/package.json", "utf8"));
const pyToml = fs.readFileSync("sdks/python/pyproject.toml", "utf8");
const manifest = JSON.parse(fs.readFileSync("specs/manifest.json", "utf8"));

assert.ok(cargoToml.includes(`version = "${ver}"`), `crates/Cargo.toml version mismatch (expected ${ver})`);
assert.strictEqual(tsPkg.version, ver, `sdks/typescript/package.json version mismatch (${tsPkg.version} != ${ver})`);
assert.ok(pyToml.includes(`version = "${pep440Ver}"`), `sdks/python/pyproject.toml version mismatch (expected ${pep440Ver})`);
assert.strictEqual(manifest.release_version, ver, `specs/manifest.json release_version mismatch (${manifest.release_version} != ${ver})`);

// Validate all schemas parse as JSON and match SHA-256 checksums in specs/manifest.json
JSON.parse(fs.readFileSync("sdks/yaml/opencircuit.schema.json", "utf8"));
JSON.parse(fs.readFileSync("sdks/yaml/opencircuit-system.schema.json", "utf8"));
for (const [key, entry] of Object.entries(manifest.specs)) {
  const raw = fs.readFileSync(entry.schema);
  JSON.parse(raw.toString("utf8"));
  const digest = crypto.createHash("sha256").update(raw).digest("hex");
  assert.strictEqual(digest, entry.schema_sha256, `SHA-256 drift detected in ${key} (${entry.schema})`);
}
console.log(`[1/6] Version alignment (${ver}) & 3 frozen spec SHA-256 checksums OK`);
'

# 2. Rust workspace tests
cargo test --manifest-path crates/Cargo.toml --workspace --quiet
echo "[2/6] Rust workspace tests OK"

# 3. TypeScript SDK build & tests
(cd sdks/typescript && ./node_modules/.bin/tsc && node --test tests/sdk.test.mjs >/dev/null)
echo "[3/6] TypeScript SDK (@opencircuit/sdk@${VER}) build & tests OK"

# 4. Python SDK tests
(cd sdks/python && .venv/bin/pytest -q >/dev/null)
echo "[4/6] Python SDK (opencircuit==${VER}) tests OK"

# 5. Go SDK + Connect-Go SQLite Server (-race) & Web Studio E2E hardening checks
(cd sdks/go && go test ./... >/dev/null)
(cd server && go test -race ./... >/dev/null)
node scripts/e2e-web-check.mjs
echo "[5/6] Go SDK, Connect-Go SQLite Server (-race) & Web E2E checks OK"

# 6. 19-Brief MCP Hardware Synthesis Benchmark (rebuild release engine if missing)
if [[ ! -x crates/target/release/opencircuit-engine ]]; then
  cargo build --manifest-path crates/Cargo.toml --release --bin opencircuit-engine
fi
node benchmarks/mcp_llm_bench.mjs
./crates/target/release/opencircuit-engine system verify stacked --strict >/dev/null
./crates/target/release/opencircuit-engine system verify dual --strict >/dev/null
echo "[6/6] 19-Brief MCP synthesis benchmark & strict multi-board CLI gate OK"

echo "────────────────────────────────────────────────────────────────────────"
echo "✓ All OpenCircuit v${VER} release gates PASSED."
