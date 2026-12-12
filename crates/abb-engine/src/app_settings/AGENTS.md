# App Settings

- Session defaults share the settings turn. Template typing reserves its turn
  immediately and writes after `TEMPLATE_PAUSE` only while `LatestEdit` is
  current; `EditStamp` lets Reset apply only when counts match so screen and
  disk agree across turn orderings.
- `JobRegistry` accepts concurrency changes before settings records the
  settled count; pinned-default launches apply immediately so later saves
  start from on-screen values.
- Sync-read settings read from the single `Arc<AppSettings>` replaced by
  `apply_to_runtime`, not another cell.
- Only remote UI Save changes Indexer URL and categories
  (`set_indexer_connection`, no `SettingsIntent`) because the same Save moves
  the API key; Reset leaves the key under the old URL.
- `storage.rs` keeps saved shapes separate from IPC types and preserves user
  choices across releases: changes that remove or narrow saved values must
  keep every `saved_settings/` sample loading (or map old values with owner
  approval); new fields need a default and a sample.
- A damaged unit resets alone, rewriting the file only on the next user save.
  Unreadable settings files are set aside via hard link (fails if target
  exists, unlike rename).
- Store request-shaped settings only (no display state); runtime owners
  validate persisted paths before I/O.
