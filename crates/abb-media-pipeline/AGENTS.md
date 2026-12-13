# Media pipeline

- Owns audio, metadata, processing, execution, and output artifacts; knows
  nothing of sessions, settings, providers, HTTP, or credentials
  (`cargo xtask check tiers` enforces this). Hosts reach it only via `abb-engine`
  re-exports.
- Logging, lock-poisoning, and test-helper rules in
  `crates/abb-engine/AGENTS.md` apply here too.
- Callers request a metadata outcome; metadata picks MP4 vs FFmpeg handling
  from the actual media. Diagnostic records never change an operation result.
- `power::PowerManager` holds idle sleep off via macOS power assertion or
  Linux logind inhibitor (logging and continuing without D-Bus). Active
  processing/acquisition holds `ActiveWork` after scheduler wait through final
  writes and cleanup; opening ABB and browsing do not.
- Private media proofs live under `src/test_cases`; `abb-engine` tests build
  fixtures through this crate's public API.
