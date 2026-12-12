# Processing

- `scripts/dev-log-analysis.ts` parses `OperationKind::log_label` (keep labels
  stable); `run_job.rs` logs `OperationKind::ProcessingBatch` while
  `work_runtime` owns operation kinds.
- Post-publication tag-write or companion PDF failures never flip a published
  title's export outcome (`title_output.rs`; PDF sets `supplemental_warning`).
- `run_job.rs` runs output-path checks and companion commits on
  `spawn_blocking` so slow disks or `lock_output_file` never stall async
  workers.
- Emit a title's terminal event only after folder cleanup and
  `TitleOutput::end` (`run/run_dispatch.rs`).
- `update_max_concurrent` requires an idle registry (`ActiveRun` covers gaps
  between titles); admission and reconfiguration share one lock.
- Keep preflight side-effect-free so refused plans leave no folders or files.
