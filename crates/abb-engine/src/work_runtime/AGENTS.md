# Work runtime

- Only TitleCancel::Offered permits individual cancellation. Work Center
  also requires multiple titles. Missing start time means unknown.
- Change live handles and snapshots under one lock. Notify outside it,
  including TitleOutput::end, which calls back into the lock. Delivery may
  reorder revisions. Publish concurrency unlock even after the last job event.
- Cleanup outlives progress. Only terminalize after cleanup and prune by
  finish order so long jobs remain visible. Metadata saves match progress
  by input index without a job ID to avoid cross-matching.
