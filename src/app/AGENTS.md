# Frontend Application Owners

- Engine snapshots own all product truth; frontend owners hold only UI
  lifetime and presentation resources (disclosure, local text drafts flushed
  on pause/blur/action, visible filter/sort, opening the auth browser).
- `attachEngineLink` listens before attaching and applies in-flight events on
  top of the reply; part revisions make double-application harmless.
- `send` sets `refusal` for a no-op outcome with no other signal
  (`draftRejected` without message, `editLost`); `superseded` stays silent.
- Give fast-changing facts narrow accessors so rows re-run only for their own
  data. Add an App Runtime two-instance test when isolation changes.
- Cross-owner tests use public owner intents; owner-internal tests may import
  private modules rather than widening `index.ts`.

## Owners

- `appSettings`: `quittingAvailable` reads `src/lib/platform` because the Quit
  shortcut is macOS-only while bindings and fixtures must match on every OS.
- `encoding`: Auto values come from `autoSampleRate` and `autoChannels`, never
  from source facts or a plan; the owner combines no titles.
- `inputSession`: a row shows the accepted chapter plan's count
  (`acceptedChapterCount` for single files, `totals.chapterCount` for groups),
  because a CUE plan replaces embedded chapters.
- `processing`: `preview()` sends no length (the engine owns preview length
  and content). A submission error shows over a preview step line because a
  failed preview also leaves a blocked submission.
- `remoteSource`: import menu, Settings radios, and Acquire dialog read
  `lanes()` and `lane()` instead of testing account state. Applied Reset
  clears the URL echo, unaccepted key, and kept refusal because no snapshot
  transition drops those local facts.

## Tests

- `src/test/fixtures/fakeEngine.ts` holds no product rules: seed the engine's
  answer on the intent that asks for it. Record new engine behaviors in
  `src-tauri/src/bin/export_bindings/scenarios.json`.
