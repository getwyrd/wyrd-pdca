# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `647a21f5ef109f9b2dc65b2cc6c4343d80ee929b5c12124a095f8ac1417bdbd8`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 250.0 | 1432606 | 5492 | 13 | 1 finding(s) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 273.7 | 1893544 | 8505 | 16 | 2 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 432.6 | 2614104 | 10194 | 26 | clean (NO FINDINGS) |

- [ ] `crates/custodian/src/orphan_identity.rs:1409` **BUG** (seen by 1 pass): The segmented walk never compares segment byte extents against the root’s `SegmentRef` table, so it can certify a map the shared resolver rejects with `SegmentBoundsMismatch`, leaving stale marks uncorrected and the migration gate open after that map is repaired.
- [ ] `crates/custodian/src/orphan_identity.rs:1679` **BUG** (seen by 1 pass): Dropping a mark under a pending retirement leaves any expired `pending:` lease intact, allowing GC with `ExpiredPendingPolicy::Reclaim` to delete the now-unmarked fragment through its lease branch while the migration gate is closed and reader grace remains.
- [ ] `crates/custodian/src/orphan_identity.rs:1409` **CONVENTION** (seen by 1 pass): The segmented walk never compares segment byte offsets and lengths with the inode’s table, allowing certification of a generation the shared resolver rejects as unreadable and bypassing the required strict maintenance validation.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
