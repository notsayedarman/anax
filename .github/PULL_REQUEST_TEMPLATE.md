## What this changes

<!-- One paragraph: the capability, not only the files. -->

## Why

<!-- The problem or research question. Link an issue: Closes #123 -->

## Evidence

<!-- The command you ran and its output, or the test that proves it. -->

```
$ cargo test --workspace
...
```

## Claims and docs touched

- [ ] No documented claim changes
- [ ] `docs/BENCHMARKS.md` / `docs/STATUS.md` updated with a dated note
- [ ] `docs/LIMITATIONS.md` or `docs/ARCHITECTURE.md` updated
- [ ] `CHANGELOG.md` updated

## Checklist

- [ ] `cargo test --workspace` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` is clean
- [ ] `cargo fmt --all -- --check` is clean
- [ ] Names follow `docs/GLOSSARY.md` (`scripts/naming_lint.sh`)
- [ ] New behavior has a test; new measurement has a `protocol.txt`
- [ ] Historical records (`GOAL.md`, `docs/DECISIONS.md`, `docs/MILESTONES.md`) were not rewritten
- [ ] AI assistance used for this change is disclosed below

## AI assistance

<!-- Which tools helped, and what did you verify yourself? "None" is fine. -->
