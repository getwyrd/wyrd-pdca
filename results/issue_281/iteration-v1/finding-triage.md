**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule and adding the invalid \`trailing-bytes\` vector to v1 without a format\_version bump, which contradicts \`conformance/v1.md:65\`; or ask for that sentence to be reworded in this PR. | docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65 | reviewer C1 Spec; adversary review; code review; §6 plan-review item |
| HUMAN | P1 | Accept that stored fragments with trailing bytes become unreadable with no recovery tool: single-copy chunks become Unrepairable and keep emitting data-loss errors, and Reed-Solomon chunks recover only with at least k intact survivors and placement capacity. | crates/custodian/src/reconstruction.rs:998 | adversary review; code review; reviewer Validation basis; §6 plan-review item |
| IMPL | P3 | Diff coverage is 30.8%, below the 80% floor: the eight new generator lines in \`xtask/src/vectors.rs\` and the new Display arm are never executed, and no automated assertion checks that the generator still matches the committed fixture. | xtask/src/vectors.rs:237 | C4-diff-cov gate \(non-gating\); reviewer T5 Judgment |
| IMPL | P3 | The prior-art search did not cover \`xtask/src/vectors.rs\`, and the single-commit target with no remote cannot establish it from the bundle. | xtask/src/vectors.rs:193 | reviewer T4 Contribution |
| IMPL | P3 | RUSTSEC-2026-0592 \(\`url\` stack overflow in \`Url::origin\(\)\`\) fails the all-features advisory check on the unpatched base against the latest database, and will fail the gate once the ADR-0049 pin moves. | — | build-notes.md |
| HUMAN | P3 | The full mutants-in-diff scan tested no mutants because its unmutated baseline failed for lack of \`.git\` metadata, so mutation adequacy of the generator code is unassessed; the narrowed chunk-format run caught all five viable mutants. | gate-logs/C5-mutants.log:308 | C5-mutants gate; reviewer C5 Causal adequacy |

Proposed follow-up issues (IMPL P3):

* Add xtask test asserting gen-vectors trailing-bytes entry matches committed fixture
* Extend prior-art search to xtask/src/vectors.rs before publish
* Upgrade url to &gt;=2.5.9 before moving the advisory-db pin \(RUSTSEC-2026-0592\)

Notes: The fix is confirmed independently: red to green on all three cases, a second red from conformance, and hand mutations plus fuzzed inputs by the adversary. All gating gates pass, and the T4-contribution gate is deferred to publish. The two P1 HUMAN items are the sign-off decisions the brief already planned for. The last §6 item says the brief promises that repair always rebuilds affected fragments; the current brief already states repair is not guaranteed, so that part looks stale. Its remaining substance is merged into the stored-data finding, together with the adversary's point that single-copy data-loss errors keep firing while the obligation stays queued. One choice the patch made itself, defensibly, is left out of the list: a fragment with both trailing bytes and a corrupt payload reports TrailingBytes. The C5 failure is a host problem: the gate's baseline copy lacks \`.git\`. It is worth fixing in the harness.
