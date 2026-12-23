# Review

Read [AGENTS.md](AGENTS.md) and nested guidance for the changed paths.
Trace the diff through owners, callers and tests. Check that any cited
local proof covers the change. The pre-push hook decides format, lint and
test results, so spend the review on what those cannot catch.

Skip Cargo.lock and upstream vendor bytes. Review ABB build changes against
their provenance and applicable guidance. Check changelog claims for accuracy.

- **Important** blocks landing. Cite the violated Golden Path, Hard Invariant,
  local rule or missing proof of a behavior change across a boundary.
- **Nit** covers refactoring, unnecessary tests and local clarity. Post at
  most five and summarize the rest.
- Report pre-existing problems only in touched code. Classify each as fix
  or reject.

Give a file and line plus the rule or concrete failing input. End with one
summary comment giving the verdict, Important findings and nit count.
Explicitly say when nothing is Important.
