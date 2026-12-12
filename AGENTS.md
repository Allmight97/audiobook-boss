# AGENTS.md

## Start Here

- Each path's nested `AGENTS.md` adds its rules; when a task crosses owners,
  read each owner's file.
- The live TS/Rust runtime contract is `src-tauri/src/ipc_contract.rs`,
  `src/lib/tauri/client.ts`, and the generated bindings.
- Cargo commands run from the repository root. Verification:
  `scripts/AGENTS.md`.
- "Public API Strip" means an owned module's allowed import/export surface;
  callers use it instead of private implementation files. `abb-*-core` crates
  are package boundaries, not further strips.
- Encode a constraint in the strongest layer that can carry it: API or
  architecture, then type, then lint or CI check, then test. Prose is only for
  judgment or outside facts no check can carry; each meaning lives in one
  place. No unrequested Markdown, docs, or comments (`scripts/comment-policy.ts`).
- Third-party source under MIT, Apache-2.0, BSD, ISC, or Zlib may be ported
  or vendored without asking; the ported file opens with a header naming the
  source, version or commit, license, and copyright line (plus Apache-2.0
  NOTICE text when present). Copyleft (GPL, LGPL, MPL) or unlicensed source,
  and bundling a whole external program, wait for the owner's yes. Vendored
  provenance lives under `vendor/`.

## Golden Path

Import one or more titles from any supported source, adjust metadata and
encoding preferences, and output a title my audiobook library immediately
recognizes as correctly tagged and validly structured.

Settings the user chooses are honored as chosen and kept between launches,
including after a later release changes a setting. The user never repairs a
settings file; a save that fails says so and is retried.

Every rule, check, test, or abstraction names the part of this path or the
hard invariant below it that it protects; one that protects neither loses to
the simpler design.

## Hard Invariants

- Preserve data-loss protections, TS↔Rust parity, path safety, and owning
  boundaries. An authorized contract change updates its owner, callers, and
  focused proof; pause when a consequential choice or data-loss risk is
  unresolved.
- Working-session and settings truth live in `abb-engine`, and product rules
  go in `abb-engine` and `abb-media-pipeline`. The Tauri host and frontend
  send intents and render snapshots. Provider protocol rules live in that
  provider's core, never in `abb-remote-source-core`.
- ABB is migrating its desktop shell from Tauri + Solid (`src-tauri/`, `src/`)
  to a native GPUI crate (`crates/abb-app`). Releases ship the macOS `.dmg`;
  Linux is built and tested in CI (Windows stays WSL, #557). Until parity cut-over,
  both hosts coexist on `main` and engine changes stay additive.
- `src/`: for version-sensitive Solid 2 behavior use `library-research`
  (`/personal-skills:library-research`; Codex `$library-research`). UI
  behavior also needs visual review where tests cannot prove UX.
- Greenfield: internal payloads and aliases change freely. Interoperability
  with real-world external audiobook files and tag variants is preserved.
- External provider partial failure is handled at the owning engine module
  with typed diagnostics; hard-fail when the selected contract cannot be met.
  Every IPC, metadata, path, and lifecycle boundary behaves explicitly, with
  no silent or caller-side substitute.

## Environment

The same two commands on macOS, Linux, cloud agents, and CI:

    bash scripts/setup.sh
    bash scripts/verify.sh

Run `verify.sh` lanes, `setup.sh --check` and `--print-env`,
`bun run bindings:check`, and `bun scripts/verification.ts plan --explain`
without asking; they write only `.logs/`, `target/`, and temp dirs. PATH
comes from `eval "$(scripts/setup.sh --print-env)"`.

## Root Config Facts

- `vite.config.ts`: `tauri://localhost` serves the built app without CORS
  headers and WebKit then refuses `crossorigin` tags, so
  `removeCrossoriginPlugin` strips them. WebKit under `tauri://localhost` also
  rejects cross-chunk import cycles, so the build emits one bundle
  (`codeSplitting: false`). Tauri expects a fixed dev port (`strictPort`).
- `Cargo.toml` optimizes image codecs in dev and test profiles because
  unoptimized cover decoding is many times slower than release.

## Refactor Discipline

- Move truth to its owning layer before extracting helpers. A function on a
  complexity allowlist gains no logic except one dispatch arm for a new intent;
  a touched exemption (`.oxlintrc.json`, `scripts/rust-complexity-allowlist.txt`)
  gets a disposition with evidence and its next trigger, and a commit touching
  an over-budget file names the split it needs.
- When merging code paths, name what each old path relied on and keep it or
  state what is dropped.
- Public API Strip tests list their expected surface by hand, independent of
  the registries and generated sources they guard.
- Report suspicious seams with evidence and classify each `fix` or `reject`
  with impact and owner.

## Testing And Proof

- Prove behavior end to end: drive the engine as a host does (intents and
  snapshots, or `abb-dev` on real files) and read the output file or snapshot.
- Test narrower pieces only where end to end cannot do the job:
  - pure domain logic with many input cases: its `abb-*-core` crate;
  - non-deterministic or slow runs: the engine owner's tests;
  - request ordering and TS↔Rust contract shape: `src-tauri` and binding tests;
  - DOM and UI state: Vitest under `src/`.
- Propose the refactor that makes end-to-end proof possible before adding a
  narrower test.

## Planning And Capture

- Record work that outlasts the session in a GitHub issue on this repo using
  `issue-hygiene` (`/personal-skills:issue-hygiene`; Codex `$issue-hygiene`),
  publishing only when the owner says so. An open issue is a candidate plan:
  verify its claims against `main`, code, and tests before acting.

## Landing Work And CI

- Land work as vertical-slice commits (or one commit group for horizontal work)
  pushed straight to `main` after local proof. Open a PR only for a named
  technical need a direct push cannot meet, and state that need first.
- The `main` ruleset requires `gate`; the owner's Admin role bypasses it, so
  a direct push prints "Bypassed rule violations" and succeeds. If a push is
  refused, stop and report the exact message instead of opening a PR.
- CI runs on every push to `main`; check its result after pushing and fix a
  failure at once (`docs/DECISIONS.md`). Work beyond the request waits for the
  owner's yes.

## Releasing

A push to `main` whose version has no `vX.Y.Z` tag triggers
`release-publish.yml` after that push's `ci` passes, publishing the GitHub
Release from its `## [x.y.z]` changelog section.

- Semver: patch for fixes, minor for added capability, major for a broken
  contract; guidance, tests, or plans alone need no release. Write changelog
  notes for users from user-visible effects.
- ABB statically links FAAC, FAAD3, and FFmpeg under LGPL-2.1-or-later. Before
  a version bump lands, verify a recipient can get the matching source and
  rebuild ABB as each `vendor/*/ABB-PROVENANCE.md` describes.
- Push nothing else to `main` until the release finishes: a follow-up push can
  replace the pending release `ci` run or publish without the earlier lanes.

## Review Guidelines

- Follow `REVIEW.md`.
