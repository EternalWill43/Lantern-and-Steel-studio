#!/usr/bin/env bash
# Build and launch the consolidated Studio locally.
#
#   scripts/run-studio.sh [listen-address]     default: 127.0.0.1:8787
#
# Works on Linux, macOS and Git Bash. PowerShell: scripts/run-studio.ps1.
set -euo pipefail
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$ROOT"
ASSET_DIR=${CHARACTER_STUDIO_MPFB_DATA:-"$ROOT/.vendor/mpfb/data"}
if [ ! -f "$ASSET_DIR/3dobjs/base.obj" ]; then
  echo "Missing MPFB data at $ASSET_DIR." >&2
  echo "Run scripts/fetch-mpfb-data.sh, or set CHARACTER_STUDIO_MPFB_DATA." >&2
  exit 1
fi
LISTEN=${1:-127.0.0.1:8787}

# Everything the Studio saves goes to art/lab/character-studio/out/, its default,
# which Git ignores. A new store starts with a copy of the tracked CS-07 Watch
# clips; delete the store folder to get them back.
SAMPLES=art/preview/character-studio/cs07/motion
STORE=art/lab/character-studio/out
seed() { # <store folder> <sample files...>
  local dir=$1; shift
  [ -d "$dir" ] || { mkdir -p "$dir" && cp "$@" "$dir/"; }
}
if [ -z "${CHARACTER_STUDIO_ANIMATION_DIR:-}" ]; then
  seed "$STORE/imported_animations" "$SAMPLES"/*.json.gz
  if [ -z "${CHARACTER_STUDIO_AUTHORED_DIR:-}" ]; then
    seed "$STORE/authored_clips" "$SAMPLES"/*.json
  fi
fi

exec cargo run --release --locked -p character-studio --bin character-studio -- \
  --asset-dir "$ASSET_DIR" --listen "$LISTEN"
