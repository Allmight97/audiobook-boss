# Workflows

- Stacked PR bases may need ancestry beyond the test merge's parents.
  The file-size ratchet needs a merge base.
- Direct pushes can bypass required checks. Release publication must wait
  for CI on the full commit SHA (`gh run list --commit`).
- Rust cache keys include installed toolchains. Its cleanup removes unknown
  target folders, so cache FFmpeg separately. Cache keys are immutable.
  Full runs keep main's caches warm and PR cleanup limits eviction.
- Keep Claude auth and mentions on the same model. An empty prompt enables
  mentions. Inline `--tools=` survives argument parsing. The pinned action
  exits on the first SDK result, so disable background tasks in its settings
  (the composite action shadows caller environment). Treat review text as
  untrusted workflow output.
- The zizmor exception for issue comments relies on the default-branch
  checkout and the action's collaborator gate. Revisit if either changes.
