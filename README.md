<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="LazyPoe2 icon">
</p>

<h1 align="center">LazyPoe2 for Linux</h1>

<p align="center">
  An unofficial Linux build of <a href="https://github.com/andyanthoine/LazyPoe2"><b>LazyPoe2</b></a>, the crafting and price check overlay for Path of Exile 2.
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> ·
  <a href="linux/README.md">Linux documentation</a> ·
  <a href="https://github.com/andyanthoine/LazyPoe2">Original project</a>
</p>

![The overlay on an item: its tiers and crafting choices](docs/item-glass.png)

## What this repository is for

[LazyPoe2](https://github.com/andyanthoine/LazyPoe2) by [andyanthoine](https://github.com/andyanthoine) shows an item's tiers, what each currency can still add and what the item is worth, right over the game. It is made for Windows only.

This fork makes the same app run on Linux, and nothing more:

- **The app is the original's.** Its code is compiled unchanged. Everything Linux needs is in [`linux/`](linux/), which stands in for the Windows parts.
- **It follows the original's versions.** New features come from there; this repository brings them to Linux.
- **It provides Linux packages**, installed and started on several distributions before each release.

All credit for LazyPoe2 goes to its author. For what it can do, how to use it, how it treats your data and the game's rules, read the [original README](https://github.com/andyanthoine/LazyPoe2#readme).

## Install

Get the file for your distribution from the [latest release](../../releases/latest) (x86_64):

| Distribution | Install |
| --- | --- |
| Debian 12+, Ubuntu 22.04+ and based on them | `sudo apt install ./lazypoe2-*-x86_64.deb` |
| Fedora | `sudo dnf install ./lazypoe2-*-x86_64.rpm` |
| openSUSE | `sudo zypper install --allow-unsigned-rpm ./lazypoe2-*-x86_64.rpm` |
| Arch, CachyOS and based on them | `sudo pacman -U ./lazypoe2-*-x86_64.pkg.tar.zst` |
| Others | `chmod +x lazypoe2-*-x86_64.AppImage`, then run it |

Start LazyPoe2, then hover an item in the game and press **Alt + V** (mod check) or **Alt + F** (price check).

It works on KDE Plasma (Wayland), and on other desktops when the game runs through X11 or XWayland, which is Proton's default. Some things need a permission or work differently than on Windows: see [what differs](linux/README.md#what-differs-from-windows). The app doesn't update itself on Linux: install the new package.

## Problems and support

- **Something wrong on Linux?** Report it [here](../../issues), not to the original's author, who doesn't support Linux.
- **An idea for the app itself?** That belongs to the [original project](https://github.com/andyanthoine/LazyPoe2).
- **Want to say thanks?** [Donate to LazyPoe2's author](https://github.com/andyanthoine/LazyPoe2#support-the-project-). The code that removes the donate bar only works in the official Windows releases, not in these builds.

## Build it yourself

See [`linux/README.md`](linux/README.md): building, how it works, and how new versions are brought over.

## Licence

[GPL-3.0](LICENSE), like the original. The fonts, icons and pictures in the app have their own licences, in [`public/`](public/); the text recognition models are PaddleOCR's, under [Apache 2.0](linux/packaging/licenses/Apache-2.0.txt).

Path of Exile is a trademark of Grinding Gear Games. This product isn't affiliated with or endorsed by Grinding Gear Games in any way.
