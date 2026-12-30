# ABB bundled FAAC and FAAD3

AudioBook Boss statically links the FAAC encoder (libfaac) and the FAAD3
decoder (libfaad3) from
[FreewareAdvancedAudio/faac](https://github.com/FreewareAdvancedAudio/faac),
release 3.1.2, tag `faac-3.1.2` (commit
`fdfc7da3486674b26309b20e7726d945bff96468`). The encoder marks an in-phase
noise band as correlated noise (ISO/IEC 14496-3 4.6.13.3); decoders that
ignore that mark decode the band as before. The license is still
LGPL-2.1-or-later (`upstream/COPYING`). Changelog:
<https://github.com/FreewareAdvancedAudio/faac/blob/faac-3.1.2/ChangeLog>.

`upstream/` holds that release's portable library sources listed in
`libfaac/meson.build`, `libfaad/meson.build`, and `common/meson.build`, their
headers, the public `include/faac.h` and `include/faad3.h`, and the license,
unmodified. The command-line tools, SIMD sources, tests, and upstream build
files are omitted. `build.rs` compiles these sources with HE-AAC (SBR) and
dynamic range control support in both libraries, parametric stereo in the
decoder only, the encoder limited to two channels and the decoder to eight,
and `PACKAGE_VERSION` set to 3.1.2.

## License and source

FAAC and FAAD3 are licensed under LGPL-2.1-or-later; see `upstream/COPYING`.
Each ABB release's source archive on
[GitHub Releases](https://github.com/Allmight97/audiobook-boss/releases)
contains this source and ABB's build scripts. To use a modified FAAC or FAAD3,
edit `vendor/faac-sys/upstream/` in that source. On an Apple Silicon Mac
running macOS 27 or later, run `bash scripts/setup.sh` and
`cargo xtask bundle --release --dmg`. The rebuilt app and DMG land in
`target/release/bundle/`.
