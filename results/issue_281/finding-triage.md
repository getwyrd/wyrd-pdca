**Would:** stop-for-human — 5 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule that a v1 fragment MUST end at its payload checksum \(sign-off decision 1\). | docs/design/specs/chunk-format/v1.md:120 | check-review C1 Spec \(also deferred C1 items\) |
| HUMAN | P1 | Approve adding the trailing-bytes vector to v1 without a format\_version bump, or have conformance/v1.md:65 reworded in this PR \(sign-off decision 2\). | docs/design/specs/conformance/v1.md:65 | check-review T5 Judgment; open-items versioning-conflict item; deferred T5/C1 and spec-basis items |
| HUMAN | P1 | Accept that stored fragments with trailing bytes become unreadable with no recovery tool, including single-copy chunks raising repeated data-loss reports \(sign-off decision 3\). | crates/custodian/src/reconstruction.rs:998 | check-review Validation row \(concrete objection\); deferred stored-data items; open-items 'unsupported guarantee' item |
| HUMAN | P2 | A single stored fragment with trailing bytes now aborts every rebalance pass on its draining server, an effect missing from the brief's Effect on stored data list. | crates/custodian/src/rebalance.rs:639 | check-advisory-adversary |
| IMPL | P3 | Prior-art coverage for xtask/src/vectors.rs is not attested in the brief, though build-notes record a full merged/closed/open PR search finding nothing relevant. | brief.md:75 | check-review T4 Contribution |
| IMPL | P3 | Test comment cites decode check lines :72 and :89, now off by one after the added doc line \(checks are at 73 and 90\). | crates/chunk-format/src/codec.rs:228 | check-advisory-adversary |
| HUMAN | P3 | Decide whether focused mutation evidence \(7 caught, 2 unviable; adversary 26/27 caught on decode\) suffices until the settled-round C5 scan runs. | crates/chunk-format/src/codec.rs:134 | check-review C5 Causal adequacy \(also deferred C5 items\) |

Proposed follow-up issues (IMPL P3):

* Record the xtask prior-art search from build-notes in the brief's Prior-art check field
* Fix off-by-one line references in codec.rs test comment

Notes: All gating gates pass, C4-verify shows 3 red→green tests, diff coverage is 100%, and every reviewer failed to find an implementation defect; the success criterion is met. The many deferred items in §6 are duplicates of the three brief sign-off decisions plus C5 evidence and were consolidated above. The T4 prior-art finding has triggered five auto-iterations that no rebuild can fix: the human should copy the build-notes search \(xtask/src/vectors.rs: e051cbf, 6b25a80; 28 closed PRs, none touching these paths\) into the brief to stop it recurring. The adversary suggests a separate issue for the bare \`?\` in rebalance.rs. C5 mutation gate remains pending for the settled round and will need .git in the copy \(--copy-vcs=true\) to run at all.
