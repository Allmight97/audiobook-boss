# WorkRuntime

- A live child's `TitleCancel::Offered` is the sole authority for title cancel
  (Work Center adds only `titles > 1`).
- Missing `ChildEnd::started_at_ms` means unknown; never derive it from logs
  or batch duration.
- One lock guards each operation's snapshot and live record: insert both
  together on acceptance and remove the live record while writing the terminal
  snapshot. Stamp `revision` under the lock before mutating.
- Run `TitleOutput::end`, event emission, and `on_finished` outside the lock
  (`TitleOutput::end` calls a listener that takes the lock). Because emission
  is unlocked, hosts keep the newest snapshot per operation and highest
  revision order.
- `follow_concurrency_lock` publishes an update whenever `concurrency_locked`
  changes so the lock can clear after an operation's last update.
- Metadata-save children match progress by `input_index` with no `job_id` so
  they do not cross-match in `apply_progress_event`.
- Prune terminal operations by terminalization order so a just-finished long
  run survives.
- Only `terminalize` transitions an operation to terminal status, never a
  progress event (cleanup ends after the last progress event).
- `title_cancel_requested` is not a `work_operation` record because
  `scripts/dev-log-analysis.ts` validates `work_operation` as lifecycle truth.
