**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The two new counter-read refusal guards in inode\_alloc.rs are untested: making either guard unconditional leaves all 802 core tests green, and the audit then reports an unknown outcome as a confirmed peer replacement. | crates/core/src/inode\_alloc.rs:540 | reviewer \(C5 Causal adequacy\) + C5-mutants gate \(2 missed\) |
| IMPL | P3 | The follow-up issue's scope should also name settle's slot read \(commit.rs:1051, likely :1313\) being reported as a store fault, and the server doc comments that are false for a refused counter \(server lib.rs:222-227, cli/store.rs:86-88, blueprint :240-246\). | crates/core/src/multipart/commit.rs:1051 | adversary advisory |
| IMPL | P3 | There is no test for a refused part: value on a replacing commit while the slot is still held; that mutant survived even though the shipped code is correct. | crates/core/src/multipart/commit.rs:1033 | adversary advisory |
| IMPL | P3 | C4 per-fix red-&gt;green is unverifiable because the automatic red leg cannot compile without the net-new error type. | — | C4-verify gate |
| HUMAN | P3 | The reviewer could not establish the prior-art disposition for the 18 affected paths, because the target has only a synthetic base and no remotes. | review-history.log:42 | reviewer \(T4 Contribution\) |
| HUMAN | P3 | The size backstop fired: the patch touches 16 production files against a threshold of 15. | — | size backstop |

Proposed follow-up issues (IMPL P3):

* Before #1282: classify refused multipart settle reads and correct counter docs in wyrd-server and the m4 blueprint
* Add test: refused part record on a replacing multipart commit with the slot held
* C4-verify: support a type-retaining red leg for patches that add a new public type

Notes: Gating gates pass: xtask ci, T4 batch review and TiKV are green. The reviewer and the adversary both reproduced a genuine red \(21 refusing-store failures with the type kept and the reader edits removed\), and all 46 tests pass with the patch, covering \(a\)-\(d\) on both stores. All five carry-forward items are verified. The mutants gate stopped at its time budget after 23 of 98 mutants; no verdict exists for the other 75, and the two survivors are the C5 finding above. build-notes already lists commit.rs:1053 and cli/store.rs:86-90 for the follow-up; the server lib.rs:222-227 comment is not listed. The Validation row asks the human to accept consumer-side preparation as this child's deliverable and to confirm the follow-up lands before #1282. The C5 test gap is the only item that would trigger a rebuild, and it is small; given the size backstop, the human may prefer to accept with it as a follow-up.
