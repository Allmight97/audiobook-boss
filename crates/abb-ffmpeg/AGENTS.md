# FFmpeg boundary

Keep stream selection, format options and product rules in the media pipeline.
Unknown codec numbers and non-UTF-8 tag bytes must survive round trips. Test
each operation's failure for a typed error and no leftover file. Check new
owning types with macOS `leaks --atExit` on the test binary.
