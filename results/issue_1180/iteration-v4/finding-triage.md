**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The success criterion's "every sound flat object … can be deleted, overwritten and replaced by a Complete" is still false for legacy records stored without a \`placement\` field: unlink commits, but both overwrites answer Conflict and Complete aborts, at any length. | crates/core/src/staged\_publication.rs:1080 | open-items §6 \(deferred HUMAN, two rows\) + check-advisory-adversary + build-notes 'Found, not fixed' 1 |
| IMPL | P3 | A multipart part's \`\{chunks\}\` retirement obligation can still exceed the ceiling and get stuck under very wide schemes \(156 chunks of RS\(20,5\) with 20-digit server ids give 100,007 bytes with the cursor\), because the server's 158-chunk part cap ignores the scheme. | crates/server/src/multipart.rs:661 | build-notes.md \(Found, not fixed 2\) |
| IMPL | P3 | The living doc says a flat object's record length "never keeps the object from being … overwritten", but a leased overwrite of 484 chunks over a prior with a 99,932-byte obligation is refused OverBudget \(502 operations\). | docs/design/architecture/06-runtime-view.md:98 | check-advisory-adversary |
| HUMAN | P3 | T4 Contribution is NEEDS-HUMAN: the reviewer cannot corroborate the prior-art search of merged and closed/rejected work, because the snapshot has a synthetic base with no remote. | brief.md:88 | check-review \(T4 Contribution\) |

Proposed follow-up issues (IMPL P3):

* Bound multipart part \{chunks\} retirement obligations under wide erasure schemes
* Qualify 06-runtime-view.md overwrite guarantee for the leased OverBudget case

Notes: All gating gates pass, and the T4 batch review is clean \(0 findings across 3 passes\). The reviewer and the adversary independently reproduced red→green \(9 red, 15 green\), including the base hold at 100,023 bytes for \(b\). No budget exception or large batch is used, so the FoundationDB/TiKV timeout concern from Plan does not arise. Runtime evidence is still in-memory redb only, and TiKV is compile-checked only. The three \[human\] §6 rows about the RED size condition, Complete's 'nothing written' criterion and the oversized fallback are Plan-review findings. The brief was already revised to resolve them \(criteria \(b\), \(d\) and the scope note\), so they are stale and can be ticked rather than treated as open. The legacy-record limitation is the only substantive gap in the criterion as literally worded; criterion\_met is true on the brief's tested cases \(a\)-\(e\) and the reviewers' PASS verdicts. C5-mutants is pending, and the reviewer's own run found 12 caught and none surviving.
