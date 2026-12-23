#!/bin/sh
# Installs the .deb with apt in a clean system (Docker), opens the window headless, then removes it again.
# test-deb.sh [aarch64|x86_64] [image, default debian:bookworm-slim]
set -eu
PKG="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$PKG/out"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$PKG")/Cargo.toml" | head -1)"
export PATH="/opt/homebrew/bin:$PATH"
A="${1:-aarch64}"; I="${2:-debian:bookworm-slim}"
[ "$A" = x86_64 ] && P=linux/amd64 || P=linux/arm64
SHOT="shot-deb-$A-$(echo "$I" | tr ':/' '--').png"; rm -f "$OUT/$SHOT"
docker run --rm --platform $P -v "$OUT:/out" -e DEBIAN_FRONTEND=noninteractive "$I" sh -ec "
  apt-get update -qq
  cp /out/GBurn-$VERSION-Linux-$A.deb /tmp/g.deb && chmod 644 /tmp/g.deb
  apt-get install -y -qq --no-install-recommends /tmp/g.deb >/dev/null
  apt-get install -y -qq --no-install-recommends xvfb xauth libgl1-mesa-dri >/dev/null
  test -x /usr/bin/gburn-link
  GBURN_SHOT=/out/$SHOT GBURN_SHOT_FRAME=12 LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -s '-screen 0 1400x900x24' gburn
  apt-get remove -y -qq gburn >/dev/null
  test ! -e /usr/bin/gburn && test ! -e /usr/bin/gburn-link && test ! -e /usr/share/mime/packages/gburn.xml"
test -s "$OUT/$SHOT" && echo "PASS deb $A on $I" || { echo "FAIL deb $A on $I"; exit 1; }
