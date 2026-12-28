**Would:** rebuild — 2 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | Property 27 builds the old and new versions from identical chunk lists, so it cannot detect a write that requires the new root while using the old version's chunks. | crates/dst/tests/custodian.rs:8280-8283 | advisory adversary |
| IMPL | P2 | The #699 comment in rebalance.rs says every maintenance pass that writes a chunk map does not certify after a lost CAS, but backfill deliberately certifies after losing its CAS. | crates/custodian/src/rebalance.rs:349-351 | advisory adversary |
| IMPL | P3 | The C4 diff-coverage gate could not measure anything because no changed line carries an lcov record. | — | C4-diff-cov |
| IMPL | P3 | A comment and its failure message say a placement names server 3 'however the race went', which is false for MovedOld when the writer deleted that seg: record. | crates/dst/tests/custodian.rs:8467 | advisory adversary |
| IMPL | P3 | Two comments still defer a seeded property for these moves to #682, although property 27 now covers part of it. | crates/custodian/src/reconstruction.rs:1379 | build-notes |
| IMPL | P3 | After 'move first', a repair can leave the new version one fragment short with nothing queued, because the writer published the pre-move placement. | — | build-notes |

Proposed follow-up issues (IMPL P3):

* run-diff-cov: report N/A instead of unverifiable for comment-only production diffs
* Fix property 27 comment/message about server 3 in the MovedOld reclaimed case
* Update remaining deferred: #682 comments in reconstruction.rs and rebalance.rs to point at properties 19/27
* Investigate whether a writer republishing a pre-move placement can leave a repaired chunk under-replicated with no obligation queued

Notes: The reviewer's C5 NEEDS-HUMAN row \(P3 mutants unconfirmed\) is left out because the evidence exists. build-notes.md records both mutations turning P1 red, with seeds and panic output, and the adversary independently reproduced both reds at :8372. The reviewer did not read the build notes and only had a stale target. The open-items HUMAN row about item 3's seeded-coverage requirement is also left out: it cites an earlier close-only version of the brief, and the current brief and patch add exactly that seeded property. The human may still wish to tick both rows at sign-off. $PDCA\_TARGET was at c3ef83f rather than e343dac, so reviewers could not rerun anything there; this is a harness setup issue to fix separately. Accepting also accepts the rule as the answer to #699 for all passes, so the rebalance.rs comment wording matters before sign-off.
