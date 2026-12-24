**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The C5 mutants gate reports 2 surviving mutants \(\`/\`→\`\*\` at crates/core/src/write.rs:908 and \`==\`→\`\!=\` at :973\), but both are caught once the wyrd-custodian gc\_revoked\_lease\_sweep tests are included. | crates/core/src/write.rs:908 | C5 surviving mutants \(C5-mutants, non-gating\) |
| IMPL | P3 | A hand mutant that blanks the \`key\` text inside RecordError::MalformedKey survives the tests. | crates/core/src/write.rs:1002 | advisory adversary review |

Proposed follow-up issues (IMPL P3):

* Scope cargo-mutants --in-diff to run dependent crates' tests \(custodian, dst\) for core changes
* Assert the key text carried in the sweep's MalformedKey error

Notes: All gating gates pass: xtask ci, the T4 batch review \(3 clean passes\) and tikv clippy. Red→green was reproduced independently \(0/7 before the fix, 7/7 after\), and the seeded DST legs pass over 50 and 5,000 seeds. The §6 HUMAN item \(revocation landing between the sweep's read and its delete\) was answered by the brief revision: criterion \(d\), bounded commits \(e\) and the seeded race leg cover it, and the reviewers confirm the patch meets them. The human can tick it at sign-off. The reviewer's validation row also asks the human to accept the frozen full-CI evidence. Independent full CI failed locally only because the synthetic snapshot omits the .github/advisory-db gitlink, which is a target-state caveat, not a patch defect. Behaviour changes beyond revoked entries: a live entry under a misspelled pending: key now yields UnreadablePendingEntries instead of Ok, and the error text says "row\(s\)". This is the sixth build attempt \(auto\_iters 5\), with a patch of about 57 KB, mostly tests.
