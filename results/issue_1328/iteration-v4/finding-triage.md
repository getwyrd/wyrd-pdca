**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | A refused \`get\_many\` is checked only for unrequested \`oversized\` keys, so an unrelated \`admissible\` row is silently dropped and a requested record reads as absent instead of returning the store error. This is the single blocking finding of the red T4 gate. | crates/core/src/metadata/stored\_value.rs:199 | T4 batched multi-pass rubric review \(gating\); reviewer C5; advisory adversary; advisory code-review |
| HUMAN | P1 | A delimiter page over 1,000 groups of 32 or more keys costs two sequential store calls per prefix, about 2,000 in all, and fails with \`500\` after the 60 s bound once calls take about 30 ms; the base answered \`200\` in about 3 s. | crates/server/src/container\_listing.rs:41 | advisory adversary; deferred from earlier rounds; reviewer Validation row |
| HUMAN | P2 | A published object whose stored name is not UTF-8 now fails the listing page that would list it \(\`500\`\), where the base answered \`200\` with a replacement character. | crates/server/src/container\_listing.rs:217 | advisory adversary; deferred from earlier rounds |
| HUMAN | P2 | The new 60 s whole-page deadline means a run of unlistable names too long to cross in time hides the keys after it, except from a \`start-after\` or a prefix beyond it. | docs/design/architecture/14-threat-model.md:116 | reviewer Validation row; build-notes decision 2 |
| IMPL | P3 | No test covers the \`+ 1\` look-ahead in the first listing window; removing it still passes the test file, though a full page then costs an extra pair of calls. | crates/server/src/container\_listing.rs:135 | advisory adversary |
| HUMAN | P3 | The prior-art claim cannot be independently confirmed, because the review target has only one synthetic commit and no remote; the builder reports a read-only GitHub check of merged, closed and open PRs. | brief.md:86 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Add a call-count test for the first-window look-ahead in container listing

Notes: The patch otherwise looks strong. Red to green is reproduced independently \(15 of 18 red, 18 green\), CI and TiKV checks pass, and the adversary's 520k randomized listings matched its model. The round fails on the one red gating T4 finding, a small fix in \`stored\_values\_at\` that should also extend the regression at \`:439\`. C5-mutants is pending for the settled round and is not listed as a finding. The two plan-review items in §6 \(page-bound versus visibility, and error visibility\) appear to have been resolved by the brief's 2026-12-28 revision; the human may tick them. The adversary also noted, without asking for action, that the new 0xFF-terminated group token is rejected by a pre-patch gateway \(mixed fleet or rollback\); the brief allows the token payload to change and there is no release yet. Size signal: 181 KB patch after 3 auto-iterations.
