# Delivery decisions

One person owns this repository, so work lands as direct pushes to main after
local verification. Linux CI then provides an independent clean build. Agent
review runs only on PRs to limit subscription usage. See
[Claude on GitHub](claude-on-github.md) for review controls.

## Releases

A push to main with an untagged version starts publication after CI succeeds
for that commit. Push nothing else until the release is published. Publish
runs share one queue, so a later push can replace the waiting run, and the
release then comes from a commit whose CI tested only what that push changed.

Use patch for fixes, minor for capabilities and major for broken contracts.
Guidance, tests and plans alone need no release. Describe user-visible effects
under the matching version heading in [CHANGELOG.md](../CHANGELOG.md).

Before bumping, verify recipients can obtain matching source and rebuild the
statically linked codecs from the [FAAC and FAAD3](../vendor/faac-sys/ABB-PROVENANCE.md),
[FFmpeg](../vendor/ffmpeg-sys-next/ABB-PROVENANCE.md) and
[Opus](../vendor/opus/ABB-PROVENANCE.md) instructions.
`cargo xtask bundle --verify-rebuild` covers only setup and bundle assembly from
an unpacked archive; it compiles nothing.
