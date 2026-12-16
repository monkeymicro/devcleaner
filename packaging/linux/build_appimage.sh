#!/usr/bin/env bash
# Builds the single-file .AppImage from the Flutter Linux bundle.
# Usage: build_appimage.sh <bundle_dir> <version> <out_dir>
set -euo pipefail

BUNDLE_DIR="$(cd "$1" && pwd)"
VERSION="$2"
OUT_DIR="$3"
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
mkdir -p "$OUT_DIR"

APPDIR="$OUT_DIR/DevCleaner.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR"
cp -a "$BUNDLE_DIR"/. "$APPDIR/"
chmod +x "$APPDIR/devcleaner_ui" "$APPDIR/devcleaner_helper"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$HERE/devcleaner_ui" "$@"
EOF
chmod +x "$APPDIR/AppRun"

cp "$REPO_ROOT/packaging/linux/devcleaner.desktop" "$APPDIR/devcleaner.desktop"
cp "$REPO_ROOT/packaging/icons/devcleaner.png" "$APPDIR/devcleaner.png"
cp "$REPO_ROOT/packaging/icons/devcleaner.png" "$APPDIR/.DirIcon"
mkdir -p "$APPDIR/usr/share/icons/hicolor/256x256/apps"
cp "$REPO_ROOT/packaging/icons/devcleaner.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/devcleaner.png"

TOOL="$OUT_DIR/appimagetool-x86_64.AppImage"
if [ ! -x "$TOOL" ]; then
  wget -q "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" -O "$TOOL"
  chmod +x "$TOOL"
fi

APPIMAGE_PATH="$OUT_DIR/DevCleaner-${VERSION}-linux-x86_64.AppImage"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" "$APPDIR" "$APPIMAGE_PATH"
rm -rf "$APPDIR"
echo "AppImage: $APPIMAGE_PATH"
