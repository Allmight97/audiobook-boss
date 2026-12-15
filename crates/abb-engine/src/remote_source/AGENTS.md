# Remote sources

- Preserve saved sign-ins across upgrades. Scope credentials to the app
  identity and Indexer keys to the normalized server URL. A failed save
  must never send an old key to a new server. Prowlarr URLs, GUIDs, errors
  and raw bodies can contain passkeys. Expose only scrubbed diagnostics.
- Run vault calls on blocking workers outside until_closing because the OS
  can prompt. Unsigned macOS builds need legacy Keychain. On Linux,
  keyutils credentials are session-only and must also clear on disconnect.
- Keep auth URLs reply-only. Progress must not supersede account reads.
  Serialize disconnect with admission and update account state before
  cleanup. Handed-off files survive logout. Decrypt workers may still hold
  staging files during cancellation.

## Audible

- The old iPhone profile can sign in but lose license access. Saved profiles
  persist until re-login. UUID bytes 6 and 8 contain fixed bits.
- A license 403 can reflect title entitlement or throttling. Account 403
  and 401 mean rejected auth. Preserve credentials on refusal. A missing
  library page invalidates the scan.
- PDF URLs are hints. Use the companion endpoint. A hinted PDF is required,
  an unhinted miss warns, and a sign-in redirect requires reauthentication.
- Wrong AAXC keys can open without decrypting. Verify by decoding before
  publication. Keep the accepted synthetic-only AAX proof and the trim
  restriction on grouped Audible exports.
