# Working Session

- Hosts keep the newest `SessionUpdate` part by revision (replies and
  `EngineEvent::Session` can arrive in either order). Emit
  `EngineEvent::Session` before awaiting file/network I/O so mid-intent
  attaches see the update. Call `begin` in user action order so immediate
  effects match.
- `SetField` and `SetFieldAction` carry the displayed form `binding` because
  an import can switch selection mid-keystroke.
- Cover revisions count session-wide without dropping entries
  (`cover_address.rs`) so no address names two images; tag-cache tokens,
  revisions, and `review_id` stay monotonic across Clear All.
- Lock order: never hold the session state lock across an await; session may
  read `WorkRuntime` (`sources_in_use`, `sources_held`) under the state lock,
  and `WorkRuntime`/`TitleOutput` callbacks never take the session lock.
- Gate removals, save plans, and waiting-write clears under the state lock so
  no submission reserves a file mid-check. Create preview cancel tokens in the
  admission turn so shutdown and preview cannot race.
- Place new rules in the owning `state/` child tested via `Desk`
  (`state_tests.rs`, sequence laws in `state/sequence_tests.rs`); put code in
  `runtime.rs`/`runtime/` only to order intents against I/O. `Desk` calls
  `SessionState` steps directly and never duplicates status or counts.
- Session owns collision review, restart offers, and the restart queue so a
  reloaded frontend cannot release file work.
- Tag Save keeps resolved title plans resolved (re-reading unresolved ones in
  case fingerprinting saw a mid-write file). PDF-only saves publish under the
  same live output folder/naming their admission check read.
