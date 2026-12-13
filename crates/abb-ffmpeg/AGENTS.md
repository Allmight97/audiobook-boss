# FFmpeg boundary

Keep stream and format policy in the pipeline. Unknown codec numbers and
non-UTF-8 tag bytes must survive round trips. Test failed operations for
typed errors and leftover files. Check new owning types with macOS
`leaks --atExit` on the test binary.
