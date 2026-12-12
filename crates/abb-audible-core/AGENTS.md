# Audible core

- FFmpeg's MP4 demuxer applies AAXC keys only to major brand `aaxc` and AAX
  activation bytes only through an `adrm` box in `stsd`; other files open
  undecrypted (`protected_file.rs`, `demuxer_options.rs`).
- Title lookup replies hold the book under `item` or `product`;
  `title_metadata.rs` reads only that so a series entry's `title` never names
  the book.
