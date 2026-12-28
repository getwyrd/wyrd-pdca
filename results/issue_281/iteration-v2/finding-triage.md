**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule and adding the trailing-bytes vector to v1 without a format\_version bump, or have conformance/v1.md:65 reworded in this PR. | docs/design/specs/conformance/v1.md:65 | check-review C1 Spec \(NEEDS-HUMAN\); open-items deferred C1 and versioning findings |
| HUMAN | P1 | Accept that fragments already stored with trailing bytes become unreadable, with no recovery tool in this fix. | crates/custodian/src/reconstruction.rs:995 | check-review Validation — fitness-to-purpose \(concrete objection\); open-items deferred stored-data findings |
| HUMAN | P2 | Decide whether the focused mutation evidence is enough, or require a full C5 rerun on a complete checkout. | gate-logs/C5-mutants.log:310 | C5-mutants gate \(fail, advisory\); check-review T5 Judgment \(NEEDS-HUMAN\) |
| HUMAN | P2 | Confirm the merged and closed-unmerged prior-art coverage for xtask/src/main.rs and xtask/src/vectors.rs. | brief.md:75 | check-review T4 Contribution \(NEEDS-HUMAN\) |
| IMPL | P3 | The C5 mutants gate copies the tree without .git, so any patch touching xtask makes the unmutated baseline fail. | xtask/tests/advisory\_db.rs:39 | build-notes / check-advisory-adversary \(C5 host caveat\) |
| IMPL | P3 | The vector-consistency guard tells the user to run gen-vectors, which cannot remove a stale committed file the guard flags. | xtask/src/main.rs:2319 | check-advisory-adversary |
| IMPL | P3 | The gen-vectors dispatch line is uncovered, and swapping its two directory arguments leaves every test green. | xtask/src/main.rs:129 | check-advisory-adversary; C4-diff-cov \(46/47\) |

Proposed follow-up issues (IMPL P3):

* mutants-in-diff: pass --copy-vcs=true so git-dependent xtask tests pass in the mutant baseline
* xtask vector guard: tell the user to delete stale vector files, not just rerun gen-vectors
* xtask: test that the gen-vectors CLI arm writes valid and invalid vectors to the right directories

Notes: All gating gates pass, and the reviewer, the adversary and C4-verify independently confirm red-to-green for the empty-payload, non-empty and header-extension cases. The iteration-1 carry-forward items \(generator consistency test, diff coverage, prior-art search\) were addressed. The open-items list repeats the deferred versioning and stored-data findings several times; they are merged into the two HUMAN P1 rows above. The earlier objection that the brief promised repair would always rebuild stored fragments is resolved: the brief's 'Effect on stored data' section now states the conditions. Unspecified in the brief: a buffer that is both corrupt and too long returns TrailingBytes. This is a defensible choice the patch already makes, so it is not listed.
