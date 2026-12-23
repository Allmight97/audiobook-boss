# AudioBook Boss

Nested AGENTS.md files add rules for their folders. Read the ones along every
path you change; some clients load only this file. Run Cargo from the root.

Set up with `bash scripts/setup.sh`. Verify with
`cargo xtask verify --changed origin/main` or a single lane. Verification,
setup probes (`--check`, `--print-env`) and planning need no approval.
[scripts/AGENTS.md](scripts/AGENTS.md) lists build and runtime traps.

## Golden Path

Import one or more titles, edit metadata and encoding preferences, and
produce a valid audiobook the library recognizes. Saved choices keep working
across releases. A failed save says so and is retried; the user never repairs
a file.

## Hard Invariants

- Preserve data-loss protections, path safety and support for the files and
  tags other tools really write. Ask before accepting a data-loss risk or
  making a consequential product choice.
- The GPUI frontend (`crates/abb-app`) sends intents and renders snapshots.
  The engine owns session and settings truth. Product rules belong in the
  engine or media pipeline, and each provider's protocol in its own core
  crate. Surface partial failures as typed engine diagnostics, and fail when
  the selected contract cannot be met.
- Load `abb-gpui` before changing or reviewing `crates/abb-app`. For
  version-sensitive GPUI or gpui-base behavior use `library-research`.
- Call a module through the surface it exports (its Public API Strip), not its
  private files. Core crates are package boundaries. Internal contracts can
  change freely; change their callers and proof with them.
- Logs may name fields, actions, sizes and formats, never tag values, artwork
  bytes or provider secrets.
- Recover a poisoned lock with `PoisonError::into_inner`, so one panic does
  not disable every later call.
- Port or vendor MIT, Apache-2.0, BSD, ISC or Zlib source with a header naming
  source, version or commit, license, copyright and applicable Apache NOTICE.
  Keep provenance under `vendor/`. Ask before copyleft or unlicensed source
  or bundling a whole program.

## Testing And Proof

Prefer end-to-end proof: drive intents, then read snapshots or output files.
`cargo xtask golden-path` does this with whole exports.
Use core tests for pure logic with many cases, engine tests for slow or
nondeterministic work, and GPUI tests for view state and dispatch. Before
adding any other narrow test, look for a way to reach the case end to end.
Write the expected names of an exported surface by hand, not from the registry
under test. Integration proofs that need private items live in the crate's
`src/test_cases`; helpers that need no engine live in
`crates/abb-test-fixtures`.

Prefer types and checks to instructions. These files hold only judgment and
outside facts. `cargo xtask check` rejects comments and Markdown outside its
allowlists, so a reason worth keeping goes in the nearest AGENTS.md.

When merging two code paths, say what each relied on and keep it or state what
is dropped. Report a suspicious seam with its evidence, impact and owner, and
decide whether to fix or reject it. A function exempted in
`crates/xtask/src/complexity/allowlist.rs` may gain only a dispatch arm for a
new intent. When you touch one, the commit says why it stays exempt and what
should prompt the next look.

## Delivery

- Review with [REVIEW.md](REVIEW.md). Record work that outlasts this session
  with `issue-hygiene`, and publish issues only on request. An open issue is a
  candidate plan: check its claims against main before acting on it.
- Push verified slices to main; open a PR only for a technical need you can
  name. The pre-push hook is the merge gate, so fix what it reports and push
  again. If GitHub refuses the push, report the exact error and stop. A
  checkout without the hook, such as the GitHub action's, pushes a branch and
  opens a PR instead.
- After pushing, check GitHub CI and fix failures. It adds only what a Mac
  cannot prove ([workflows](.github/workflows/AGENTS.md)). Land bot PRs by
  pushing them from a local checkout so the hook runs.
- For releases follow [the release policy](docs/DECISIONS.md#releases)
  before bumping. Hold further main pushes until publication finishes.
