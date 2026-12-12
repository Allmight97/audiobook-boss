# Metadata core

- CUE `INDEX 00` is the pregap, not chapter start; `parse_cue` takes
  `INDEX 01`.
- `MetadataIntentPatch`'s `comment`, `track`, and `disk` are provenance
  fields: normal saves keep them; only explicit intent edits or clears them.
