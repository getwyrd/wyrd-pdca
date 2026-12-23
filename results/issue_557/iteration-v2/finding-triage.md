**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: C4 Wyrd gate: cargo xtask ci \(fmt/clippy/build/test/deny/conformance\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | An existing DST test, \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\`, requires a renewal to commit after GC deleted a fragment, which the fix correctly forbids. So \`cargo xtask ci\` \(C4-ci, gating\) stays red, and the brief forbids editing existing tests. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci\); reviewer T5 Judgment; advisory adversary; advisory code-review; deferred from round 1 |
| HUMAN | P1 | On TiKV, a PUT that committed and is whole can be answered with an error when GC revokes its expired lease while the PUT's blind \`release\` is in flight. | crates/custodian/src/gc.rs:538 | advisory adversary \(deferred from round 1\); build-notes |
| HUMAN | P2 | C4 diff coverage could not be measured: the llvm-cov run exits on the same network.rs:2122 assertion, even though the new tests pass under it. | crates/dst/tests/network.rs:2122 | C4-diff-cov |
| IMPL | P3 | The two new operator signals have no assertions: the \`lease-changed\` audit event and the naming of a skipped \`pending:07\`-style key. | crates/custodian/src/gc.rs:2104 | advisory adversary |
| IMPL | P3 | Existing test comments still say a swept writer commits over missing bytes, or that GC deletes the pending entry last; the fix makes both statements false. | crates/server/tests/custodian\_gc.rs:763 | advisory adversary; build-notes |

Proposed follow-up issues (IMPL P3):

* Assert the lease-changed audit event and the skipped-key operator signal in gc\_expired\_lease\_race tests
* Update stale GC-ordering comments in custodian\_gc.rs and buffered\_lease\_renewal.rs

Notes: The production fix passes every reviewer and the adversary: the new regression goes from 10 red to 13 green, both DST properties pass up to 400 seeds, all 718 custodian tests pass, and 4 mutants were caught. The only blocker is the human decision on editing the brink test. build-notes.md contains a ready, stricter replacement diff that makes \`cargo xtask ci\` fully green in a scratch clone. Do not auto-rebuild again: patch.diff is identical to round 1, and a rebuild without that authorization fails the same way. Gate summaries mislead in two places. C4-diff-cov's 'shipped test did not pass' is wrong: the network test failed. C4-verify's '13 ran red' is really 10 red, with the 3 guard legs \(f\)–\(h\) green on both sides as the brief intends. Known cost, not a defect: under Reclaim, a pending: scan that keeps failing now ends the pass before corrupt committed or staged records are named \(gc.rs:539\). The Validation row also suggests Tier-1/Tier-2 fault follow-up for this durability change.
