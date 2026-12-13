# Processing

Refused preflight must leave no files or folders. Keep disk and output-lock
waits off async workers. Hold scheduler admission across gaps between titles
so concurrency changes cannot split a run. Report completion after folder
cleanup and TitleOutput::end. Later tag or PDF failures need a warning
without reversing a published export.
