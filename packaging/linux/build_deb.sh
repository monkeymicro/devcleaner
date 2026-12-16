#!/usr/bin/env bash
# Builds the Ubuntu .deb package from the Flutter Linux bundle.
# Usage: build_deb.sh <bundle_dir> <version> <out_dir>
set -euo pipefail

BUNDLE_DIR="$(cd "$1" && pwd)"
VERSION="$2"
OUT_DIR="$3"
REPO_ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
ARCH="amd64"
STAGE="$OUT_DIR/deb_stage/devcleaner_${VERSION}_${ARCH}"

rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" \
  "$STAGE/opt/devcleaner" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps" \
  "$STAGE/usr/share/polkit-1/actions" \
  "$STAGE/usr/share/doc/devcleaner"

cp -a "$BUNDLE_DIR"/. "$STAGE/opt/devcleaner/"
chmod +x "$STAGE/opt/devcleaner/devcleaner_ui" "$STAGE/opt/devcleaner/devcleaner_helper"
ln -sf /opt/devcleaner/devcleaner_ui "$STAGE/usr/bin/devcleaner"
install -m 0644 "$REPO_ROOT/packaging/linux/devcleaner.desktop" "$STAGE/usr/share/applications/devcleaner.desktop"
install -m 0644 "$REPO_ROOT/packaging/icons/devcleaner.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/devcleaner.png"
install -m 0644 "$REPO_ROOT/packaging/linux/dev.devcleaner.helper.policy" "$STAGE/usr/share/polkit-1/actions/dev.devcleaner.helper.policy"
install -m 0644 "$REPO_ROOT/README.md" "$STAGE/usr/share/doc/devcleaner/README.md"

cat > "$STAGE/DEBIAN/control" <<EOF
Package: devcleaner
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Maintainer: DevCleaner <devcleaner@users.noreply.github.com>
Installed-Size: $(du -sk "$STAGE/opt/devcleaner" | cut -f1)
Depends: libgtk-3-0, liblzma5, libstdc++6, libc6, libglib2.0-0
Recommends: policykit-1
Description: Cross-platform developer disk cleanup tool
 DevCleaner helps programmers reclaim disk space from package manager caches,
 old installers, duplicate files, uninstall leftovers and multi-version
 toolchains. The main UI always runs as a normal user; system-level cleanups
 are executed on demand by a separate privileged helper (pkexec).
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
update-desktop-database -q /usr/share/applications 2>/dev/null || true
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor 2>/dev/null || true
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postinst"
cat > "$STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
update-desktop-database -q /usr/share/applications 2>/dev/null || true
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor 2>/dev/null || true
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postrm"

mkdir -p "$OUT_DIR"
DEB_PATH="$OUT_DIR/DevCleaner-${VERSION}-linux-${ARCH}.deb"
dpkg-deb --build --root-owner-group "$STAGE" "$DEB_PATH"
rm -rf "$OUT_DIR/deb_stage"
echo "Deb package: $DEB_PATH"
