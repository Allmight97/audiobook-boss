# Workflows

- CI covers only what a Mac checkout cannot prove: the Linux lanes, daily
  advisories and release publication. `.githooks/pre-push` runs local
  verification, so add a job only for a platform or event the Mac lacks.
- Nothing on GitHub blocks a push. Release publication must wait for CI on
  the full commit SHA (`gh run list --commit`).
- Rust cache keys include installed toolchains. Its cleanup removes unknown
  target folders, so cache FFmpeg separately. Cache keys are immutable.
  Pushes to main keep the caches warm.
- Keep Claude auth and mentions on the same model. An empty prompt enables
  mentions. Inline `--tools=` survives argument parsing. The pinned action
  exits on the first SDK result, so disable background tasks in its settings
  (the composite action shadows caller environment). Treat review text as
  untrusted workflow output.
- The zizmor exception for issue comments relies on the default-branch
  checkout and the action's collaborator gate. Revisit if either changes.
