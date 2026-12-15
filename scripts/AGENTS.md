# Scripts

## Proof

- `scripts/golden-path/run.sh corpus` runs only when `ABB_CORPUS_DIR` names a
  folder (the owner's audiobooks) and works only on copies.
- CI sets `ABB_FILE_SIZE_BASE` to the PR base or push parent because a
  checkout makes the index and HEAD the same commit.
- A change to CI or validation speed quotes before/after numbers from
  `bun run ci:timing` in its commit message.
- `bun scripts/bench-metadata.ts` measures local/SMB metadata save timings and
  verifies `mdat` SHA-256 digests on temporary copies.
- `bun run app:build:test` builds a debug bundle under this checkout's dev
  identity. Write its `settings.toml` before launching, never while running:
  the engine reads settings once at start and its next save replaces the file.
- Before asking the owner for pasted terminal output, read
  `.logs/tauri-dev-summary.md`, then `.logs/tauri-dev.log`, from
  `bun run app:dev:log`.

## Traps

- Select Rust packages with `-p` so Cargo workspace discovery does not pull
  unrelated binaries.
- Each git worktree holds its own `target/`; remove finished worktrees.
- Linux links with `mold` through `clang` (`.cargo/config.toml`; GCC < 12
  rejects `-fuse-ld=mold`). A `RUSTFLAGS` env var replaces that config's flags.
- Clippy still typechecks `ffmpeg-sys-next` after a build because Cargo treats
  check and build as separate units.
- Direct Cargo or upstream Tauri CLI launches bypass `scripts/tauri.ts`'s
  per-checkout dev identity. A release build with `custom-protocol` (such as
  upstream `tauri build`) shares the installed app's settings, credentials,
  and caches unless given its own identifier.

## Script & Dependency Rules

- Oxfmt skips Markdown, YAML, and TOML so it does not rewrite `vendor/`
  sources or hand-wrapped guidance.
- Update `bun.lock` in place at `lockfileVersion` 1: Dependabot's Bun updater
  rejects version 2, which Bun 1.4+ writes from scratch.
- Manifest ranges stay compatible; exact pins are for prereleases,
  cross-version boundaries, synchronized families, and vendored/provenance
  dependencies (reasons enforced by `scripts/check-known-mistakes.ts`).
- Fresh Bun resolutions and Dependabot wait 5 days for supply-chain safety;
  Cargo has no age gate, so review manual `cargo update` for that risk. A
  security fix may skip the wait with focused proof. An owner-approved early
  Python tool release goes in `--exclude-newer-package` with a removal date.
- Update a direct dependency only for a concrete trigger in the touched owner.

## Environment & Outside Facts

- Setup cannot install `rustup` or Homebrew; without root/sudo, Linux frontend
  setup skips `shellcheck`.
- `.githooks/pre-commit` runs formatters and lints on staged files only so
  commits stay fast; CI runs full lanes.
- Run `eval "$(scripts/setup.sh --print-env)"` before calling `bun` or `uvx`
  directly in agent shells; do not copy its tool lookups into callers.
- The FFmpeg CLI media tests spawn is not ABB's encoder (Homebrew's lacks the
  NMR coder); run ABB's bundled FFmpeg through `scripts/abb-dev.sh`. Distro
  FFmpeg 6.x decodes edit lists and Opus pre-skip differently (readback
  artifact, not a regression). Linux cannot prove Apple AAC (`apple` lane runs
  on macOS).
- `setup.sh`: Homebrew FFmpeg prints `-version` on stderr and may be unlinked
  (setup reads the formula prefix). FFmpeg-Builds appends `-YYYYMMDD`, keeps
  dailies 14 days and month-ends 2 years. Uses `awk` because BSD `sed` reads
  `\?` literally. Fetches Bun from GitHub releases (some agent networks block
  `bun.sh`). `setup.sh rust` mirrors pinned FFmpeg source for offline runs and builds
  static libopus 1.6.1 beside the tools directory. `--print-env` exports
  `PKG_CONFIG_PATH`, `ABB_OPUS_VERSION`, `ABB_OPUS_SHA256`, and
  `ABB_OPUS_PREFIX` from that pin. CI and release jobs copy the version into
  the job env, and they cache the prefix so a later job skips the build.
  Cursor cloud wraps `core.hooksPath` in `.cursor-original-hooks-path`.
- `check-file-size.mjs`: git resolves symlinks in repo root (macOS `/tmp` is
  `/private/tmp`).
- `check-rust-complexity.sh` raises lizard's length limit because lizard can
  misread function ends. `check-workflows.sh` runs zizmor `--offline`.
- `dev-tauri-log.sh`: drain signal is the tee exit-status file (written by
  rename, awaited <=10 s, never `wait` because bash 5.3 returns 127 in an EXIT
  trap after SIGINT). Tee runs with `-i` because Ctrl-C hits the process group
  and `trap '' INT` inside process substitution does not reach tee.
- `tauri.ts`: Bun 1.4 does not pass `process.env` changes to native `getenv`,
  so it spawns `node_modules/.bin/tauri` to pass `ABB_BUILD_REVISION`
  (`knip.json` ignores `@tauri-apps/cli` for that path). Parent ignores SIGINT
  and forwards SIGTERM/SIGHUP because Bun exits on SIGINT immediately.
- `ffmpeg-upstream.ts` uses `gh api` REST only (cloud sessions block GraphQL).
- `github-release.sh`: a draft release has no tag until published, yet
  `gh release view <tag>` finds it by that pending tag name.
- `golden-path/features/corpus.sh` measures raw ADTS length by decoding
  (ffprobe estimates ~1.1% short); its 0.25 s tolerance covers 2112 AAC
  priming samples at 22.05 kHz.
