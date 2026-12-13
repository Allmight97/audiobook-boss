# Decisions

The why behind choices no single owner can enforce. Enforceable facts stay in
the owner named here.

## Landing and CI policy

Work lands as commits pushed straight to `main` after local proof. One person
owns the repo, so a pull request adds ritual without a second reader. CI is
the independent check on a clean Linux runner after the push
(`.github/workflows/ci.yml`, `crates/xtask/src/workflow_contract.rs`).

The `main` ruleset requires `gate`, which the owner's Admin role bypasses on
direct push. A skipped `gate` counts as a successful required check.

Agent review (`.github/workflows/claude-review.yml`) runs only on pull
requests because it is the costliest check; a review that posts nothing fails
its job so silence never reads as a pass. Triggers and controls live in
`docs/claude-on-github.md`.

Only `main`'s own runs can save caches that pull requests restore (GitHub
gives PRs read-only access to `main`'s cache scope). Pushes to `main` save
changed-lane caches, and Monday/Thursday full runs prevent GitHub's 7-day
unused-cache eviction. Because GitHub caps repo caches at 10 GB, closed PR
runs delete their own caches before they evict `main`'s.

Pull request runs cancel older runs for the same PR; pushes to `main` and
scheduled runs never cancel an in-progress run (though GitHub still replaces a
queued pending run when a third push arrives before the second starts).
