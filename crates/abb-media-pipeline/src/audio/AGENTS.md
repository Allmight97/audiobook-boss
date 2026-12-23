# Audio

- Inspection and execution must use the same accepted decoder and output plan.
  Report a FAAD3 failure instead of retrying another decoder, so its defects
  stay visible.
- Measure the duration of a file whose length FFmpeg estimates from bitrate
  (`duration_is_estimated`). In a merge, one wrong length shifts every later
  chapter.
- Identify files by their native path bytes. Import skip notices show full
  paths; sanitize paths in other diagnostics.
- Keep FFmpeg's log threshold at Warning. At Info it can log AAX checksums
  that reveal the account's activation bytes.
- Keep the default downmix, which retains center and surround and omits LFE,
  and keep its normalization so the sum cannot overflow. Pad with silence only
  by explicit policy or for a verified missing plane.
- Peaks up to +1 dBFS are routine after lossy decoding, so `CLIP_WARN_PEAK`
  warns only above that. A warning in the log should mean something to fix.
- For buffer, resampler or encoder changes, test channel mapping, tails and
  frame boundaries. For Native AAC changes also use real media, and report
  structural correctness separately from listening quality.
- The bundled FFmpeg contains only the components ABB's formats need. A new
  import format needs its components added and a real fixture proving them.

## Outside facts

- Apple Books reads QuickTime text chapters. FFmpeg also reads Nero `chpl`, so
  it can show chapters when the text track is broken. Inspect the text track.
- `write_output_header` pins the MP4 movie timescale because FFmpeg through 9.1
  overflowed long chapters in a file with artwork. The bundled FFmpeg already
  has the upstream fixes (`272113c66a`, `bef9251aa3`).
- FFmpeg reports missing MP4 packets as a normal end of file.
- An FFmpeg demuxer name can be a comma-separated list of aliases.
- WAV may declare its channel layout only on frames, which swresample rejects
  as a changed input unless the decoder sets the layout first.
- Opus headers and skip counts use a 48 kHz clock even for lower input rates.
- AudioToolbox quality runs backwards: zero is best. Its CVBR mode needs a
  target bitrate.
- Set the native AAC NMR coder and rate control explicitly, so a changed
  FFmpeg default cannot alter output.
