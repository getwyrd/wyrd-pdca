**Would:** stop-for-human — 5 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | C1 Spec: the new normative reader rule and the v1 vector without a version bump need human approval, because \`conformance/v1.md:65\` says adding a vector is a format version bump. | docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81 | check-review \(C1 Spec\) |
| HUMAN | P1 | Fragments already stored with trailing bytes become unreadable and unusable as repair sources, single-copy chunks cannot be reconstructed, and this patch adds no recovery tool. | crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995; brief.md:54 | check-review \(Validation — fitness-to-purpose\) |
| HUMAN | P1 | One stored single-copy fragment with extra bytes now makes every rebalance pass over its draining D server fail, so the drain never finishes and later moves are skipped; the brief's Effect on stored data does not list this. | crates/custodian/src/rebalance.rs:639 | check-advisory-adversary |
| HUMAN | P2 | T4 Contribution: prior-art searches for every affected path \(notably \`xtask/src/main.rs\` and \`xtask/src/vectors.rs\`\) are not attested in the brief, and the synthetic target history cannot confirm them. | brief.md:75 | check-review \(T4 Contribution\) |
| HUMAN | P2 | C5 Causal adequacy: there is no mutation result yet, and the reviewer's scanner tested zero mutants because the checkout lacks the advisory-db gitlink. | check-gates.json:69; reviewer-mutants.log:314 | check-review \(C5 Causal adequacy\) |
| IMPL | P3 | The generator consistency test's failure message tells the user to run \`cargo xtask gen-vectors\`, which cannot fix a leftover stray file because the generator never deletes. | xtask/src/vectors.rs:303 | check-advisory-adversary |
| IMPL | P3 | \`decode\` casts \`payload\_length\` to \`usize\`, which would truncate a length over 4 GiB on 32-bit builds. | crates/chunk-format/src/codec.rs | build-notes \(For the human\) |

Proposed follow-up issues (IMPL P3):

* Make the vector-consistency failure message say to delete stray conformance files
* chunk-format: guard payload\_length usize conversion on 32-bit targets

Notes: The success criterion is met: C4-verify shows 3 red without the fix and 4 green with it, C4-ci passes, diff coverage is 96.4%, and the batched review found nothing. No IMPL P0-P2 remains, so this round has nothing a rebuild can fix. The repeated T4 prior-art finding has driven four auto-iterations, yet the evidence already sits in build-notes.md where the reviewer cannot see it. The human should record that search in the brief's Prior-art field or accept it, or rebuilds will keep looping. Many deferred HUMAN items from earlier rounds duplicate the C1, C5 and stored-data items listed here. The two brief-level objections in §6 \(the versioning conflict being unnamed, and the promise that repair always rebuilds\) appear resolved by the current brief text, which names the conflict and says repair is not guaranteed; verify before ticking. C5-mutants is pending for the settled round and will likely error again for environmental reasons.
