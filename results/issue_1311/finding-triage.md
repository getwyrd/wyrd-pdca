**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | While any \`retire:bytes:\` obligation is present, \`settle\_all\` settles no record, so steady unrelated removals can stop a vacated fragment from ever being reclaimed; the adversary saw no reclaim after 400 GC passes \(100 graces\). | crates/custodian/src/vacated.rs:379-385 | check-advisory-adversary |
| IMPL | P2 | The threat model's Premature GC row states the settlement guarantee without the rule against older custodians, rolling upgrades, rollback and older moves still in flight, and its 'goes after it' is unqualified. | docs/design/architecture/14-threat-model.md:151 | check-advisory-security-review |
| IMPL | P3 | cargo mutants left 3 survivors: \`Debt::stands\` returning true, and the removal of the settlement-success and malformed-key telemetry. | crates/custodian/src/premark.rs:779 | C5-mutants |
| IMPL | P3 | The Tier-1 disk-fault and Tier-2 kill/reconstruct observation campaigns that the standing rubric asks for on durability changes were not run. | AGENTS.md:78 | check-review |

Proposed follow-up issues (IMPL P3):

* Assert unsettled-vacated-mark warning absence and settlement telemetry so the surviving C5 mutants are killed
* Run Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns over vacated-mark settlement

Notes: All gating gates pass, the T4 batch review is clean, the 20 named tests go red→green \(15 red on base\), and both simulation arms are red on base. The named legs \(a\)–\(f\) are met. The adversary argues that the criterion's 'reclaimed after it' and the bounded-time invariant fail on a store with steady removals; that rests on the human-ordered retirement wait, so it is listed as a HUMAN item rather than counted against the criterion. The size-backstop row in §6 is not listed as a finding, because the brief accepts the size and round 3 kept the work whole. The reviewer's deployment reminder is not listed either: the human must still confirm that the release notes carry the no-mixed-versions declaration from build-notes §6, and that operators can enforce it. The builder also asks for a follow-up issue on adoptions over MAX\_BATCH\_OPS, and left four scratch directories under $PDCA\_SCRATCH that can be deleted.
