# Session

- Begin intents in user order and publish before awaiting I/O. Events and
  replies race, so compare revisions per part. Bind edits to the displayed
  form because imports can change selection mid-keystroke. Clear All cannot
  recycle cover addresses, review IDs, tag tokens or revisions.
- Never await under the session lock. Session may read WorkRuntime under
  lock. WorkRuntime and TitleOutput callbacks may not take the session lock.
  Check removals, saves and waiting writes under lock to exclude concurrent
  reservations. Preview cancellation must exist at admission.
- Keep decisions in SessionState and I/O ordering in runtime. Reloading the
  host must preserve collision reviews and pending restarts.
- A tag save may observe a file mid-write. Preserve resolved plans and
  re-read unresolved ones. PDF saves must publish under the naming and
  directory admitted together.
