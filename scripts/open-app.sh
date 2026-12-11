#!/usr/bin/env bash
# Opens the bundled app, building it only when there is none; `yarn app:bundle` rebuilds it.
set -euo pipefail
cd "$(dirname "$0")"
app="${CARGO_TARGET_DIR:-$HOME/.cargo-target/cicerone}/release/Cicerone.app"
if [[ ! -d "$app" ]]; then
  app="$(./bundle-app.sh)"
fi
open "$app"
