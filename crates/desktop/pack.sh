#!/usr/bin/env bash
# Builds the Windows version and packs it with everything it needs into a zip.
set -euo pipefail
cd "$(dirname "$0")/../.."
target=x86_64-pc-windows-gnu
# Crash reports say which build they are from.
ICEBREACH_BUILD="${TAG:-by hand} $(git rev-parse --short HEAD)"
export ICEBREACH_BUILD
cargo build -p icebreach-desktop --profile play --target "$target" --locked
out=target/pack
rm -rf "$out"
mkdir -p "$out/Icebreach"
cp "target/$target/play/icebreach.exe" "$out/Icebreach/Icebreach.exe"
cp -r crates/desktop/assets "$out/Icebreach/assets"
cp crates/desktop/READ-ME.txt CREDITS.md "$out/Icebreach/"
python3 tools/licenses.py "$target" "$out/Icebreach/LICENSES.txt"
(cd "$out" && zip -qr Icebreach-windows.zip Icebreach)
ls -lh "$out/Icebreach-windows.zip"
