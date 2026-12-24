#!/usr/bin/env bash
# Build and launch the consolidated Studio locally. Defaults to 127.0.0.1:8787.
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
# The Watch clips are stored beside their imports, not in a sibling directory.
export CHARACTER_STUDIO_AUTHORED_DIR=${CHARACTER_STUDIO_AUTHORED_DIR:-"$ROOT/art/preview/character-studio/cs07/motion"}
cargo build --release -p character-studio --bin character-studio
exec "$ROOT/target/release/character-studio" \
  --asset-dir "$ASSET_DIR" \
  --listen "$LISTEN" \
  --animation-dir art/preview/character-studio/cs07/motion
