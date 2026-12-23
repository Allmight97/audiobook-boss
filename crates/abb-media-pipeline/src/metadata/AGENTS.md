# Metadata

## Edits

- Keep absent, clear and set distinct; clear is never a special value.
- Validate a series edit against the source's tags, but do not let odd
  inherited tags block an unrelated edit.
- Keep the order of tag operations. Replacing an FFmpeg dictionary entry can
  move it.
- Write Author to both artist and album artist, which library apps group by.
- ABB does not write Apple's movement tags (`MVNM`, `MVIN`). Changing that
  needs player evidence and owner approval.
- Leave technical iTunes COMM comments as they are.
- CUE FILE lines can hold Windows paths or colons. Never select a path from
  one.
- Warn about unreadable artwork the file already had. Fail on artwork the user
  chose that cannot be used.

## Saves

- Recover a leftover journal before any read or save. Patch in place only an
  MP4 with a single hard link, under an exclusive lock, when the filesystem
  cannot clone it. Every other save goes through a verified copy.
- Verify the media bytes and the source's identity before publishing. Advance
  a stored fingerprint only for ABB's own write.
- Stop a copy loop only at end of file. Treating another read error as the end
  would publish truncated audio.
- Avoid remuxing MP4: FFmpeg's MOV muxer drops freeform and sort tags. When a
  remux is needed, keep the encoding-tool tag and the audio units an edit list
  hides, because HE timing depends on both.

## Proof

- Check both series tag families at atom level. ffprobe merges names that
  differ only in case.
- Reading a file back and an actual
  [Audiobookshelf import](https://audiobookshelf.org/docs/documentation/libraries/book-library/book-metadata/#local-metadata-priority-order)
  prove different things. Say which one you did.
- Name an intended tag snapshot change in its commit.

## Outside facts

- MP4 players end a chapter where the next one starts.
- An MP4 may have padding before `ftyp` or start with `moov`. In Matroska,
  accept an unknown size only on Segment.
- Opening a file can allocate its whole picture, so limit thumbnail size
  before opening the demuxer.
- Matroska stores artwork as attachments. MP3 and FLAC artwork needs the
  stream comment `Cover (front)`.
- Muxers need picture dimensions even for formats the bundled decoder cannot
  open. A negative BMP height means the rows run top-down.
- FFmpeg maps a FLAC Comment to DESCRIPTION, so Comment and Description come
  back joined.
- Copying Opus from Matroska to MP4 needs packet timing at 48 kHz and the
  smallest legal frame size, or the trailing discard is lost.
- Never invent a Xing delay for an MP3 that lacks one.
