# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `9ed1ae5c514cce3a045b8d987b901722a6a0611f2c5e902620d6c3bb6dd57fa1`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 115.3 | 1230074 | 2990 | 12 | 1 finding(s) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 110.7 | 1237025 | 2806 | 14 | 1 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 170.4 | 2008393 | 4859 | 17 | 1 finding(s) |

- [ ] `crates/custodian/src/premark.rs:605` **BUG** (seen by 1 pass): Adopting without pinning a refused vacated mark lets a concurrent replacement with an expired mark authorize GC between adoption and settlement, reclaiming the old fragment inside the reader grace window.
- [ ] `crates/custodian/src/premark.rs:605` **BUG** (seen by 1 pass): If another writer clears or ages the refused mark before adoption, GC can reclaim the vacated fragment inside its grace period before `settle` runs, and a crash or indeterminate adoption can leave it permanently unmarked because adoption already deleted the repair obligation.
- [ ] `crates/custodian/src/premark.rs:605` **BUG** (seen by 1 pass): If another writer replaces the refused mark with an expired one before adoption, committing without its precondition lets concurrent GC reclaim the vacated fragment inside its reader grace window before `settle` runs, and a crash or unknown adoption outcome can prevent settlement entirely.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
