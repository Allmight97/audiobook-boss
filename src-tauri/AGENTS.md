# Tauri Host

- Product rules stay in `abb-engine`; add new host needs to the engine's host
  interface. A new user action is an engine intent variant, not a new command,
  unless it needs a host capability (`open_preview_output` stays a command so
  the webview never names a path to open, returning `Rejected` on failure so
  its update still applies).
- The webview can deliver requests out of order, so the frontend numbers each
  session and settings intent and `intent_order.rs` runs them in order.
- Covers never cross IPC as bytes: `src/lib/tauri/coverSrc.ts` turns an engine
  cover address into an `abb-cover` URL served by `cover_protocol.rs` on a
  background task (the scheme handler runs on the webview thread).
- `log_file.rs` writes `abb.log` per Tauri identifier (Finder launches have no
  stderr; dev builds must not touch the installed app's log) and appends so a
  second copy keeps a running copy's log.
- Tauri runs `RunEvent::Opened` on the main thread with no Tokio runtime and,
  on cold launch, before `setup`; `opened_files` blocks on the async engine
  call and queues paths until startup finishes.
- `Quit` and `FrontendLink` are managed before the engine starts so the
  second-copy exit path and hidden-webview commands never panic. Process exit
  skips `Engine::shutdown` only on Quit Now or Quit Anyway with unsaved
  settings; `QuitPhase` holds re-entrant quit/close requests.
- Tauri's default Quit menu item calls AppKit `terminate:` with no holdable
  event, so on macOS `take_over_quit_item` replaces it. Dock Quit and logout
  still hit `terminate:` (tao lacks `applicationShouldTerminate:`), where
  `settle_unheld_exit` runs shutdown without prompting.
- After a new command or engine behavior change, run `bun run bindings:generate`
  to update `src/lib/generated/` and recorded fixtures. Pin machine-varying
  values in `pin_machine_values` (checked on macOS and Linux); name a title in
  `scenarios.json` only after importing it.
- In `commands/session_invoke_tests.rs`, send numbered intents in order: a gap
  stalls for `MISSING_INTENT_WAIT` and rejects the number as late.
- Automated tests never run window, menus, quit, or macOS Open With. Verify a
  host change or release on a real build: Cmd+Q and close with an export
  running; Cmd+Q twice idle; Open With closed and running; second copy; cover
  display; native folder picker; and (when Indexer changed) Grab with
  qBittorrent stopped.

## Outside facts

- `events.rs`: Rust's orphan rule forbids implementing `tauri_specta::Event`
  for an engine type, so each payload gets a host wrapper type.
- Bindings export uses `BigIntForbidden` because JS numbers are exact only up
  to 2^53 - 1. Mark ABB-bounded integers `specta_typescript::Number`; external
  provider integers cross as `JsSafeU64`/`JsSafeI64` from
  `abb-remote-source-core`. Floats may use `Number` only when Rust keeps them
  finite.
- `ipc_contract.rs` calls `.disable_serde_phases()` because `tauri-specta`
  otherwise splits every `Option<T>` type into `*_Serialize`/`*_Deserialize`
  unions.
- Native dialogs select files and folders only; render session questions from
  snapshots because a native dialog cannot be dismissed if the frontend
  reloads.
