**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | A \`reclaiming\` mark restored before the move lands still costs the fragment its whole grace, and the patched simulation property asserts that loss for this schedule. | crates/custodian/src/premark.rs:684 | advisory adversary |
| IMPL | P3 | The patch shifts lines that orphan\_identity.rs cites as evidence, so its citations are now stale; \`settle\_all\` is cited as vacated.rs:340-408 but now starts at :371. | crates/custodian/src/orphan\_identity.rs:152 | advisory adversary |
| HUMAN | P3 | The prior-art search the brief reports \(merged and closed-unmerged PRs on vacated.rs, premark.rs and gc.rs\) could not be independently corroborated: the supplied target has one synthetic commit and no remote or PR refs. | brief.md:74 | reviewer \(T5 Judgment NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Move adopting a hand-restored \`reclaiming\` mark records no settlement debt, so the vacated fragment loses its grace
* Refresh line citations in orphan\_identity.rs after #1326 moved settle\_all, settle and record\_intents

Notes: All gating gates pass. The new restored\_reclaiming\_mark.rs is red on the base for \(a\), \(b\) and \(c\), green with the fix, and \(d\) is green on both, as the brief requires. The reviewer and the adversary independently reproduced the simulation red and green, and all compilable mutants were caught. The §6 row "Case \(c\) requires behavior excluded by the scope" appears already resolved: the current brief gives \(c\) its own oracle \(only the fragment is held; ordinary settlement and a later \`Satisfied\` are allowed\), and the patch's \(c\) test follows it. The human can likely tick that row, so it is not re-listed. The adversary's pre-move restored-mark case is triaged as an out-of-scope follow-up. The human may still want to say explicitly whether to open that issue, because the patch's DST property now encodes the loss for that schedule. Build-notes also flag a residual: under \`Defer\`, bytes are kept for good if the mark is cleared after a past-grace settlement.
