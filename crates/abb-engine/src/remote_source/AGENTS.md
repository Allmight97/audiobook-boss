# Remote sources

- Saved sign-ins must survive upgrades; changing the stored sign-in's JSON
  shape signs users out. Scope credentials to the app identity and Indexer
  keys to the normalized server URL. A failed Save must never pair one server
  with another's key.
- Prowlarr URLs, GUIDs, errors and raw response bodies can contain tracker
  passkeys. Show and log only scrubbed diagnostics.
- The OS can prompt during a vault call. Run vault calls on a blocking worker
  and never inside `until_closing`, which would drop a call already started.
- Use the legacy macOS Keychain, because the newer one needs a signed build.
  On Linux without a Secret Service, credentials go to kernel keyutils and
  last until restart; Disconnect must clear those copies too.
- Return sign-in URLs only in the reply, never in a snapshot. A progress tick
  must not cancel an account read in flight; only `begin_account_read` and
  `change_lane` may start a new generation.
- Run Disconnect under the same guard as admission, and update account state
  before cleanup. Files already handed to the session survive sign-out.
- A cancelled decrypt worker can still be using staging files, so remove them
  with `purge_with_retries`.

## Audible

- Register as the current Audible iPhone app. Since October 2026 Audible
  denies licenses to the 2021 profile (mkb79/Audible#909), though it can still
  sign in. A saved sign-in keeps its old profile until the user signs in again.
- Skip bytes 6 and 8 when drawing random digits from a UUID. They hold fixed
  version and variant bits.
- A license 403 fails only that title: entitlement, region or throttling. A
  401 anywhere, or a 403 on an account call, means rejected sign-in. Keep the
  stored credentials either way.
- One failed library page fails the whole scan, so a partial library never
  looks complete.
- `pdf_url` only hints that a companion PDF exists; download it from the
  companion-file endpoint. A hinted PDF is required, an unhinted miss is a
  warning, and a redirect to sign-in means the user must sign in again.
- FFmpeg opens an AAXC file with a wrong key without reporting an error.
  Decode the result before publishing it.
- Accepted limits, not findings: FFmpeg keeps key material in memory
  unwiped, AAX is proven only on synthetic books, and joining Audible titles
  without re-encoding is refused because downloads carry trimmed edges.
