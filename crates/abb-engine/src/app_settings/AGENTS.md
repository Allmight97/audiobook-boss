# Settings

- Save what the user asked for, not display state. A new field needs a default
  and a `saved_settings/` sample. Get owner approval before mapping an old
  choice to a new one.
- A failed read may be temporary, so leave the user's file untouched.
- Typing in the naming template saves after a pause. Reserve its place in the
  save order when the user types, so Reset cannot erase a later edit.
- Save the concurrency the scheduler accepted, not the one requested. Defaults
  pinned at launch must match what the screen shows.
- Synchronous readers use the runtime's one settings snapshot.
- Only the remote Save changes the Indexer connection
  (`set_indexer_connection`), because it moves the API key with the server
  URL. Reset leaves the key stored under the old URL.
