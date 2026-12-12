# Remote Source

- Credential service names use `<identifier>.remote-source` so dev profiles
  cannot touch production credentials.
- Audible registers as current Audible for iPhone
  (`providers/audible/registration.rs`): since October 2026 Audible denies
  licenses to the 2021 profile (mkb79/Audible#909). Saved sign-ins keep their
  registered profile until re-login; changing `Auth`'s keychain JSON shape
  signs users out.
- Scrub credentials, release GUIDs/URLs, and raw response bodies from Grab and
  Indexer logs/errors (Prowlarr errors can include tracker passkeys in URLs);
  show only status and JSON `message` truncated to 200 chars with URLs
  replaced. Release detail URLs are optional source HTTP(S) links only.
- Indexer API keys are scoped to the normalized server URL; a failed Save
  never pairs one server with another's key. Keep the Indexer URL draft as
  typed until Test/Save so edits do not jump the cursor.
- Audible companion PDFs come from `GET /companion-file/{title_id}`; `pdf_url`
  fields are presence hints only. Unhinted requests import audio with
  `SupplementalPdfUnavailable`; hinted PDFs stay required; Amazon sign-in
  redirects ask the user to sign in again. `SavePdf` runs as
  `AcquisitionWork::Pdf` so selection stays intact.
- License 401 is `AuthRejected`; license 403 fails that title only
  (entitlement/region/rate limit). Library/title 401 or 403 is `AuthRejected`,
  and any failed library page fails the whole scan. `AuthRejected` persists in
  the vault until re-login or disconnect (never delete stored sign-in on
  refusal; report vault write errors).
- `content_license.status_code == Denied` fails as `LicenseDenied` even with a
  download URL; `CustomerThrottled` tells the user to sign in again and retry.
  Dash/Widevine stays unsupported until ABB has a CDM/MPD/PSSH design.
- Cancel/failure purges staging with `purge_with_retries` (aborted decrypt
  workers may still touch files; retries wait out AV/indexer locks). Cancel
  ignores finished acquisitions; handoff files survive logout. Post-decrypt
  staging purge failure is non-blocking (next startup sweeps it).
- Progress ticks carry only acquisition state. `begin_account_read` and
  `change_lane` are the sole generation-bumping entry points. `StartAuth` URLs
  appear only in the reply (never snapshots). Disconnect updates account truth
  before cleanup and shares the remote UI guard with admission.
  `AUTH_REGISTRATION_TIMEOUT` bounds stalled Amazon registration.
- Decryption key alone selects AAX vs AAXC. For AAXC, FFmpeg's mov demuxer
  drops `mov_aaxc_crypto`'s error on a short key and opens undecrypted, so
  decrypt decodes the partial with FFmpeg's built-in decoder and reads
  chapters before rename (`decrypt_copy_failure_tests.rs`). Decrypt honors the
  download's edit list (which makes multi-title preserve merges hit the trim
  rule).
- Accepted risks: FFmpeg retains un-wiped key material in `mov.c`/options; AAX
  lane is proven only on synthetic FFmpeg-encrypted test books (every real
  download observed was AAXC; do not re-flag).

## Outside facts

- `vault.rs`: macOS uses legacy file Keychain (Data Protection Keychain needs
  Developer ID signing + `keychain-access-groups`). Linux uses Secret Service
  when available on session bus, else kernel keyutils (session-volatile; UI
  warns); Disconnect removes keyutils copies too. Never write plaintext files.
  Headless `abb-dev`/tests fail closed to keyutils instead of hanging.
- Run vault I/O on a blocking thread (OS keyring prompts block); never wrap in
  `until_closing`.
- `providers/audible/signing.rs`: Audible expects UTC RFC 3339 with `+00:00Z`.
  `providers/audible/registration.rs`: bytes 6 and 8 of device UUID carry
  version/variant bits.
- Decrypt test books use FFmpeg's public `audible_fixed_key` algorithm and
  compare against generated source rather than fixed hashes.
- `providers/indexer/prowlarr_tests.rs`: building the client loads system root
  certs (slow under full suite), so its timeout bounds only hangs.
