# abb-ffmpeg

- Thin FFmpeg operations only; stream selection, format options, and product
  rules stay in `abb-media-pipeline`.
- Keep codec, sample format, and profile as FFmpeg numbers (`CodecId`,
  `SampleFormat`, `profile`) so unnamed build values stay representable.
- File text is raw bytes (`Text`), not always UTF-8; convert only for display.
  `Tags::get` ignores ASCII case like FFmpeg.
- Every new operation gets a failure-path test (typed error, no file left);
  verify new owning types with macOS `leaks --atExit` on the test binary.
