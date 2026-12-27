[LazyPoe2](https://github.com/andyanthoine/LazyPoe2) @VERSION@ for Linux (x86_64). What's new is in [upstream's release notes](https://github.com/andyanthoine/LazyPoe2/releases/tag/v@VERSION@).

This is an unofficial build: upstream only supports Windows, so please don't report Linux problems there.

| Distribution | File | Install |
| --- | --- | --- |
| Debian 12+, Ubuntu 22.04+, Mint, Pop!_OS | `.deb` | `sudo apt install ./lazypoe2-@VERSION@-@RELEASE@-x86_64.deb` |
| Fedora | `.rpm` | `sudo dnf install ./lazypoe2-@VERSION@-@RELEASE@-x86_64.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./lazypoe2-@VERSION@-@RELEASE@-x86_64.rpm` |
| Arch, CachyOS, Manjaro | `.pkg.tar.zst` | `sudo pacman -U ./lazypoe2-@VERSION@-@RELEASE@-x86_64.pkg.tar.zst` |
| Others | `.AppImage` | `chmod +x` it, then run it |

The `.tar.gz` holds the program alone, for packagers. `SHA256SUMS` has the checksums; the packages have no signature of the distribution's kind. `latest.json` is for the app's own updates.

KDE Plasma on Wayland and X11/XWayland are supported: see [what differs from Windows](https://github.com/phillipo6/LazyPoe2/blob/main/linux/README.md#what-differs-from-windows).
