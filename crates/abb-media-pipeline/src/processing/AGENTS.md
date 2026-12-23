# Processing

- A refused preflight must leave no files or folders behind.
- Run disk checks and output-lock waits off the async workers.
- `ActiveRun` holds admission across the gaps between titles, so a concurrency
  change cannot split a run.
- Report a title finished only after folder cleanup and `TitleOutput::end`.
- If a tag write or PDF fails after publishing, warn; the export stays
  published.
