# Work runtime

- `TitleCancel::Offered` alone decides whether one title can be cancelled. A
  missing start time means unknown; do not estimate it.
- Change an operation's live handle and snapshot under one lock, and notify
  after releasing it. `TitleOutput::end` calls a listener that takes the lock.
  Notifications can therefore arrive out of order, so compare revisions.
- The concurrency lock can clear after an operation's last event, so publish
  that change separately (`follow_concurrency_lock`).
- Cleanup continues after the last progress event. Only `terminalize` ends an
  operation. Prune finished operations by finish order, so a long job that
  just ended stays visible.
- Metadata saves match progress by input index and carry no job ID, so they
  cannot match an export's events.
