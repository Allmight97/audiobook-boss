# Metadata

- `ffprobe -show_format` merges freeform names differing only in case; only
  atom-level readback proves both series families exist.
- Apple movement tags (`MVNM`/`MVIN`) are not ABB's series mechanism (product
  decision; changing needs player evidence and owner yes).
- Audiobookshelf reads its documented
  [File Metadata](https://audiobookshelf.org/docs/documentation/libraries/book-library/directory-structure/#file-metadata)
  subject to
  [local priority](https://audiobookshelf.org/docs/documentation/libraries/book-library/book-metadata/#local-metadata-priority-order).
  Report file proof separately from player/scanner import proof.
- Real file saves go through `save_metadata_intent` so series validation sees
  source tags. MP4-family tag truth never depends on a bare remux (FFmpeg's
  mov muxer drops series/freeform/sort keys): `finish_artifact_tags` rewrites
  MP4 tags via `mp4::write_metadata` after every mux.
- Save safety (`write_strategy.rs`, `journal.rs`): CoW (`cow_clone`),
  multi-link, or non-MP4 saves verify a sibling copy and swap atomically;
  single-link non-CoW surgical MP4 updates take an exclusive `flock` (falling
  back to sibling copy when unsupported), journal SHA-256 pre-images, verify
  `mdat` integrity, and roll back any prior journal before reads or saves.
- `tag_support::refuse_unholdable_edits` fails edits the container cannot
  store. Remux read loops stop only at EOF (other errors fail rather than
  truncating).
- MP4 remux preserves `encoder` (`encoding_tool`) and edit-list-hidden access
  units (needed for FAAC HE recognition and delayed tails). Matroska pictures
  write as attachments (muxer drops attached-picture streams).
- Muxers refuse unsized pictures and bundled FFmpeg decodes JPEG only, so
  `cover_art::format::picture_dimensions` parses headers; MP3 Save with a
  JPEG XL cover fails cleanly (no JXL bit-reader).
- Inherited odd series tags never block unrelated edits, but touched series
  edits must round-trip. Sinks write in op order (FFmpeg dict replacement
  moves the last entry into the slot).
- Unreadable source covers drop with a warning; user-chosen covers fail the
  title. Convert covers only in `prepare_output_cover_art` and engine
  `cover_source.rs`. MP3/FLAC require stream `comment` = `Cover (front)` or
  muxers write type 0 "Other".
- Save preserves album sort unless changed; processing writes only derived
  album sort (preserving book-number fractions). `reader.rs` still reads
  legacy `sort_album` TXXX on MP3.
- Cover readers offer pictures in file order to `CoverChoice` with no extra
  rule. Thumbnail readers bound allocations before demux/decode (FFmpeg open
  can read whole pictures before size checks; unknown non-MP4 returns none).
- Prove cross-layer metadata policy through the production planner and read
  output files (plus confirm source tags stay untouched).
  `crates/abb-media-pipeline/tests/snapshots/tag-interop/` pins tag output on
  save, preserve, merge, and encode routes (raw audio bytes and Matroska
  random segment IDs vary by linked FFmpeg/run); name any intended snapshot
  change in its commit.
- Keep `set | clear | absent` semantics everywhere (clear is explicit, never a
  sentinel). `----:com.apple.iTunes:SERIES`/`SERIES-PART` are FFmpeg
  read/clear keys only; `mp4` writes them beside lowercase keys for interop.
  `mp4` writes the full normalized date to `©day`. MP4 artist/composer join
  repeated values with `;`.
- CUE `FILE` text never selects paths or refuses sheets (real rips hold colons
  and Windows paths). Chapter repair refuses moves >1 s. Own tag writes
  advance a source fingerprint only if unchanged just before write.
- Every route writes the accepted chapter plan; remux MP4 only on real chapter
  changes (mov muxer drops unmodeled freeform tags). Same-container remux
  without a cover copies all pictures intact.
- Opus Matroska-to-MP4 copies restore 48 kHz timing from RFC 6716 TOC/packing
  without decoding (discontinuities fail), declare Opus's smallest legal frame
  so trailing discard padding works, and never invent MP3 Xing delay.

## Outside facts

- `mp4/metadata.rs`: thumbnails walk `moov/udta/meta/ilst/covr` with a size
  bound; valid MP4s may pad before `ftyp` and legacy QuickTime may start with
  `moov`.
- `matroska_cover.rs`: only Segment may have unknown size; other unknown-size
  elements cannot be skipped safely.
- `container.rs`: MP4 players end chapters at the next start (compare starts
  and titles only). FFmpeg probes raw ADTS as `aac`, muxer is `adts`.
- `cover_art/format.rs`: negative BMP height means top-down; MIME mapping
  follows FFmpeg `ff_id3v2_mime_tags`.
- `field_schema.rs`: FFmpeg exports ID3 `COMM` as
  `comment[-descriptor][-language]`; pass technical iTunes `COMM` untouched.
- Sinks write Author to both artist and album artist (Audiobookshelf/Plex
  grouping).
- `verify.rs`: non-MP4 remuxes verify packet counts, compressed bytes to EOF,
  and 0.5 s duration tolerance; surgical MP4 writes verify full-file atom scan
  to EOF, unchanged `mdat` offsets/lengths, container open, and pre-commit
  fingerprint; non-fragmented >4 GiB MP4s with final box size 0 fail
  `FileValidation` if `moov` cannot fit in place.
- FLAC: FFmpeg maps `comment`/`COMMENT` to `DESCRIPTION` on write and back to
  `comment` on read, joining Comment and Description.
- `cue_tests.rs`: case-only CUE name differences collide on case-insensitive
  volumes.
