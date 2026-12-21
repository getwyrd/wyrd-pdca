# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `c9e8f363c38cc4d00e795420bf76e487300bb0c85f4e95bbc83b0425643a1358`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 156.8 | 1140932 | 3655 | 38 | clean (NO FINDINGS) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 188.6 | 1644549 | 4282 | 26 | 1 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 209.0 | 1561051 | 4300 | 24 | 2 finding(s) |

- [ ] `crates/dst/tests/custodian.rs:11667` **TEST-GAP** (seen by 1 pass): The crash/restart oracle considers parts preserved when either range is nonempty, so losing a part while retaining its summary still passes the rollback campaign; verify both original records independently.
- [ ] `crates/metadata-conformance/src/lib.rs:1644` **TEST-GAP** (seen by 1 pass): Both calibration shapes charge 500 operations but exercise only 250 sequential FoundationDB reads because puts are locally buffered, so they can pass while a read-heavy batch within the same budget exceeds the claimed 2.5-second bound.
- [ ] `crates/dst/tests/custodian.rs:11667` **TEST-GAP** (seen by 1 pass): Treating either a remaining part record or summary as evidence that the part survived lets the rollback crash campaign pass after losing the actual part record; assert that both seeded records remain unchanged.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
