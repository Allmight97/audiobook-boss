# AudioBook Boss

This is the only agent guide. Learn how it works from the code, its tests
and Git history. Run Cargo from here.

Set up with `bash scripts/setup.sh`. While working, agents and subagents run
only tests that prove the change in hand. The pre-push hook runs the full check
once, when the PR or agreed changes are finished. Verification, setup probes
and planning need no approval.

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
- Call a module through the surface it exports, not its private files. Core
  crates are package boundaries. Internal contracts can change freely; change
  their callers and proof with them.
- Logs may name fields, actions, sizes and formats, never tag values, artwork
  bytes or provider secrets.
- Recover a poisoned lock with `PoisonError::into_inner`, so one panic does
  not disable every later call.
- Port or vendor MIT, Apache-2.0, BSD, ISC or Zlib source with a header naming
  source, version or commit, license, copyright and applicable Apache NOTICE.
  Keep provenance under `vendor/`. Ask before copyleft or unlicensed source
  or bundling a whole program.

## Owner Decisions

- `scripts/abb-dev.sh audible` uses the owner's real Audible account. Run it
  only when asked, for as few titles as possible, then delete its state
  folder, which holds decrypted audiobooks.
- A release build uses the installed app's settings, sign-ins and caches. Set
  `ABB_APP_IDENTIFIER` to another name before you run one.
- Ask before turning an old saved setting into a different new one, or writing
  Apple's movement tags (`MVNM`, `MVIN`), which ABB never adds.
- Fix a FAAC or FAAD3 defect by moving to a newer upstream version. Never edit
  `vendor/faac-sys/upstream/`; no check catches it.
- Update a dependency by hand only for a concrete reason, and skip versions
  under 5 days old, so a hijacked release has time to be caught:
  `CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE="5 days" cargo update`. A security fix
  may skip the wait.
- Accepted limits, not findings: FFmpeg leaves decryption keys in memory, AAX
  is proven only on synthetic books, and Audible titles cannot be joined
  without re-encoding.

## Outside Facts

- Keep FFmpeg's log level at Warning. At Info it prints an AAX checksum that
  can reveal the account's activation bytes.
- Since October 2026 Audible refuses downloads to devices registered with the
  old profile (mkb79/Audible#909), although their sign-in still works.
- FFmpeg reads two chapter lists in an MP4 and Apple Books uses only the
  QuickTime text track, so chapters in ffprobe do not prove that track works.
- ffprobe merges tags whose names differ only in case. Check series tags in
  the file's atoms.
- Media tests run a separately installed FFmpeg. Judge ABB's own encoding with
  `scripts/abb-dev.sh`.
- Reading a file back does not prove a library app accepts it. Prove a change
  to folder layout or grouping tags with a real Audiobookshelf import.

## Testing And Proof

Prefer end-to-end proof: drive intents, then read snapshots or output files.
`cargo xtask golden-path` does this with whole exports.
Use core tests for pure logic with many cases, engine tests for slow or
nondeterministic work, and GPUI tests for view state and dispatch. Before
adding another narrow test, try to reach the case end to end.
Prove interface behavior through accessibility before screenshots.
Write the expected names of an exported surface by hand, not from the registry
under test. Integration proofs that need private items live in the crate's
`src/test_cases`; helpers that need no engine live in
`crates/abb-test-fixtures`.

Prefer types and checks to instructions. `cargo xtask check` rejects comments
and Markdown outside its allowlists, so put a reason in the commit message or a
test name. Add a line here only for an owner decision or an outside fact that
the code, a test or one command would not show, and check it at its source
first. If a line here disagrees with the code or upstream, trust them and fix
it.

When merging two code paths, say what each relied on and keep it or state what
is dropped. Report a suspicious seam with its evidence, impact and owner, and
fix or reject it. A function exempted in
`crates/xtask/src/complexity/allowlist.rs` may gain only a dispatch arm for a
new intent. When you touch one, the commit says why it stays exempt and what
should prompt the next look.

## Delivery

- Review with [REVIEW.md](REVIEW.md). Record work that outlasts this session
  with `issue-hygiene`, and publish issues only on request. Check an
  open issue's claims against main before acting on it.
- Push finished work to main; open a PR only for a technical need you can
  name. The hook is the merge gate, so fix what it reports and push again. If
  GitHub refuses the push, report the exact error and stop. A checkout without
  the hook, such as the GitHub action's, pushes a branch and opens a PR
  instead.
- After pushing to main, finish without waiting for GitHub CI. Before your next
  push to main, look once at its last finished CI run and fix any failure.
  Only a release waits for CI.
- Land bot PRs from a local checkout so the hook runs.
- For releases follow [the release policy](docs/DECISIONS.md#releases)
  before bumping. Hold further main pushes until publication finishes.
