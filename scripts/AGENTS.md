# Build and verification

- `scripts/` holds only the bootstrap and the abb-dev launcher. Put other
  repository tooling in xtask. For CI speed changes cite before/after lane
  times from `.logs/verification/` in the commit.
- Before running a pinned tool directly, or a Cargo command that builds
  FFmpeg, run `eval "$(scripts/setup.sh --print-env)"`. The FFmpeg build
  refuses any libopus but the version `setup.sh` pins.
- Linux links with mold through clang (`.cargo/config.toml`). A RUSTFLAGS
  variable replaces those flags, and GCC before 12 rejects mold.
- Debug logs and launch commands are in [README](../README.md#development).
  Release builds share the installed app's settings, credentials and caches
  unless `ABB_APP_IDENTIFIER` names another identity. Edit a settings file
  only while the app is stopped, because its next save replaces the file.
- Update a dependency by hand only for a concrete reason. Dependabot waits
  5 days so a hijacked release has time to be caught. Give a manual update the
  same wait: `CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE="5 days" cargo update`.
  A security fix may skip it with proof.

## Media test facts

- The FFmpeg command line that media tests run is a separate build from the one
  ABB bundles. Judge ABB's own encoding through `scripts/abb-dev.sh`.
- Only macOS can prove Apple AAC.
- Measure raw ADTS length by decoding, because ffprobe's estimate runs short.
  The corpus tolerance of 0.25 s covers AAC priming at 22.05 kHz.

## Tool traps

- `setup.sh` allows for Homebrew FFmpeg being unlinked, Cursor wrapping
  `core.hooksPath`, and release archives having no `.git`. Keep those branches.
- When bumping `ffmpeg_cli_release` in `setup.sh`, pick a month-end build.
  FFmpeg-Builds deletes daily builds much sooner.
- macOS resolves /tmp through /private/tmp, so canonicalize temp roots before
  comparing them with paths Git prints.
- Cloud sessions can block GitHub GraphQL; `gh api` REST calls still work.
- `gh release view` finds a draft release by its pending tag name even before
  the tag exists.
