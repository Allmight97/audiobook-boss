# FAAC and FAAD3

- Fix an upstream defect by moving the pin to a release or current master,
  never by editing `upstream/`. No check catches an edit there, so compare the
  whole vendored slice byte for byte with the pinned commit.
- With the pin, reconcile `build.rs` with upstream's Meson sources and options,
  and update the package version and [source notice](ABB-PROVENANCE.md). The
  notice ships inside the app, so write it for users.
- Each library compiles the shared code under its own `COMMON_PREFIX`.
  Otherwise the linker keeps one library's tables for both.
- Leave upstream's statistics counters off. They are unsynchronized globals,
  and ABB runs handles concurrently.
- ABB's encoder timing covers only LC and HE v1. Keep PS, coupling and
  surround in the decoder for third-party audio. Before a change that moves
  encoder delay, read [HE timing](../../crates/abb-media-pipeline/src/audio/processor/AGENTS.md).
