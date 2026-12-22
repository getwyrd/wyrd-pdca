# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `45931c13ea6ed40375f6bc3c13edeeb9ccf29ff668723b6d0d71b7d7e3fdc9fd`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 263.8 | 1572382 | 7267 | 46 | 1 finding(s) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 247.3 | 1579224 | 6237 | 15 | 1 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 168.7 | 955557 | 4279 | 15 | clean (NO FINDINGS) |

- [ ] `crates/dst/tests/network.rs:1231` **BUG** (seen by 1 pass): Independent arrival orders can put a different chunk last on each D server, making every chunk wait up to eight service intervals (1–1.6 TTLs), so the steady leg can legitimately return Conflict and fail its unconditional Committed assertion on valid seeds.
- [ ] `crates/dst/tests/network.rs:1230` **TEST-GAP** (seen by 1 pass): Independently reordered gRPC arrivals can place each chunk last on some D server, delaying every chunk’s completion beyond the 10-second lease despite steady fragment progress, so the steady test’s unconditional `Committed` assertion can fail on valid seeded schedules.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
