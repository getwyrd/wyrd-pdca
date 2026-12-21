# Batched review — 3 passes, union of findings

Requested `gpt-6.1-sol` / effort `high`; patch sha256 `50fba974e4530bcf440954979af61e8fc27cf68265250333174ca4ddb77156d3`; per-pass evidence in `review-passes.json`.

| chunk | pass | attempt | applied | secs | input tok | reasoning tok | commands | result |
|---|---|---|---|---|---|---|---|---|
| 1 | 1 | 1 | gpt-6.1-sol/high | 193.0 | 1159225 | 5306 | 18 | 3 finding(s) |
| 1 | 2 | 1 | gpt-6.1-sol/high | 244.0 | 1391588 | 6888 | 53 | 2 finding(s) |
| 1 | 3 | 1 | gpt-6.1-sol/high | 319.1 | 1461059 | 9797 | 52 | 5 finding(s) |

- [ ] `crates/core/src/read.rs:545` **BUG** (seen by 1 pass): After bound_inode succeeds, deletion and inode reuse can make resolve_chunk_map restart onto another key’s record without rechecking the name, serving that other object’s bytes.
- [ ] `crates/core/src/inode_alloc.rs:258` **BUG** (seen by 1 pass): Reissuing a deleted inode restarts its version at 1 even when retire:bytes:g:<id>:1 remains outstanding, making subsequent multipart Complete or routed retirement conflict with the previous object’s obligation.
- [ ] `crates/core/src/inode_alloc.rs:284` **BUG** (seen by 1 pass): During allocation, a repair that lands but returns CommitUnknownResult exits before witness.resolved, permanently overwriting unreadable counter bytes without recording their required audit attribution.
- [ ] `crates/core/src/read.rs:722` **BUG** (seen by 1 pass): After the binding check, deleting a segmented object and reusing its inode lets `read_committed` follow the resolver’s inode-only restart onto the reuser and return another name’s bytes.
- [ ] `crates/core/src/read.rs:722` **BUG** (seen by 1 pass): After the binding check, deleting a segmented object and reusing its inode lets the chunk-map resolver restart solely by inode and serve the replacement object's bytes under the deleted name.
- [ ] `crates/core/src/inode_alloc.rs:258` **BUG** (seen by 1 pass): Reissuing an inode with an outstanding `retire:bytes:g:<id>:1` obligation resets its new record to version 1, causing subsequent multipart overwrites or routed deletions to conflict with the previous object's obligation until it drains.
- [ ] `crates/core/src/inode_alloc.rs:202` **BUG** (seen by 1 pass): After exhausting the two-second budget, this branch starts another metadata commit whose separate FoundationDB deadline defaults to ten seconds, violating the advertised allocation bound.
- [ ] `crates/core/src/inode_alloc.rs:460` **BUG** (seen by 1 pass): The final CAS conflict can mean another writer repaired the counter, but `finish` reports the damaged bytes as left in place without rereading them, producing a false audit outcome.
- [ ] `crates/dst/tests/concurrency.rs:510` **TEST-GAP** (seen by 1 pass): The ledger excludes creates that land but return `CommitUnknownResult`, allowing the live-id assertion to pass when a later allocation incorrectly returns an inode occupied by an ambiguously committed create.
- [ ] `crates/dst/tests/concurrency.rs:510` **TEST-GAP** (seen by 1 pass): The ledger excludes creates that landed with `CommitUnknownResult`, so its allocation-safety assertion can pass when an allocator incorrectly hands out an inode already occupied by an ambiguously committed create.

Triage rule: every finding above must be fixed (it then leaves the next run) or recorded-rejected in the decisions file ($PDCA_BUNDLE/review-rejected.md) as `<file:line> | <CLASS> | <MATCH> | <reason>`, where MATCH is a phrase from the finding's rationale (a decision follows its finding to the nearest matching line when the line shifts) — not re-reviewed to silence. The gate blocks while any finding here is unchecked.
