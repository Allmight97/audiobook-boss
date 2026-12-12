# Audio Processor

- Re-check source fingerprints before creating workspaces (and again at the
  copy boundary after scheduler waits in Preserve) so queued replacements
  cannot reuse stale plans or cached validity.
- Source bytes are never the metadata writer's target; every route stages
  locally and commits through the shared final commit. Recheck cancel right
  before commit because publishing may wait on the output lock first.
- Drop FFmpeg probe/inspection/remux contexts before reopening the same path.
- Auto sample rate resolves at planning (`audio/output_plan.rs`), never at
  execution. Previews carry export metadata without chapters.
- Accumulator flush keeps real tail length so encoders mark their own padding
  non-playable instead of turning ABB's zero pad into audio.
- Never log user cancel as ERROR (`dev-log-analysis.ts` flags ERROR as
  degradation).

## HE-AAC timing

- ABB's FAAC HE files are identified by encoding-tool tag (`he_timing.rs`:
  2079 priming for original tag, 2080 for `timing-2`); upstream priming
  changes get a new tag keeping both. FAAC LC uses a distinct tag and encoder
  delay.
- Third-party HE/HE v2 files get a window only when `iTunSMPB` is present
  (Apple and upstream `faac` omit SBR delay from priming); files with only an
  edit list or no gapless metadata keep FFmpeg's trimming.
- FFmpeg's native HE decoder leaves SBR delay untrimmed (+962 samples in its
  window); FAAD3 trims its reported delay (`SbrDelayOwner`). Windowed inputs
  set `ignore_editlist` so edit lists cannot drop the final delayed-tail unit.
- `he_timing.rs` parses `iTunSMPB` per FFmpeg's MP4 reader (four <=16-digit
  hex fields, counts <=2^40, priming 1..16384, positive length). HE's half-rate
  timeline cannot express odd full-rate durations.
- FAAC HE postroll packets are retained and marked discard (`encoder/write.rs`
  `retain_postroll`). Backward-compatible HE AudioSpecificConfig starts with
  LC object type; only demuxer-probed profile sees SBR/PS (`streams.rs`).

## FAAD3 and packet joins

- `faad_decoder.rs` shifts by FAAD's delay before FFmpeg packet trimming
  (matching `faad` and libavcodec `discard_samples()`, tested against
  `api-skip-samples`). Build the resampler after FAAD's first PCM (implicit
  SBR/ADTS reveals format only then).
- Packet-copy joins accept only AAC sources with complete, contiguous frames
  (`preserve_merge.rs`); one stream cannot carry interior priming, padding, or
  decoder resets.
