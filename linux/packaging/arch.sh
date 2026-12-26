#!/usr/bin/env bash
# In an archlinux:base-devel container: writes the AUR's PKGBUILD and .SRCINFO for the .tar.gz of
# package.sh, and builds the pacman package from them, into the same folder.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
eval "$("$here/version.sh" "${1:-}")"
packages=$(cd "${2:-$here/../target/packages}" && pwd)
name="lazypoe2-$VERSION-$RELEASE-x86_64"

# makepkg doesn't run as root.
id builder >/dev/null 2>&1 || useradd -m builder
work=$(mktemp -d)
sum=$(sha256sum "$packages/$name.tar.gz" | cut -d' ' -f1)
sed "s/@VERSION@/$VERSION/; s/@RELEASE@/$RELEASE/; s/@SHA256@/$sum/" "$here/PKGBUILD.in" >"$work/PKGBUILD"
# Beside the PKGBUILD, makepkg takes it instead of downloading it: it isn't published yet.
cp "$packages/$name.tar.gz" "$work/"
chown -R builder "$work"
# Without the dependencies: only packing here, check.sh installs it with them.
su builder -c "cd '$work' && PKGEXT=.pkg.tar.zst makepkg --nodeps --noconfirm && makepkg --printsrcinfo >.SRCINFO"
mkdir -p "$packages/aur"
cp "$work/PKGBUILD" "$packages/aur/PKGBUILD"
cp "$work/.SRCINFO" "$packages/aur/SRCINFO" # not hidden: artifacts leave hidden files out
cp "$work"/lazypoe2-bin-*.pkg.tar.zst "$packages/$name.pkg.tar.zst"
rm -rf "$work"
