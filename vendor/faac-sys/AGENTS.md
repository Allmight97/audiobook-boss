# FAAC and FAAD3

Move the pin to a release or current master to fix upstream defects.
Compare the entire vendored slice byte for byte with that commit. Reconcile
build.rs with upstream Meson sources and options, then update the package
version and [shipped source notice](ABB-PROVENANCE.md) together.

Separate COMMON_PREFIX values prevent the linker from sharing one library's
tables. Statistics counters are unsynchronized across handles. The encoder
timing covers LC and HE v1 only. Retain decoder PS, coupling and surround
for third-party audio. For delay changes see [HE timing](../../crates/abb-media-pipeline/src/audio/processor/AGENTS.md).
