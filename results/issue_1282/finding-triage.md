**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The patch adds size checks to inode-record writers in \`core\` and to custodian backfill, about 120 lines that the brief's scope does not list; the human must decide whether to keep them here or split them into a PR that merges first. | crates/core/src/metadata/ops.rs:63 | build-notes.md / open-items \(T5 Judgment, deferred\) |
| HUMAN | P1 | The size backstop fired: the patch touches 17 production and 15 test files, past the 15-production-file threshold, after three auto-iterations, and recommends iterate-plan plus \`pdca split\`. | — | size backstop \(open-items\) |
| IMPL | P2 | The new publish guard admits chunk-dominated flat-map records of about 99,942–100,000 bytes that then cannot be deleted or overwritten, because their retirement obligation exceeds RETIRE\_VALUE\_CEILING \(99,931 bytes\). | crates/core/src/metadata/inode.rs:227 | check-advisory-adversary |
| IMPL | P2 | S3 PUT refused by \`InodeOverCeiling\` answers \`500 InternalError\`, pinned by the new test, instead of \`400 MetadataTooLarge\`, so SDKs retry a request only the client can fix. | crates/server/tests/s3\_object\_metadata.rs:402 | check-advisory-adversary |
| IMPL | P3 | Both new shared conformance clauses plant only one oversized row, so a store that names only the first oversized key passes \`run\_all\` and \`run\_all\_cap\_scoped\`. | crates/metadata-conformance/src/lib.rs:1752 | check-advisory-adversary |
| HUMAN | P3 | The TiKV read refusal, including \`an\_oversized\_row\_counts\_across\_internal\_chunks\`, has no live PD-endpoint run this round; only simulation and native compilation cover it. | crates/metadata-tikv/tests/scan.rs:283 | check-review T3 Runtime |

Proposed follow-up issues (IMPL P3):

* Conformance: plant a second oversized row in the value-ceiling clauses and add a first-key-only broken store to demonstrated\_red.rs

Notes: All gating gates pass. C5-mutants is pending for the settled round, T4-contribution is deferred to publish, and the frozen T4 three-pass review is clean. Criteria \(a\)–\(e\) are evidenced, including all four feature clippy commands and independent red→green. The four \[human\] brief-revision items in §6 \(commit-unknown evidence, feature-compile evidence, cap-precedence falsifier, simulator refusal side\) appear already resolved by the current brief text \(§3 step 4, criterion \(e\), the run\_all\_cap\_scoped clause, and §2's sim-TiKV read and sim-FDB write split\) and can likely be ticked. The deferred HUMAN items about unreadable acknowledged writes \(wyrd put, redb, S3 Content-Type\) are addressed by this round's publication guard, apart from the adversary's narrow undeletable-record gap above; what remains open is the scope question listed as a HUMAN finding. Two further points for the human: the builder kept a TiKV test \(\`an\_oversized\_row\_counts\_across\_internal\_chunks\`\) beyond the brief's 'add nothing more there', and it can be dropped; at sign-off, also file the scan\_page byte-budget follow-up and settle draining\_servers skip reporting, as the brief requests.
