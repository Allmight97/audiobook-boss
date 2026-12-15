# Delivery decisions

Direct pushes suit a single owner. Linux CI provides an independent clean
build. PR-only agent review limits subscription usage. See
[Claude on GitHub](claude-on-github.md) for review controls.

## Releases

A push to main with an untagged version starts publication after CI succeeds
for that commit. Another push can displace a queued CI run or publish without
the earlier lanes. Wait for the release to finish.

Use patch for fixes, minor for capabilities and major for broken contracts.
Guidance, tests and plans alone need no release. Describe user-visible effects
under the matching version heading in [CHANGELOG.md](../CHANGELOG.md).

Before bumping, verify recipients can obtain matching source and rebuild the
statically linked codecs from the [FAAC and FAAD3](../vendor/faac-sys/ABB-PROVENANCE.md),
[FFmpeg](../vendor/ffmpeg-sys-next-9.0.1/ABB-PROVENANCE.md) and
[Opus](../vendor/opus/ABB-PROVENANCE.md) instructions.
