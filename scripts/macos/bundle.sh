#!/usr/bin/env bash
# Build the macOS app bundle with the Info.plist metadata ansa needs for
# LaunchServices URL-scheme registration (ansa://) and camera permission.
#
# Usage: scripts/macos/bundle.sh [release|debug]
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
profile="${1:-release}"
case "$profile" in
  release|debug) ;;
  *)
    echo "usage: $0 [release|debug]" >&2
    exit 2
    ;;
esac

cd "$root"
if [ "$profile" = "release" ]; then
  cargo build --locked --release -p ansa-desktop
else
  cargo build --locked -p ansa-desktop
fi

version="$(tr -d '[:space:]' < "$root/VERSION")"
app="$root/target/$profile/ansa.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$root/target/$profile/ansa-desktop" "$app/Contents/MacOS/ansa-desktop"
sed "s/__VERSION__/${version}/g" "$root/apps/desktop/Info.plist" \
  > "$app/Contents/Info.plist"

if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$app"
fi

echo "Built $app"
