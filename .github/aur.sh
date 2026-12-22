#!/bin/bash
# Points the recipe in aur/ at a release: aur.sh <version> <tarball>
set -euo pipefail
cd "$(dirname "$0")/../aur"
sum=$(sha256sum "$2" | cut -d' ' -f1)
sed -i "s/^pkgver=.*/pkgver=$1/; s/^pkgrel=.*/pkgrel=1/; s/^sha256sums=.*/sha256sums=('$sum')/" PKGBUILD
docker run --rm -v "$PWD:/aur:ro" archlinux:base-devel \
  bash -c 'cp -r /aur /tmp/r && chown -R nobody /tmp/r && cd /tmp/r && setpriv --reuid=nobody --clear-groups env HOME=/tmp makepkg --printsrcinfo' > /tmp/srcinfo
cp /tmp/srcinfo .SRCINFO
