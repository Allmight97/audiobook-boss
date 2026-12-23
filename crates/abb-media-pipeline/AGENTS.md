# Media pipeline

- Callers ask for a metadata result; this crate picks MP4 or FFmpeg handling
  from the actual media, not the file name.
- Writing a diagnostic must never change an operation's result.
- Hold `ActiveWork`, which keeps the computer awake, from scheduler admission
  through final writes and cleanup. Browsing never holds it.
