#!/usr/bin/env bash
# One-shot macOS build: installs what's missing (Rust, Node via Homebrew),
# builds a native app for this Mac, and copies it to /Applications.
set -euo pipefail
cd "$(dirname "$0")/.."

if ! xcode-select -p >/dev/null 2>&1; then
    echo "Installing Xcode command line tools (a dialog will appear; re-run this script when it finishes)..."
    xcode-select --install || true
    exit 1
fi

if ! command -v cargo >/dev/null 2>&1; then
    if [ -x "$HOME/.cargo/bin/cargo" ]; then
        export PATH="$HOME/.cargo/bin:$PATH"
    else
        echo "Installing Rust (rustup)..."
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
        export PATH="$HOME/.cargo/bin:$PATH"
    fi
fi

if ! command -v npm >/dev/null 2>&1; then
    if command -v brew >/dev/null 2>&1; then
        echo "Installing Node.js with Homebrew..."
        brew install node
    else
        echo "Node.js is required. Install it from https://nodejs.org (LTS) and re-run this script."
        exit 1
    fi
fi

echo "Installing JS dependencies..."
npm ci

echo "Building eDEX-UI (first build takes a few minutes)..."
npx tauri build --bundles app

APP="src-tauri/target/release/bundle/macos/eDEX-UI.app"
if [ -d "$APP" ]; then
    rm -rf "/Applications/eDEX-UI.app"
    cp -R "$APP" /Applications/
    xattr -cr "/Applications/eDEX-UI.app" 2>/dev/null || true
    echo
    echo "Done: /Applications/eDEX-UI.app"
    echo "Open it from Launchpad/Spotlight, or: open -a eDEX-UI"
else
    echo "Build finished but $APP was not found; see output above."
    exit 1
fi
