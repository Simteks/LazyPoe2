#!/usr/bin/env bash
# Builds LazyPoe2 for Linux. Without arguments: the program alone, at
# linux/target/release/lazy-poe2. With `--bundles deb,rpm,appimage` (any of them): packages too.
set -euo pipefail
cd "$(dirname "$0")/.."

node linux/sync.mjs --check
linux/models.sh
npm install --no-audit --no-fund
cd linux
if [ $# -eq 0 ]; then set -- --no-bundle; fi
exec ../node_modules/.bin/tauri build "$@"
