**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | Naming the retirement segment group only by \(inode, version, epoch 0\) makes obligations for different objects byte-identical when an inode id is reused, so a stale in-flight drain could delete a replacement's obligation and strand its segments and fragments. | crates/core/src/metadata/retirement.rs:483 | advisory code review |
| IMPL | P2 | Complete's new refusal sorting in \`superseded\` \(\`Stop::Record\` vs \`Stop::Unretirable\`\) has no test, and a mutant deleting the Obligation→Record arm survives. | crates/core/src/multipart/complete.rs:2018-2020 | advisory adversarial review |
| HUMAN | P2 | Legacy flat records stored without \`placement\` can be deleted but still cannot be overwritten \(Conflict\) or replaced by Complete \(OperationAborted\), so the criterion's "every sound flat object" is not literally met for them. | target/crates/custodian/tests/over\_ceiling\_flat\_retirement.rs:1358 | reviewer \(C1 Spec\); also adversarial advisory and build-notes |
| IMPL | P3 | The living doc and two comments still state the old rule: 05-building-block-view.md:270 says a flat generation is owed only by its chunk list, retire.rs:277-282 calls RetiredMap a mirror of the committed map, and retirement.rs:478 rests group-name safety on the allocator. | docs/design/architecture/05-building-block-view.md:270 | advisory adversarial review |
| HUMAN | P3 | The prior-art search of merged and closed/rejected work on the affected paths cannot be independently confirmed from this artifact-only snapshot. | brief.md:88 | reviewer \(T4 Contribution\) |

Proposed follow-up issues (IMPL P3):

* Update 05-building-block-view and retirement comments for segmented obligations of flat generations

Notes: Gates are green, and the reviewer and adversary both independently reproduced 7-red/12-green, including the required base hold for Complete \(advanced value 100,023 bytes\). No removal batch exceeds budget and there is no committer exception, so the earlier FoundationDB/TiKV timeout concern no longer applies. The criterion is met except for the pre-existing legacy-no-placement overwrite/Complete limitation, which is a scope call for the human. The three older \[human\] rows in §6 come from the Plan review \(RED size condition, 'nothing written' for Complete, the shared-committer budget exception\). The brief records all three as accepted and revised, and the patch takes the within-budget route, so they appear resolved and can be ticked rather than treated as open. The inode-reuse race is a static finding, not reproduced at runtime, and the adversary disputed group-name collision on different grounds \(require\_absent\), so the human should weigh it before rebuilding. C5 mutants is still pending for the settled round.
