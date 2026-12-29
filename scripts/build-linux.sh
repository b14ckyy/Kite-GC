#!/bin/bash
# ============================================================
# Kite Ground Control — Linux Build Script
# Builds the Linux packages (.deb, .rpm) and the portable ZIP
#
# Recommended: Use "just build-linux" or "just build" instead
# ============================================================
# Prerequisites:
#   - Node.js (LTS)
#   - Rust (via rustup)
#   - System packages (Debian/Ubuntu example):
#       sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
#                        libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
#                        libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev
# ============================================================

set -e

echo ""
echo "============================================"
echo " Kite Ground Control — Linux Release Build"
echo "============================================"
echo ""

# Check for just (new recommended way)
if command -v just &> /dev/null; then
    echo "[INFO] just is installed - recommended command: just build-linux"
    echo ""
fi

# Check prerequisites
if ! command -v node &> /dev/null; then
    echo "[ERROR] Node.js not found."
    echo "        Install via your package manager or https://nodejs.org/"
    exit 1
fi

if ! command -v cargo &> /dev/null; then
    echo "[ERROR] Rust/Cargo not found."
    echo "        Install from https://rustup.rs/"
    exit 1
fi

# Detect architecture
ARCH=$(uname -m)
echo "Building for architecture: $ARCH"
echo ""

echo "[1/4] Checking Node.js version..."
node -v

echo "[2/4] Installing npm dependencies..."
# `npm ci`, not `npm install`: install rewrites package-lock.json, which makes the tree dirty and
# stamps the About dialog "<hash>-dirty" for a build that changed nothing. See build-macos.sh.
npm ci

# Anything still modified or untracked here is the maintainer's own and gets stamped into the About
# dialog, so a released build could not be tied back to a commit anyone else can check out.
if [ -n "$(git status --porcelain 2>/dev/null)" ]; then
    echo ""
    echo "[WARN] The working tree is not clean, so this build will be stamped <hash>-dirty:"
    git status --short | sed 's/^/       /'
    echo "       Stash or commit these first if this is a build you intend to distribute."
    echo ""
fi

echo "[3/4] Building application with Tauri..."
npm run tauri build

echo "[4/4] Build completed successfully!"

# Gather the packages + the portable ZIP into <repo>/release/ (git-ignored).
bash "$(dirname "$0")/collect-release.sh"
