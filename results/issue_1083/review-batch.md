# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `91f0802b38513e1945c0847459cb65f04e727ac6dd02d3052d8a94278d10c1fd`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 240.4 | 1318386 | 6853 | 23 | 3 finding(s) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 226.5 | 1680002 | 6226 | 49 | 2 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 246.9 | 1779410 | 6659 | 17 | 2 finding(s) |

- [ ] `crates/custodian/src/orphan_identity.rs:1354` **BUG** (seen by 1 pass): Retaining every pending generation’s segment group makes memory grow with the unbounded retirement backlog even for an empty orphan window, allowing cleanup to exhaust memory while marked GC remains disabled.
- [ ] `crates/custodian/src/orphan_identity.rs:1083` **BUG** (seen by 1 pass): The upload index keeps appending positions after staged evidence reaches its cap, so damaged records repeatedly naming one marked position can consume namespace-sized memory despite the promised window bound.
- [ ] `crates/custodian/src/orphan_identity.rs:839` **BUG** (seen by 1 pass): `groups` retains every segmented obligation’s group and `by_upload` retains every staged occurrence even after evidence overflows, allowing namespace-sized memory growth and custodian OOM despite a fixed mark window.
- [ ] `crates/custodian/src/orphan_identity.rs:1354` **BUG** (seen by 1 pass): Every segmented obligation adds its group to this pass-wide set, even when unrelated to the mark window, so the deliberately unbounded retirement backlog can exhaust memory and prevent cleanup certification and marked GC indefinitely.
- [ ] `crates/custodian/src/reconciliation.rs:211` **TEST-GAP** (seen by 1 pass): The new mark-deletion and certification path lacks the required seeded Tier-0 race coverage: its dedicated tests use scripted Tokio interleavings, while the DST changes preinstall a completed marker that bypasses cleanup.

## Recorded rejections (triaged — not blocking)

- `crates/dst/tests/custodian.rs:163` TEST-GAP: These DST cases preinstall the completion marker while the new cleanup races are tested only through Tokio/redb, leaving mark deletion and certification without the seeded Tier-0 coverage required for a new destructive concurrent path.
- `crates/dst/tests/custodian.rs:163` TEST-GAP: The added DST fixtures bypass the cleanup with a preinstalled marker, leaving its new conditional deletions and certification races without the seeded Tier-0 coverage required by the rubric.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
