# Engine

- The engine creates no Tokio runtime. A host enters one before calling a
  method that spawns. An OS callback, such as the keep-awake error, may arrive
  outside it.
- `Engine::start` locks the cache folder before it cleans up abandoned work,
  so a second engine never deletes live exports or downloads.
- Admit a task and register its cancel handle under one lock, or shutdown can
  miss it. Await `Engine::shutdown` before exiting or reusing its folders.
  Quitting may stop only the work the user was shown and agreed to stop.
- `scripts/abb-dev.sh audible` spends the owner's Audible account. Run it only
  on explicit request, for the fewest titles, then delete its state folder,
  which holds decrypted audiobooks.
- Validate input audio paths on entry (`validate_input_audio_path`) and
  compare canonical paths.
- Keep provider-private details out of host payloads. A failed remote cover
  logs only its origin. Keep per-packet traces at debug.
- When a test needs a busy scheduler, hold a real export at its output lock
  (`crates/abb-engine/src/test_cases/support/blocked_export.rs`).

## Outside facts

- reqwest's HTTP/3 needs the `reqwest_unstable` flag and does not fall back to
  HTTP/2 when a network blocks UDP, so it stays off.
- The Linux keyring uses the async-io backend. Its Tokio backend would switch
  on Tokio for all of zbus, and keepawake's blocking calls would then start a
  runtime inside a Tokio worker.
- A URL whose host is an IP address skips the DNS resolver, so check the
  parsed host as well. Resolved addresses carry port 0 because reqwest
  substitutes the URL's port.
- A terminal in canonical mode cuts off long lines, including the Audible
  sign-in URL. abb-dev turns that mode off to read the URL and restores it
  afterward. A blocked stdin read can outlive the command.
- `abb-dev parity` reads outputs with an external FFmpeg so it shares no code
  with ABB, and ignores the encoder tag because that only names the muxer.
- Child processes started by parallel tests briefly inherit `flock`
  descriptors, so a released lock can look held for a moment.
