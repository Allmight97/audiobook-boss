# Output safety

- Use one target lock across publication, tag saves and PDF naming. The
  audio plan fixes the extension before collision review. APFS can treat
  NFC and NFD as the same name. A collision never authorizes replacement.
- Network and FUSE mounts vary in hard-link errors. Only rename over an
  intact empty regular placeholder we created. Never follow mimicking
  symlinks during cleanup.
- Folder claims outlive individual jobs and can survive crashes. Remove only
  empty ABB-created folders below their anchor after the last claimant.
  Sweep only the published title's temps. Cleanup failure after publication
  is a retried warning.
- Verify actual scanner import against [Audiobookshelf layout](https://audiobookshelf.org/docs/documentation/libraries/book-library/directory-structure/).
  The [Plex guide](https://github.com/seanap/Plex-Audiobook-Guide) applies
  only to that setup.
