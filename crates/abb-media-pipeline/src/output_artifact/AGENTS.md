# Output Artifact

- Folder claims are process-wide and recorded in cache (`folder_records.rs`,
  surviving crashes); cleanup removes only empty ABB-created folders below
  their anchor after the last claimant ends.
- Publication, post-export tag saves, metadata Saves, and companion PDF name
  selection hold the target's `file_lock.rs` lock so concurrent writes cannot
  clobber newer outputs.
- Publishing under a new name hard-links staged complete content (atomic,
  never replaces). Any hard-link error except name-taken falls back to an
  empty placeholder plus rename (network/FUSE mounts vary in error codes),
  refusing rename unless the placeholder is still a zero-length regular file.
- Replacement temps hash the final name instead of embedding it so stale-temp
  sweeps remove only that title's temps after a successful publish;
  `replace_file` returns `CrossesDevices` before moving an existing target.
  Staged-source cleanup failure after publish is a retried warning, not a
  failure.
- Audiobookshelf layout rules live in its
  [Book Library Structure](https://audiobookshelf.org/docs/documentation/libraries/book-library/directory-structure/)
  guide (verify real scanner import;
  [Plex Audiobook Guide](https://github.com/seanap/Plex-Audiobook-Guide)
  applies only to that Plex setup).
- Audio resolves output extension before collision review; naming/collision
  take that path and never pick codecs.

## Outside facts

- `file_lock.rs` folds case on macOS/Windows so case-differing names wait on
  each other.
- APFS folds Unicode normalization forms; NFC/NFD collisions must fail, never
  replace.
- Stale-temp sweep in `commit.rs` uses `DirEntry::file_type` (does not follow
  symlinks) so imitating symlinks/folders stay untouched.
