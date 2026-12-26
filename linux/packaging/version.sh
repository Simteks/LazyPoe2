#!/usr/bin/env bash
# The version and the release of the packages, as VERSION=… and RELEASE=… lines. From a tag
# (linux-v0.3.46-1: upstream's version, then our own count for it); without one, release 1.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
release=1
if [ -n "${1:-}" ]; then
  if ! [[ $1 =~ ^linux-v([0-9]+\.[0-9]+\.[0-9]+)-([1-9][0-9]*)$ ]]; then
    echo "$1 isn't a release tag such as linux-v$version-1." >&2
    exit 1
  fi
  if [ "${BASH_REMATCH[1]}" != "$version" ]; then
    echo "The tag says ${BASH_REMATCH[1]}, linux/Cargo.toml $version." >&2
    exit 1
  fi
  release=${BASH_REMATCH[2]}
fi
echo "VERSION=$version"
echo "RELEASE=$release"
