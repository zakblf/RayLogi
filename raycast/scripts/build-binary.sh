#!/bin/sh
# Build the raylogi backend and bundle it into the extension's assets.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cargo build --release --manifest-path "$root/Cargo.toml" -p raylogi
cp "$root/target/release/raylogi" "$root/raycast/assets/raylogi"
chmod 755 "$root/raycast/assets/raylogi"
echo "Bundled $root/raycast/assets/raylogi"
