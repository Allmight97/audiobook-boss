# Output safety

- Hold the target's one lock for publishing, tag saves and choosing a PDF's
  name.
- The audio plan fixes the file extension before collision review. A
  collision never authorizes replacement. APFS treats NFC and NFD spellings
  as the same name, so that is a collision too.
- Publish a new name with a hard link. Network and FUSE mounts report
  hard-link failures inconsistently, so the fallback renames over an empty
  placeholder, and only while it is still the empty regular file ABB created.
- Folder claims outlive a job and survive crashes. After the last claim ends,
  remove only empty folders ABB created below their anchor.
- Sweep only the published title's own temporary files, and do not follow
  symlinks that imitate them. A cleanup failure after publishing is a warning
  that is retried.
- Check layout changes with a real import against the
  [Audiobookshelf layout](https://audiobookshelf.org/docs/documentation/libraries/book-library/directory-structure/).
  The [Plex guide](https://github.com/seanap/Plex-Audiobook-Guide) applies
  only to that setup.
