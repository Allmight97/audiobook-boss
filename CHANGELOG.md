# Changelog

All notable changes to AudioBook Boss™ will be documented in this file.

## [Unreleased]

## [1.24.3] - 2026-12-30

### Changed

- One Work card replaces the progress bar and the Work Center. It starts, shows and cancels exports, metadata saves and audio previews, with one overall bar per job split into a segment per title. Failed titles, titles with warnings and titles being worked on get their own line, and waiting and finished ones fold into one line each.
- Audible downloads show in the Work card too, so you can close the Audible window and still follow, cancel and see the result of a download.
- A finished job shows how it ended instead of returning to "Ready", and finished exports have a Show in Finder button (Show in Folder on Linux).
- The log file no longer records each export's encoder details, so ABB no longer reopens every finished book to read them. Start ABB with `RUST_LOG=info` to record them.
- Titles in a job go by their book title instead of their file name.

### Security

- Updated the bundled FAAC and FAAD3 to release 3.1.2. A damaged or malicious AAC file could overflow memory when FAAD3 is the chosen AAC decoder (`GHSA-f8hp-7p4r-63r4`).

## [1.24.2] - 2026-12-29

### Changed

- Quitting with metadata edits that aren't saved now asks first and says how many titles have them. Edits that a finished export already carries don't count.
- Settings changes apply right away without waiting out the custom-template typing pause, and workspace redraws share snapshots instead of copying them each frame.

### Fixed

- Recovering a shrinking metadata save that is interrupted again during rollback now restores the original book instead of setting the journal aside, and recovery syncs restored bytes before removing the journal.
- Starting an export or an Audible download on a slow or stalled disk no longer freezes the window.
- When a source being encoded ends more than a second before its stated length, as an incomplete download does, the export still finishes but now warns you, naming the file and both lengths.
- Importing a folder skips the hidden copy that an interrupted save can leave beside a book, instead of listing it as another title.
- Typing metadata for a file ABB can't read now says the text won't be kept, instead of seeming to accept it.
- Fields stay filled in when you save a title while ABB is still reading its tags.
- A stray file or a folder that can't be deleted in ABB's temporary folder no longer stops the rest of an interrupted export's leftovers from being cleared at launch.
- If Audible refuses an old sign-in just after you sign in again, the new sign-in stays connected.
- Saving settings after an initially unreadable file turns out to be corrupt keeps the saved `.unusable-*` copy's name if the replacement write fails and is retried.
- An invalid series number in custom output naming no longer repeats the "Invalid input:" prefix.

### Security

- Requests that carry your Audible sign-in no longer follow a redirect to another site.
- The log no longer records metadata search text, ASINs from lookups, the values in an unusable `settings.toml`, or the names of Audible titles that fail their audio check.
- Updated `zbus` to 5.19.2 and 6.10.0 (`RUSTSEC-2026-0724`, `RUSTSEC-2026-0740`).

## [1.24.1] - 2026-12-26

### Added

- The AudioBook Boss menu on macOS has an About item that shows the version and exact build.

## [1.24.0] - 2026-12-25

### Added

- One long book now encodes on several fast processor cores at once with the FFmpeg and Apple AAC encoders. On an M4 Max, a one-hour book went from about 17 seconds to under 3. Splitting uses more memory: a ten-hour stereo book peaked at 526 MB. FAAC, HE-AAC and Opus still encode each book on one core.
- Number of Jobs goes up to 16. Auto now uses every performance core on Apple Silicon Macs, and half the processor threads elsewhere. A number you chose keeps its meaning.
- VoiceOver and automation tools can now read warnings, tips, cover art, open panels and list positions, and buttons repeated for each book say which book they act on.

### Changed

- Importing reads each file once, eight files at a time, and titles appear as their files finish.
- A file that changed after import is read again when you export, instead of having to be removed and imported again.
- In an Audible batch, one title is unlocked while the next one downloads.
- While an accessibility tool is connected, moving to a text field with the keyboard selects its text. Clicking still places the cursor.

### Fixed

- The progress panel keeps the cover of the book being exported when you clear the list or select another book.
- Pressing a control through VoiceOver or an automation tool while it is scrolled out of view scrolls to it and presses it, instead of pressing whatever was drawn in its place. A control behind an open dialog can't be pressed.
- VoiceOver and automation tools can tell which text field has keyboard focus, so automation tools can fill it in directly.

## [1.23.0] - 2026-12-24

### Added

- VoiceOver and automation tools can now find, read and operate ABB's controls by name, including text fields, dropdowns and status text. The indexer key is never read out.
- A new app icon: an open book with a play button.

### Fixed

- Two titles whose names differ only in accents or letter case no longer overwrite each other when they replace an existing file. The second book gets a numbered name.
- Repairing the chapters of an M4B whose audio is kept no longer drops tags ABB doesn't edit, such as ASIN, ISBN, publisher and Apple's movement tags, or shortens a full date to a month.
- An M4B with a badly encoded text tag can be opened, edited and exported.
- After an interrupted tag save, a fresh copy of the same book can be imported and saved without deleting a hidden file first.
- A typed bitrate is saved when you press Tab, click elsewhere or close the panel, not only when you press Enter.

### Changed

- Updated the bundled FFmpeg to upstream master `66415b5ac9`, which fixes memory-safety bugs in reading some AAC, Opus, AC-3 and cover image data.

## [1.22.1] - 2026-12-17

### Fixed

- If ABB can't read `settings.toml` at launch, changes you make later are saved on top of your saved settings once the file can be read again, instead of replacing them with defaults. Settings and the workspace say whether reading or saving failed and when to retry or restart.
- When a metadata save stops partway through a batch, files already saved keep their edits, and the interrupted file is reported so you can check its tags before retrying.
- Saving tags or keeping the location for an export in progress now reports that edit's own result instead of a later edit's failure.

### Changed

- Updated the bundled FFmpeg, FAAC, and Opus encoders, with FAAC and FAAD3 at release 3.1. Opus exports on Linux now use libopus 1.6.1, the same version as macOS.

## [1.22.0] - 2026-12-15

### Changed

- AudioBook Boss now uses a native GPUI desktop interface on macOS and Linux.
- Enter a bitrate supported by the selected encoder, including 24 kbps for Opus. When selected titles use different audio settings, choose how to handle them before editing shared encoding options.
- Removing titles with unsaved metadata asks for confirmation and shows how many titles have edits.
- Work Center keeps long lists scrollable and shows warnings for completed exports.

## [1.21.0] - 2026-12-07

### Added

- Opening audio files with AudioBook Boss on Linux now imports launch file and `file://` URL arguments instead of opening an empty window.
- Settings now displays a visible warning when the OS cannot acquire an idle-sleep hold while exports or downloads are running.
- Failed cover thumbnails in metadata lookup can now be retried with a click.

### Fixed

- Keychain failures, out-of-order edit conflicts, and refused encoder edits now surface their actual error category and message instead of being mislabeled or silently dropped.
- A transient OS read error when loading `settings.toml` no longer renames the file to `.unusable` or replaces it with defaults on quit or retry; only corrupt files are set aside.
- Typing a custom naming template just before quitting now saves on shutdown, and PDF-only saves now honor the session's live output folder and naming defaults.
- Cross-device exports (such as publishing to a network share or external drive) now flush copied bytes to disk before exposing the final file name.
- Audible downloads now retry transient first-connect failures while failing fast on redirect-policy errors, cancel promptly during retry backoff, and match non-US account domains when sending supplemental PDF cookies.
- Settings pinned-defaults summaries now include pinned audio format and handling choices, and cover image responses sniff actual PNG, WebP, or JPEG image types.

### Changed

- Metadata, lookup, output template, and indexer text inputs now edit in local drafts (committed on pause, blur, or action) with keyed list updates and zero-copy cover/tag state settling, removing per-keystroke IPC lag.
- Switched FAAC encoding to zero-copy packed F32 input, removed the high-risk `>4 GiB` open-ended MP4 streaming-shift path in favor of an explicit validation error, and isolated FFmpeg operations behind the media pipeline.
- Updated bundled FFmpeg to upstream master `62a7268eb6` (preserving minimal audio-only components, capping QuickTime chapter timescales at 1000 Hz to prevent overflow on long audiobooks, and setting QuickTime chapter track language to `und`), hardened webview CSP, and updated `serde_json` (`1.0.157`), `sha2` (`0.11.3`), and development dependencies.

## [1.20.4] - 2026-12-05

### Fixed

- Applying an online metadata lookup result to a blanked metadata field now writes the looked-up value instead of clearing the field on save, and multi-title fields clear their "Mixed values" state as soon as a uniform edit is staged.

### Changed

- Consolidated title readiness, metadata form edits, export location offers, lookup results, and file-list drag reorder state into explicit typed states across the engine and UI, tightening internal state invariants with no changes to audio encoding, metadata tags, or saved settings compatibility since 1.20.3.

## [1.20.3] - 2026-12-05

### Security

- Tightened cover-art URL and DNS filtering to block additional non-public IPv6 address ranges (`2002::/16` 6to4 tunneling, `2001::/23` IETF protocol assignments, `2001:db8::/32` and `3fff::/20` documentation prefixes) with an owned pure-Rust check, removing the unmaintained `bogon` dependency while allowing future public IPv6 allocations.

### Changed

- Simplified repository verification tooling and updated development test and CI dependencies.
- No changes to audio encoding, metadata handling, or saved settings compatibility since 1.20.2.

## [1.20.2] - 2026-12-04

### Changed

- Upgraded the desktop runtime and UI foundation to Solid 2.0 stable (2.0.4), Tauri 2.13.0, Rust 1.100.1, and FAAC/FAAD3 3.0.1, retiring two legacy Linux GTK/glib security-audit suppressions and updating the bundled build and verification toolchains.
- No changes to audio encoding, metadata handling, or saved settings compatibility since 1.20.1.

## [1.20.1] - 2026-11-27

### Changed

- Saving metadata and cover art on M4B and MP4 audiobooks now updates tags directly instead of
  copying or remuxing the entire audio stream, using APFS copy-on-write clones locally on macOS and
  crash-safe journaled in-place writes on SMB network shares and other disks, while skipping
  redundant tag reads after a book is loaded.

### Fixed

- Saving metadata on macOS SMB network shares no longer fails with a permission error (`EACCES`)
  when extended attributes or ACLs cannot be copied.
- Interrupted metadata saves automatically roll back to the original file on the next import,
  read, cover load, or save—including after partial mid-write crashes—while refusing stale
  journals if the file changed elsewhere, handling filenames near the filesystem length limit, and
  preserving QuickTime cover metadata, multi-`udta` tags, non-standard freeform atoms, and
  overflowing front-`moov` or `>4 GiB` files safely.

## [1.20.0] - 2026-11-26

### Added

- Importing a local audiobook folder (or dropping audio and PDF files together) now detects
  companion PDFs, shows them with the PDF badge and in the File Inspector, and copies them into
  the final destination folder alongside the exported audiobook for both pass-through and encoded
  exports.
- Grouped multi-part titles imported from a folder share the folder's companion PDF and copy it
  once to the destination folder, while local source audio and PDFs are never deleted.

## [1.19.5] - 2026-11-25

### Fixed

- Saving metadata to a file now waits for any in-flight export replacing that same file (and vice
  versa), including on macOS when file names differ in Unicode normalization.
- Resuming a partial Audible download now verifies the server's returned byte range before
  appending, instead of appending mismatched bytes into the download.
- Replacing an existing audiobook whose file name differs only by letter case updates the existing
  file and keeps its spelling instead of leaving a second copy on case-sensitive disks, and
  prevents overwriting an input source file under a case-variant name.
- When every numbered file name from `-1` to `-99` is already taken, you can still open the
  conflict dialog and choose Overwrite Existing or Skip Existing instead of failing before the
  dialog appears.
- The conflict dialog now disables Keep Existing (and Overwrite Existing when a batch duplicate
  would need a numbered name) whenever a numbered name cannot be created, and explains why.

## [1.19.4] - 2026-11-24

### Changed

- Updated the bundled FFmpeg provenance notice included in the app bundle and decoupled Linux
  development and CI media-test tooling from the bundled FFmpeg commit by pinning a long-lived
  month-end FFmpeg 9 build. No changes to audio encoding, metadata handling, or app behavior since
  1.19.3.

## [1.19.3] - 2026-11-23

### Fixed

- Replacing an audiobook across drives no longer moves the existing file aside before detecting
  the cross-drive rename, and leftover replacement temp files are removed only after a new
  audiobook or companion PDF finishes publishing.
- Exporting to network shares and USB drives (ExFAT, FAT32, SMB) checks that its empty
  placeholder file is still untouched before moving the finished audiobook into place.
- Saving metadata now verifies every audio stream's packet count and payload bytes to end of
  file and checks that the source file did not change during the save, keeping the original
  untouched if the saved copy is truncated or the source changed.
- Embedded chapters whose end time comes before their start time are refused with the chapter
  named, instead of being silently adjusted.
- Partial Audible downloads import only complete, valid titles (with their own companion PDFs)
  and report any refused title instead of dropping it silently or leaving its files behind.
- When Audible rejects your sign-in (during a library refresh or a download), AudioBook Boss
  remembers that status across restarts until you sign in again or disconnect, while a
  temporary keychain lock no longer marks a working sign-in as rejected.
- AudioBook Boss refuses to start with a clear dialog if it cannot lock its working folder,
  instead of starting unlocked or crashing.

### Changed

- Updated bundled FAAC/FAAD3 to 3.0.0 (`af49a893f1`) and FFmpeg to a newer upstream build
  (`05c674c913`). Encoded audio parity is unchanged.

## [1.19.2] - 2026-11-20

### Fixed

- A title waiting in a batch shows its place among the titles still waiting, as "#1 of 2",
  not its row in the list. A title third in the list but first to wait used to show as #3.
- The status counts for a batch come from the engine. A batch that fails or is cancelled counts
  titles that already finished as completed, not as failed or cancelled.
- The next launch removes empty output folders left when an export was killed. A folder that
  holds a file, or one AudioBook Boss did not create, is left alone. A folder on a disk that is
  not connected is left for a later launch.

### Changed

- The bundled FFmpeg note names the exact FFmpeg commit the app is built from, where that source
  lives, and the one patch the build applies.

## [1.19.1] - 2026-11-13

### Fixed

- A chapter title longer than 255 bytes is no longer cut in the middle of a character in the
  chapter list some players read (the Nero `chpl` list in M4B files).
- Damaged cover art and rare AAC variants are handled more safely on import, from the updated
  FFmpeg.

### Changed

- FFmpeg is updated to a newer upstream build. Encoded audio is unchanged.

## [1.19.0] - 2026-11-13

### Added

- **Save PDF** for Audible titles that offer a companion PDF: it saves only the PDF, without
  downloading the audiobook, into your output folder where that audiobook would go under your
  naming layout (for example `Author/Series/Book 5 - Title/Book 5 - Title - Supplemental
  PDF.pdf`). A second save of the same title gets a " (2)" name. It is refused, before anything
  downloads, while another download runs, for a title you can't acquire, and when no output
  folder is set.

### Fixed

- A failed Audible download no longer leaves its temporary files behind until the next launch.
- An Audible download whose import finished just as its temporary files were cleaned up no
  longer stays shown as running.
- Downloaded files are matched to the session by one spelling of their path, so an import no
  longer depends on how the cache folder was reached (for example through a symlink).

## [1.18.6] - 2026-11-12

### Fixed

- A title that fails in a multi-title export now shows as failed when it fails, not when the
  whole export ends.
- A cover-art message no longer comes back after it hid, and a local cover error no longer hides
  later notices.
- A second quit request while the "work is still running" prompt is open no longer opens
  anything new.
- If an export task stops on an internal error, the export ends as Failed with the message "The
  export stopped on an internal error." and releases its source files. Before, it could show as
  running until restart.
- After such an internal error, later exports, cancels, and the work list keep working. Before,
  they failed until restart.

## [1.18.5] - 2026-11-11

### Fixed

- The app now includes FFmpeg's LGPL 2.1 license and a note naming the FFmpeg source it is
  built from, in its `licenses` folder beside the FAAC and Opus licenses.

## [1.18.4] - 2026-11-11

### Changed

- FAAC HE-AAC files sound slightly different and are up to 1% smaller. The bundled FAAC now
  uses upstream's retuned noise shaping for HE-AAC; in a blind listening test on real
  narration the old and new files could not be told apart.
- Audible sign-in and library requests run on ABB's own network client, so ABB carries one HTTP
  and TLS stack instead of two. Building ABB on Linux no longer needs OpenSSL (`libssl-dev`).

### Fixed

- AAC files with a 7.1 channel layout (channel configurations 11 and 12, or a 7.1 layout
  described in the stream) now import. ABB used to refuse them when FAAD3 decoded them.

## [1.18.3] - 2026-11-10

### Changed

- The app is smaller. The bundled FFmpeg now builds only the formats ABB imports and writes; the
  engine's release build shrank from 34 MB to 20 MB.
- A file with an MP3, M4A, M4B, AAC, WAV, FLAC or MKA extension whose content is another format
  (Ogg, AIFF, CAF, WMA, raw AC-3) no longer imports. ABB goes by what a file holds, not its name,
  so such a renamed file used to import; it now shows as invalid. So does a WAV, MP4 or MKA whose
  audio is a codec ABB does not list, such as DTS in an MKA. AC-3 and E-AC-3 audio in an M4A or
  M4B still imports, and covers in GIF, BMP, TIFF or WebP still import and save. A JPEG XL cover in
  an MP3 blocks a tag Save of that file: the Save fails and the file stays unchanged.

### Fixed

- Saving a tag edit on a raw AAC (.aac) or WAV file that cannot hold the edit now fails with a
  reason in the Work Center and keeps the edit pending. It used to report success and drop the
  edit. A WAV still saves title, author, album, genre, date, comment and track number.
- Exporting an Opus MKA with a PNG cover to M4A without re-encoding no longer fails; the PNG
  cover is kept.

## [1.18.2] - 2026-11-10

### Fixed

- A Native AAC export no longer stalls forever on some books. FFmpeg's AAC encoder could
  re-encode one frame without end after a near-silent stretch before a loud onset; a 9.6-hour
  book stopped at about one hour with the CPU busy. The bundled FFmpeg now carries the upstream
  fix.
- A title you switch from Opus back to M4B keeps its AAC bitrate. It used to take the Opus
  bitrate instead.
- Preserve on an M4B with a cover keeps new chapters longer than about 8 minutes. The export used
  to fail because those chapters were lost.
- A title that already finished no longer reads "Cancelling" in the status panel after you
  cancel a whole preview.
- A bitrate the engine refuses for several selected titles leaves the field on "Mixed". It used
  to fill in one title's number.
- A download that finds no usable Audible sign-in now asks you to sign in again. It used to fail
  with a protocol error while the account kept showing Connected.
- Settings keeps naming the copy of an unreadable settings file when the first save after it
  fails. The notice used to vanish once a retry saved.
- A cover you pick is saved as the front cover. An MP3 or FLAC used to get it as picture type
  "Other", which some players do not show as the cover.
- Dev builds write their own log file. A dev launch used to append to the installed app's log.
- An Audible title whose license Audible refuses is no longer downloaded. A refused license
  that still carried a download link used to start the download. ABB now stops and shows
  Audible's reason.
- A failed Audible download now says why. When a title could not be read, the status line showed
  only "Acquisition failed." and dropped the reason. It also showed a job as finished while
  later titles still ran, which let Disconnect remove the sign-in during a download.
- An export keeps the cover the app shows. A file with several pictures, such as an MP3, FLAC
  or MKA with the front cover after another picture, exported the first picture instead of the
  front cover.
- A preview of an Opus title now matches the final file's name and container. An M4A Opus
  preview was named `.m4b`, and an MKA Opus preview was written as an MP4 file named `.m4b`.
- A one-title export no longer shows as failed or cancelled while it still cleans up its files.
  Work Center, quit handling and the dev tool treated it as finished too early.
- A failed Prowlarr search or connection test shows only a short message. It used to print the
  start of Prowlarr's reply, which can hold a tracker passkey. A reply of the wrong shape no
  longer quotes its content in the error.
- The Indexer URL field keeps exactly what you type. It used to rewrite `HTTPS://Host:443/` while
  you typed. ABB cleans the address when you Test or Save, and a refused address stays visible
  beside its reason.
- Settings lists every Indexer category you saved and lets you uncheck it. Only the two known
  categories (3030 and 3000) used to show.
- A default you change while a settings Reset runs now stays on screen and in the settings file.
  The screen used to reset while the file kept the change.
- The Number of Jobs control locks whenever ABB would refuse a change, including during an export
  and while tags save. It used to lock only while Start prepared an export.
- Dragging a file reorders the title you grabbed, even when an import or a removal changes the
  list during the drag.
- ABB retries a failed removal of a finished download's files on its own, after 30 seconds. The
  wait doubles after each failure, up to 10 minutes.
- A failed processing run with no detail says "Processing failed." once. It used to repeat it.
- A tag that is not valid UTF-8, such as an ID3v1 or WAV tag written in Latin-1, shows as its
  text: "Café". It used to show broken characters, and a development build stopped when it
  exported such a file. Saving another field keeps the tag's original bytes.

### Changed

- Bundled FFmpeg now follows current master. Native AAC still uses the NMR coder,
  which no release includes yet. This build picks up the AAC coefficient restore,
  Opus and Ogg Opus link fixes, an HE-AAC SBR reset when the decoder is flushed,
  and durations for spliced ADTS frames. Linux readback tools are the BtbN build
  of that same commit.
- An Audible reply with an empty PDF address now means the title has no Supplemental PDF. The
  library no longer offers one and the title imports without it. An empty address used to count
  as a PDF the title then had to download.
- Imported files now sort the way the Sort button does. `Chapter 01 - Part 1` comes before
  `Chapter 1 - Part 2`, `Book` comes before `Book1`, and `über 2` comes before `Über 10`.
- Cancelling an export that waits for a free slot takes effect at once. It used to wait for the
  next periodic check.
- A settings Retry that never reached ABB now says "Retry didn't reach ABB." The note goes away once a later change reaches ABB.
- Settings shows pinned defaults in the encoder panel's words: "VBR", "FAAC" and "Opus (libopus)".
  It used to show "VBR_TARGET", "faac" and "opus".
- The audio plan popover shows the planned sample rate only. It used to show the source rate
  first, as in "44.1 → 48 kHz".
- The Indexer's busy message reads the same wherever it appears. It used to list search, grab and
  save in two different orders.
- Audible titles end where Audible's download says the book ends, a fraction of a second earlier
  than before on some titles. Keep original audio can no longer merge several Audible titles into
  one file; encode them instead.
- Audible decryption no longer needs .NET. ABB decrypts AAX and AAXC downloads itself with the
  bundled FFmpeg, and setup, CI, and the app bundle no longer include a helper program.
- ABB calls the bundled FFmpeg through its own layer, `abb-ffmpeg`, in place of the `ffmpeg-next`
  wrapper. Exports of ABB's test files are byte-identical to before. An FFmpeg error now names the step that
  failed: "FFmpeg error: cannot open the input: Invalid data found when processing input".

## [1.18.1] - 2026-11-07

### Fixed

- Start and Preview work again after a grouped download title has exported. The finished title
  no longer blocks the next book.
- A cover no title can take no longer says it loaded. ABB now says to select one usable title.
- A wrong Audible handoff path or URL can be corrected and tried again, without starting the
  browser sign-in over. ABB shows the reason and keeps waiting.
- Saving tags no longer waits for a running export to free a slot. A Save used to lock title
  selection and Start until an export finished. A Save can now run as one job above the limit.

### Removed

- Work Center no longer shows a queue position (`#2`, `#3`) beside an export. An export starts
  at once, so the position almost never appeared.

## [1.18.0] - 2026-11-06

### Added

- Cmd+Q now needs a second press within 3 seconds, so a stray press does not close ABB. The
  first press shows a reminder. Turn this off in App Settings under Quitting. If work is
  running, one press goes straight to the question before quitting.

### Fixed

- Cmd+Q and the Quit menu item now ask before stopping running work and write waiting Saves
  first. They skipped both before. Dock Quit and logout still ask nothing, but now save first.
- Opening an audio file from Finder while ABB is running no longer crashes the app.
- Opening an audio file while ABB is closed now imports it, instead of starting with an empty
  list.
- A failed Indexer grab now says in one line which side is down (Prowlarr, the downloader, or
  the indexer) and names it, instead of Prowlarr's raw JSON cut off mid-word. It names a
  downloader only if that downloader is in the group Prowlarr sends to.
- A grab batch counts releases Prowlarr never confirmed apart from failed ones.
- A title joined from sources that already have chapters now warns in Work Center when a
  source's length is unknown and the later chapters may start too early, as it already did
  for sources without chapters.
- An Indexer API key saved earlier that has a character that cannot be sent in a request now
  makes search, grab, and Test connection say so, instead of sending the request with no key.
- Editing the title or author query, or the source, while a metadata lookup result is being
  applied, or while a queue Apply moves on to its next title, now says "Apply stopped because
  the search changed. Apply again." instead of leaving the earlier "Found" or "Applied" line
  in place.
- A queue Apply whose chosen cover failed to load still says so when the next title has no
  search text or cannot be selected, instead of dropping the cover failure.
- A refused Indexer URL or API key stays refused until you replace it, and its reason stays
  in the error line. Before, editing another field cleared the error, and Save stored the old
  value while the field still showed the refused one.
- When the drag-and-drop listener cannot start, the import area now says drag and drop is not
  working and points to Add Folder; the Opus "Player compatibility" link says why when the
  page does not open.
- When a selected file's tags cannot be read, the status line now names the file and says
  the fields shown are not its tags, so a Save no longer writes over tags you could not see
  without warning.
- An Indexer API key with a character that cannot be sent in a request is refused when you
  enter it, instead of being sent as no key and read as a generic rejection.
- Submitting with an invalid file in the list now says "Submitted to Work Center. 1 invalid
  file was left out." instead of only "Submitted to Work Center."
- Pasting text that is not a web address while the pointer is over the cover now says "This
  is not an image URL." instead of doing nothing.
- Choosing "Keep location" on an out-of-date restart offer now says the offer no longer
  matches, as Restart does, instead of doing nothing.
- A rejected naming template and a Browse button that cannot open the folder dialog now
  show the reason in the notice, instead of only logging it.
- Opening an unsupported file with ABB from the OS now shows the same "no supported files"
  notice as importing one, instead of doing nothing.
- A click on a row, Select All, or a keyboard selection while a Save runs now says
  "A Save is running. Try again when it finishes." A metadata edit or cover change dropped
  because the selection changed says "Your edit was not applied because the selection changed."
- Editing the metadata search query or source while a search runs now ends the status
  with "Search stopped because it changed. Search again." instead of "Searching…" forever.
  Changing the apply mode or replace-cover option no longer cancels a running search.
- A download that imported some titles and failed on others now says which failed,
  instead of only the count imported.
- The app writes a log file (`~/Library/Logs/com.audiobook-boss/abb.log` on macOS), so a
  failure in an app opened from Finder can be read. Failures the window used to show
  only in its console now reach that file too. It moves to `abb.previous.log` at a launch
  that finds it over 5 MB.
- With nothing running in this window, the step line reads "Ready" instead of
  "Waiting for files...", which it showed even with files loaded.
- Work Center's "Failed to show the exported file" message clears when a later
  attempt works.
- A CUE sheet that ABB ignored or could not read no longer shows a "chapters from"
  line in the file list.
- Screen readers announce a file-list row and its reorder button by the title
  label, as the row shows it, instead of by the file name.
- Work Center gives the reason for a skipped or cancelled title, as it already did
  for a failed one.
- A metadata edit waiting for an export to finish reading its file is no longer lost
  when its title is removed and imported again and a later Save changes another field.
- When a waiting Save failed and a newer one for the same file succeeded, the form
  no longer returns to the failed value, which the next Save would have written back.
- When two waiting Saves to one file both fail, the form keeps your newest value after the
  title is imported again.
- Reordering several selected titles no longer loses what you typed into the form
  when an import or download finishes afterward.
- A Save that only updates finished outputs no longer marks a later Save as done
  while that Save is still writing.
- Pressing Start or Preview clears a finished preview's stage, bar, and cover from
  the status header, so a failed preview no longer reads as the new export's status.
- After you start an export, the status line reads "Submitted to Work Center." without
  a Completed stage or 100% bar, since the work has only been accepted.
- The Audible status shows it is busy while the library loads after an account
  check, instead of reading idle until the load ends.
- The metadata lookup queue names each title as the file list does, by its title
  tag, instead of by its file name.
- After a Save, the file list shows each file's new size, and a saved title's
  audio plan no longer drops back to checking.
- The Preview Audio tooltip names the sample length ABB renders. A title of more
  than 18 files runs longer than 90 seconds, and the tooltip now says so.
- When a path can't be built, the output Example line says why, such as the
  unknown template token and the tokens allowed, instead of a generic message.
- Work Center and Status Panel buttons (Cancel, Show in Finder) no longer lose a
  click when a progress update lands between press and release.
- The file list shows the full list of supported audio formats from the first moment.
  Before, it read "Supports audio files" until a background lookup finished.
- After a finished Audible download, the status line now shows later library
  loads and failures, sign-in guidance, and the sign-in warning instead of
  keeping the old download result. A running download also shows its progress
  over an older sign-in or account failure.
- A good Audible library load now replaces an earlier sign-in or account failure in the
  status line.
- The Auto sample rate and channels options no longer read "Differs by title"
  when only some of the selected titles use Auto.
- A title made of several files with no chapters now shows the chapters ABB
  sends to the output, one per file, instead of no chapter count.
- A keystroke typed into the blank form just as an import selects a title no
  longer lands on that title as an unsaved edit.
- Text typed during an export is no longer wiped when ABB removes the finished
  Audible download. The form keeps it, and Save writes it to the exported file.
- After a Save, the file list shows the title and author you just saved. Before,
  it kept the old name until the file was imported again.
- Saving a cover on one file now refreshes only that file's thumbnail in the
  list. Before, every thumbnail faded and reloaded.

### Removed

- MP3 is no longer an output format. MP3 files still import, and export to M4B or
  another output format. Keep original audio on an MP3 source now asks you to choose
  encoding settings.

## [1.17.1] - 2026-11-05

### Changed

- The Indexer URL and categories now live in `settings.toml` with every other
  setting. A damaged connection is kept and named in the recovery notice instead
  of being overwritten, and a failed save is retried. `indexer.toml` is no longer
  read, so enter the connection once more.
- Credentials are stored under a new service name, so sign in to Audible and
  enter the Indexer API key once more. The old entries stay in the system
  credential store until you remove them.
- Reset all settings also clears the Indexer URL and categories and keeps the
  API key. It is refused while an Indexer search, grab, or save is running.
- MP3 exports write the album sort as a real TSOA frame. ABB still reads the
  older `sort_album` tag.
- A full test audit removed about 155 tests that protected nothing and added
  end-to-end proof that every output route, edit, Save, setting, and cleanup
  path reaches real files. UI tests now replay replies recorded from the real
  engine.
- Guidance and code comments were audited against the code, and more of their
  rules are enforced by checks.

### Fixed

- An exported title whose Audible download was removed reads as finished, not
  as an error.
- Blanking a field on an MKA, or an upper-case series tag on an MP3, removes it.
  Before, the job said Completed and the tag stayed.
- Restarting a title that is still queued removes its empty folders before the
  restart finishes.
- After you remove a title above the Shift-click anchor, the next Shift-click
  extends from the right title.
- An Audible book with no decryption key fails before the download, not after
  the whole book has downloaded.
- The Audible lookup fallback keeps the series.

### Removed

- The Audible PDF live probe, and Indexer Disconnect, which no screen offered.

## [1.17.0] - 2026-11-05

### Added

- Settings → Decoding offers the FAAD3 AAC decoder beside Auto. It reads
  Audible books and surround AAC, downmixed with its center channel.

### Changed

- Preview Audio is one button. Each title's preview is 90 seconds with the
  export's metadata and no chapters. A merged title plays the start of each
  file in order, at least 5 seconds each, so you hear every join.
- The bundled FAAC encoder is FAAC 3. With profile Auto, 64 kbps stereo at
  32 kHz now encodes HE-AAC v1 instead of AAC-LC.
- Bundled FFmpeg is refreshed to November 4 upstream, with AAC, MP3 chapter,
  Opus, and MP4 fixes. Native AAC output sounds the same.

### Fixed

- A merged title's chapters start where each file starts, also after a
  variable-bitrate MP3 without a length header or MP3 parts joined into one
  file. Before, every later chapter could start seconds early.
- Apple AAC exports end at their last sample instead of playing 14 ms past it.
- A FAAC HE-AAC book kept with Preserve after a chapter repair keeps its full
  length and timing when ABB imports it again.

### Removed

- The 15, 30, 45, and 60 second preview lengths.

## [1.16.0] - 2026-10-26

### Added

- On Linux, a saved Audible sign-in and Indexer key survive a restart when the
  desktop has a keyring (GNOME, KDE, gnome-keyring). Without one, the account
  view says sign-in will not be remembered after a restart.

### Changed

- ABB uses far less CPU while idle. Progress bars shimmer only while work is
  running, and under Reduce Motion a running bar shows still stripes instead.
  Progress bars have stronger contrast in light and dark mode.
- A download no longer rebuilds every row of a large Audible library, and the
  Audible and Indexer lists keep their scroll position when reopened.
- Bundled FFmpeg is refreshed to October 18 upstream, with the Native AAC NMR
  encoder, short-window and intensity-stereo fixes, and newer MOV and AAC
  decoder fixes.
- Dependencies are updated, closing advisories in the certificate checks
  every HTTPS connection uses, Audible included.

### Fixed

- Audible downloads work again. Audible had been denying licenses to ABB's old
  device profile; ABB now registers as a current Audible for iPhone. Sign in to
  Audible again once so the new profile takes effect. A denied license now
  says why instead of reporting a missing download URL.
- A tag Save never damages the original file. ABB writes a copy, checks it
  against the original, and only then replaces it; a read error can no longer
  turn a long MP3 into a short one.
- Publishing a finished title never replaces another file, and a name the disk
  cannot hold is refused before encoding.
- A settings value a new release no longer accepts resets only its own group,
  with a notice, and an unreadable settings file is kept aside instead of
  being overwritten.
- An Audible error shows "Needs sign-in" or fails the one title, instead of
  looking like an empty or shorter library.
- Large or undecodable source covers, chapters that are slightly off, and CUE
  `FILE` names no longer fail a whole conversion.
- A title shows Completed only after its file exists, refused changes say so,
  and an import lists the files it could not read.
- A second copy of ABB on the same folders refuses to start instead of
  deleting the first one's work.
- A click selects the title it was aimed at even after the list moves, and a
  stale lookup or preflight result no longer lands.
- ABB reads the iTunSMPB gapless timing of HE-AAC files correctly.

## [1.15.0] - 2026-10-04

### Changed

- Covers load once and faster everywhere: the file list, Lookup results, the
  Audible library, the main cover, and the preview. Thumbnails fade in, and a
  cover that cannot load shows a placeholder instead of a broken image.
- Quitting while work is running lists what quitting would stop, including
  exports still being prepared. Work that starts while you decide is asked
  about too. If ABB cannot save your settings at quit, it offers Retry.
- Audiobooks opened from Finder (Open With, or dropping on the app icon) are
  imported, also when ABB was not running.
- An audio change for several selected titles applies to all of them or to
  none, and names the titles that cannot take it.
- Indexer searches use exactly the categories you chose. The default is Audio
  and Audiobooks; at least one category is required, and Audiobooks is
  recommended.
- Disconnecting the Indexer no longer affects Audible downloads.
- ABB starts even when leftover working files from an earlier run cannot be
  removed.
- Work Center now takes its operation list and display order from the engine,
  with one update contract for progress and retained history.
- Reopening ABB's window keeps the Audible library, its selection, and any
  download in progress, instead of showing an empty library.
- Refresh Library waits while a download is running, and Connect and Logout
  wait for each other. Switching between Audible and Indexer keeps the title
  filter and search text.

### Fixed

- OpenLibrary covers in Lookup results load again.
- After you save metadata into an imported file, that title can still be
  exported and given audio choices; before, it said the audio had changed and
  needed a new import.
- Start refuses a title that has no title tag or typed title, and names it,
  instead of exporting an audiobook with no title.
- A preview length that is not a positive number is refused instead of
  running as a full-length export.
- Two imports started close together are added in the order you started them.
- An Audible sign-in that Amazon never finishes now fails after a minute
  instead of blocking the Acquire window until ABB quits. A mistyped handoff
  path can be corrected without signing in again.
- After launching from pinned defaults, pinning again saves the defaults on
  screen instead of older ones from before the launch.

## [1.14.0] - 2026-10-02

### Changed

- Saving metadata while an export is reading the same file no longer risks
  changing the file mid-export. A file you imported from disk is updated as
  soon as every export reading it finishes. The save shows as waiting until
  then, and the status says when it was written or failed. An Audible
  download is never changed; its edits go with its exports.
- Saving metadata for a title that is exporting, or already exported, updates
  that export's audiobook too: its tags and cover, before or after it
  finishes. If the edit would change where an unfinished audiobook goes, the
  title's row in Work Center offers Restart (at the new location, removing its
  unfinished output and the empty folders made for it) or Keep Location (it
  finishes where it is, with the new tags). A refused restart can be tried
  again. A finished audiobook is retagged where it is and never moved.
- A cancelled or failed title removes the empty folders made for it right
  away, without removing a folder another export is writing into.
- The encoder panel's Auto sample rate and channels show what the export will
  actually use.
- Quitting or closing the window while exports or Audible downloads are
  running, or while metadata changes wait to be saved, asks first. Quitting
  then cancels the exports, downloads, and any running preview cleanly and
  saves the waiting metadata changes before ABB closes. If that takes longer
  than about 15 seconds, ABB asks whether to keep waiting instead of closing
  with changes unsaved.
- An Audible download that finishes while an export is being prepared, or
  while you choose what to do with existing files, is added to the list when
  that ends instead of being discarded.
- If more existing files appear while you choose what to do with them, ABB
  asks again before overwriting anything you have not seen.
- Exporting a downloaded title again after its first export removed the
  download now says the download is gone and needs acquiring again.
- An indexer release already sent to your downloader is not sent twice, even
  when Grab is pressed twice quickly.
- Typing into a field you set to Blank replaces the Blank with what you typed.
- Saving metadata while a preview is running, or while an export is waiting
  for you to resolve existing files, waits for it the same way and then
  writes, instead of refusing the save.
- A preview shows while it is being prepared, reviewed, queued, and run;
  Cancel stops the actual preview; and reopening the window returns to a
  preview still running.
- The status-panel thumbnail shows the cover the export will use, including a
  custom one.
- Dropping a file that is not a supported image onto the cover explains why it
  was not used.
- The inspector shows the selected title's real position and source count.
- Grabbing several indexer releases sends them in order, keeps each one's
  outcome, and Retry resends only the ones that failed.
- Moving titles up or down by clicking twice quickly moves the title you
  clicked, not whichever title the first move put in its place.
- Titles tagged with only dots ("." or "..") no longer misplace their folder.
- Quitting while an indexer search or grab waits on a slow server no longer
  hangs.
- The bundled FAAC encoder is the formal FAAC 2.2 release.
- Settings are stored in a new format. This version starts from the default
  settings once; set your defaults again, including the Indexer URL and
  categories (a saved Indexer API key is kept). From then on every choice
  takes effect at once and is kept between launches. If a choice can't be
  saved (for example, the disk is full), it stays in effect, ABB says so, and
  it is saved on the next change, on Retry, or when ABB quits.

### Removed

- The external FDK AAC encoder and everything that supported it: the FDK
  option and its profile and Afterburner controls in the encoder panel, and the
  Settings section for the custom FFmpeg path, Recheck FDK, and Homebrew setup.
  Encoding uses the bundled encoders: Native AAC, Apple AAC, FAAC, and Opus.
  Auto always resolves to Native AAC. v1.13.2 is the last version with FDK.

## [1.13.2] - 2026-09-28

### Fixed

- A shared metadata edit (for example Author across several selected titles)
  is no longer dropped when a later edit changes a different field; the form
  can no longer show a value that saving or processing won't write. A custom
  cover followed by a text edit is kept the same way.
- Processed books now get the series sort key (TSOA) the tag preview shows,
  replacing a stale one from the source; novellas numbered like 2.5 sort
  between whole books.
- Typing in the metadata form does less work: keystrokes no longer send the
  cover image with each output-path preview and validation, and file-list
  updates that leave the selection unchanged no longer reload the form.
- An Audible download no longer picks a cover or sample link over the book's
  audio link when the license response carries both.

### Changed

- Audible download progress now reads "Requesting download license." while
  the license is fetched.
- Developer docs: `docs/DECISIONS.md` is retired. Each still-operative design
  reason now sits beside the rule it justifies, in the owning `AGENTS.md` or at
  the enforcing code; PR bodies and git history keep the chronology.
- Developer upkeep: `bun run clean` removes release build output, `dist/`, and
  caches while keeping the incremental dev build; the release steps run it after
  publishing and verify the published DMG by checksum.

## [1.13.1] - 2026-09-27

### Changed

- Updated the bundled FAAC encoder to upstream `d841c4e` (2026-09-27): real
  mid/side stereo, better Huffman and quantizer choices, and realigned HE-AAC
  analysis. With profile Auto, FAAC now picks HE-AAC up to 32 kbps per channel
  (was 22), so a 64 kbps stereo book encodes as HE-AAC instead of AAC-LC.
  Choose AAC-LC explicitly to keep the previous result. Timing of files ABB
  writes, and re-import of older ABB FAAC files, is unchanged.

## [1.13.0] - 2026-09-27

### Added

- Work Center can cancel one title in a running multi-title export; the other
  titles keep going, and the cancelled title keeps its Audible download (#513).
- Each finished title in Work Center has a "Show in Finder" button (named for
  your system's file manager) that reveals the exported audiobook (#513).

### Fixed

- Metadata edits write only the fields you changed. Blank then Keep no longer
  clears a field on every selected title; an invalid file in the selection no
  longer clears untouched fields; an inherited series number like `7/8` no
  longer blocks unrelated edits; and unchanged cover art is no longer
  rewritten by text edits or Lookup applies (#509).
- Edits changed while validation is running are no longer lost or overwritten
  by the older result, including before processing and in the output-path
  preview.
- A replaced cover stays in place after saving a text edit on a file with no
  text tags.
- Failed metadata saves show each file's reason in Work Center, and save
  errors show a readable message instead of "see console".
- A failed save no longer leaves a hidden `.abb_meta_*` file beside the
  audiobook.
- Cover URLs can no longer reach private network addresses through IPv6
  literals, redirects, or environment proxies; local cover images over 32 MB
  are rejected, and a 401/403 response suggests loading the image from a file.
- Cancelling a preview stays cancelled; a failure that arrives afterwards no
  longer turns the row from Cancelled to Failed (#510).
- An export rejected at collision review no longer leaves behind an empty
  output folder it created, and a failed export removes every folder it
  created (#510).
- Logout is refused while an Audible acquisition is running, so titles not
  yet handed to Input are not purged (#510).
- A title Audible returns without usable audio shows one message instead of
  two (#510).
- When an audiobook exports but its companion PDF can't be saved, the title
  shows Done with a warning instead of Failed, and its Audible download is
  kept so reprocessing can save the PDF (#513).
- Titles skipped because their output already exists keep their Audible
  downloads until you remove them, log out, or relaunch; only fully exported
  titles release their downloads (#513).
- Cancelling an external FDK export now stops it promptly even while the
  encoder is reporting progress quickly (#513).
- Changing concurrency while an export is waiting to start is refused, so the
  waiting export can't run under the old limit (#513).
- Resetting settings while an export is running now says to wait for it to
  finish, instead of showing a concurrency error under the FFmpeg path (#513).

### Changed

- Work Center's Source button, which opened the original input file in its
  default app, is replaced by the reveal button above (#513).
- Metadata Lookup's queue apply validates each title when it moves to the next
  one, and the last title's applied values stay as form edits until saved or
  processed.
- Work Center names each export after its books (for example "Tidy First + 1
  more"), using a title edited in Metadata when there is one, so concurrent
  exports can be told apart (#510).
- A multi-title Audible acquisition shows one continuous progress bar instead
  of restarting at each title (#510).
- Retired the unused global merge route; grouped titles remain the way to
  combine sources into one audiobook (#510).
- The dev-log summary no longer counts small, inaudible clipping (up to
  +1 dBFS) as an actionable warning; larger clipping and invalid samples still
  warn (#513).
- Cancelling an export or a title no longer marks the dev-log session
  degraded or indeterminate (#513).
- Updated the frontend to Solid 2.0.0-rc.10 and Effect 4.0.0-rc.118, and
  refreshed build and test tooling (Vitest 5, Vite 8.3, Biome 2.5.14) and the
  Tauri dialog/opener plugins.

## [1.12.1] - 2026-09-25

### Changed

- Simplified encoder setup and run-log internals: consolidated bitrate-range
  validation onto one source, replaced the unsafe FFmpeg encoder-lookup
  wrapper with a safe call, and removed dead validation paths and the
  redundant `encoder/common.rs` module. No user-visible behavior change.

## [1.12.0] - 2026-09-23

### Added

- FDK profile selection: Auto follows VBR quality, with manual AAC-LC, HE-AAC v1,
  and HE-AAC v2 choices. Auto uses HE v2 for stereo VBR 1 (HE v1 for mono),
  HE v1 for VBR 2, and AAC-LC for VBR 3–5. Existing FDK settings adopt Auto.
- Rough FDK size estimates for supported stereo profile/quality combinations
  at 44.1/48 kHz, using FDK's published reference averages. Other combinations
  retain “Size varies with audio”.

### Changed

- Default audio handling uses Native AAC (NMR) at a 65 kbps target when encoding
  is needed. FDK AAC remains available as an explicit choice with VBR 3 as its
  encoder default.
- Rename the Recommended audio-handling choice to Default throughout the app.

### Fixed

- Validate FDK profile sample-rate/channel requirements before processing, and
  apply mono signaling correction only to HE-AAC v1 output.
- Show the concrete FFmpeg detection failure when FDK AAC is unavailable.
- Check whether the Homebrew FFmpeg formula still offers FDK before its setup
  script installs, reinstalls, or upgrades anything.

## [1.11.0] - 2026-09-23

### Added

- Group selected files into one audiobook title, reorder its sources, and edit
  metadata and audio settings once for the whole title.
- Set audio preferences in App Settings, edit individual titles in their audio
  popovers, and apply changes to selected titles together.
- Create tagged, chapterized MP3 titles by passing through suitable MP3 sources;
  encode Opus titles in M4A or MKA with player compatibility guidance.
- Choose FAAC profile Auto, AAC-LC, or HE-AAC v1 with ABR or quality-based VBR.

### Changed

- Recommended audio handling keeps suitable compact audio and otherwise uses
  FDK AAC when available, with Native AAC (NMR) as fallback. User Preference
  applies the saved encoding choices; Keep original audio never silently encodes.
- Simplify encoder controls, show resolved Auto values inside selectors, and
  place FDK Afterburner beside the encoder choice. Afterburner defaults to off.
- Show estimates beside each title. Quality-based VBR says “Size varies with
  audio” rather than presenting an unsupported bitrate estimate.
- Update bundled FAAC to upstream `1cbe2a0`, Solid to 2.0.0-rc.9, and Effect to
  4.0.0-rc.117. Retain the current NMR implementation, verified against upstream.
- Record accepted audio decisions, ordered source paths, output paths, and
  observed output audio properties in processing logs.

### Fixed

- Retain every source through grouped processing and mixed-result cleanup.
- Reject queued sources changed after planning before encoding with stale settings.
- Preserve chapter timing, packet boundaries, and metadata across supported
  copied and encoded titles, including FAAC HE re-import.
- Retry failed audio-plan queries on reopening, show invalid grouped sources
  and multichannel pass-through accurately, and prevent MP3 encoding choices.
- Read bounded MKA cover attachments and handle cover replacement and removal.

## [1.10.0] - 2026-09-18

### Added

- Keep original audio per book in mixed batches while exporting updated tags,
  artwork, and library folders. Supports AAC in M4B/M4A and MP3 files.
- Show each input’s bitrate, sample rate, channels, and codec, with a quiet
  suggestion when its existing audio is already compact.
- Bundled FAAC HE-AAC with a numeric ABR target and 32, 44.1, or 48 kHz output.
  Select it explicitly; Auto keeps its existing order.

### Changed

- Refresh FAAC to September 18 upstream source, including revised HE-AAC
  high-frequency reconstruction. Retain safe initialization for parallel jobs.
- Refresh bundled FFmpeg with MP4 metadata-read fixes and current media handling;
  retain the NMR encoder and nonzero chapter-start correction.

### Fixed

- Reject a changed source before a queued original-audio export copies it.
- Show source bitrates in kbps throughout the interface.
- Keep processing validation errors visible when the selected encoder cannot
  use the source sample rate.
- Keep FDK HE-AAC mono output mono in both Apple and FFmpeg readers.
- Load saved FAAC encoder defaults from experimental builds without resetting
  other preferences or requiring settings recovery.
- Preserve FAAC output's playable interval and final audio through Apple playback
  and ABB re-import on macOS.

## [1.9.0] - 2026-09-15

### Added

- Keep the Mac awake during active encoding, acquisition, Indexer handoffs, and
  metadata saves. Enabled by default with a Settings opt-out; display sleep
  remains available and an idle app does not prevent sleep.

### Changed

- Native AAC uses the NMR encoder with target bitrate and an advanced speed control.
- Enter numeric target bitrates for Native AAC and Apple AAC; each encoder shows
  its applicable rate control automatically.
- Reuse media inspection within each processing phase to reduce repeated preparation work.
- Record comparable encoder timing and requested/opened audio formats in diagnostic logs.
- Refresh the Solid 2 and Effect 4 prereleases and their required compiler packages.
- Dev-run summaries expose build/toolchain identity, effective encoder settings,
  metadata decisions and stage outcomes, artifact handoffs, and cleanup records.

### Fixed

- Reject Native bitrates above the selected output's sample-rate/channel ceiling
  before starting a job.
- Update rustls to 0.23.45 to correct TLS handshake validation (RUSTSEC-2026-0285).
- Prevent early Auto processing or previews from using an unsupported bitrate mode.
- Preserve MP3 comments carried in language or description variants, while keeping
  technical iTunes comment records separate from editable comments.
- Keep completed output successful when temporary cleanup fails, show a cleanup
  warning, and retain failed paths for retry.
- Clean newly created processing workspaces when cancellation arrives during setup.
- Estimate stereo output size from the total target bitrate without an extra channel multiplier.
- Recover unsupported saved encoder defaults explicitly in Settings, preserving
  other preferences and backing up the original file.
- Keep the full settings reset available when a settings file cannot be loaded.
- Isolate development settings, caches, and provider credentials by checkout so
  experimental builds do not interfere with installed builds or other checkouts.
- Identify metadata input/output open failures and staged-path availability in logs.

## [1.8.2] - 2026-09-09

### Fixed

- Preserve chapter positions when chapterless audio precedes a chaptered file.
- Identify unsupported input audio formats more clearly when no decoder can read them.
- Give the bitrate control its correct accessible label.

### Changed

- Show elapsed completion times for operations and individual files in Work Center.
- Include recent encoder diagnostics in development summaries to aid troubleshooting.
- Clarify test-audit guidance to prioritize observable behavior and record the test
  tier, using end-to-end coverage where real boundary handoffs need protection.

## [1.8.1] - 2026-09-08

### Fixed

- Find existing FDK AAC installations across standard macOS locations and PATH,
  retain stable Homebrew paths across upgrades, and time out unresponsive tools.
- Keep FDK AAC available as a setup choice, with a Settings shortcut, explicit
  Homebrew installation/update handoff, and Recheck that refreshes Auto immediately.
- Keep Settings responsive while macOS Keychain waits for credential access.
- Seal macOS app resources before DMG packaging and reject invalid bundle signatures.
- Make all Settings content reachable by scrolling and give the API-key field
  the same stable styling as other text inputs.

## [1.8.0] - 2026-09-07

### Added

- Grab Indexer releases directly from each result, or Cmd/Ctrl-click multiple
  releases and use Grab All. Each result shows its handoff status and offers
  an explicit retry when submission could not be confirmed.

### Fixed

- Load the Audible library consistently when entering from the Source selector.
  Keep Audible progress, status, and busy controls with its running acquisition
  while Indexer searches and submissions proceed independently.
- Preserve release selections through filtering and retain confirmed Grab
  outcomes when closing and reopening the same source.
- Keep Grab batches on one Indexer connection and distinguish mirrored releases
  from different indexers for screen readers.
- Keep file selection and metadata Lookup changes bound to the accepted input,
  preventing delayed work from changing a newer selection.
- Keep Work Center current when delayed snapshots or responses arrive.
- Retain accepted settings when saving fails, show the failure, and let Retry
  save the newest choices without disrupting active jobs.

### Changed

- Add correlated native logs for Indexer handoff requests, HTTP responses, and
  outcomes to make downloader-submission troubleshooting easier.

## [1.7.3] - 2026-09-07

### Fixed

- Preserve the exact playable audio tail when encoding with Native AAC or Apple
  AAC, preventing extra silence from accumulating during reprocessing.
- Preserve stereo in mixed mono/stereo merges regardless of input order, and
  normalize explicit downmixes to avoid clipping. Auto now asks for Mono or
  Stereo when source channels are unknown or multichannel.
- Retain every repeated MP4 author and narrator name during metadata reads,
  while preserving repeated values during unrelated edits.
- Reject truncated MP4 audio and propagate media processing errors instead of
  reporting success for shortened output.

### Changed

- Reduce Native AAC and Apple AAC startup overhead by resolving encoder settings
  once and avoiding unnecessary external-toolchain probes.
- Report the affected channel, clipped versus non-finite sample counts, and
  the peak before clipping in audio repair diagnostics.

## [1.7.2] - 2026-09-07

### Changed

- Update the bundled AAXClean helper to 3.1.0 for reliable xHE-AAC seeking and
  sample-accurate chapter splitting.
- Refresh eligible frontend, Rust, and helper dependencies, including jsdom 30
  and the current RustCrypto AES, CBC, SHA-2, and base64 releases.

## [1.7.1] - 2026-09-07

### Changed

- Adopt Solid 2 with exact prerelease toolchain pins and one disposable
  frontend runtime. File-list thumbnails and metadata lookup covers are
  isolated to their owning view or runtime.

### Fixed

- Preserve newer metadata and cover edits when validation, loading, or an
  earlier save finishes. Disposed runtimes cannot start a pending metadata save.
- Preserve CUE decisions and removed inputs when an asynchronous import finishes.
- Keep Settings opening reliable and refresh available encoders after resetting
  a configured FFmpeg path.
- Record the encoder actually used in optional processing diagnostics without
  probing external FFmpeg again after every output.

## [1.7.0] - 2026-09-05

### Added

- Sort Indexer results by largest size or most seeders. Filtering and sorting
  preserve the selected release.
- Open a release's source page from its View details link, including for
  manual follow-up after a failed Grab.
- Indexer connection help recommends HTTPS and explains unencrypted HTTP
  connections. API keys remain in the operating system's credential store.

### Changed

- New Indexer connections search both Audio (3000) and Audiobook (3030)
  categories by default. Explicit saved category choices are preserved.
- Compacted repository agent guidance: root `AGENTS.md` is the always-loaded
  routing surface, the system map is conditional cross-owner topology, and
  live contracts own command/event discovery instead of a prose inventory.
- Release skill first move now chooses patch/minor/major from the accepted
  change and names the host-tuned `.app` vs portable DMG before any bump
  or build.

### Fixed

- Reject Indexer URLs containing embedded credentials when loading, saving,
  or testing a connection, before they can reach the interface or requests.

## [1.6.0] - 2026-09-04

### Added

- Import chapters from a UTF-8 CUE beside a same-stem MP3. Input shows the
  chapter source and count; standard CUE timestamps apply directly, while
  nonstandard hundredths require confirmation or an explicit Ignore choice.
- Preserve accepted CUE chapter names and positions through Native AAC,
  Apple AAC, and external FDK encoding, including valid short final chapters.
  Supplied markers are transferred as written; ABB does not infer spoken
  boundaries or rename chapters.

### Fixed

- Selected chapters that cannot be written or survive final metadata writes
  now fail processing instead of reporting success.
- An account refresh failure after saving Indexer settings reports a visible
  diagnostic while preserving the successful save.

## [1.5.0] - 2026-09-04

### Added

- Indexer search and Grab alongside Audible in Acquire Audiobooks. Search by
  author, title, or both, filter results, and send a selected release to your
  configured download client. Grab does not import downloaded files into ABB.
- Import source picker and a configurable default acquisition source.
- Indexer connection settings with a write-only API key, audiobook categories,
  and a Test action that checks the current form without saving it.

### Changed

- Indexer results show protocol, named categories, and indexer tags, ordered by
  seeders. Filtering preserves that order; Enter submits author/title searches.

### Fixed

- Saving an Indexer connection updates an already-open Acquire dialog.
  Unrelated Settings edits preserve connection drafts, and Reset All immediately
  restores the default Import source.
- Grab preserves the selected indexer when multiple results share a release ID.
- Connection tests reject invalid server responses. API keys are scoped to their
  server URL, and API requests do not follow redirects, so keys stay with the
  configured server.
- Closing and reopening Acquire preserves selection in the same source;
  accepted Audible downloads continue through source changes.

## [1.4.1] - 2026-08-31

### Fixed

- Processing no longer fails when a source audiobook embeds PNG cover art.
  JPEG already at the write target is left untouched. Other covers, including
  large PNG art, are converted once before mux.

## [1.4.0] - 2026-08-30

### Changed

- Rebuilt the desktop UI on Solid and a native CSS foundation. The audiobook
  workflow, IPC, and encoding behavior stay the same; shared chrome now uses
  foundation tokens and primitives instead of Svelte and Tailwind.
- Acquire Audiobooks uses a dedicated toolbar and a wider dialog so Source,
  Refresh, Acquire, Filter, and the PDF/availability toggles sit as sibling
  fields.
- Cover Art Load and App Settings Reset/Confirm/Cancel use the shared
  foundation Button.

### Fixed

- Encoder Quality and Bitrate no longer occupy layout space when the other
  control is shown.
- The file-list reorder grip no longer picks up the foundation button look.
- File selection, cover loads, metadata staging, and output naming no longer
  apply stale answers after a newer user action.
- Imported files stay in the list when support-text lookup fails.
- Audible acquire progress updates while the job is still running, and Status
  Panel cancel stays latched across late queue snapshots.

## [1.3.6] - 2026-08-28

### Changed

- Updated the frontend toolchain to TypeScript 7 and Effect 4 RC, with Bun
  1.4.0 required for the supported frontend diagnostic setup. This is a patch
  release because the migration preserves ABB's existing user-facing feature
  and IPC behavior while improving dependency and runtime foundations.

### Fixed

- Kept QuickTime chapter timestamps valid when cover art is embedded in an
  audiobook.
- Reported an unavailable external FDK encoder when an FFmpeg candidate cannot
  start, instead of treating the candidate as ready.

## [1.3.5] - 2026-08-13

### Changed

- Removed committed upstream research snapshots from the repository dependency
  graph. External-library research now uses ABB's resolved package versions,
  installed or registry source, exact public docs, and ephemeral verified
  upstream retrieval only when necessary.
- Updated the Rust property-list/XML dependency chain and frontend build
  toolchain to patched releases. Dependency auditing now checks both Rust and
  JavaScript graphs without one failed audit suppressing the other.

## [1.3.4] - 2026-08-13

### Changed

- Release packaging is now deterministic: Cargo binary discovery is explicit,
  bundle verification rejects any unexpected executable next to the app and
  AAXClean helper, and both shipped executables are checked for architecture
  and external library links.
- Public DMG builds always rebuild the AAXClean helper from current source
  instead of reusing machine-history output; developer builds keep fast reuse.
  A failed or interrupted helper publish no longer copies leftover output.
- Formal releases now verify the uploaded GitHub asset is byte-for-byte the
  locally validated DMG (`gh release verify-asset`).

## [1.3.3] - 2026-08-10

### Changed

- Updated ABB's Tauri desktop runtime, build tooling, and dialog stack to the
  current compatible patch releases.
- Updated the Specta/tauri-specta binding stack to RC25 and made ABB's numeric
  IPC contract explicit for bounded sizes, timestamps, counts, indices,
  sequence values, and progress values.

### Fixed

- Non-finite progress values are normalized at their Rust owners instead of
  becoming unexpected `null` values in generated JSON payloads.
- Work Center source files and generated previews can open again from
  user-owned, temporary, and mounted-volume paths. Opener failures now appear
  as Work Center feedback instead of an unhandled frontend rejection.
- Public and local app bundles no longer include developer-only TypeScript
  binding-export or AAC decoder-contract executables.

## [1.3.2] - 2026-08-10

### Changed

- Migrated ABB's in-process media stack and portable bundled builds to FFmpeg
  9.0 with a reproducibly pinned upstream source; existing audio, metadata,
  output, IPC, and user-supplied external-FDK behavior remains unchanged (#441).
- Source-built apps now target the compiling Apple Silicon Mac natively;
  prebuilt DMG releases retain a portable Apple Silicon baseline.

## [1.3.1] - 2026-08-09

### Added

- Design-system foundations ahead of the UI evolution (#412): a full token
  scale (spacing, type, radius, motion) with a user-preference density switch
  (`data-density`), a shared primitive kit (cover thumbnail, modal
  status/empty, progress track), and a dev-only design lab at `/lab.html`
  rendering every token and primitive for visual review. Progress bars across
  Status Panel, Work Center, and Remote Source now share one chosen height.
  Interactive UI direction mockups stored under `docs/design/`.
- Codex agent environment setup script for ABB worktrees/cloud sessions:
  installs the Linux/Tauri media-lane prerequisites, builds the pinned FFmpeg
  major with `libmp3lame`, creates the gitignored AAXClean sidecar stub, and
  documents the Linux-vs-macOS proof boundary for encoder-path testing.

### Changed

- Find Metadata Online now shows separate Title and Author search fields,
  auto-filled from the selected file (title/album into Title, author into
  Author), so you can see and adjust each criterion before searching. ASIN
  pastes into the Title field keep working.
- Frontend metadata truth (per-file cache, pending drafts, validation, and
  batch save) is consolidated under one owned Metadata Session module with a
  contract-pinned surface and an end-to-end edit→save / lookup→save smoke
  test. No user-visible behavior change; re-applying values identical to the
  file now truthfully reports "no pending metadata changes" instead of
  re-writing them.
- FFmpeg toolchain probing is now per-platform behind one seam: macOS
  behavior unchanged; Linux (Mint-class) probe rules ship unit-tested ahead
  of the Linux port. Error messages about Apple AAC availability are
  platform-truthful.
- The media test lane now proves the Apple AAC (AudioToolbox) encoder route
  end-to-end alongside Native AAC — real processing to a valid M4B with
  truthful duration and tag re-read. External FDK real-execution proof stays
  manual or env-gated because it requires a user-supplied `libfdk_aac`
  FFmpeg build.
- Native AAC always uses FFmpeg's best coder (twoloop) — previously a
  "Twoloop" checkbox appeared to control this but had no effect either way.
  Apple AAC now pins its wrapper quality option explicitly at the best value
  (the scale is inverted: 0 is best), guarding against accidental
  degradation (#413).
- The media test lane also covers sample-rate-converted merges and stereo
  channel preservation (per-channel RMS on the decoded artifact), and its
  Apple AAC tests skip cleanly on non-macOS agents (#413).

### Removed

- The "Embedded artifacts" inspect/clear drawer under the metadata form
  (added in 1.3.0). Normal saves still preserve Album sort (TSOA), Comment,
  Track, and Disc untouched — only the inspect/clear surface is gone while
  its purpose is re-evaluated (#411).
- The Native AAC "Twoloop" checkbox and the internal encoder threads
  setting: both were end-to-end no-ops (FFmpeg's coder default is already
  twoloop; AAC encoders do not frame-thread). Saved settings containing the
  old fields load cleanly (#413).

### Fixed

- Rate-converted encodes (output sample rate different from the source) no
  longer drop the resampler's held-back tail at each file boundary — a few
  milliseconds of end-of-file audio per input file — and upsampled inputs
  stream converted audio steadily instead of buffering it until end of file
  (#413).
- Audiobooks encoded with the FDK HE-AAC (external FFmpeg) encoder no longer
  lose series, series number, and album-sort tags on the finished file:
  artifact metadata finalize now rewrites MP4 tag truth through mp4ameta after
  the remux that carries chapters/cover, proven against an external reader
  (`ffprobe`), with chapters preserved.
- Metadata Manager subseries edits no longer disappear unless the full
  series/subseries quadruple is present: representable partials are written to
  artifact tags, while touched orphan shapes fail before processing or save
  instead of silently clearing series tags (#415).
- Merge processing now stages dirty Metadata Manager edits onto the merge
  artifact owner instead of dropping edits made while a non-first input is
  selected; non-merge processing blocks dirty edits on an invalid selection
  instead of retargeting them to another file (#415).

## [1.3.0] - 2026-07-02

### Added

- App Settings panel (Cmd+,) with a durable, validated path to your own
  FFmpeg build with `libfdk_aac` — a working user path unlocks the FDK HE-AAC
  encoder and wins over auto-detection; a rejected path falls back to
  auto-detection with the rejection reason shown, never silently.
- Pinned launch defaults: pin your current encoder, output, and max-jobs
  settings as startup defaults and choose whether launch restores those
  defaults or your last-used settings (the previous behavior, still the
  default). In-flight tweaks stay session-only when pinned mode is on.
- Embedded artifacts drawer under the metadata form: inspect and clear
  Album sort (TSOA), Comment, Track number, and Disc number on the selected
  file. Clears apply on the next metadata save; normal saves keep preserving
  these fields untouched.

### Changed

- If the encrypted Audible source can't be removed after a successful
  decryption, the app now retries briefly and then shows a non-blocking
  notice on the acquisition instead of only logging — the decrypted book
  stays import-ready either way, and leftover files are cleaned on next
  launch.
- When an output destination (network share, external drive, cloud-synced
  folder) refuses the final file commit, the error now says so directly and
  suggests checking write permissions/space or retrying to a local folder,
  instead of reading like a generic processing failure.
- Crash-leftover temporary files beside a destination file are now swept
  automatically the next time the same audiobook is written there.
- The automated test suite now proves real media behavior end-to-end — WAV,
  M4B, and MP3 inputs, cover-art round-trips, chapter preservation, and
  metadata integrity on real artifacts — with all fixtures synthesized at
  test time. A narrow CI tripwire (typecheck, binding drift, core tests) now
  runs on every push to main.

### Fixed

- WAV files failed native processing with "Resample failed: Input changed" —
  containers without channel-layout metadata (WAV/PCM) now normalize to the
  correct layout before resampling, so WAV imports process correctly.

## [1.2.0] - 2026-06-24

### Added

- Remote acquisition now shows cover thumbnails for matched audiobooks, with
  Audible product-image covers mapped into the acquire-dialog preview.

### Changed

- Tightened metadata cover-art compatibility, Audible Supplemental PDF
  acquisition, and Status Panel ownership so format detection, PDF
  orchestration, and UI state updates live with their owning modules.
- Moved native audio processing onto a blocking worker so long encodes do not
  occupy async runtime workers and cancellation stays responsive during
  concurrent processing.
- Removed dead internal seams from the audio processing pipeline — the
  `ProcessorAdapterKind` mirror enum, unused finalize reporter/passthrough
  parameters, the `ProcessingRun` namespace struct, and a stray progress
  reporter — leaving the encode path with less unused indirection. No behavior
  change.
- Consolidated metadata compatibility proof at owning modules and tightened
  encode/acquisition orchestration seams for workspace lint compliance.

### Fixed

- Cover-art compatibility warnings now distinguish supported JPEG/PNG, known
  unsupported formats, and unrecognized bytes without warning on arbitrary
  placeholder data.
- Restored a green runtime test suite by replacing stale cover-art integration
  tests with owner-boundary proofs in the metadata layer and clearing the
  workspace clippy gate introduced in 1.2.0 prep.

### Security

- Updated quinn-proto to 0.11.15, fixing RUSTSEC-2026-0185 (memory exhaustion
  via unbounded out-of-order QUIC stream reassembly) on remote acquisition
  paths.
- Dropped the keyring umbrella crate in favor of registering the native OS
  keychain directly via `keyring-core`, removing the memmap2 advisory
  (RUSTSEC-2026-0186) and its unused database keystore backends. Keychain
  behavior is unchanged.
- Pinned undici to >=7.28.0 to clear transitive jsdom dev-only advisories and
  updated Vite to 8.0.16 plus other build/test dependencies.

## [1.1.4] - 2026-06-15

### Changed

- Tightened path, remote-source, and audio contract hygiene so basename fallback
  behavior is explicit, Status Panel consumes remote-source processing helpers
  through the public UI surface, and external audio tooling preserves OS-native
  path arguments.

### Fixed

- Packaged macOS builds no longer open to a blank window: production frontend
  bundling avoids split-chunk cycles and tauri:// asset loading issues that
  dev mode does not exercise.

## [1.1.3] - 2026-06-11

### Changed

- Tightened file-list, status-panel, metadata-lookup, and remote-source UI
  boundaries so panels consume owner-specific surfaces instead of reaching
  through removed shared helpers.

### Fixed

- Multi-file import no longer skips full metadata for the first selected file
  when a cover-only cache entry was written during import.
- Status step color returns to neutral after informational messages that follow
  an error or success state.
- External OS file drags no longer show false reorder highlights in the file
  list.

## [1.1.2] - 2026-06-10

### Changed

- Tightened metadata passthrough and processing/output-artifact boundaries so
  audio processing uses owner-specific public APIs with focused contract
  coverage.
- Moved FileList rendering and OutputPanel review workflow access behind their
  public UI surfaces, reducing cross-panel state reach-through while preserving
  existing import and processing workflows.

### Fixed

- File-list move and remove buttons no longer also select the clicked row.

## [1.1.1] - 2026-06-09

### Fixed

- Cover art ownership now follows output mode consistently: merge cover updates
  commit to the merge key, batch updates apply only to one selected file, and
  batch multi-select ignores cover-art commits.
- Metadata lookup cover previews now load automatically through a bounded,
  backend-proxied scheduler while preserving URL-keyed cache and stale-result
  guards.
- Audible acquisition validation now moves materialized audio probing and hash
  work off the async executor.

## [1.1.0] - 2026-06-09

### Changed

- Runtime settings capability loading now has explicit cache, refresh, and
  invalidation semantics so App Settings can pass one capability snapshot into
  encoder and job controls.
- Remote acquisition ownership is now split across tested UI selection policy,
  backend runtime lifecycle, provider-private Audible per-title acquisition,
  and output-artifact Supplemental PDF commit boundaries.

### Fixed

- Metadata lookup results no longer render provider-controlled cover URLs
  directly; selected cover art still loads through the backend-validated
  cover-art URL path.
- Pages deployment actions are pinned to audited commit SHAs.
- Required Supplemental PDF output commits now report artifact-owned partial
  failure truth while preserving the created audiobook output.

## [1.0.37] - 2026-06-09

### Changed

- Work Center now uses backend-authored WorkRuntime snapshots as the background
  operation truth, with Status Panel retained for preview, metadata save, and
  direct foreground cancellation.
- Tightened frontend runtime-boundary validation so Tauri command mocks and
  runtime settings capability state fail typecheck when generated IPC shapes
  drift.
- Split processing run, remote-source acquisition dialog, Audible probe, and
  remote-source session lifecycle internals into clearer ownership modules.
- Enhanced `bun run app:dev:log` with run summaries, Tauri package/runtime
  matrix output, port handling, and a separate encoder log.
- Updated Tauri frontend/Rust dependency declarations to the 2.11 runtime
  family resolved by the lockfiles.

### Fixed

- WorkRuntime cancellation now preserves the visible cancelling state when late
  processing progress arrives before terminal cancellation.
- Remote-source logout and cancellation cleanup now purge stale sessions more
  reliably without deleting already materialized handoff sessions.

### Removed

- Removed the stale encoder panel shell, dependency-only Effect smoke test, and
  completed pattern-cleanup roadmap packet.

## [1.0.36] - 2026-06-07

### Changed

- Reworked the authoring workspace into separate metadata, encoding, output,
  tags, input, and file-inspector zones to reduce scrolling and keep `App.svelte`
  as shell composition.
- Updated the default app window to a 1600x1000 logical canvas with a 1440x900
  minimum and monitor-fit startup sizing for high-DPI displays.
- Renamed the main processing action to "Start Processing".

### Fixed

- `bun run app:dev:log` now replaces an existing ABB-owned dev server on port
  1420 instead of failing with a stale-port error.

## [1.0.35] - 2026-06-07

### Added

- Work Runtime: backend owner for accepted operation identity, immutable
  submissions, operation snapshots, operation-scoped cancellation, and terminal
  summaries for batch and merge processing.
- Work Center UI: multiple background operations with child rows, progress,
  operation cancel, terminal summaries, and source actions.
- FileList now unlocks after accepted submit, allowing continued
  editing/importing/reordering while background operations run.
- Encode-permit acquisition with external cancel flag so operation-scoped jobs
  ignore legacy global cancel, including while waiting for permits.
- Output parent directory cleanup tracks only ABB-created empty parent dirs;
  cancelled/failed operations prune those dirs while preserving preexisting,
  non-empty, and symlinked paths.

### Changed

- Final batch/merge processing routes through accepted background submissions
  (Work Runtime); preview processing stays on the legacy foreground path.
- Status Panel ignores WorkRuntime-scoped legacy queue/progress events and
  its Cancel action fans out only to visible foreground job IDs.
- Remote-source sessions are retained while accepted processing operations are
  in flight so FileList cleanup cannot purge source/PDF assets out from under
  background work; terminal cleanup purges deferred sessions.
- Path basename handling uses `to_string_lossy()` for non-UTF-8 path
  components.

### Fixed

- WorkRuntime operation-scoped jobs ignore legacy global cancel.
- Work Center initialization cleans up registered listeners if initial
  operation listing fails.
- Terminal remote-source cleanup is race-guarded, includes merge
  `sourceInputIds`, and purges deferred sessions if background submission
  fails after retain.
- AGENTS.md file lists and crate test commands aligned with current repo
  state.

## [1.0.34] - 2026-06-06

### Added

- Added Audible library pagination up to the API page limit so larger accounts
  can load beyond the previous first 100 titles.
- Added Audible title availability labels, unavailable-title filtering, selected
  count copy, and a Supplemental PDF-only filter in the acquisition dialog.

### Changed

- Requested Supplemental PDFs are now treated as required companion artifacts
  once selected; processing no longer reports success unless the audiobook and
  requested Supplemental PDF both commit.
- Audible acquisition internals now split license selection, audio download,
  materialization handoff, diagnostics, and Supplemental PDF handling into
  clearer backend-owned boundaries.

### Fixed

- Audible catalog/subscription-visible titles that are not downloadable are now
  shown as unavailable instead of allowing acquisition to fail later with a
  missing license URL.
- Supplemental PDF identity checks now reject oversize, symlink, and stale-file
  cases before final output copy.

## [1.0.33] - 2026-06-04

### Added

- Added bundled AAXClean materialization for Audible AAX/AAXC remote
  acquisition on Apple Silicon, with helper protocol and provider secrets kept
  behind the backend runtime.
- Added authenticated Audible Supplemental PDF acquisition and final PDF
  copy-through next to matching processed M4B outputs.

### Changed

- Remote acquisitions now use title-derived materialized audio and Supplemental
  PDF display names, with compact PDF indicators in FileList and inspector
  surfaces.
- Local dev and release build routes now publish and package the AAXClean helper
  sidecar without requiring manual helper-path setup.
- The default developer run command is `bun run app:dev:log`, which refreshes
  `.logs/tauri-dev.log` for shared debugging.

### Fixed

- Provider logout no longer deletes staged materialized files that have already
  been handed to FileList for later processing.
- `app:build:all` now applies the same noninteractive DMG safeguards and bundle
  verification as explicit DMG builds.

## [1.0.32] - 2026-06-03

### Changed

- Tightened Tauri runtime boundary checks so generated command/event values and
  raw Tauri invoke calls stay behind the owned `tauriClient` boundary.
- Replaced the shell version bump helper with a structured Bun script that
  validates and updates all release version surfaces.
- Shrunk repo glossary guidance to implementation-changing terms for clearer
  human and agent routing.

### Fixed

- Removed global remote-source Tauri mocks from frontend test setup so
  remote-source tests must own their provider command fixtures locally.
- Staged binding checks now treat deleted Rust contract files as
  contract-related changes instead of skipping regeneration.

## [1.0.31] - 2026-06-03

### Added

- Added remote source acquisition with an app-level Acquire dialog, Audible
  account handoff, library loading, import-ready M4B handoff, and Supplemental
  PDF copy-through during normal processing.
- Added backend-owned remote source and media contract boundaries for classifying
  provider lanes, protected formats, materialized source files, and staged
  session cleanup.

### Fixed

- Cancelled remote acquisitions now stop the background provider task, keep the
  cancelled terminal state, and remove staged handoff files instead of importing
  late provider results.
- Protected Audible AAX, AAXC, and Dash lanes now stop at the materializer
  boundary instead of entering the FileList as import-ready audio.
- Blocked acquisition handoff paths now purge staged remote files and avoid false
  import success messages.

## [1.0.30] - 2026-05-30

### Changed

- Encoder settings now show effective Auto FDK, Afterburner, sample-rate, and
  channel choices in the existing encoder area with compact resolved-source
  hints.
- File import copy now more clearly describes adding files, folders, or dragged
  folders from one input surface.
- Review proof no longer keeps repo-local `.proof/runs` history by default and
  now runs tracked frontend tests to avoid scratch-file pollution.

### Removed

- Removed the ad hoc FDK FFmpeg override UI, settings, commands, preflight, and
  processing payload plumbing; FDK AAC still works through backend
  auto-detection.

## [1.0.29] - 2026-05-30

### Changed

- Import and processing workflow preparation now use smaller owned helpers,
  reducing duplicated entry and feedback logic in the frontend workflows.
- Repo agent guidance now uses clearer Public API Strip and local trap wording
  for future boundary work.

### Fixed

- File-list selection changes, select-all, clear-selection, and sorting now
  preserve staged metadata drafts or block on validation instead of discarding
  dirty edits.
- Moving or reordering files now refreshes inspector, output, and tag previews
  without resetting dirty metadata fields.
- Metadata Save now shares one entry decision path for busy, processing-active,
  validation, no-op, success, partial failure, and typed failure states.

## [1.0.28] - 2026-05-30

### Changed

- Metadata and runtime settings validation now route through backend-owned
  boundaries with tighter TS/Rust parity.
- Processing terminal outcomes are split into focused classification,
  aggregation, event, and test surfaces.
- External FDK processing internals are split into private Audio Engine modules;
  preview outputs omit chapter markers while full outputs preserve chapters.
- File Import now consumes FileList append/dedupe outcomes, preserving metadata
  drafts and surfacing duplicate-only imports in the import panel.
- Proof routing now uses `bun scripts/proof/runner.ts` with immutable
  `.proof/runs/<run-id>/` summaries, logs, and focused route categories.
- Bun baseline: **1.3.14 stable**. Refresh with `bun upgrade --stable`.

### Removed

- Removed `scripts/proof.sh`; use `bun scripts/proof/runner.ts ...` or the
  existing `bun run proof*` package scripts.

## [1.0.27] - 2026-05-27

App Settings control-plane release.

### Added

- Added durable App Settings so encoder defaults, output defaults, remembered
  output directory, and max-concurrency preference load back into the existing
  controls after app restart.
- Added a backend-owned App Settings module with Tauri commands for reading,
  updating, and resetting persisted preferences.

### Changed

- Existing encoder, output, and concurrency controls now persist accepted
  settings through the App Settings boundary instead of remaining session-only.
- Updated the metadata lookup and cover-art HTTP dependency path to `reqwest`
  0.13.4 after upstream/security review.

### Fixed

- Replaced deprecated Svelte event directives across production components so
  the production build remains free of `event_directive_deprecated` warnings.
- Hardened App Settings persistence against concurrent patch loss, temporary
  settings-file leaks, and max-concurrency drift when persistence fails.

## [1.0.26] - 2026-05-26

Import ingress and file-list workflow release.

### Added

- Added recursive folder import so selecting or dropping a folder loads supported
  audio files from nested directories into the existing flat file list.
- Added macOS Open With support for supported local audio files, including
  cold-start and already-running app imports.
- Added keyboard navigation for the focused file list with Arrow Up/Down,
  Home/End, and Page Up/Down selection movement.

### Changed

- Local audio import now flows through one frontend import boundary backed by
  Rust-owned supported audio metadata and recursive discovery.
- File-list keyboard handling is owned by the focused file list instead of a
  window-level listener for file-specific navigation.
- Replaced the legacy checks script surface with canonical `scripts/proof.sh`
  proof routes for review, package, Rust, media-fixture, frontend, runtime,
  coverage, timing, and dependency validation.

### Fixed

- Large imported file lists now stay inside the input panel and scroll instead
  of forcing the ABB window taller.
- Cleared Svelte/devalue dependency advisories and recorded the preferred
  Bun-first tooling baseline for dependency hygiene work.
- Removed the temporary Node version gate from build, test, lint, and proof
  routes so dependency warning noise does not become repo policy.

### Removed

- Removed the frontend supported-audio allowlist mirror so Rust owns local audio
  importability.

## [1.0.25] - 2026-05-21

Operation lifecycle contract release.

### Added

- Added a processing-owned Backend Lifecycle contract so processing, metadata
  save, and status-panel runtime behavior share explicit operation identity and
  terminal summary vocabulary.
- Added lifecycle operation identity for batch processing, merge processing, and
  metadata save events.

### Changed

- Moved lifecycle event names and progress math out of audio ownership and into
  processing-owned progress/lifecycle surfaces.
- Metadata batch save now reports queue and progress lifecycle truth through
  processing-owned helpers while keeping metadata write policy inside metadata
  APIs.
- Status Panel now consumes backend operation identity from queue/progress events
  without becoming a backend lifecycle owner.

### Fixed

- Tightened Audio Engine boundary documentation and public-strip checks so audio
  no longer exposes lifecycle/status constants.

## [1.0.24] - 2026-05-19

Effect workflow adoption release.

### Added

- Added Effect-backed workflow owners for processing, cancellation, metadata
  save, metadata lookup, output-plan review, toolchain validation, and file
  import so long-running frontend orchestration has typed errors, injectable
  services, and focused test harnesses.
- Added an Effect adoption roadmap artifact to keep the
  architecture direction, milestones, and boundary decisions visible.
- Added local public-strip guidance for the encoder, output, status, and Effect
  workflow surfaces.

### Changed

- Moved process request composition into the status-panel workflow boundary:
  encoder settings now come from the encoder panel, output/naming settings come
  from the output panel, and processing composes both through explicit public
  strips.
- Replaced duplicated workflow Promise/sync harness code with shared AppEffect
  helpers.
- Routed processing directly through the output-plan workflow owner instead of
  the status-panel output-plan review adapter.
- File import, output preflight, metadata save, metadata lookup, cancellation,
  and toolchain validation now use explicit workflow services instead of hidden
  UI orchestration.

### Fixed

- Reviewed no-write batch outputs are now skipped without blocking runnable
  preview or processing jobs.
- Auto and explicit FDK processing now log the resolved processor adapter,
  making External FDK routing auditable during manual testing.
- Removed stale encoder/toolchain/sample-rate mirroring from the output panel so
  encoder changes cannot drift from the processing payload.
- Removed the ineffective import-analysis live-layer dynamic import warning.

## [1.0.23] - 2026-05-14

Resource lifetime and bulk metadata progress release for PR #306.

### Added

- Bulk metadata saves now publish queue-aware progress so metadata batches show
  active, queued, completed, failed, and cancelled jobs in the status panel.
- Status panel queue details can now stay compact by default, with a dedicated
  expandable queue view and summary chips for large metadata batches.

### Changed

- Metadata save batches now run through a backend batch command with
  cancellation checks between files, matching the safer cancellation behavior
  used by audio processing jobs.
- File replacement now uses a shared helper to preserve backup cleanup
  diagnostics and avoid silent cleanup residue.

### Fixed

- Reduced file-handle contention during metadata remuxing and output artifact
  commit replacement by tightening resource lifetimes before source-file
  replacement.
- Backup cleanup leftovers are now surfaced as warnings instead of being hidden
  after an otherwise successful write.

## [1.0.22] - 2026-05-12

Metadata/audio file-handle hygiene release for PR #305 and issue #296.

### Changed

- Metadata reads now classify container routes from an existing FFmpeg input
  context, avoiding probe-only reopen churn before the real metadata read.
- Audio file-list validation now scopes its duration probe before decoder
  inspection opens the same file.

### Fixed

- MP4-family metadata reads now release the FFmpeg probe context before
  `mp4ameta` opens the file, avoiding simultaneous library readers on stricter
  file-locking platforms.
- FFmpeg metadata remux now releases input/output contexts before replacing the
  source path, avoiding same-path replacement while FFmpeg handles are live.

## [1.0.21] - 2026-05-11

Grey-box architecture promotion. This release preserves user-facing behavior
while moving the branch's validated module ownership model into mainline, with
owner manual testing reported clear before promotion.

### Added

- Grey-box review artifacts retained under `docs/artifacts/`, with remaining
  follow-up audits deferred to GitHub issue #304.
- Public API strip contract tests and source allowlisting for the Tauri Runtime
  Boundary, Processing Plan, Output Artifact Plan / Commit, Metadata Intent
  Plan, and Status Panel Runtime.
- Nested `AGENTS.md` guidance for the grey-box Public API strips, private
  clusters, allowed edits, and breaking-change triggers.

### Changed

- Reshaped processing planning, output artifact commit, metadata intent
  projection, Tauri runtime adapters, and status-panel runtime behavior behind
  smaller Public API strips.
- Decoupled output artifact commit from `ProcessingContext` by passing an
  explicit `OutputCommitRequest` and cancellation check into the commit
  boundary.
- Refreshed repo guidance, skill docs, and the audio-processing system map for
  the promoted grey-box ownership model.
- Moved the status-panel cover-art tracker test into the local `__tests__`
  cluster.

### Fixed

- Strengthened boundary assertions so generated invokers, metadata intent
  projection, status-panel internals, output artifact commit behavior, and raw
  Tauri invoke usage stay behind their owning boundaries.

### Removed

- Removed the promoted grey-box implementation spec after review and cleaned up
  obsolete root-level scratch probe files.

## [1.0.20] - 2026-05-10

Audio pipeline fallback cleanup, staging hardening, retired perf-infra removal,
and supporting documentation. Prepares `main` for merge by documenting
encoder/staging/finalize ownership without restoring removed compatibility
shims.

### Added

- `docs/artifacts/audio-processing-system-map.html` interactive system-map artifact for
  backend processing seams and boundaries.
- `docs/artifacts/glue-elements-validation-report.md` boundary-orientation notes for
  IPC and orchestration seams.
- `src-tauri/src/audio/AGENTS.md` subsystem guidance aligned with processor staging
  behavior.

### Changed

- Encoder common/context/engine/prepare paths and finalize behavior updated after
  removing audio fallback shims; staging responsibilities expanded and integrated with
  processor orchestration.
- Audio buffer behavior and unit coverage updated to match the non-fallback pipeline.
- Consolidated Codex automation guardrails and refreshed root agent guidance touched by this
  release train.

### Fixed

- Follow-ups from audio staging review, including native AAC regression integration
  coverage and staging edge cases.

### Removed

- Audio encoding/container fallback shims and related constants; fallback registry and
  docs references aligned with root policy.
- Removed the retired local performance benchmark infrastructure, including
  package entrypoints, the manual GitHub Actions workflow, committed benchmark
  scripts/results, and the app E2E perf harness.

## [1.0.19] - 2026-05-01

Metadata boundary consolidation release. This tag makes metadata routing
container-aware, removes stale fallback and movement-tag compatibility claims,
and puts MP4-family and FFmpeg metadata writes behind a single metadata-owned
boundary.

### Changed

- Metadata read/write routing now uses probed container truth instead of
  filename suffixes, so renamed files are handled according to their actual
  container.
- Metadata save, cover-art write, and finalized metadata paths now delegate
  through metadata-owned entry points instead of choosing mp4ameta or FFmpeg in
  command/processor callers.
- Non-MP4 metadata remuxing now maps FFmpeg demuxer names to writable muxers,
  including raw AAC `aac` input to `adts` output.
- Repo metadata guidance and tag-preview copy now describe the current
  canonical/freeform series-tag strategy.

### Fixed

- Raw AAC metadata remux no longer fails by passing FFmpeg's `aac` demuxer name
  as an output muxer.
- Mislabeled MP3-as-M4B files now stay on the FFmpeg metadata path instead of
  entering MP4 atom handling because of the `.m4b` suffix.

### Removed

- Removed the false `ffmpeg_bridge.rs` facade and moved exported helpers to the
  modules that own the work.
- Removed fallback register entries for the old extension-first metadata route
  and Apple movement-tag support.
- Removed Apple movement-tag series read/write support; possible reintroduction
  is deferred pending manual player testing.

## [1.0.18] - 2026-04-30

Terminal-truth, frontend-stack, dependency-tooling, and agent-surface cleanup
release. This tag makes processing results more truthful, completes the
Tailwind Vite plugin cutover, removes stale frontend/documentation residue, and
keeps repo guidance focused on current operating rules instead of past-state
notes.

### Added

- Added a repo-local dependency maintenance skill and snapshot helper for Bun,
  JS package, Rust toolchain, Cargo, workflow-pin, and supply-chain audits.
- Added a decision-alignment skill for substantial planning work now that
  long-lived implementation specs are no longer the default planning surface.

### Changed

- Processing terminal outcome normalization now preserves backend truth for
  success, skipped, cancelled, failed, and mixed batch results.
- Tailwind now runs through the official `@tailwindcss/vite` plugin instead of
  ABB's former PostCSS adapter configuration.
- Output plan panel code now uses value/action helpers owned by the Svelte
  island rather than exported event-shaped handler seams.
- Dependency tooling was refreshed, including Rust toolchain and Cargo lockfile
  updates plus workflow-pin maintenance.
- Repo guidance and glossary surfaces now describe current decision, boundary,
  and agent-operating rules without using completed work as history lessons.

### Fixed

- Release automation now publishes release assets before the immutable release
  step.
- Changed-file harness verification is stable after the UI harness cleanup.
- Processing run results no longer lose failed or cancelled terminal truth in
  batch result normalization.

### Removed

- Removed the Tailwind PostCSS adapter config, dead Tailwind JS config, and
  stale frontend-stack implementation spec.
- Removed legacy UI harness residue and stale output-panel `handlers`/`dom`
  naming that no longer matched the owning code.
- Removed the old planning contract file in favor of the decision-alignment
  skill and current repo guidance.
- Removed a stale history/delta system-shape diagram from docs.

## [1.0.17] - 2026-04-27

Output-truth and boundary cleanup release. This tag makes required output
metadata writes fail truthfully, keeps best-effort passthrough behavior
explicit, and removes stale wrapper/export glue that was obscuring runtime
ownership.

### Changed

- Required metadata, chapter, and explicit cover-art writes now fail the
  affected processing job instead of logging and continuing with a misleading
  success result.
- Passthrough chapter and source-cover preservation remain best-effort, with
  warning diagnostics instead of fatal job results.
- Metadata staging failures now abort processing, selection transitions,
  clear-selection, save, and file-import flows instead of allowing later
  actions to proceed from invalid pending metadata.
- Boundary cleanup removed unused public exports, identity adapters, test-only
  passthroughs, one-line re-exports, and status-panel error helper wrappers.

### Fixed

- Explicit cover clear now suppresses source cover-art passthrough so cleared
  outputs do not silently regain the original embedded cover.
- Single-selection series-part validation now runs before processing starts.
- `rustls-webpki` is patched to `0.103.13`.

## [1.0.16] - 2026-04-25

Formal runtime architecture train closeout release. This tag includes the
already-recorded 1.0.13 through 1.0.15 architecture work plus the final
status-panel state-machine pass and repo hygiene needed to close the train.

### Added

- A pure status-panel state machine for queue, progress, cancellation, skipped,
  failed, and completion-hold transitions.
- A repo-local `audit-boundary-glue` skill for classifying accidental
  indirection, trivial wrappers, dead public exports, identity adapters, and
  related boundary-glue cleanup.

### Changed

- `StatusPanelRuntime` now acts as the side-effect shell for subscriptions,
  timers, feedback, cover art, cancel commands, and rendering while the domain
  state machine owns event truth.
- Issue tracking was narrowed after the runtime architecture train: native AAC
  decoder-probe follow-up is merged into the fixture validation lane, Processing
  Run follow-up now focuses on terminal/artifact truth, and boundary-glue
  cleanup tracks only remaining live wrapper debt.

### Fixed

- Skipped single-job completion now reports as skipped instead of cancelled.
- Command-result reconciliation now repairs missed failed terminal rows as well
  as skipped and cancelled rows.

### Removed

- Removed the completed runtime architecture PR train spec after all five PRs
  landed and related issue state was reconciled.

## [1.0.15] - 2026-04-25

Runtime architecture release that lands the Processing Run boundary and the
Metadata Draft / Intent workflow from the architecture train.

### Added

- A `ProcessingRun` command-layer boundary for preflight and execution flow,
  keeping output planning, job lifecycle, execution routing, cancellation
  interpretation, terminal result handling, and artifact truth behind one
  runtime owner.
- A frontend metadata draft owner that compiles single-selection edits,
  multi-selection staging, metadata lookup application, processing overlays,
  and pending-save state into the existing metadata intent contract.

### Changed

- Processing command orchestration now delegates run construction and terminal
  result normalization through the Processing Run boundary instead of spreading
  those decisions across private command helpers.
- Metadata docs and generated bindings now describe the writable intent surface
  directly: UI draft fields are separate from read-compatible fields, and
  `album_sort` remains explicit backend intent.

### Fixed

- Metadata lookup, save, and processing-overlay paths now preserve set, clear,
  and noop intent consistently through the draft boundary.
- Removed PR4-owned boundary glue around metadata-save state and deduplicated
  series/subseries sequence validation while keeping the public validator names.

## [1.0.14] - 2026-04-24

Audio import hardening release for extension-case handling.

### Fixed

- Audio files with uppercase or mixed-case supported extensions, including
  `.M4B`, now validate through one canonical backend extension table instead of
  failing the file-list format pass.
- Drag-and-drop import coverage now proves uppercase and mixed-case supported
  audio paths are forwarded for analysis.

## [1.0.13] - 2026-04-24

Runtime architecture release that lands the first two PRs of the architecture
train: output planning ownership and external FDK processor ownership, with
real xHE-AAC fixture evidence for the external path.

### Added

- A processor adapter boundary that routes native `ffmpeg-next` processing and
  external FFmpeg/libfdk_aac processing through one processor-owned decision
  point.
- Runtime architecture train notes that fold in the high-ROI boundary-glue audit
  without creating extra GitHub issue churn.

### Changed

- Output naming, collision detection, preview suffix planning, duplicate
  handling, rename candidates, source-overlap blocking, and preflight signatures
  now live behind a deeper output planning boundary.
- External FDK processing moved under `audio::processor` ownership instead of
  being selected directly by command orchestration.
- README, API map, processor docs, and tests now describe ABB as having a native
  in-process path plus an external FFmpeg/FDK adapter path, not an embedded-only
  single-engine runtime.

### Fixed

- Cached output collision planning avoids repeated directory scans and canonical
  source-path work during batch review.
- External FDK stderr-reader tasks are now awaited on early progress/cancel
  errors, child wait errors, and normal process exit.
- Real USAC / xHE-AAC preview validation confirmed both tested sources select
  `aac_at`, force that decoder through the external FDK adapter, and produce
  valid 60-second preview outputs.

## [1.0.12] - 2026-04-22

Status-panel follow-through release that fixes the remaining user-visible
completion-message and progress-stage seams uncovered by post-cutover audit,
while keeping the cutover architecture intact.

### Added

- Regression coverage for batch completion message retention after idle reset.
- Regression coverage proving stage transitions bypass the progress throttle and
  render immediately.

### Changed

- Batch, single, and merge-skip completion holds now use named constants
  instead of scattered literals in the status-panel runtime.

### Fixed

- Batch completion now preserves the terminal user-facing message instead of
  clobbering it with the idle step text in the same tick.
- Mid-job stage transitions are no longer dropped by the one-second progress
  throttle window.
- Removed the dead `clearStatusPanelTransientStatusLock` public status-panel
  export and corresponding stale test mock.

### Removed

## [1.0.11] - 2026-04-21

Repo-hygiene and perf-signal cleanup release that removes the last standing
Biome warning noise from current `main`, splits the overloaded metadata perf
lane into honest synthetic vs network-probe semantics, and defers the broader
settings-panel and metadata-routing work into durable issue owners.

### Added

- A dedicated `metadata-lookup-network-probe` perf benchmark for optional
  external metadata-provider latency measurement in real mode.
- Follow-on issue `#269` to design a basic user-accessible settings panel and
  move durable preferences out of scattered frontend persistence.
- Follow-on issue `#270` to replace suffix-based metadata routing with shared
  container classification and retire `FB-001`.

### Changed

- `metadata-lookup-latency` is now a synthetic-only benchmark for deterministic
  local parsing/mapping work instead of overloading real-mode runs with hidden
  synthetic fallback behavior.
- Perf benchmark selection now respects supported modes so `--all` and
  `--bench-scope core3` do not fabricate inapplicable metadata results.
- Shared checkbox and art-thumbnail CSS rules now follow intentional base-first,
  override-later cascade order so Biome’s selector-specificity lint stays
  meaningful.

### Fixed

- Removed the `FB-016` path where real metadata perf runs silently recorded
  synthetic numbers as successful real-mode results.
- Eliminated the remaining Biome warning noise on current `main`, including the
  repeated manual null-guard patterns Biome was flagging for optional chaining.

## [1.0.10] - 2026-04-20

Focused contract-truth follow-through release that closes the last small
enforcement and invariant gaps left after the `1.0.9` branch cluster.

### Changed

- Encoder construction now treats unresolved `Auto` as an invariant violation
  instead of quietly collapsing it to Native AAC behavior.
- Exported encoder bitrate docs now match the actual validated whitelist,
  including `104` and `120` kbps, across Rust source and generated bindings.
- Fallback policy docs now state that marker-side sunsets are validated as real
  calendar dates, not just register rows.

### Fixed

- `scripts/check-fallback-policy.sh` now rejects malformed source-adjacent
  `sunset=` metadata instead of only checking that the marker field exists.

## [1.0.9] - 2026-04-20

Focused contract-truth release that closes the remaining metadata proof gaps,
hardens fallback sunset enforcement, and reduces handwritten encoder boundary
drift at the Tauri edge.

### Changed

- Preview and full metadata proof now explicitly cover source-derived cover art
  preservation, multi-input chapter behavior, external-FDK preview parity, and
  ffmpeg-path `track` / `disk` reads.
- TypeScript encoder/process boundary types now derive from generated Tauri
  bindings more directly, keeping UI-only wrappers explicit while making Rust
  contract drift fail loudly.

### Fixed

- Fallback policy expiry and renewal checks now validate real calendar dates
  instead of accepting impossible `YYYY-MM-DD` values.
- Preview metadata behavior is now proven against both native and external
  processing paths, including exact cover-art byte preservation and truthful
  preview chapter suppression.
- FFmpeg-only and forced-fallback metadata reads now hydrate `track` and `disk`
  truthfully instead of leaving that proof limited to the mp4ameta path.

## [1.0.8] - 2026-04-20

Release follow-through for the durable output-contract branch, plus the final
status-panel and collision-dialog refinements needed to ship it cleanly.

### Added

- Existing-file collision preflight and one batch-wide resolution flow with
  explicit overwrite, keep-existing, and skip-existing choices before work
  starts.

### Changed

- Decoder/toolchain routing now uses stable decoder IDs at runtime while
  keeping friendly labels as display-only UI text.
- Preview and final outputs now share one backend-owned output plan and
  finalization contract, including `.preview.m4b` path resolution.
- Collision dialog copy and layout were tightened for clearer existing-file
  review without changing policy behavior.
- `track` and `disk` remain readable for compatibility but are no longer part
  of ABB's supported writable metadata contract.

### Fixed

- Existing output files are no longer replaced unless the user explicitly
  selects that policy, and finalization now re-checks destination occupancy
  before commit.
- Skipped batch rows now emit truthful terminal progress, all-skipped runs no
  longer surface as success, and skipped rows are preserved if cancellation
  arrives later.
- Hidden env-driven preview fallback was removed so normal processing no longer
  drifts into preview behavior without an explicit request.
- Frontend progress/status types now include the `skipped` terminal wire stage,
  keeping the TypeScript build aligned with regenerated Rust bindings.

## [1.0.7] - 2026-04-19

Focused contract-hardening release that makes output collision handling explicit
and finalization-aware, stabilizes external decoder routing, and closes the
in-process tail-loss gap in ABB's native pipeline.

### Added

- Backend output preflight planning plus a batch collision-resolution dialog
  with explicit replace, rename, and skip policies before processing starts.
- Skipped-result reporting for collision-dialog behavior and preview-path parity.

### Changed

- Output planning now flows through one backend-owned resolver across preview,
  queueing, execution, and finalization, including `.preview.m4b` artifacts.
- External decoder routing now uses stable decoder IDs instead of friendly UI
  labels, with toolchain validation that fails preflight when the chosen ffmpeg
  cannot honor the requested decoder.
- `track` and `disk` remain readable for compatibility but are no longer part
  of ABB's supported writable metadata contract.

### Fixed

- Existing destinations are no longer replaced unless the user selected an
  explicit collision policy, and source/destination overlap now hard-fails in
  backend planning.
- Preview output naming now matches the real preview artifact path, including
  finalization and fallback flows.
- The native in-process pipeline now drains decoder tail audio correctly and
  flushes accumulator tail samples exactly once, covering both loss and
  duplication regressions.

## [1.0.6] - 2026-04-18

Focused audiobook-edge-case fix release that closes a real xHE-AAC decode
handoff bug, restores large embedded cover-art rendering, and brings output
path behavior closer to the actual processing results ABB now emits.

### Changed

- External FDK processing now carries ABB's selected AAC-family input decoder
  into the subprocess ffmpeg command instead of letting that handoff drift.
- Existing output destinations now resolve to the requested path by default,
  while same-batch naming conflicts are still deconflicted separately.

### Fixed

- xHE-AAC / USAC inputs that validated against Apple AAC no longer fall back to
  ffmpeg's default external decode path during Auto(FDK AAC) processing.
- Large embedded cover art from imported sources now renders reliably in the UI
  without overflowing the old byte-to-data-URL conversion path.
- The Star Trek / Libation regression investigated in this thread now produces
  clean full-length output on the corrected external decoder path.

## [1.0.5] - 2026-04-17

Focused import-workflow release that closes the single-file re-add trap in ABB.
`Add audio files` and file-drop now behave coherently for iterative imports, and
tests now prove that behavior instead of masking it.

### Added

- File-management coverage for add-while-populated behavior, plus mock
  dialog/analyzer paths that can distinguish append from replace during tests.

### Changed

- Status and file-list state now stay truthful under queued batches, fresh file
  imports, and ambiguous thumbnail lookups.
- The Tauri client boundary now uses typed command/event adapters instead of the
  old duplicate metadata-save alias and broader cast-heavy paths.
- Backend terminal progress cleanup now preserves failure `jobId` context
  without degrading cancellation into failed batch results.
- Tooling/docs cleanup pass: shared release shell helpers, cheaper release
  fixture setup, deduped context lists, and compressed historical
  release notes.

### Fixed

- `Add audio files` and file-drop now append unseen audio files into a populated
  list instead of replacing the current import set on repeated adds.
- Additive imports now preserve pending metadata drafts, keep selection stable
  for pure append operations, and ignore duplicate-only batches with a transient
  status instead of mutating the list.
- **Status-panel terminal regression coverage now includes all terminal
  aggregates**. Failed and cancelled terminal aggregates, not just completed
  ones, are covered against stale `currentFile` / `etaSeconds` leakage, and
  batch terminal lifecycle tests now assert only the highest-priority toast
  fires.

### Removed

## [1.0.4] - 2026-04-16

Internal state-shape tightening release that continued the "make impossible
states unrepresentable" pass started in 1.0.3. Three boundary/UI refactors,
no wire-format or user-visible behavior changes.

### Changed

- `unwrapGeneratedResult` now accepts only the canonical specta `Result`
  shape, keeps bare values unchanged, and reduces `UnwrapGeneratedResult<T>`
  to three branches (`src/lib/tauri/appError.ts`, `src/lib/tauri/client.ts`).
- Cover art inline status is now a `CoverArtMessage` union instead of the
  `messageText` / `messageVariant` / `messageVisible` triple, and
  `showCoverArtMessage` / `clearCoverArtMessage` are exported for lifecycle
  tests (`src/ui/coverArt/state.svelte.ts`, `src/ui/coverArt/CoverArtIsland.svelte`).
- `ProcessingStatus` is now a `stage`-keyed discriminated union where only
  active stages carry `currentFile` / `etaSeconds`, and the factory and call
  sites route through that shape (`src/ui/statusPanel/state.ts`,
  `src/ui/statusPanel/controller.ts`).

### Added

- New unit coverage for the three seams above:
  - `src/lib/tauri-client.test.ts` pins canonical success/error wrapping,
    bare-value passthrough, and the `status: 'pending'` misclassification guard.
  - `src/ui/coverArt/__tests__/coverArtMessage.test.ts` covers show, auto-dismiss,
    and clear behavior for the inline message timer.
  - `src/ui/statusPanel/__tests__/progressAggregator.test.ts` verifies active
    progress fields do not leak into terminal aggregates.

### Deferred

Intentionally out of scope for this release (tracked for a successor plan):

- `normalizeProcessResult` inner `results` walk / `normalizeAppError(entry.error)`
  pattern in `src/lib/tauri/normalizers.ts`.
- Cleanup of the unused `isProcessingProgressEvent` runtime guard in
  `src/types/events.ts`.

## [1.0.3] - 2026-04-15

Internal seam-tightening release. No user-visible behavior changes; the
`processing-progress` wire format stayed identical, so older frontend builds
remained compatible with this backend.

### Changed

- IPC seam types were tightened end-to-end: Rust `EventStage`, the
  `From<&ProcessingStage>` mappings, regenerated TS bindings, stricter
  normalizers, and a simpler `src/types/events.ts` now agree on the same
  typed wire stage.

### Removed

- Dead TypeScript type definitions: `ProcessingProgress` and `ProcessingStage`
  from `src/types/audio.ts`, plus `MetadataResult`, `WriteMetadataParams`, and
  `WriteCoverArtParams` from `src/types/metadata.ts`.

### DX / Documentation

- Boundary guidance was refreshed in `.agents/skills/job-registry-and-progress/SKILL.md`,
  `src/types/events.ts`, and `src/lib/tauri/normalizers.ts` so the current
  Rust-authoritative wire stage model is documented in one place.

## [1.0.2] - 2026-03-31

Supply-chain install hardening release after the March 31, 2026 axios incident review.

### Changed

- **Dependency Intake Hardening**
  - Enforce lockfile-based Bun installs in CI by switching the perf workflow from `bun install` to `bun ci`.
  - Add a repo-level Bun release-age gate (`bunfig.toml`) so fresh dependency resolutions skip packages published within the last 7 days.

## [1.0.1] - 2026-02-22

Metadata lookup hardening release for legacy-title coverage and no-result recovery UX.

### Added

- **Metadata Lookup**
  - Add OpenLibrary as a selectable metadata source for online lookup.
  - Add a no-results modal CTA (`Use Manual Entry`) that closes lookup and focuses the main metadata title field for faster manual completion on rare/legacy editions.

### Changed

- **Metadata Lookup Resilience**
  - ASIN fast-path now respects selected source intent (OpenLibrary-only lookups skip Audnexus ASIN direct resolution).
  - Merge behavior preserves Audnexus-first ordering while reducing cross-source duplicate title/author matches.
- **DX / Contract Guardrails**
  - Introduce change-aware local IPC binding drift checks (`scripts/check-generated-bindings.sh --mode local`) to reduce iteration churn during non-contract edits.
  - Add binding auto-sync/stage flow for staged Rust IPC contract changes.
  - Add explicit scripts for strict/local/sync binding workflows: `bindings:check`, `bindings:check:local`, `bindings:sync`.

### Fixed

- **Metadata Lookup**
  - Online lookup now returns a real error when all selected providers fail, instead of silently surfacing an empty-result state.
  - OpenLibrary lookups now request `description` in search fields so mapped descriptions can populate when available.

## [1.0.0] - 2026-02-20

Stable architectural milestone: zero-legacy IPC boundary with Svelte app shell.

### Added

- **IPC Boundary**
  - Centralized `tauriClient` (`src/lib/tauri/client.ts`) as canonical command/event interface
  - Generated TypeScript bindings via tauri-specta with drift detection
  - Normalizers for nullish/event-shape handling at boundary (`src/lib/tauri/normalizers.ts`)

- **Svelte Architecture**
  - App shell with reactive state model (`src/App.svelte`, `src/main.ts`)
  - Svelte islands for status panel, file list, cover art, metadata form, job controls, file import, metadata lookup
  - Reactive view-state modules (`.svelte.ts`) for island data binding

- **Guardrails**
  - `scripts/check-no-bridge-imports.sh` — blocks bridge resurrection
  - `scripts/check-no-imperative-dom-runtime.sh` — blocks new imperative DOM in migrated paths
  - `scripts/check-no-legacy-test-contracts.sh` — blocks legacy test contract patterns

- **Testing**
  - `@testing-library/svelte` integration for component testing
  - Colocated test strategy with reactive state assertions

### Changed

- **Architecture**
  - Retired `src/lib/bridge.ts` — all IPC now through `tauriClient`
  - Retired `src/lib/mocks.ts` — test mocking simplified
  - Status panel moved from imperative DOM to reactive view-state ownership
  - File-list control state moved to reactive bindings
  - Metadata save flow uses transient status API
  - Output config processing uses canonical `readOutputConfigForProcessing()`

- **Metadata Intent**
  - Explicit patch semantics (`set|clear|noop`) preserved at boundary
  - Clear intent compiles to Rust sentinels at normalizers, not scattered callsites

### Removed

- `src/lib/bridge.ts` — legacy IPC wrapper
- `src/lib/mocks.ts` — legacy test mocking layer
- `EncoderSettingsProvider` global coupling
- Legacy status-panel DOM fallback renderers
- Imperative row builders from `src/ui/fileList/dom.ts`
- `index.html` UI structure — now in `src/App.svelte`

## [0.1.0] - 2025-12-27

Initial development release with core audiobook processing functionality.

### Added

- **Audio Processing**
  - M4B audiobook creation from MP3, M4A, M4B, and FLAC source files
  - AAC encoding via ffmpeg-next with configurable bitrate and channels
  - Chapter marker preservation from source files
  - Progress tracking with real-time UI updates

- **Metadata Management**
  - Read/write metadata for MP4/M4B files via mp4ameta
  - Support for title, author, narrator, series, and series position
  - Cover art embedding with JPEG/PNG support
  - Audiobookshelf and Apple Books compatible tagging

- **Batch Processing**
  - Process multiple audiobooks in parallel
  - Configurable concurrency limits via job registry
  - Per-job cancellation support
  - Batch metadata application with defaults toggle

- **User Interface**
  - Drag-and-drop file import
  - Metadata editing panel with cover art preview
  - Processing progress display with time estimates
  - Dark theme support

- **Build & Distribution**
  - macOS app bundle generation
  - DMG installer creation script
  - Apple Silicon (ARM64) primary target

### Fixed

- Cover art reads for MP4/M4B files now work correctly
- Channel/sample rate probe failures now fail fast with clear errors
- Decoder flush no longer logs duplicate entries

### Changed

- Migrated from shell FFmpeg to ffmpeg-next Rust bindings
- Refactored audio pipeline to v2 configuration architecture
- Encoder settings now use type-safe configuration objects
