# Settings

- Persist requests, not display state. New fields need a default and a
  saved_settings sample. Get owner approval before mapping old choices.
  A transient read failure must leave the user's file untouched.
- Reserve typing order before debounce so Reset cannot erase a later edit.
  Save the concurrency the scheduler accepted and the defaults shown at
  launch. Use the runtime's single settings snapshot for synchronous reads.
- Only remote Save can move the Indexer connection and its URL-scoped key
  together. Reset leaves credentials scoped to the original server.
