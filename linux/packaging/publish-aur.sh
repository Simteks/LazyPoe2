#!/usr/bin/env bash
# Pushes the PKGBUILD and .SRCINFO of arch.sh to the AUR, with the private key in AUR_SSH_KEY.
# Without a key it says so and does nothing: the AUR is optional.
set -euo pipefail
from=$(cd "$1" && pwd)
if [ -z "${AUR_SSH_KEY:-}" ]; then
  echo "::notice::Not published on the AUR: there is no AUR_SSH_KEY secret (see linux/README.md)."
  exit 0
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
(umask 077; printf '%s\n' "$AUR_SSH_KEY" >"$work/key")
# The host's key, as published on https://aur.archlinux.org (SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4).
echo "aur.archlinux.org ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEuBKrPzbawxA/k2g6NcyV5jmqwJ2s+zpgZGZ7tpLIcN" >"$work/known_hosts"
export GIT_SSH_COMMAND="ssh -i $work/key -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile=$work/known_hosts"

# An empty repository the first time: the push then creates the package.
git -c init.defaultBranch=master clone "${AUR_URL:-ssh://aur@aur.archlinux.org/lazypoe2-bin.git}" "$work/aur"
cp "$from/PKGBUILD" "$work/aur/PKGBUILD"
cp "$from/SRCINFO" "$work/aur/.SRCINFO"
cd "$work/aur"
git add PKGBUILD .SRCINFO
if git diff --cached --quiet; then
  echo "The AUR has this version already."
  exit 0
fi
version=$(sed -n 's/^\tpkgver = //p' .SRCINFO)-$(sed -n 's/^\tpkgrel = //p' .SRCINFO)
git -c user.name=phillipo6 -c user.email=phillipo6@users.noreply.github.com commit -qm "$version"
git push origin HEAD:master
