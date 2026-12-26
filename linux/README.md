# LazyPoe2 on Linux

A wrapper around [LazyPoe2](https://github.com/andyanthoine/LazyPoe2), which is made for Windows.
Everything about Linux is in this folder; every other file is upstream's, unchanged. It isn't meant
to be merged there: please report Linux problems here, not to upstream's author.

## Build and run

You need Rust, Node.js, Tauri's Linux libraries (<https://v2.tauri.app/start/prerequisites/>),
and `gtk-layer-shell`. The first build downloads the models of the screen reading (31 MB,
`linux/models.sh`).

```sh
linux/build.sh                       # the program: linux/target/release/lazy-poe2
linux/build.sh --bundles deb,rpm     # packages too: linux/target/release/bundle/
```

To develop: `linux/models.sh` once, then `cd linux && ../node_modules/.bin/tauri dev`.

## Get a new upstream version

```sh
linux/update.sh        # merges origin/main (another branch: linux/update.sh origin/beta)
```

It merges, checks that nothing outside this folder differs from upstream, brings upstream's version
and dependencies into `linux/Cargo.toml` (`sync.mjs`), then builds and runs all the Rust tests.
Commit what it changed in `linux/`.

### When an update doesn't compile

Upstream then uses a Windows call it didn't use before. The compiler names it; add it to the
stand-in it belongs to, with the signature of the real crate:

| Upstream uses | Here |
| --- | --- |
| `windows`, `windows-future` | `crates/windows`, `crates/windows-future` |
| `clipboard-win` | `crates/clipboard-win` |
| `tauri` (`hwnd()`, windows over the game) | `crates/tauri`, the rest is Tauri's own |
| `tauri-plugin-global-shortcut` | `crates/tauri-plugin-global-shortcut` |

`web/reader.ts` stands in for `src/wealth/reader.ts` in the same way (`vite.config.ts` swaps it): it
calls upstream's, then reads more of the Currency tab's counts and empty cells in a 1440 px high game.
If upstream's own reader reads them all one day, delete it.

`web/compact.ts` makes the downloaded mod data small enough for WebKit's local storage;
`vite.config.ts` puts it where `src/mod-data.ts` saves it, and stops the build if that line changes.

A new Windows-only dependency needs a new stand-in, and its name in `STAND_INS` in `sync.mjs`.

What compiles can still behave differently: a call that is there but asked something new (another
registry value, another window title) answers "not found". Try the new features after an update.

## How it works

`linux/Cargo.toml` compiles `../src-tauri/src/lib.rs` as it is, but gives it stand-ins under the
names of the Windows-only crates. They translate the Windows calls to `crates/platform`, which does
the work and knows nothing of upstream. It has two modes, chosen at start:

- **KDE** (Plasma on Wayland): KWin scripts for the shortcuts, the game's window and the mouse;
  layer-shell windows over the game; uinput for the key presses; Klipper; Spectacle for the
  screenshots.
- **X11** (everywhere else, through XWayland on Wayland): the game must run through XWayland too,
  which is Proton's default.

The screen reading (`crates/platform/src/ocr.rs`) is PaddleOCR's PP-OCRv6 small models, run on four
processor threads by `rten`: made for text in scenes, where Tesseract, made for pages, misses most
lines without a dark box behind them.

`LAZYPOE2_BACKEND=kde` or `x11` forces one. The mode, and what doesn't work and why, is in the app's
log, on the lines with `[linux]`.

## What differs from Windows

- KDE mode: the overlay can't be dragged.
- KDE mode: the key that keeps the overlay open, closing it by clicking outside, and mouse buttons
  as shortcuts need to read the input devices: `sudo usermod -aG input $USER`, then log in again.
  Any program you run can then read your keyboard. Keys are taken as on a US keyboard there, and a
  mouse button used as a shortcut also reaches the game.
- KDE mode: the item copy is pressed through XWayland when the game runs there (Proton's default).
  KDE asks once whether LazyPoe2 may control the input; to allow it for good, put
  `XwaylandEisNoPromptApps=lazy-poe2` under `[Xwayland]` in `~/.config/kwinrc`. For a game run as a
  native Wayland client it needs write access to `/dev/uinput`, and Alt must be let go quickly.
- Wealth needs a game from 1080 to 2880 pixels high, after the screen's scaling.
- The trade site's login (travel to a hideout, off by default) is encrypted with a key kept in
  `~/.local/share/lazypoe2-secret/`, readable by you alone, instead of by Windows.
- The built-in updater only has Windows versions: use `linux/update.sh`.
