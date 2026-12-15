# Engine

- Startup and macOS file-open callbacks have no ambient Tokio runtime.
  Register cancellation under the admission lock before shutdown can
  enumerate tasks. Quit consent covers only the work shown. Await shutdown
  before reusing folders. Lock the cache before abandoned-work cleanup.
- Real Audible runs via abb-dev spend the owner's account. Only on explicit
  request, use the fewest titles and remove its decrypted test state afterward.
- Validate audio inputs at entry and compare canonical paths. Keep provider
  secrets out of host payloads and logs. For remote cover failures log only
  the origin. Log field actions and artwork sizes or formats, never tag
  values or bytes. Keep packet traces at debug.
- Recover poisoned locks so one panic cannot disable later requests.
  Keep private integration proofs in src/test_cases and engine-free helpers
  in abb-test-fixtures. For a busy scheduler hold a real export at its
  output lock (blocked_export.rs).

## External constraints

- reqwest HTTP/3 requires reqwest_unstable. Keyring's async-io backend
  avoids enabling Tokio throughout zbus, which would nest a runtime in
  keepawake's blocking calls.
- IP literals bypass DNS. Resolved addresses carry port zero because
  reqwest substitutes the URL port.
- Terminal canonical mode truncates long Audible sign-in URLs. Restore it
  after reading. A blocked stdin worker can outlive the command.
- Parity uses external FFmpeg and ignores the muxer's encoder tag.
  Permission tests need a file blocking the parent path under root.
  Parallel child processes can briefly inherit flock descriptors.
