# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `d51ef390c06f523bf60ab227d630e0480cc089db7fd1075d149ac5e3b63c7281`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 235.9 | 2535578 | 7009 | 35 | 1 finding(s) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 217.0 | 1840551 | 6109 | 12 | 1 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 233.8 | 2341668 | 6979 | 20 | 1 finding(s) |

- [ ] `crates/custodian/src/orphan_identity.rs:631` **BUG** (seen by 1 pass): Permanently skipping cleanup after certification misses new stale marks from failed staged in-place repairs: if that part is subsequently published and superseded, its surviving repair pre-mark still passes the gate and GC can reclaim the prior generation before the supersede’s grace expires because the pre-mark names no retirement obligation.
- [ ] `crates/custodian/src/orphan_identity.rs:631` **BUG** (seen by 1 pass): Permanently accepting the marker misses new pre-marks left by failed in-place staged repairs after certification, so publishing and then superseding such a part lets GC reclaim its fragment on the old repair stamp before the retirement drain runs, violating the superseded generation’s reader grace.
- [ ] `crates/custodian/src/orphan_identity.rs:633` **BUG** (seen by 1 pass): A failed staged in-place repair can leave a new pre-mark after certification, but this fast path never checks it again, allowing GC to reclaim on that stale stamp after the part is published and subsequently superseded, before the superseded generation’s reader grace expires.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
