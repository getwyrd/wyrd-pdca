**Would:** rebuild — 4 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched rubric review is red with 6 unchecked blocking rows: 3 on the premark.rs:594 grace gap, 2 on premark.rs:709 placement validation, and 1 on the sessions.rs:599 seeded-coverage gap. | — | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P1 | settle's helper \`names\` re-reads a concurrently rewritten placement with the liberal ChunkRef::fragments instead of checked\_fragments, so a malformed placement either invents or hides the vacated position. | crates/custodian/src/premark.rs:704-711 | advisory-adversary, advisory-code-review, advisory-security-review, T4 batch review \(2 rows\) |
| IMPL | P1 | The reaper's fence re-read \`lost\_any\` was missed: when the session record is refused, core's \`lost\` returns an error and the session is held as store-fault. | crates/custodian/src/reaper.rs:1586 | advisory-adversary |
| HUMAN | P1 | The Check reviewer leaf failed \(codex exited with status 1\), so this bundle has no advisory verdict table. | — | check-review \(reviewer leaf\) |
| HUMAN | P1 | A refused vacated mark replaced by an expired one lets an ordinary overlapping GC pass reclaim the vacated fragment between the adoption commit and settle, inside the old readers' grace, and nothing reports it. | crates/custodian/src/premark.rs:594 | advisory-adversary, advisory-code-review, advisory-security-review, T4 batch review \(3 rows\) |
| IMPL | P2 | settle's Vacated::Stamped branch re-stamps any structured mark, overwriting a second mover's live pre-mark with a legacy stamp. | crates/custodian/src/premark.rs:655-662 | advisory-adversary |
| IMPL | P3 | The threat model still states the reader-safe grace mitigation without the two-commit exception that 06-runtime-view.md now documents. | docs/design/architecture/14-threat-model.md:103 | advisory-security-review |
| IMPL | P3 | Deleting a refused owned entry under the session-only guard has no seeded Tier-0 coverage. | crates/custodian/src/retirement/sessions.rs:599 | T4 batch review |
| HUMAN | P3 | The size backstop reports an oversized slice: 226 KB of production logic across 16 production files. | — | size backstop |

Proposed follow-up issues (IMPL P3):

* Document the two-commit move grace gap in the threat model \(§14.5/§14.7-14.9\)
* Seeded coverage of the refused owned-entry delete in the session walk \(#660\)

Notes: The literal gates pass: the new test runs red→green \(60 of 117 fail on base\), xtask ci is green, and diff coverage is 96%. Even so, the adversary reproduced a missed reader \(reaper lost\_any\) that breaks criterion \(a\)'s equivalence, and the gating T4 gate is red. The three T4 rows on premark.rs:594 cannot clear until the human decides on the live-GC grace gap, by accepting it or demanding protection; if accepted, they should be recorded-rejected along with the #660 row. The reviewer leaf must be re-run before any accept. Minor point: the C4-verify wording '117 test\(s\) ran red' overstates the result, since 57 of those tests passed on base.
