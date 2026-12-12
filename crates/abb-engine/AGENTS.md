# Engine

- `Engine::start` is synchronous with no Tokio runtime; async methods use the
  host's runtime (`open_audio_files` is async so the macOS opened-files thread
  supplies one).
- `Engine::start` locks its cache folder before abandoned-work cleanup runs,
  so a second engine never deletes live exports or downloads.
- Add host needs to `EngineConfig`, `EventSink`, or `Engine`; never reach host
  types. Hosts await `Engine::shutdown` before exiting or reusing folders;
  quit never stops work the user was not asked about. Task admission and
  shutdown share one lock so cancellation handles register before shutdown
  enumerates work.
- `abb-dev` uses its own identity and state folder, away from app settings and
  credentials. Run `scripts/abb-dev.sh audible` only when asked, for the
  fewest titles (spends the owner's account), then delete its state folder
  (holds decrypted audiobooks).
- Keep provider-private details out of other owners, logs, and host payloads.
  Log transitions/cleanup at their owners; a cover failure names only its
  remote origin; metadata diagnostics log field actions and cover
  sizes/formats, never tag values or artwork bytes; per-packet tracing stays
  debug.
- Take locks that guard atomic state with `PoisonError::into_inner` so one
  panic does not fail every later call.
- Validate input audio paths on entry (`validate_input_audio_path`) and
  compare canonical paths.
- Private engine proofs live under `src/test_cases` (`tests/all_tests.rs`
  proves only `abb-dev`); shared engine-free test helpers live in
  `abb-test-fixtures`. Tests needing a busy scheduler use a real export held
  at its output lock (`test_cases/support/blocked_export.rs`).

## Outside facts

- `Cargo.toml` reqwest keeps HTTP/3 off (needs `reqwest_unstable`, no
  fallback: seanmonstar/reqwest#2303).
- `Cargo.toml` keyring uses `rt-async-io-crypto-rust` on Linux because zbus's
  tokio feature is crate-wide and `keepawake`'s blocking bus calls would start
  a runtime inside a Tokio worker.
- `cover_source.rs`: IP-literal hosts bypass the resolver (judge from the
  parsed host); resolved addresses carry port 0 because reqwest substitutes
  the URL port.
- `metadata_lookup/providers/openlibrary.rs`: Open Library has no narrator or
  duration data.
- `abb-dev audible`: canonical terminal mode drops lines past 1024 bytes
  (shorter than the sign-in URL), so reading turns canonical mode off and
  exits after restoring the terminal so a blocked stdin read does not hang
  shutdown.
- `abb-dev parity` reads outputs with external `ffmpeg`/`ffprobe` (sharing no
  code with `abb-ffmpeg`) and ignores the `encoder` tag (muxer name only).
- Root ignores permission bits, so write-failure tests put a regular file at
  the parent path; under uid 0, `tests/all_tests.rs` runs unprivileged from a
  copy beside the book because that user cannot traverse `/root`.
- `test_cases/integration_session_desk.rs`: child processes from parallel test
  threads briefly inherit `flock` descriptors until `exec` (~1 ms).
