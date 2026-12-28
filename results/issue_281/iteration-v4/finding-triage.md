**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule and adding the trailing-bytes vector to v1 without a format\_version bump, or have conformance/v1.md:65 reworded in this PR. | docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81 | reviewer \(C1 Spec\); also plan-review and deferred rounds \(duplicates merged\) |
| HUMAN | P1 | Accept that previously stored fragments with trailing bytes become unreadable without a recovery tool: they are not repair sources, and single-copy chunks are reported as data loss. | crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995 | reviewer \(T5 Judgment\); also deferred rounds \(duplicates merged\) |
| HUMAN | P2 | After this patch, one stored fragment with extra bytes makes every rebalance pass over its draining server fail, because the \`?\` aborts the whole pass; the brief's Effect on stored data omits this. | crates/custodian/src/rebalance.rs:639 | advisory adversary |
| HUMAN | P2 | Confirm merged and closed/rejected prior-art coverage for the xtask paths; the brief's attestation covers only chunk-format and spec paths. | brief.md:75; xtask/src/vectors.rs; xtask/src/main.rs | reviewer \(T4 Contribution\) |
| IMPL | P3 | Mutation evidence is missing because cargo mutants copies the tree without .git, so the advisory\_db tests fail on the unmutated baseline and no mutants run. | xtask/tests/advisory\_db.rs:67; reviewer-mutants.log:262 | reviewer \(C5 Causal adequacy\) |
| IMPL | P3 | decode casts payload\_length to usize, which would truncate a length over 4 GiB on a 32-bit build. | crates/chunk-format/src/codec.rs | build-notes \(builder, for the human\) |

Proposed follow-up issues (IMPL P3):

* mutants-in-diff: preserve VCS metadata \(--copy-vcs\) so xtask advisory\_db tests pass on the baseline
* chunk-format decode: reject payload\_length that overflows usize on 32-bit targets

Notes: All gating gates pass, and red→green was independently reproduced for the empty, non-empty and header-extension cases plus the conformance vector, so the success criterion is met. The open items are sign-off decisions, not builder defects. The T4 prior-art item has driven three auto-iterations without resolution; the builder's build-notes carry the evidence \(no earlier attempt on any affected path\), but only a brief or human update can clear it, so another rebuild would not help. Two older stored-data concerns, one deferred and one from plan review, are superseded: the revised brief now states that repair is not guaranteed. The adversary's minor notes need no action: the check order is an untested but defensible choice, and the gen-vectors write loop is untested.
