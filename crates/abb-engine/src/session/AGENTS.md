# Session

- Begin intents in the order the user acted, and publish before awaiting I/O.
  Events and replies race, so hosts keep the newest revision of each part.
- An edit names the form it was typed in (`binding`), because an import can
  change the selection mid-keystroke.
- Cover addresses, review IDs, tag tokens and revisions only count up. Clear
  All must not reset them, or a late reply could match a new item.
- Lock order: never await while holding the session lock. The session may read
  WorkRuntime under its lock, but WorkRuntime and TitleOutput callbacks must
  never take the session lock.
- Decide removals, saves and waiting writes under the session lock, so no
  export can reserve a file mid-check. Create a preview's cancel token when it
  is admitted, or shutdown can miss it.
- Put decisions in `SessionState` and only I/O ordering in `runtime`.
- A tag save may read a file mid-write. Keep title plans already resolved and
  re-read only unresolved ones. A PDF-only save publishes under the folder and
  naming its admission check saw.
