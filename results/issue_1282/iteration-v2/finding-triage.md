**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | On redb \(and likely TiKV\), writers can store records over the 100,000-byte ceiling that every read now refuses: a \`wyrd put\` with enough chunks or an S3 PutObject with a 100,500-byte Content-Type is acknowledged, then cannot be read back. | crates/core/src/metadata/ops.rs:65 | check-advisory-adversary \(also build-notes 'What needs your decision' #1 and the deferred HUMAN item on \`wyrd put\`, crates/server/src/cli/put\_get.rs:44-49\) |
| IMPL | P3 | The TiKV read-side refusal, including on-receipt and chunked \`scan\_page\` counting, has no live-cluster run; only simulation and native compilation cover it. | crates/metadata-tikv/tests/conformance.rs:27 | check-review T3 Runtime |

Proposed follow-up issues (IMPL P3):

* Run live \`cargo xtask tikv-conformance\` to exercise the value-ceiling clauses on real TiKV

Notes: Criteria \(a\) to \(e\) are all shown: verify is 4 red to 5 green, both new clauses pass on redb, sim-TiKV and sim-FDB, the reader suites pass, xtask ci is green, all four feature clippy runs pass, and the reviewer saw a live FDB conformance pass. The writer-side gap is not a failure of the criterion. It is a consequence the brief's scope excludes, and it needs your decision before merge; the adversary advises against merging without a writer bound \(for example \`flat\_value\_ceiling\_crossed\`\). If you defer it, the stale text at \`crates/core/src/metadata.rs:612-616\` \('not a durability hazard'\) should be corrected. Four §6 rows are Plan-review objections that the current brief already resolves, so they are not listed here: definite write refusal, feature-compile evidence, the cap-precedence falsifier, and sim-TiKV read refusal versus the sim-FDB write limit. C5-mutants is pending for the settled round, so it is not a finding; the builder's own sweep left 3 survivors and explains each. The patch departs from brief §3 step 3: a cursor walk replaces the 'one page with limit ≥ 4' assertion, which is the previous round's fix and which reviewers accepted. It is also stricter than the brief: a refusal on write must classify as Terminal. The reviewer's independent CI rerun failed only on the advisory-db gitlink, an artifact of its disposable checkout. Sign-off tasks from the brief remain: file the \`scan\_page\` byte-budget issue, decide on \`draining\_servers\` reporting skipped rows, and keep the merge order behind the other #674 children.
