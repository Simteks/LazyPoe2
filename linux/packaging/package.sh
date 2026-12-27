#!/usr/bin/env bash
# Builds the program and packages it, into linux/target/packages: .tar.gz, .deb, .rpm, .AppImage.
# In the container of setup-ubuntu.sh. The argument is the release's tag, if there is one.
set -euo pipefail
cd "$(dirname "$0")/../.."
eval "$(linux/packaging/version.sh "${1:-}")"
name="lazypoe2-$VERSION-$RELEASE-x86_64"
out="$PWD/linux/target/packages"
rm -rf "$out"
mkdir -p "$out"
# For the updater: which of our releases of this version the program is.
export LAZYPOE2_RELEASE=$RELEASE

# linuxdeploy is an AppImage itself, and containers have no FUSE.
APPIMAGE_EXTRACT_AND_RUN=1 linux/build.sh --bundles appimage --config packaging/appimage.conf.json -- --locked
cp "linux/target/release/bundle/appimage/LazyPoe2_${VERSION}_amd64.AppImage" "$out/$name.AppImage"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tree="$work/$name"
install -Dm755 linux/target/release/lazy-poe2 "$tree/usr/bin/lazy-poe2"
install -Dm644 linux/packaging/lazy-poe2.desktop -t "$tree/usr/share/applications"
for size in 32x32 64x64 128x128; do
  install -Dm644 "linux/icons/$size.png" "$tree/usr/share/icons/hicolor/$size/apps/lazy-poe2.png"
done
install -Dm644 "linux/icons/128x128@2x.png" "$tree/usr/share/icons/hicolor/256x256/apps/lazy-poe2.png"
install -Dm644 LICENSE public/*-LICENSE.txt linux/packaging/licenses/* -t "$tree/usr/share/licenses/lazypoe2"
desktop-file-validate "$tree/usr/share/applications/lazy-poe2.desktop"

tar -C "$work" --owner=0 --group=0 --sort=name -czf "$out/$name.tar.gz" "$name"
export VERSION RELEASE TREE="$tree"
for format in deb rpm; do
  nfpm package --config linux/packaging/nfpm.yaml --packager "$format" --target "$out/$name.$format"
done
ls -lh "$out"
