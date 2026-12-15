# Metadata

- Distinguish absent, clear and set. Validate series edits against source
  tags without blocking unrelated edits on inherited anomalies. Replacing
  FFmpeg dictionary entries can reorder them. Preserve operation order.
- Verify both series families at atom level because ffprobe merges case
  variants. Movement tags need player evidence and owner approval. Write
  Author to artist and album artist for library grouping. File readback
  and actual [Audiobookshelf import](https://audiobookshelf.org/docs/documentation/libraries/book-library/book-metadata/#local-metadata-priority-order)
  prove different things. Name intentional tag snapshot changes in the commit.
- FFmpeg's MOV muxer drops freeform and sort keys. Avoid unnecessary remuxes.
  Preserve encoding-tool tags and edit-list-hidden units for HE timing.
  MP4 players end chapters at the next start. Real CUE FILE labels may
  contain Windows paths or colons and must never select a path.
- Recover journals before reads or saves. Only patch single-link non-CoW
  MP4s under exclusive lock. Verify media bytes and source identity before
  publishing. Advance fingerprints only for our own writes. Non-EOF read
  failures can otherwise publish truncated audio.
- Bound thumbnails before demux because opening can allocate whole pictures.
  Warn on unreadable inherited art and fail on unusable chosen art. Matroska
  needs attachments. MP3 and FLAC need the stream comment `Cover (front)`.
  Muxers need dimensions even for images the bundled decoder cannot open.
- MP4 may have padding before ftyp or start with moov. Only Matroska
  Segment tolerates unknown size here. Negative BMP height means top-down.
  Preserve technical iTunes COMM variants. FFmpeg joins FLAC Comment and
  Description through its DESCRIPTION mapping.
- Matroska-to-MP4 Opus needs packet timing at 48 kHz and the smallest legal
  frame for trailing discard. Never synthesize MP3 Xing delay.
