# Building eDEX-UI for macOS ARM64 (Apple Silicon)

This document explains how to build eDEX-UI on modern macOS with Apple Silicon.

## Requirements

- **Node.js 16.x** (e.g., v16.16.0) - newer versions have incompatible V8 APIs
- **Python 3.10** - Python 3.11+ removed APIs required by node-gyp

## Why These Specific Versions?

1. **Node.js 16**: The project uses `node-pty` 0.10.1 which depends on the `nan` library. This library is incompatible with Node.js 17+ due to V8 API changes.

2. **Python 3.10**: The bundled `node-gyp` uses `open(file, 'rU')` mode which was removed in Python 3.11, and `distutils` module which was removed in Python 3.12.

## Build Steps

1. Download portable Node.js 16 for ARM64:
   ```bash
   curl -O https://nodejs.org/dist/v16.16.0/node-v16.16.0-darwin-arm64.tar.gz
   tar xzf node-v16.16.0-darwin-arm64.tar.gz
   ```

2. Install Python 3.10 (using uv, pyenv, or download from python.org):
   ```bash
   uv python install 3.10
   ```

3. Set environment and build:
   ```bash
   export PATH="$(pwd)/node-v16.16.0-darwin-arm64/bin:$PATH"
   export PYTHON="$(uv python find 3.10)"  # or path to your Python 3.10

   npm install
   npm run build-darwin
   ```

4. The built app will be at `dist/mac-arm64/eDEX-UI.app`

## Changes Made

Two files were modified from the original project:

1. **package.json**:
   - Updated `electron-builder` from `^22.14.5` to `^24.13.3` (fixes missing `/usr/bin/python` on modern macOS)
   - Changed mac target arch from `x64` to `arm64`
