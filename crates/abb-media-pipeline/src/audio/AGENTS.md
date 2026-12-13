# Audio

- Inspection and execution must agree on the accepted decoder and output
  plan. Do not mask FAAD3 failures by retrying another decoder. Measure
  bitrate-estimated durations because errors shift all later chapters.
- Preserve native path bytes for identity. Show full paths in import skip
  notices and sanitize other diagnostics. FFmpeg Info logs can expose AAX
  activation checksums. Keep its threshold at Warning.
- Test channel mapping, tails and frame boundaries. Downmix retains center
  and surround, omits LFE and needs normalization. Only pad silence by
  explicit policy or for a verified missing plane. Peaks up to +1 dBFS are
  routine after lossy decode. For Native AAC changes use real media and
  distinguish structural correctness from listening quality.
- Apple Books uses QuickTime text chapters. FFmpeg can read Nero chpl even
  when text chapters are broken. Inspect the text track. Default movie
  timescale can overflow chapter deltas with artwork and long chapters.
- For new imports exercise the bundled component set with real fixtures.
  MP4 missing packets can look like normal EOF. Demuxer names can be
  comma-separated aliases. WAV channel layout may appear only on frames,
  causing swresample to reject a layout change.
- Opus headers and skips use a 48 kHz clock even at lower input rates.
  Apple and native AAC can report zero frame size but need 1024 samples.
  AudioToolbox quality runs backwards (zero is best). CVBR needs a target.
  Pin native NMR and rate control against upstream default changes.
