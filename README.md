# AudioBook Boss™

**Personal audiobook management for power users.**

Convert, tag, and organize your audiobook library with metadata for Audiobookshelf, Plex, and Apple Books.

## What it does

- **Batch convert** MP3/M4A/M4B/AAC/WAV/FLAC/MKA to optimized M4B audiobooks
- **Title stacks** — Group ordered source files into one tagged audiobook with chapters, alongside independent titles.
- **Audible acquire** — sign in, browse the library, and decrypt AAX/AAXC titles with the bundled FFmpeg
- **Audio choices** — Default to AAC/M4B, keep original audio when the selected output supports it, or choose Opus in M4A/MKA. Edit one title or a selected group; set defaults for future imports in Settings. Tags, artwork, chapters, and library folders still update when audio passes through. Opus direct playback and chapter navigation depend on the library and player.
- **Smart metadata** — series, narrator, cover art with Audiobookshelf/Apple Books dual-write compatibility
- **Parallel processing** with real-time progress and per-job cancellation
- **Metadata lookup** — search online databases and apply results in batch
- **Drag & drop** workflow — import files, edit tags, process, done

[Download latest release →](https://github.com/Allmight97/audiobook-boss/releases) for Apple Silicon Macs on macOS 13 or later. On Linux, build from source.

## Build from source

```bash
# Installs everything except rustup and Homebrew.
bash scripts/setup.sh

# Runs a debug build of the GPUI app with bundled FFmpeg, under this checkout's dev identity.
cargo xtask dev
```

Requires: macOS (Apple Silicon) or x86_64 Ubuntu 22.04 or newer (X11 or Wayland with Vulkan), and Rust (rustup). macOS also needs Homebrew. App, test, and release builds use **bundled FFmpeg**. Setup also installs a separate FFmpeg command line, which only the real-media tests use.

## Audio choices

Choose the output encoder and input decoder independently. Auto
selects Native NMR; Apple AAC (macOS only) and bundled FAAC are explicit choices.
Native AAC uses the bundled NMR coder with a numeric target and speed control.
Apple AAC uses a numeric target. Bundled FAAC offers Auto, AAC-LC, and HE-AAC v1
profiles with ABR or VBR. FAAC defaults to profile Auto and ABR; the shared
target defaults to 65 kbps, and sample rate/channels retain their Auto behavior.
FAAC chooses Auto’s profile from the requested output settings when encoding
opens: HE-AAC v1 when the bitrate per channel suits HE at the output rate (for
example 64 kbps stereo at 32, 44.1, or 48 kHz), otherwise AAC-LC. VBR offers Q50, Q100, and Q200; size varies
with the audio, so use ABR for a bitrate target. Explicit HE supports 32, 44.1,
and 48 kHz; Auto and LC also support the other available output rates. Saved
HE/ABR preferences retain that intent.

Settings → Decoding chooses the AAC input decoder independently of the output
encoder. Auto selects a compatible FFmpeg decoder per file, including Apple's
`aac_at` on macOS. FAAD3 selects the bundled decoder for AAC-LC, HE-AAC v1/v2,
and ADTS with up to eight channels, which the output setting then downmixes;
other AAC profiles, including xHE-AAC, keep Auto. The choice is saved between
launches. `vendor/faac-sys/ABB-PROVENANCE.md` names the bundled FAAC and FAAD3 source. A failed FAAD3 decode is
reported without switching decoders.

ABB preserves gapless timing on re-import of its FAAC HE files and accounts
for SBR decoder delay on third-party HE files with valid iTunSMPB.

## Unattended work

Settings → Power enables **Keep computer awake while working** by default. It
prevents idle sleep on macOS and Linux during encoding, Audible acquisition,
Indexer handoff, and metadata saves, while allowing display sleep. Turning it
off takes effect during active work. Leaving ABB open and idle does not prevent
sleep; manual sleep, lid closure, and low-battery sleep remain controlled by the
operating system.

## Development

While working, run only the tests that prove the change in hand, or one lane
such as `cargo xtask verify core`. To see which lanes cover a file, run
`cargo xtask plan --explain <path>`.

Every push runs `cargo xtask verify --changed origin/main` through the
pre-push hook that `bash scripts/setup.sh` installs. The hook judges the pushed
commit, so it refuses a push while files its lanes read are uncommitted. GitHub
CI only tests the Linux lanes a push to main affects, checks advisories daily,
and publishes releases.

Debug builds log to `.logs/app/abb.log`. Running `cargo xtask dev` also
captures stderr in `.logs/app/native.log`. Set `RUST_LOG=info` to also record each
export's encoder details. For a headless session with
separate state, run `bash scripts/abb-dev.sh --help`.

Linux is a tested target.
A saved Audible sign-in and indexer key go to the desktop secret service when
one is running, so they survive a reboot. With no secret service, they last
until the next restart, and the account view says sign-in will not be
remembered
([#557](https://github.com/Allmight97/audiobook-boss/issues/557)).
Windows has no native build. The plan is to run ABB under WSL, which
[#557](https://github.com/Allmight97/audiobook-boss/issues/557) has yet to prove.

### Install a local build

On Apple Silicon Macs, the installer replaces an existing GPUI build at
`/Applications/AudioBook Boss.app` without prompting. It refuses to replace
the earlier Tauri app. To keep that build, rename it or move it aside before
installing the new one.

```bash
cargo xtask bundle --install               # release build, verify, install
cargo xtask bundle --install --skip-build  # install the already-built bundle
```

`cargo xtask bundle --debug` packages a checkout-specific app. To build a
release DMG on Apple Silicon with macOS 27 or later, run
`cargo xtask bundle --release --dmg`. The output is in `target/release/bundle/`.

### Rebuilding bundled codecs

The app includes license and source notices. Start from the matching release
source archive and follow the [FAAC and FAAD3](vendor/faac-sys/ABB-PROVENANCE.md),
[FFmpeg](vendor/ffmpeg-sys-next/ABB-PROVENANCE.md) and
[Opus](vendor/opus/ABB-PROVENANCE.md) build instructions.
`cargo xtask bundle --verify-rebuild` checks setup and bundle assembly from an unpacked source archive without Git.

## Docs

- Why the landing, CI, and review policies are what they are: [docs/DECISIONS.md](docs/DECISIONS.md)
- Claude on GitHub (tokens, workflows, review triggers): [docs/claude-on-github.md](docs/claude-on-github.md)
- Release history: [CHANGELOG.md](CHANGELOG.md)
- Architecture: the crate tiers are checked by [crates/xtask/src/checks/tiers.rs](crates/xtask/src/checks/tiers.rs); agent rules start at [AGENTS.md](AGENTS.md)
