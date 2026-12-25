#!/bin/sh
# The Linux builds as Debian / Ubuntu / Mint packages (GCarve's deb.sh), from the .tar.gz files build.sh made (run that
# first): -> rust/packaging/out/GBurn-<version>-Linux-<arch>.deb. Test: linux/test-deb.sh
set -eu
PKG="$(cd "$(dirname "$0")/.." && pwd)"
RUST="$(dirname "$PKG")"
REPO="$(dirname "$RUST")"
OUT="$PKG/out"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$RUST/Cargo.toml" | head -1)"
if [ ! -f /.dockerenv ]; then
  export PATH="/opt/homebrew/bin:$PATH"
  exec docker run --rm -v "$REPO:/src" -w /src gcarve-rust-build sh rust/packaging/linux/deb.sh
fi
for A in aarch64 x86_64; do
  [ $A = aarch64 ] && DEB=arm64 || DEB=amd64
  NAME="GBurn-$VERSION-Linux-$A"
  # staged outside the mounted folder: file modes survive there
  T="$(mktemp -d)"; R="$T/root"
  tar -C "$T" -xzf "$OUT/$NAME.tar.gz"
  install -D -m755 "$T/$NAME/gburn" "$R/usr/bin/gburn"
  install -D -m755 "$T/$NAME/gburn-link" "$R/usr/bin/gburn-link"
  install -D -m644 "$PKG/linux/gburn.desktop" "$R/usr/share/applications/gburn.desktop"
  install -D -m644 "$PKG/linux/gburn.xml" "$R/usr/share/mime/packages/gburn.xml"
  install -D -m644 "$T/$NAME/gburn.png" "$R/usr/share/icons/hicolor/512x512/apps/gburn.png"
  install -D -m644 "$REPO/LICENSE.md" "$R/usr/share/doc/gburn/copyright"
  install -D -m644 "$REPO/THIRD_PARTY.md" "$R/usr/share/doc/gburn/THIRD_PARTY.md"
  mkdir -p "$R/DEBIAN"
  # the window libraries are opened at run time, so nothing but this list asks for them
  cat > "$R/DEBIAN/control" <<C
Package: gburn
Version: $VERSION
Architecture: $DEB
Maintainer: G Workshop <support@gburn.app>
Installed-Size: $(du -sk "$R/usr" | cut -f1)
Depends: libc6 (>= 2.31), libgcc-s1, libgl1, libegl1, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2
Recommends: libgl1-mesa-dri, libwayland-client0, libwayland-egl1, xdg-desktop-portal | zenity, xdg-utils
Section: graphics
Priority: optional
Homepage: https://gburn.app
Description: Laser engraving and cutting software
 Draw or import designs, set power and speed per layer, preview the burn and
 run the laser, or export its job file.
C
  chmod -R go-w "$R"
  dpkg-deb --root-owner-group -Zxz --build "$R" "$OUT/$NAME.deb"
  rm -rf "$T"
  ls -l "$OUT/$NAME.deb"
done
