**Would:** rebuild — 6 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The retirement regression at the oversized gate only counts 900 \`orphan:\` keys, so wrong fragment identities, placements or \`T0\` timestamps would still pass; this keeps the gating T4 batch review red. | crates/core/tests/oversized\_value\_readers.rs:895 | T4 batched multi-pass rubric review \(gating\); also T5 Judgment, advisory code-review, advisory security-review |
| IMPL | P1 | An oversized \`meta:next\_inode\` still stops gateway startup: \`seed\_floor\` reads it with a bare \`?\`, and \`Gateway::recover\` and \`serve\_s3\` propagate the error. | crates/core/src/inode\_alloc.rs:373 | advisory adversary \(also reviewer C5\) |
| HUMAN | P1 | With a refused \`meta:next\_inode\`, every \`allocate\` fails, and the CAS repair cannot be made without the bytes; someone must choose between failing closed, claiming ids by \`require\_absent\` alone \(a write-side change the brief excludes\), or an explicitly tracked deferral. \`BucketPin\` and rename exact-bytes commits have the same gap. | crates/core/src/inode\_alloc.rs:210 | reviewer C5 Causal adequacy; advisory adversary; build-notes §5 NEEDS-HUMAN |
| IMPL | P2 | After a fence commit of unknown outcome, Abort's \`fence\_rounds\` re-reads the session with a raw \`get\`, so a refused session gives \`InDoubt\`/Indeterminate where plain redb gives \`Stopped\{Record\}\`/Terminal; \`expire.rs:344\` has the same shape. | crates/core/src/multipart/abort.rs:547 | advisory adversary |
| IMPL | P2 | When a Complete's release conflicts on a refused session, it reports \`FenceState::Unknown\` where plain redb reports \`Gone\`. | crates/core/src/multipart/complete.rs:1420 | advisory adversary |
| IMPL | P2 | The presence-only reads \`obligation\_key\_free\` and \`session\_gone\` were not converted, so an oversized record now answers \`Stop::Store\` instead of \`ObligationKeyTaken\` / \`SessionRecordMissing\`, while the matching read in \`lost\` was converted. | crates/core/src/multipart/commit.rs:834 | advisory adversary |
| IMPL | P2 | The derived \`Debug\` on \`ValueCeilingExceeded\` prints every admissible row's key and full value, although \`Display\` prints only a summary. | crates/traits/src/lib.rs:352 | advisory security-review |
| HUMAN | P2 | Size backstop: the patch touches 16 production files against a threshold of 15, with a recommendation to answer \`iterate-plan\` and split rather than \`iterate-do\`. | — | size backstop |
| IMPL | P3 | The own-commit proof's converted first-upload part read has no test: reverting it leaves all 38 new tests and the \`wyrd-core\` suite green, and diff coverage marks \`commit.rs:1035-1036\` and \`:1061-1062\` as missed. | crates/core/src/multipart/commit.rs:1061 | advisory adversary |
| IMPL | P3 | The C4 per-fix red-&gt;green gate is unverifiable because the red leg cannot compile without the net-new type. | — | C4 per-fix red-&gt;green \(C4-verify\) |

Proposed follow-up issues (IMPL P3):

* Add a first-upload settle case covering commit.rs:1035/1061 oversized part reads
* Let C4-verify accept a hand-captured red leg for net-new-type slices

Notes: The criterion holds: all 38 two-store tests pass, \(a\)-\(d\) are independently red on the wrapper and green after the fix, and \`cargo xtask ci\` is green. The gating failure is the retirement-test fidelity gap, reported identically by T4, T5 and two advisory reviewers and merged here into one finding. The multipart classification drifts \(Abort, Complete, the presence-only reads\) are not live until the sibling that makes stores refuse lands. The builder disclosed most of them in the build-notes §5 'stops on both' table, but the adversary shows they contradict the patch's own 'refused is not the bytes' rule. Build-notes also flags \`wyrd-server\` presence-only and exact-bytes reads that no named sibling owns; no reviewer raised them, but they need an owner before stores begin to refuse. The inode-counter decision \(seed\_floor vs allocate\) should be settled together: if the human chooses a scoped deferral, the seed\_floor fix may be folded into that decision.
