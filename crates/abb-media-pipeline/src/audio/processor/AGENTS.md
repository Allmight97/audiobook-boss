# Processor

Recheck fingerprints before staging and after scheduler waits because queued
sources can change. Close media contexts before reopening a path. Stage away
from source bytes and recheck cancellation after waiting for the output lock.
Flush the real tail length so encoder padding stays non-playable. User
cancellation is a normal outcome.

## Timing

- Encoding-tool tags identify ABB HE priming. A delay change needs a new tag
  while preserving prior tags. Half-rate HE clocks cannot express odd
  full-rate durations. Retain discard-marked postroll.
- Apple and upstream FAAC omit SBR delay from iTunSMPB priming. Leave
  third-party files without usable iTunSMPB to FFmpeg. For windowed files
  an edit list can drop the delayed tail. Native HE and FAAD3 both remove
  SBR delay, so windows apply priming only. Backward-compatible HE headers
  can look like LC until demuxer probing.
- Apply FAAD delay before packet trimming. Wait for first PCM to configure
  resampling because implicit SBR and ADTS can change the format.
  Packet-copy joins cannot carry interior priming, padding or decoder resets.
