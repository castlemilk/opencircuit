#!/usr/bin/env bash
# Package reproducible OpenCircuit release archives for macOS, Linux, or Windows.
# Usage:
#   scripts/package-release.sh <target-slug> <rust-target> <goos> <goarch> [out-dir]
# Examples:
#   scripts/package-release.sh macos-arm64   aarch64-apple-darwin       darwin  arm64 dist/releases
#   scripts/package-release.sh macos-x64     x86_64-apple-darwin        darwin  amd64 dist/releases
#   scripts/package-release.sh linux-arm64   aarch64-unknown-linux-gnu  linux   arm64 dist/releases
#   scripts/package-release.sh linux-x64     x86_64-unknown-linux-gnu   linux   amd64 dist/releases
#   scripts/package-release.sh windows-x64   x86_64-pc-windows-gnu      windows amd64 dist/releases
set -euo pipefail

if [[ $# -lt 4 ]]; then
  echo "Usage: $0 <target-slug> <rust-target> <goos> <goarch> [out-dir]" >&2
  exit 1
fi

SLUG="$1"
RUST_TARGET="$2"
GOOS_VAL="$3"
GOARCH_VAL="$4"
OUT_DIR="${5:-dist/releases}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VER="$(tr -d '[:space:]' < VERSION)"
PREFIX="opencircuit-v${VER}-${SLUG}"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

mkdir -p "$OUT_DIR"

EXE=""
if [[ "$GOOS_VAL" == "windows" ]]; then
  EXE=".exe"
fi

echo "◈ Building OpenCircuit v${VER} for ${SLUG} (${RUST_TARGET}, ${GOOS_VAL}/${GOARCH_VAL})"

# 1. Build Rust binaries (opencircuit-desktop + opencircuit-engine)
cargo build --manifest-path crates/Cargo.toml --release --target "$RUST_TARGET" \
  -p opencircuit-desktop -p opencircuit-engine

BIN_DIR="crates/target/${RUST_TARGET}/release"
DESKTOP_BIN="${BIN_DIR}/opencircuit-desktop${EXE}"
ENGINE_BIN="${BIN_DIR}/opencircuit-engine${EXE}"

if [[ ! -f "$DESKTOP_BIN" || ! -f "$ENGINE_BIN" ]]; then
  echo "Missing compiled Rust binaries in ${BIN_DIR}" >&2
  exit 1
fi

# 2. Build Connect-Go gateway binary (pure Go, CGO_ENABLED=0)
SERVER_BIN="${STAGE}/opencircuit-server${EXE}"
(cd server && CGO_ENABLED=0 GOOS="$GOOS_VAL" GOARCH="$GOARCH_VAL" \
  go build -trimpath -ldflags="-s -w -X main.serverVersion=${VER}" -o "$SERVER_BIN" ./cmd/opencircuit-server)

# 3. Assemble portable archive directory
PKG_DIR="${STAGE}/${PREFIX}"
mkdir -p "$PKG_DIR"
cp "$DESKTOP_BIN" "${PKG_DIR}/opencircuit-desktop${EXE}"
cp "$ENGINE_BIN"  "${PKG_DIR}/opencircuit-engine${EXE}"
cp "$SERVER_BIN"  "${PKG_DIR}/opencircuit-server${EXE}"
cp LICENSE README.md "$PKG_DIR/" 2>/dev/null || cp README.md "$PKG_DIR/"
cp web/assets/brand/opencircuit-mark.svg "${PKG_DIR}/opencircuit.svg"

if [[ "$GOOS_VAL" == "windows" ]]; then
  cat > "${PKG_DIR}/README-WINDOWS.txt" <<EOF
OpenCircuit v${VER} (Windows x86_64)
====================================

Included binaries:
  - opencircuit-desktop.exe   Native Rust/wgpu Desktop Studio (DX12 / Vulkan)
  - opencircuit-engine.exe    CLI, MNA simulator, 13-format exporter & 26-tool MCP server
  - opencircuit-server.exe    Connect-Go REST/gRPC/MCP gateway + SQLite storage

Quick start:
  1. Double-click opencircuit-desktop.exe to launch OpenCircuit Studio.
  2. For Claude Code / Cursor MCP, add this folder to PATH and run:
       claude mcp add opencircuit -- opencircuit-engine.exe mcp

Docs & Specs: https://opencircuit.beneb.systems/docs
EOF
  (cd "$STAGE" && zip -q -r "${ROOT_DIR}/${OUT_DIR}/${PREFIX}.zip" "${PREFIX}")
  echo "✓ Built ${OUT_DIR}/${PREFIX}.zip"

elif [[ "$GOOS_VAL" == "linux" ]]; then
  cat > "${PKG_DIR}/opencircuit.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=OpenCircuit
Comment=Circuit boards written down — 3D/2D PCB Studio & MNA Simulator
Exec=opencircuit-desktop
Icon=opencircuit
Terminal=false
Categories=Development;Electronics;Engineering;
EOF
  cat > "${PKG_DIR}/install-local.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DST="${HOME}/.local/bin"
APP_DST="${HOME}/.local/share/applications"
ICO_DST="${HOME}/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$BIN_DST" "$APP_DST" "$ICO_DST"
install -m 755 "$DIR/opencircuit-desktop" "$DIR/opencircuit-engine" "$DIR/opencircuit-server" "$BIN_DST/"
cp "$DIR/opencircuit.svg" "$ICO_DST/opencircuit.svg"
sed "s|^Exec=.*|Exec=${BIN_DST}/opencircuit-desktop|" "$DIR/opencircuit.desktop" > "$APP_DST/opencircuit.desktop"
echo "Installed OpenCircuit into ${BIN_DST} and registered desktop launcher."
EOF
  chmod +x "${PKG_DIR}/install-local.sh"
  tar -C "$STAGE" -czf "${OUT_DIR}/${PREFIX}.tar.gz" "${PREFIX}"
  echo "✓ Built ${OUT_DIR}/${PREFIX}.tar.gz"

elif [[ "$GOOS_VAL" == "darwin" ]]; then
  # Portable tarball (CLI + Desktop + Server)
  tar -C "$STAGE" -czf "${OUT_DIR}/${PREFIX}.tar.gz" "${PREFIX}"
  echo "✓ Built ${OUT_DIR}/${PREFIX}.tar.gz"

  # Native macOS drag-and-drop OpenCircuit.app bundle + .dmg
  APP_DIR="${STAGE}/dmg-root/OpenCircuit.app"
  mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources"
  cp "$DESKTOP_BIN" "${APP_DIR}/Contents/MacOS/opencircuit-desktop"
  cp "$ENGINE_BIN"  "${APP_DIR}/Contents/MacOS/opencircuit-engine"
  cp "$SERVER_BIN"  "${APP_DIR}/Contents/MacOS/opencircuit-server"
  chmod +x "${APP_DIR}/Contents/MacOS/"*

  # Generate native .icns icon from brand SVG if sips + iconutil exist
  ICON_KEY=""
  if command -v sips >/dev/null && command -v iconutil >/dev/null && command -v qlmanage >/dev/null; then
    ICONSET="${STAGE}/OpenCircuit.iconset"
    mkdir -p "$ICONSET"
    if qlmanage -t -s 1024 -o "$STAGE" web/assets/brand/opencircuit-mark.svg >/dev/null 2>&1 && [[ -f "${STAGE}/opencircuit-mark.svg.png" ]]; then
      SRC_PNG="${STAGE}/opencircuit-mark.svg.png"
      for sz in 16 32 128 256 512; do
        sips -z "$sz" "$sz" "$SRC_PNG" --out "${ICONSET}/icon_${sz}x${sz}.png" >/dev/null 2>&1 || true
        dbl=$((sz * 2))
        sips -z "$dbl" "$dbl" "$SRC_PNG" --out "${ICONSET}/icon_${sz}x${sz}@2x.png" >/dev/null 2>&1 || true
      done
      if iconutil -c icns "$ICONSET" -o "${APP_DIR}/Contents/Resources/OpenCircuit.icns" >/dev/null 2>&1; then
        ICON_KEY="  <key>CFBundleIconFile</key><string>OpenCircuit</string>"
      fi
    fi
  fi

  cat > "${APP_DIR}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>OpenCircuit</string>
  <key>CFBundleDisplayName</key><string>OpenCircuit</string>
  <key>CFBundleIdentifier</key><string>systems.beneb.opencircuit</string>
  <key>CFBundleVersion</key><string>${VER}</string>
  <key>CFBundleShortVersionString</key><string>${VER}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>opencircuit-desktop</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
${ICON_KEY}
</dict>
</plist>
EOF

  # Ad-hoc codesign so Apple Silicon macOS launches cleanly after user clears quarantine
  if command -v codesign >/dev/null; then
    codesign --force --deep --sign - "$APP_DIR" >/dev/null 2>&1 || true
  fi

  ln -s /Applications "${STAGE}/dmg-root/Applications"
  if command -v hdiutil >/dev/null; then
    DMG_PATH="${OUT_DIR}/${PREFIX}.dmg"
    rm -f "$DMG_PATH"
    hdiutil create -volname "OpenCircuit ${VER}" -srcfolder "${STAGE}/dmg-root" -ov -format UDZO "$DMG_PATH" >/dev/null
    echo "✓ Built ${DMG_PATH}"
  fi
fi
