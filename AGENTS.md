# AudioBook Boss

Read nested AGENTS.md files along each affected path. Run Cargo from the root.
Bootstrap with `bash scripts/setup.sh`. For local proof use
`cargo xtask verify --changed origin/main` or a focused lane. Verification,
setup probes (`--check`, `--print-env`) and planning need no approval.
See [scripts/AGENTS.md](scripts/AGENTS.md) for build and runtime traps.

## Golden Path

Import one or more titles, edit metadata and encoding preferences, and
produce a valid audiobook the library recognizes. Honor saved choices across
releases. Report and retry failed saves without requiring file repair.

## Hard Invariants

- Preserve data-loss protections, path safety and real-world file variants.
  Pause for unresolved data-loss risks or consequential product choices.
- The GPUI frontend (`crates/abb-app`) sends intents and renders snapshots.
  The engine owns session and settings truth. Product rules belong in the
  engine or media pipeline. Keep provider protocol in its own core. Surface
  partial failures as typed engine diagnostics and fail when the selected
  contract cannot be met.
- Load `abb-gpui` before changing or reviewing `crates/abb-app`. For
  version-sensitive GPUI or gpui-base behavior use `library-research`. Keep
  launch arguments for Linux Open With. gpui_platform_linux 0.3.0 stores the
  URL callback but never calls it.
- Use the owner's allowed imports and exports (Public API Strip). Core crates
  are package boundaries. Change internal contracts, callers and proof together.
- Port or vendor MIT, Apache-2.0, BSD, ISC or Zlib source with a header naming
  source, version or commit, license, copyright and applicable Apache NOTICE.
  Keep provenance under `vendor/`. Ask before copyleft or unlicensed source
  or bundling a whole program.

## Testing And Proof

Drive intents and read snapshots or output files. Use core tests for pure
cases, engine tests for slow or nondeterministic work and GPUI tests for
view state and dispatch. Propose a way to make other cases testable end to
end first. Handwrite expected public surfaces independently of registries.

Prefer types and checks to instructions. Keep only judgment and outside facts
here. No unsolicited docs or comments. When merging paths, account for each
old obligation. Report suspicious seams with evidence, impact, owner and a
fix or reject decision. Complexity exemptions allow only a new intent arm.
For touched exemptions give evidence and the next review trigger. Name the
needed split in commits touching over-budget files.

## Delivery

- Review with [REVIEW.md](REVIEW.md). For work beyond this session use
  `issue-hygiene`. Publish issues only on request. Verify open plans against main.
- Push verified slices to main unless a PR serves a named technical need.
  If refused, report the exact error and stop. The pre-push hook is the
  merge gate; GitHub CI adds only what a Mac cannot prove
  ([workflows](.github/workflows/AGENTS.md)). Check it and fix failures.
  Land bot PRs by pushing them from a local checkout so the hook runs.
- For releases follow [the release policy](docs/DECISIONS.md#releases)
  before bumping. Hold further main pushes until publication finishes.
