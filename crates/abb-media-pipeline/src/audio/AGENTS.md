# Audio

- Per-file trial decoding selects the decoder (`processor/streams.rs`). Files
  routed to FAAD3 by `AacDecoder` fail rather than fall back so FAAD3 defects
  stay visible.
- Exports and previews snapshot `AacDecoder` at acceptance (`ProcessPayload`,
  `ProcessingContext`) so inspection and decode agree; Audible's post-download
  check uses Auto. Audible decrypt probes with `probe_builtin_audio_decoder`
  so wrong AAXC keys fail on every OS (`aac_at` is macOS-only).
- Filesystem/process identity uses `Path`/`OsStr`/`OsString`; lossy strings
  are for display ordering only. Import skip notices list full paths; other
  diagnostics use sanitized display strings.
- Keep swresample's default downmix matrix (retains center/surround, omits
  LFE); `resampler_options` normalizes coefficients to avoid overflow.
  Silence padding requires an explicit policy or verified missing plane with
  regression coverage.
- `scripts/dev-log-analysis.ts` treats WARN as actionable, so `CLIP_WARN_PEAK`
  (`buffer.rs`) controls log level: peaks up to +1 dBFS are routine after
  lossy decode/resample near 0 dBFS.
- Sample-buffer, resampler, or encoder-boundary changes add channel/tail/frame
  regression coverage; Native AAC changes add real-media probes separating
  structural correctness from subjective quality.
- `write_output_header` pins MP4 movie timescale because FFmpeg's default
  drops chapters >~8 min when a cover is present (32-bit chapter deltas reject
  `i32::MAX` and round starts). Apple Books reads QuickTime `text` chapters,
  not Nero `chpl` (which FFmpeg reads), so chapter proofs walk `text`
  (`../test_cases/media_fixtures.rs`).
- Bundled FFmpeg compiles only components ABB's formats need; new import
  formats need fixture coverage in
  `../test_cases/integration_media_import_formats_tests.rs` and components in
  `vendor/ffmpeg-sys-next-9.0.1/ABB-PROVENANCE.md`.
- Measure duration when FFmpeg estimates from bitrate
  (`Input::duration_is_estimated`) because merges place chapters at prior
  durations.
- Session plans and processing preflight share one resolver; execution takes
  the resolved plan, never frontend preferences.
- Opus caps at 48 kHz and its headers/skip counts use the 48 kHz clock even on
  24 kHz input (`processor/encoder/write.rs` converts libopus trims).
  Packet-copy Opus merges cannot express decoder resets, so Auto encodes them.

## Outside facts

- `ffmpeg_log.rs`: keep FFmpeg logs at Warning; at Info the MP4 demuxer logs
  AAX checksums that map to account activation bytes.
- `file_list.rs`: FFmpeg's MP4 demuxer reports normal EOF at missing packets,
  so import checks every indexed packet fits in the file.
- `format.rs`: FFmpeg's `format().name()` is a muxer name or comma-separated
  demuxer aliases (`mov,mp4,m4a,3gp,3g2,mj2`).
- `processor/decoder.rs`: WAV/PCM open with unspecified channel layout while
  frames carry default layout, causing swresample "Input changed" unless the
  decoder declares the layout.
- `processor/encoder/context.rs`: `AacAt` and `NativeAac` report frame size 0
  and take 1024-sample frames; other encoders reporting 0 fail. Write accepted
  chapters before the output header.
- `processor/encoder/options/apple.rs`: FFmpeg maps `aac_at_quality` to
  `96 - value * 32` (`libavcodec/audiotoolboxenc.c`, FFmpeg 9.0), so 0 is best
  quality; CVBR requires a target bitrate on the context.
- `processor/encoder/options/native.rs`: set `AAC_CODER_NMR` (2) and `aac_rc`
  (0) explicitly so upstream default changes cannot alter constant-target
  behavior.
