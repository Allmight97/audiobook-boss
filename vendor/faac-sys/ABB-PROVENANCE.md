# ABB bundled FAAC and FAAD3

AudioBook Boss statically links the FAAC encoder (libfaac) and the FAAD3
decoder (libfaad3) from
[FreewareAdvancedAudio/faac](https://github.com/FreewareAdvancedAudio/faac),
commit `cbe4967a5946e9d144afa4a88706201981c3818f` on `master`. That commit's
`meson.build` still declares version 3.0.1. It is the unreleased work after
tag `faac-3.0.1` (`abe837f95ef10b4c51eb5b4c7723ab5530d3c4e0`). The encoder
marks an in-phase noise band as correlated noise (ISO/IEC 14496-3 4.6.13.3);
decoders that ignore that mark decode the band as before. The license is
still LGPL-2.1-or-later (`upstream/COPYING`). Changelog:
<https://github.com/FreewareAdvancedAudio/faac/blob/cbe4967a5946e9d144afa4a88706201981c3818f/ChangeLog>.

`upstream/` holds that commit's portable library sources listed in
`libfaac/meson.build`, `libfaad/meson.build`, and `common/meson.build`, their
headers, the public `include/faac.h` and `include/faad3.h`, and the license,
unmodified. The command-line tools, SIMD sources, tests, and upstream build
files are omitted. `build.rs` compiles these sources with HE-AAC (SBR) and
dynamic range control support in both libraries, parametric stereo in the
decoder only, the encoder limited to two channels and the decoder to eight,
and `PACKAGE_VERSION` set to 3.0.1.

## License and source

FAAC and FAAD3 are licensed under LGPL-2.1-or-later; see `upstream/COPYING`.
Each ABB release's source archive on
[GitHub Releases](https://github.com/Allmight97/audiobook-boss/releases)
contains this source and ABB's build scripts. To use a modified FAAC or FAAD3,
edit `vendor/faac-sys/upstream/` in that source. On an Apple Silicon Mac
running macOS 27 or later, run `bash scripts/setup.sh` and
`cargo xtask bundle --release --dmg`. The rebuilt app and DMG land in
`target/release/bundle/`.
