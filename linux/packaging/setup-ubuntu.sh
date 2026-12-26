#!/usr/bin/env bash
# What a bare ubuntu:22.04 container needs to build LazyPoe2. That old one on purpose: a program
# built there runs on every distribution with glibc 2.35 or newer.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -qq -y --no-install-recommends \
  build-essential ca-certificates curl file git patchelf pkg-config xz-utils xdg-utils desktop-file-utils \
  libwebkit2gtk-4.1-dev libgtk-3-dev libgtk-layer-shell0 libayatana-appindicator3-dev librsvg2-dev \
  libssl-dev libdbus-1-dev >/dev/null

node=v22
if ! command -v node >/dev/null; then
  cd /tmp
  sums=$(curl -fsSL "https://nodejs.org/dist/latest-$node.x/SHASUMS256.txt" | grep -- '-linux-x64.tar.xz$')
  curl -fsSLO "https://nodejs.org/dist/latest-$node.x/${sums##* }"
  echo "$sums" | sha256sum --check --quiet
  tar -xJf "${sums##* }" -C /usr/local --strip-components=1 --exclude='*.md' --exclude=LICENSE
fi

nfpm=2.49.2
curl -fsSL -o /tmp/nfpm.tar.gz "https://github.com/goreleaser/nfpm/releases/download/v$nfpm/nfpm_${nfpm}_Linux_x86_64.tar.gz"
echo "494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15  /tmp/nfpm.tar.gz" | sha256sum --check --quiet
tar -xzf /tmp/nfpm.tar.gz -C /usr/local/bin nfpm

if ! command -v cargo >/dev/null; then
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path
  ln -sf "${CARGO_HOME:-$HOME/.cargo}"/bin/* /usr/local/bin/
fi
node --version; cargo --version; nfpm --version | grep -i gitversion || true
