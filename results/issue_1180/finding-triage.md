**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Flat records stored without a \`placement\` field can be deleted, but neither overwrite nor a Complete can replace them at any length, because the prior is pinned as re-encoded with \`"placement":\[\]\`. | crates/custodian/tests/over\_ceiling\_flat\_retirement.rs:1464 | deferred finding \(earlier round\) + check-advisory-adversary |
| IMPL | P3 | A multipart part's \`\{chunks\}\` obligation is not measured against the ceiling and can be held for good under a very wide scheme, such as 156 chunks of RS\(20,5\). | crates/core/src/multipart/retire.rs:692 | check-advisory-adversary |
| HUMAN | P3 | The brief's prior-art conclusion is not independently corroborated: the reviewer's seventeen local path searches saw only a synthetic base or no history. | brief.md:88 | check-review \(T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Bound multipart part \{chunks\} retirement obligations against RETIRE\_VALUE\_CEILING for wide schemes

Notes: All gating gates pass. The 3-pass batch review found nothing, the reviewer reproduced red→green \(9 of 15 tests red on the base\), and the base hold is quoted at 100,023 bytes. C5 mutants is pending, but the reviewer's and the adversary's own mutant runs caught everything buildable. The final route uses no large batch and adds no committer exception, so the FoundationDB/TiKV timeout risk the brief flagged no longer applies. The three \[human\] §6 items on the brief's wording \(size condition, Complete 'nothing written', oversized fallback\) appear resolved by the Plan-review revision of the brief and by this design; the human can tick them. The T4 prior-art item has driven several rebuild rounds even though no patch can clear it, so treat it as a human tick and not as build work. The criterion is met except for legacy placement-less records, which await the human's scope disposition.
