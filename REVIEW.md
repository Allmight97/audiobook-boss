# Review

Read [AGENTS.md](AGENTS.md).
Trace the diff through owners, callers and tests. Check that any cited
local proof covers the change. The pre-push hook decides format, lint and
test results, so spend the review on what those cannot catch. A PR may come
from a checkout without the hook: if it shows no passing `cargo xtask verify`
result for its latest commit, report that as Important.

Skip Cargo.lock and upstream vendor bytes. Review ABB build changes against
their provenance. Check changelog claims for accuracy.

- **Important** blocks landing. Cite the violated Golden Path, Hard Invariant,
  local rule or missing proof of a behavior change across a boundary.
- **Nit** covers refactoring, unnecessary tests and local clarity. Post at
  most five and summarize the rest.
- Report pre-existing problems only in touched code. Classify each as fix
  or reject.

Give a file and line plus the rule or concrete failing input. End with one
summary comment giving the verdict, Important findings and nit count.
Explicitly say when nothing is Important.
