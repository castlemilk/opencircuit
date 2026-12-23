#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MODE="${1:-full}" # full | headless | web | demo
ENGINE_ADDR="${OPENCIRCUIT_ENGINE_ADDR:-127.0.0.1:50051}"
SERVER_ADDR="${OPENCIRCUIT_ADDR:-127.0.0.1:8080}"
WEB_PORT="${OPENCIRCUIT_WEB_PORT:-5178}"
PROFILE="${OPENCIRCUIT_PROFILE:-debug}" # debug | release

ENGINE_BIN="$ROOT_DIR/crates/target/$PROFILE/opencircuit-engine"
DESKTOP_BIN="$ROOT_DIR/crates/target/$PROFILE/opencircuit-desktop"
SERVER_BIN="$ROOT_DIR/server/bin/opencircuit-server"

ENGINE_PID=""
SERVER_PID=""
WEB_PID=""

CYAN='\033[0;36m'
GREEN='\033[0;32m'
AMBER='\033[0;33m'
DIM='\033[2m'
BOLD='\033[1m'
RESET='\033[0m'

cleanup() {
  local exit_code=$?
  echo ""
  echo -e "${DIM}[opencircuit] Shutting down local services...${RESET}"
  if [[ -n "$WEB_PID" ]] && kill -0 "$WEB_PID" 2>/dev/null; then
    kill "$WEB_PID" 2>/dev/null || true
    wait "$WEB_PID" 2>/dev/null || true
  fi
  if [[ -n "$SERVER_PID" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
    kill "$SERVER_PID" 2>/dev/null || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  if [[ -n "$ENGINE_PID" ]] && kill -0 "$ENGINE_PID" 2>/dev/null; then
    kill "$ENGINE_PID" 2>/dev/null || true
    wait "$ENGINE_PID" 2>/dev/null || true
  fi
  exit "$exit_code"
}
trap cleanup EXIT INT TERM

wait_for_http() {
  local url="$1"
  local label="$2"
  local attempts=40
  for ((i = 1; i <= attempts; i++)); do
    if curl -fsS "$url" >/dev/null 2>&1; then
      echo -e "${GREEN}✓${RESET} $label ready (${url})"
      return 0
    fi
    sleep 0.25
  done
  echo "Timed out waiting for $label at $url" >&2
  return 1
}

wait_for_tcp() {
  local host_port="$1"
  local label="$2"
  local host="${host_port%:*}"
  local port="${host_port##*:}"
  local attempts=40
  for ((i = 1; i <= attempts; i++)); do
    if nc -z "$host" "$port" >/dev/null 2>&1; then
      echo -e "${GREEN}✓${RESET} $label listening (${host_port})"
      return 0
    fi
    sleep 0.25
  done
  echo "Timed out waiting for $label at $host_port" >&2
  return 1
}

echo -e "${CYAN}${BOLD}◈ OpenCircuit Local Environment${RESET} ${DIM}(mode=${MODE}, profile=${PROFILE})${RESET}"

if [[ ! -x "$ENGINE_BIN" ]]; then
  echo -e "${AMBER}→ Building Rust workspace (${PROFILE})...${RESET}"
  if [[ "$PROFILE" == "release" ]]; then
    (cd "$ROOT_DIR/crates" && cargo build --release --workspace)
  else
    (cd "$ROOT_DIR/crates" && cargo build --workspace)
  fi
fi

if [[ ! -x "$SERVER_BIN" ]]; then
  echo -e "${AMBER}→ Building Connect-Go API gateway...${RESET}"
  (cd "$ROOT_DIR/server" && go build -o bin/opencircuit-server ./cmd/opencircuit-server)
fi

mkdir -p "$ROOT_DIR/renders"

echo -e "${DIM}→ Starting Rust Core Engine gRPC daemon on ${ENGINE_ADDR}...${RESET}"
"$ENGINE_BIN" serve --addr "$ENGINE_ADDR" >"$ROOT_DIR/.engine.log" 2>&1 &
ENGINE_PID=$!
wait_for_tcp "$ENGINE_ADDR" "Rust Core Engine (gRPC)"

echo -e "${DIM}→ Starting Connect-Go API Gateway on http://${SERVER_ADDR}...${RESET}"
"$SERVER_BIN" -addr "$SERVER_ADDR" -engine "http://${ENGINE_ADDR}" >"$ROOT_DIR/.server.log" 2>&1 &
SERVER_PID=$!
wait_for_http "http://${SERVER_ADDR}/healthz" "Connect-Go API Gateway"

echo ""
echo -e "${BOLD}Active Endpoints:${RESET}"
echo -e "  • Connect-Go Gateway : ${CYAN}http://${SERVER_ADDR}${RESET}  (Connect / gRPC / gRPC-Web)"
echo -e "  • Health Check       : ${CYAN}http://${SERVER_ADDR}/healthz${RESET}"
echo -e "  • Rust Core Engine   : ${CYAN}http://${ENGINE_ADDR}${RESET}  (tonic gRPC)"
echo -e "  • Logs               : ${DIM}.engine.log, .server.log${RESET}"
echo ""

case "$MODE" in
  headless)
    echo -e "${GREEN}Stack is live.${RESET} Press ${BOLD}Ctrl-C${RESET} to stop both services."
    wait "$SERVER_PID"
    ;;
  web)
    if [[ ! -f "$ROOT_DIR/web/src/wasm/opencircuit_wasm.js" ]]; then
      echo -e "${AMBER}→ Building Rust/WASM browser engine (opencircuit-wasm)...${RESET}"
      (cd "$ROOT_DIR" && task web:build)
    elif [[ ! -f "$ROOT_DIR/web/src/spec-wasm/opencircuit_spec_wasm.js" ]]; then
      (cd "$ROOT_DIR" && task web:bench)
    fi
    echo -e "${DIM}→ Starting OpenCircuit Browser Studio on http://127.0.0.1:${WEB_PORT}...${RESET}"
    OPENCIRCUIT_WEB_PORT="$WEB_PORT" node "$ROOT_DIR/web/serve.mjs" >"$ROOT_DIR/.web.log" 2>&1 &
    WEB_PID=$!
    wait_for_http "http://127.0.0.1:${WEB_PORT}/_opencircuit_web_ready" "OpenCircuit Browser Studio (Rust/WASM + WebGPU/WebGL2)"
    echo ""
    echo -e "  • Browser Studio     : ${CYAN}${BOLD}http://127.0.0.1:${WEB_PORT}${RESET}"
    echo -e "${GREEN}Full web stack is live.${RESET} Press ${BOLD}Ctrl-C${RESET} to stop all services."
    wait "$WEB_PID"
    ;;
  full)
    echo -e "${GREEN}→ Launching OpenCircuit Native Rust Desktop Studio...${RESET}"
    echo -e "${DIM}  (Close the desktop window or press Ctrl-C to stop the entire local stack)${RESET}"
    "$DESKTOP_BIN"
    ;;
  demo)
    echo -e "${AMBER}${BOLD}→ Running live cross-language SDK demos (Go, TypeScript, Python + YAML)...${RESET}"
    (cd "$ROOT_DIR/sdks/go" && RENDER_OUT="$ROOT_DIR/renders/e2e_go.png" go run ../../examples/go_e2e/main.go)
    (cd "$ROOT_DIR" && RENDER_OUT="$ROOT_DIR/renders/e2e_ts.png" node examples/ts_e2e.mjs)
    (cd "$ROOT_DIR" && RENDER_OUT="$ROOT_DIR/renders/e2e_python_yaml.png" sdks/python/.venv/bin/python examples/python_e2e.py)
    echo ""
    echo -e "${AMBER}${BOLD}→ Rendering 4 stylized 3D showcase modes...${RESET}"
    "$ENGINE_BIN" render mosfet_led_driver --mode studio --sim-time-s 0.08 --out "$ROOT_DIR/renders/mosfet_studio.png"
    "$ENGINE_BIN" render thermal_stress_array --mode thermal --sim-time-s 0.2 --out "$ROOT_DIR/renders/thermal_vision.png"
    "$ENGINE_BIN" render rlc_opamp_filter --mode xray --sim-time-s 0.05 --out "$ROOT_DIR/renders/rlc_xray.png"
    "$ENGINE_BIN" render cmos_logic_clock --mode blueprint --sim-time-s 0.08 --out "$ROOT_DIR/renders/cmos_blueprint.png"
    echo ""
    echo -e "${GREEN}${BOLD}✓ Demo complete!${RESET} Inspect generated PNGs in ${CYAN}renders/${RESET} or run ${BOLD}task render:open${RESET}."
    ;;
  *)
    echo "Unknown mode: $MODE (expected: full | headless | demo)" >&2
    exit 2
    ;;
esac
