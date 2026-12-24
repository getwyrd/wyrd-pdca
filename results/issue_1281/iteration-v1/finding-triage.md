**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | T4 batched rubric review is red and gating, with 6 unchecked blocking rows. | — | T4-batch-review gate |
| DESIGN | P0 | The new \`Vacated::Refused\` adoption arm commits the move with no precondition and no fresh mark on the vacated key. A concurrent writer \(another object's inline unlink, or an operator repair\) can replace or clear the refused mark between adopt's read and its commit; the move then lands, leaving an earlier stamp or no mark at all. | crates/custodian/src/premark.rs:574 | check-review \(C5 F1\); advisory adversary, code-review and security; T4-batch-review \(premark.rs:574 BUG and TEST-GAP\) |
| IMPL | P1 | The new delete of a refused owned \`sidx:\` entry is guarded only by \`pins\_session\`, and no test covers that guard: removing it leaves every \`wyrd-custodian\` test green. | crates/custodian/src/retirement/sessions.rs:600 | advisory adversary; advisory security \(sessions.rs:588\); T4-batch-review \(TEST-GAP\) |
| HUMAN | P2 | The size backstop fired: 214 KB of production logic across 16 production files exceeds the 150 KB and 15-file thresholds, and it recommends iterate-plan with a split. | — | size backstop |
| IMPL | P3 | Three T4 rows object that a refused drain record in \`draining\_servers\` is skipped silently, so rebalance can answer Satisfied without draining that server. | crates/custodian/src/desired\_state.rs:174 | T4-batch-review \(3x CONVENTION\); advisory adversary |
| HUMAN | P3 | Runtime evidence rests only on the redb and simulation wrappers: no shipped store's refusal path was exercised, pending sibling #674. | brief.md:30 | check-review \(T3 Runtime\) |

Proposed follow-up issues (IMPL P3):

* Report unreadable or refused drain records in draining\_servers instead of skipping silently

Notes: The new test file passes red→green and \`xtask ci\` is green, but four reviewers independently show that the refused vacated-mark path breaks criterion \(a\) equivalence under a concurrent write, so the criterion is not met in substance. That finding challenges the brief's own §4 no-pin default \(which the brief marked 'for plan review to confirm'\), so it needs a re-plan decision rather than a blind rebuild; the adversary's post-commit re-read and re-stamp prototype is one option but leaves a crash gap. Build-notes items 4 \(refused owned-walk bookmark replaced without exact bytes\) and 5 \(refused owned entry deleted under the session record's bytes\) are builder choices flagged NEEDS-HUMAN that no reviewer objected to; confirm or overrule them at sign-off. C5-mutants is pending for the settled round and is not listed. The run-verify gate's '110 test\(s\) ran red' overstates it: 55 failed and 55 were plain-redb legs that pass on both sides. The reviewer's $PDCA\_TARGET lacked prerequisite #1280, so its source checks used patch reconstruction rather than a full build.
