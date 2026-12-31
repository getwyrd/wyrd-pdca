**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | A listing whose last synchronous metadata window finishes after the 60-second PAGE\_BOUND still returns a successful page, and no regression test covers this case. | crates/server/src/container\_listing.rs:63 | T4-batch-review \(gating, 3 duplicate reports\); also reviewer C5/T3/T5, advisory code-review, security-review, adversary |
| HUMAN | P1 | The new 60-second page bound, combined with serial per-group calls, can make a listing that succeeds on the base \(200 in 0.8 s\) fail every time with 500 when calls average about 30 ms, even in a bucket of only published objects. | crates/server/src/container\_listing.rs:55 | advisory adversary; reviewer Validation row; build-notes decisions 1 and 4 |
| IMPL | P2 | A delimiter page over groups of 8 or more keys makes about 2,000 serial store calls \(the base makes about 11\), because the window never grows past 8 names when each group fills it, and the call test stops at groups of 7. | crates/server/src/container\_listing.rs:152 | advisory adversary \(also deferred from earlier rounds\) |
| HUMAN | P2 | A published object whose name is not UTF-8, listed on the base under a replacement character with 200, now fails the page that would list it with 500. | crates/server/src/container\_listing.rs:188 | deferred from earlier rounds; reviewer Validation row; advisory adversary evidence notes |
| IMPL | P3 | A hand-made mutant that drops \`after = Some\(key\)\` in the group skip survives every test. | crates/server/src/container\_listing.rs:117 | advisory adversary \(evidence notes\) |
| HUMAN | P3 | Prior art by affected path cannot be independently confirmed from the synthetic single-commit checkout, although the builder reports a read-only GitHub check. | brief.md:86 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Cover the group-skip cursor advance over a full window of names after 0xFF

Notes: The paging core is independently confirmed: 13 of 16 tests red before the fix, 16 of 16 green after, the unchanged S3 tests and the DST races pass, and reads are bounded by the page. criterion\_met is false for two reasons: the gating T4 gate is red on the late-success deadline defect, and the non-UTF-8 and 60-second exceptions contradict the literal 'answers exactly as today' clause until the human accepts them. The deferred T5 item about mutation results refers to C5-mutants, which is pending for the settled round, so it is not listed. The two plan-review HUMAN items \(visibility versus the bound, error-visibility scope\) were resolved by the brief revision and are not open. The builder also notes that during a rolling upgrade an older gateway rejects new post-prefix tokens with 400; no reviewer raised this, but the human may want to acknowledge it. Size signal: about 176 KB across 19 files after 2 auto-iterations.
