# This fork: phillipo6's Linux LazyPoe2, plus a few tweaks

Base: [phillipo6/LazyPoe2](https://github.com/phillipo6/LazyPoe2) (upstream LazyPoe2 with a Linux
layer in `linux/`). The tweaks are one commit on top, outside `linux/`:

- Quality potential bars in the mod check (defences and weapon DPS at 20% quality; on rings,
  amulets and jewels, what each catalyst would raise): `src/item/quality-potential.ts`, `ItemView.vue`.
- "Compare with my gear" opens by default when gear is saved for that slot.
- Trade site lookups off on Linux unless started with `LAZYPOE2_TRADE_SITE=1`
  (`trade.rs`, `trade_session.rs`): those addresses aren't part of GGG's documented API.
- Pressing a check's key again closes its overlay (for controllers): `hotkeys.rs`.
- A copy of the log as `lazypoe2.log` beside the program, when its folder is writable: `log.rs`.

## Taking a new version

```sh
git remote add phillipo6 https://github.com/phillipo6/LazyPoe2   # once
git fetch phillipo6 && git merge phillipo6/main
linux/build.sh          # the program: linux/target/release/lazy-poe2
```

`linux/update.sh` refuses to run here, because the tweaks change files outside `linux/`: merge
phillipo6's `main` instead, as above. The built program doesn't update itself (it would replace
the tweaks with phillipo6's release).
