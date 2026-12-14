# Opus build provenance

ABB uses FFmpeg's libopus encoder and statically links libopus 1.6.1. The bundled
FFmpeg build records the package version and archive content hash in
`abb-build-inputs`; replacing the archive invalidates the cache.

Upstream: https://opus-codec.org/ and https://github.com/xiph/opus.
`scripts/setup.sh rust` builds static libopus 1.6.1
(`https://downloads.xiph.org/releases/opus/opus-1.6.1.tar.gz`, SHA-256
`6ffcb593207be92584df15b32466ed64bbec99109f007c82205f0194572411a1`)
with upstream's default configure, which leaves DRED, deep PLC, and OSCE off.
The build refuses any version other than `ABB_OPUS_VERSION`, which
`--print-env` exports from `opus_version` in `scripts/setup.sh`. The accompanying BSD license is that
tarball's `COPYING`. Opus's patent grants are at https://opus-codec.org/license/.
The linked library's license and this provenance file ship in app resources.
No Opus implementation source is copied into ABB.

`--print-env` puts that archive's pkg-config directory first. CI and release
jobs copy `PKG_CONFIG_PATH` and `ABB_OPUS_VERSION` into the job environment, so
the DMG links this archive rather than another libopus on the runner. M4A and Matroska playback compatibility is a separate client
concern from libopus availability.
