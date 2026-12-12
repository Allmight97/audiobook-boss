# UI Views

- A `<For>` over rows rebuilt by snapshots passes `keyed` a stable key: a
  recreated `<option>` resets its `<select>` to the first option, and a button
  rebuilt on a progress tick between press and release drops the click.
- Open an external link with `tauriClient.openUrl` only on a user click.
- Long scrolling lists set `contain: content` (`.app-modal-results`) so motion
  elsewhere in the dialog does not make WebKit relayout every row.

## View traps

- `collisionDialog`: Overwrite, Skip, Keep, and Restart ignore repeat clicks
  (`event.detail > 1`) so a double-click cannot answer an unread re-review.
  Closing the restart dialog keeps the location; teardown answers neither
  question.
- `encoderPanel`: element ids carry a per-instance suffix because several
  panels can be open at once.
- `fileList`: selection changes send an Input intent so the engine's draft
  gate runs; removal passes the title's identity, and drag tracks the pressed
  row's identity and re-resolves positions at release so mid-drag mutations
  cannot move another title. A Pass-through audio plan shows a check and an
  explicit label, not color alone. Late focus/hover after Escape must not
  reopen the audio-plan popover.
- `metadataLookup`: result covers load eagerly (decision surface) from engine
  `cover` addresses via `coverSrc`, never raw provider URLs.
- `remoteSource`: Select, Grab, and details accessible names include the
  indexer because mirrored releases share titles. Rows and progress read
  narrow accessors, never `view()`, so download ticks re-run no row.
- `tagPreview`: with several titles selected, the TSOA row omits per-title
  source values and can show blank where outputs keep their own.
- `workCenter`: Restart and Keep Location render only when an engine restart
  offer matches both operation and input.

## Foundation (`src/ui/foundation`)

- `JobRow` keys injected `actions` by `id` so progress ticks do not rebuild
  buttons mid-click.
- Open modals form one stack (`src/ui/foundation/internal/modal.ts`) where
  only the topmost handles Escape and Tab: listeners attach in capture phase
  on `document` (so Escape still fires when focus falls on `body`, pinned by
  `modal.test.ts`), and `stopPropagation` cannot order listeners on one node.
  Focus retries on the next frame because WebKit can refuse focus before the
  backdrop transition's style recalc or before content mounts.
- `.app-modal-*` in `src/ui/foundation/internal/dialogs.css` is the one shared
  dialog-body class exception outside `src/ui/foundation/`.
- `Progress` fill, stripes, and track keep at least 3:1 contrast in both
  themes (`src/ui/foundation/internal/tokens.css`).
