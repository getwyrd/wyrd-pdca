**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | On redb and TiKV, a write can succeed and then never be readable again: core publication \(\`create\_leased\`, overwrite commit\) and the S3 gateway persist records over the new 100,000-byte read ceiling without checking their size. | crates/metadata-redb/src/lib.rs:213 | T4 batched multi-pass rubric review \(gating, red\); reviewer T4/T5; advisory code-review; advisory adversary; deferred earlier-round HUMAN rows |
| IMPL | P3 | The TiKV read refusal and its cross-chunk counting have no reviewer-verified live run; the reviewer had no endpoint, and the builder's self-reported live TiKV 8.5.1 run was not independently reproduced. | crates/metadata-tikv/tests/scan.rs:283 | reviewer T3 Runtime |
| IMPL | P3 | The shared conformance clauses plant only one oversized row, so a store that names only the first refused row and silently drops the rest passes the whole suite. | crates/metadata-conformance/src/lib.rs:1563 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Run live TiKV conformance \(incl. cross-chunk oversized-row test\) in CI for the read ceiling
* Add multi-oversized-row case to shared value-ceiling conformance clauses and demonstrated\_red

Notes: All five parts of the success criterion hold on gate and reviewer evidence: redb red→green, both clauses on all drivers, the readers' plain-redb legs, xtask ci green, and all four feature clippy commands quoted and independently rerun. The gating T4 batch-review row stays red until the human decides the publication-size finding: either add a writer guard, or record-reject the finding in review-rejected.md and accept the risk; a plain rebuild cannot clear it. If the risk is accepted, the adversary notes that \`14-threat-model.md:114\` and \`crates/core/src/metadata.rs:614\` understate the effect, since LIST and GC block rather than skipping one damaged record. The builder added a test-only file to the TiKV crate despite the brief's 'add nothing more there'; the build notes flag it as droppable. The C5 NEEDS-HUMAN row rests only on the pending settled-round mutants gate, so it is not listed; round 2's sweep had 3 survivors that the builder explained. The plan-stage brief findings \(commit-unknown evidence, feature-build gate, cap-precedence falsifier, sim-TiKV write option\) are already resolved in the current brief text. At sign-off, file the scan\_page byte-budget follow-up as the brief asks.
