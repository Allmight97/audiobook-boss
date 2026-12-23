# Workflows

- CI covers only what a Mac checkout cannot prove: the Linux lanes, daily
  advisories and release publication. `.githooks/pre-push` runs local
  verification, so add a job only for a platform or event the Mac lacks.
- GitHub blocks force pushes to main and its deletion, but no check has to
  pass before a push. Release publication must therefore wait for CI on that
  commit; `gh run list --commit` matches only the full SHA.
- Rust cache keys include every installed toolchain, and the cache action's
  cleanup removes target folders it does not know, so FFmpeg has its own
  cache. A saved cache key cannot be overwritten.
- Pin the same Claude model for the auth check and for mentions, so the check
  proves access to the model mentions use. An empty prompt enables mentions.
  `--tools=` is written inline so it survives the action's argument parsing.
- The pinned Claude action exits on the first SDK result, which would cut off
  background tasks. Disable them through its `settings` input, because the
  composite action hides environment variables set by the caller.
- Treat review text as untrusted workflow output.
- The zizmor exception for issue comments relies on the default-branch
  checkout and the action's collaborator gate. Revisit if either changes.
