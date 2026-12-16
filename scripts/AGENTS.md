# Build and verification

- Keep CI planning std-only. CI compiles it before Cargo setup. Put other
  repository tooling in xtask. For CI speed changes cite before/after lane
  times from `.logs/verification/` in the commit.
- For direct tool invocations, including Cargo builds of FFmpeg, use
  `eval "$(scripts/setup.sh --print-env)"`. The FFmpeg build refuses any
  libopus but the version `setup.sh` pins.
  RUSTFLAGS replaces Cargo's Linux linker flags. GCC before 12 rejects mold.
- Debug logs and launch commands are in [README](../README.md#development).
  Release builds share the installed app's settings, credentials and caches
  unless isolated with ABB_APP_IDENTIFIER. Edit settings only while stopped
  because the next save replaces the file.
- The fixture CLI differs from the bundled encoder. Homebrew lacks NMR and
  FFmpeg 6 reads edit lists and Opus pre-skip differently. Use macOS for
  Apple AAC. For raw ADTS measure decoded duration because ffprobe estimates
  short. The corpus tolerance covers AAC priming at 22.05 kHz.
- Manual dependency updates need a concrete reason. Consider Dependabot's
  cooldown because Cargo has none. Security fixes may bypass it with proof.

## Tool traps

Homebrew FFmpeg may be unlinked and print its version to stderr. Linux
FFmpeg daily archives expire sooner than month-end builds. BSD sed treats
`\?` literally. Cursor can wrap core.hooksPath. Release source archives
lack Git metadata. macOS resolves /tmp through /private/tmp.

Cloud sessions can block GitHub GraphQL. A draft release is discoverable
by pending tag name even before the tag exists.
