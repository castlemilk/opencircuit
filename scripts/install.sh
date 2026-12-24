#!/usr/bin/env bash
# OpenCircuit installer for macOS (Apple Silicon & Intel) and Linux (x86_64 & ARM64).
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.sh | sh
# Optional env:
#   OPENCIRCUIT_VERSION=0.10.0-beta.1   (defaults to latest release tag)
#   OPENCIRCUIT_INSTALL_DIR=$HOME/.local/bin
set -euo pipefail

REPO="castlemilk/opencircuit"
INSTALL_DIR="${OPENCIRCUIT_INSTALL_DIR:-${HOME}/.local/bin}"

OS_RAW="$(uname -s)"
ARCH_RAW="$(uname -m)"

case "$OS_RAW" in
  Darwin) OS="macos" ;;
  Linux)  OS="linux" ;;
  *)
    echo "Unsupported OS: ${OS_RAW}. For Windows, run scripts/install.ps1 in PowerShell." >&2
    exit 1
    ;;
esac

case "$ARCH_RAW" in
  arm64|aarch64) ARCH="arm64" ;;
  x86_64|amd64)  ARCH="x64" ;;
  *)
    echo "Unsupported CPU architecture: ${ARCH_RAW}" >&2
    exit 1
    ;;
esac

VERSION="${OPENCIRCUIT_VERSION:-0.10.0-beta.1}"
VERSION="${VERSION#v}"
TAG="v${VERSION}"
ARCHIVE="opencircuit-v${VERSION}-${OS}-${ARCH}.tar.gz"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "◈ Installing OpenCircuit ${TAG} (${OS}-${ARCH}) into ${INSTALL_DIR}..."
curl -fsSL "${BASE_URL}/${ARCHIVE}" -o "${TMP_DIR}/${ARCHIVE}"

# Verify SHA-256 checksum if SHA256SUMS.txt is present on the release
if curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt" 2>/dev/null; then
  EXPECTED="$(grep " ${ARCHIVE}\$" "${TMP_DIR}/SHA256SUMS.txt" | awk '{print $1}' || true)"
  if [[ -n "$EXPECTED" ]]; then
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL="$(sha256sum "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
    else
      ACTUAL="$(shasum -a 256 "${TMP_DIR}/${ARCHIVE}" | awk '{print $1}')"
    fi
    if [[ "$EXPECTED" != "$ACTUAL" ]]; then
      echo "SHA-256 verification failed for ${ARCHIVE}!" >&2
      echo "  expected: ${EXPECTED}" >&2
      echo "  actual:   ${ACTUAL}" >&2
      exit 1
    fi
    echo "✓ Verified SHA-256 (${ACTUAL:0:12}…)"
  fi
fi

tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "${TMP_DIR}"
SRC_DIR="${TMP_DIR}/opencircuit-v${VERSION}-${OS}-${ARCH}"

mkdir -p "$INSTALL_DIR"
install -m 755 "${SRC_DIR}/opencircuit-desktop" "${SRC_DIR}/opencircuit-engine" "${SRC_DIR}/opencircuit-server" "$INSTALL_DIR/"

if [[ "$OS" == "linux" && -f "${SRC_DIR}/opencircuit.desktop" ]]; then
  APP_DST="${HOME}/.local/share/applications"
  ICO_DST="${HOME}/.local/share/icons/hicolor/scalable/apps"
  mkdir -p "$APP_DST" "$ICO_DST"
  cp "${SRC_DIR}/opencircuit.svg" "${ICO_DST}/opencircuit.svg"
  sed "s|^Exec=.*|Exec=${INSTALL_DIR}/opencircuit-desktop|" "${SRC_DIR}/opencircuit.desktop" > "${APP_DST}/opencircuit.desktop"
fi

echo ""
echo "✓ Installed OpenCircuit ${TAG}:"
echo "    Desktop Studio: ${INSTALL_DIR}/opencircuit-desktop"
echo "    CLI & MCP:      ${INSTALL_DIR}/opencircuit-engine"
echo "    API Gateway:    ${INSTALL_DIR}/opencircuit-server"
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    echo ""
    echo "Add ${INSTALL_DIR} to your PATH:"
    echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac
echo ""
echo "Next:"
echo "  opencircuit-desktop                                   # Launch native Studio"
echo "  claude mcp add opencircuit -- opencircuit-engine mcp  # Connect Claude Code"
