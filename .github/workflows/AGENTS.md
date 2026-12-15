# Workflows

## Outside facts

- `ci.yml` checkout depth 2 holds a PR's test-merge parents; a stacked base is
  not one of them, so the plan job fetches it. The Workflows and shell job
  checks out full history because the file-size ratchet merge-bases a stacked
  PR and a depth-1 base has no ancestry.
- The owner's admin role bypasses `gate`, so `release-publish.yml`'s CI wait
  is the only gate on a direct push.
- `release-publish.yml`: `gh run list --commit` matches only a full SHA.
- `rust-toolchain.toml` pins the compiler, and rustup installs it on first
  use.
- Release and CI toolchain steps eval `scripts/setup.sh --print-env` and copy
  `PKG_CONFIG_PATH` and `ABB_OPUS_VERSION` into the job env. The DMG proof
  step rejects a binary whose `otool -L` output names libopus, and it reads
  `abb-build-inputs` from the tree whose `abb-last-used` is newer than the
  job start. A reused tree does not rewrite `abb-build-inputs`.
- CI and both release workflows cache `ABB_OPUS_PREFIX` on
  `opus_version`, `opus_sha256`, and the runner OS, arch, and `ImageOS`.
- `Swatinem/rust-cache` keys on every installed toolchain (an image's extra
  stable toolchain changes the key) and its post step cleans unknown folders
  under `target/`, so the FFmpeg build tree has its own cache. Actions cache
  keys are immutable, so restores prefix-match and saves use a per-run key.
- `claude-review.yml` and `claude.yml` pin the model so the action does not
  fall back to an older default; `claude.yml` pins both branches so the auth
  check proves access to the same model.
- `claude-review.yml` wraps review text in stop-commands so it cannot issue
  workflow commands.
- `claude.yml`: an empty `prompt` selects interactive mention handling, and
  `--tools=` is inline so it survives the action's argument parser.
- `claude-review.yml` and `claude.yml` set
  `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS: "1"` in the action's `settings` input
  because the pinned `claude-code-action` ends on the first SDK `result`
  message before background subagents finish and its composite `env:` shadows
  caller env vars.
- `.github/zizmor.yml` ignores `dangerous-triggers` on `claude.yml:4` because
  zizmor 1.33+ flags `issue_comment` unconditionally even though `claude.yml`
  checks out only `main` and relies on `claude-code-action`'s collaborator
  gate.
