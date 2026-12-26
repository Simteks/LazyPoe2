#!/usr/bin/env bash
# In a bare container of a distribution: installs its package from the folder given (or runs the
# AppImage, with "appimage" as second argument) and starts the program on a virtual screen.
set -euo pipefail
packages=$(cd "$1" && pwd)
kind=${2:-package}
. /etc/os-release
like=" $ID ${ID_LIKE:-} "
one() { local f=("$packages"/*"$1"); [ -f "${f[0]}" ] || { echo "no $1 in $packages" >&2; exit 1; }; echo "${f[0]}"; }

case "$like" in
  *" debian "*)
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -qq
    # ca-certificates, shared-mime-info, libgl1…: every desktop has them, the AppImage leaves them out.
    apt-get install -qq -y --no-install-recommends xvfb xauth dbus file ca-certificates libgl1 libegl1 libgles2 libgbm1 shared-mime-info libfontconfig1 libfribidi0 libharfbuzz0b >/dev/null
    [ "$kind" = appimage ] || apt-get install -qq -y --no-install-recommends "$(one .deb)" >/dev/null ;;
  *" fedora "*)
    dnf install -q -y xorg-x11-server-Xvfb xorg-x11-xauth dbus-daemon file mesa-libGL mesa-libEGL libglvnd-gles mesa-libgbm shared-mime-info fontconfig fribidi harfbuzz which >/dev/null
    [ "$kind" = appimage ] || dnf install -q -y --nogpgcheck "$(one .rpm)" >/dev/null ;;
  *suse*)
    zypper -q -n install xvfb-run xauth dbus-1-daemon file which >/dev/null
    [ "$kind" = appimage ] || zypper -q -n --no-gpg-checks install --allow-unsigned-rpm "$(one .rpm)" >/dev/null ;;
  *" arch "*)
    pacman -Syu --noconfirm --needed xorg-server-xvfb xorg-xauth dbus file ttf-dejavu shared-mime-info fontconfig fribidi harfbuzz mesa libglvnd >/dev/null
    [ "$kind" = appimage ] || pacman -U --noconfirm "$(one .pkg.tar.zst)" >/dev/null ;;
  *) echo "Unknown distribution: $ID" >&2; exit 1 ;;
esac

if [ "$kind" = appimage ]; then
  cp "$(one .AppImage)" /tmp/lazypoe2.AppImage
  chmod +x /tmp/lazypoe2.AppImage
  export APPIMAGE_EXTRACT_AND_RUN=1
  program=/tmp/lazypoe2.AppImage
else
  program=lazy-poe2
  if ldd "$(command -v lazy-poe2)" | grep "not found"; then exit 1; fi
  test -f /usr/share/applications/lazy-poe2.desktop
fi

# The page saves its theme in the browser engine's storage: that one works, not only the program.
export HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d)
unset XDG_DATA_HOME XDG_CONFIG_HOME
data="$HOME/.local/share/com.lazypoe2.app"
log="$data/logs/lazypoe2.log"
xvfb-run -a dbus-run-session -- timeout 40 "$program" >/tmp/output 2>&1 &
for _ in $(seq 35); do
  if grep -qs "LazyPoe2 .* started" "$log" && compgen -G "$data/localstorage/*.localstorage" >/dev/null; then
    sleep 3
    if grep -iE "crash|panic" "$log" /tmp/output || ! kill -0 $!; then break; fi
    echo "$PRETTY_NAME, $kind: starts"
    exit 0
  fi
  sleep 1
done
echo "$PRETTY_NAME, $kind: doesn't start" >&2
cat "$log" /tmp/output >&2 || true
exit 1
