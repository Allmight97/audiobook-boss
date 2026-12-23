# Processor

- Queued sources can change. Recheck fingerprints before staging and again
  after a scheduler wait.
- Close every FFmpeg context on a path before reopening that path.
- Stage output away from the source file, and recheck cancellation after
  waiting for the output lock.
- Flush the last partial frame with its real length, so the encoder marks its
  own padding as non-playable.
- User cancellation is a normal outcome, not an error.

## HE-AAC timing

- `he_timing.rs` recognizes ABB's own HE files by their encoding-tool tag. A
  change in encoder delay needs a new tag, and every earlier tag must keep
  working.
- Apple and upstream FAAC leave SBR delay out of the priming they write to
  iTunSMPB. Native HE and FAAD3 both remove that delay while decoding, so a
  trim window applies priming only.
- Give a third-party file a trim window only when its iTunSMPB is usable, and
  leave the rest to FFmpeg. Ignore a windowed file's edit list, which can drop
  the delayed tail.
- HE's half-rate clock cannot express an odd duration at the full rate.
- HE output keeps the packets past the end of the audio, marked discard
  (`retain_postroll`).
- A backward-compatible HE header can look like LC until the demuxer probes
  the stream.

## FAAD3 and packet joins

- Apply FAAD's delay before packet trimming. Configure resampling only after
  the first decoded audio, because implicit SBR and ADTS can change the format.
- Joining packets without re-encoding cannot carry priming, padding or decoder
  resets between files. Refuse such joins.
