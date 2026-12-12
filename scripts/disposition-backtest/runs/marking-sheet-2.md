# Finding kinds: mark each one right or wrong

Kinds: implementation_defect, test_gap, design_error, design_question, risk_acceptance, out_of_scope, slice_too_big. Tick `right`, or write what is wrong: the kind, or core vs follow-up.

## 1. issue_1014-r3 — design_error, THREATENS CORE (reviewer)

- Finding: Repair and rebalance can rebuild a fragment onto a position that still carries an old displacement mark after the marker exists; a probe through production `repoint_chunk` plus a routed unlink reproduced a premature GC reclaim before the drain marked it.
- Where: crates/custodian/src/reconstruction.rs:1232
- Why this kind: The brief relies on a one-time cleanup, but a steady-state source of stale marks means its invariant (a fragment's mark names its most recent unreference event) cannot hold; two sign-offs have left this undecided.
- Core or follow-up: After migration, a routed delete can reclaim a referenced-until-now fragment inside reader grace, which is a regression from the base's inline re-stamp.
- [ ] right   - should be: 

## 2. issue_509-r7 — design_error, follow-up (other)

- Finding: The brief assumes the verify base contains 507's routing split (via $PDCA_VERIFY_BASE), but it was empty and the base is plain origin/main 07d0244. The builder therefore re-implemented the feature self-contained, with its own `bucket_only_path` interception in `dispatch` before `split_bucket_key`.
- Where: crates/gateway-s3/src/lib.rs:817-835, :388
- Why this kind: The brief's falsifiability and ordering premise, that this wave's base contains 507, is false in practice, and the builder had to depart from the brief's 'plug into 507's split' design, which the brief itself warns would re-invent and collide with that split.
- Core or follow-up: The feature meets the criterion red→green on the base it was given; the risk is an integration collision with 507/510 in the shared dispatch file, not wrong behaviour. — follow-up: "Fold 509's bucket_only_path interception into 507's bucket_scoped_path arm and fix $PDCA_VERIFY_BASE wave-fold wiring (harness#273)"
- [ ] right   - should be: 

## 3. issue_554-r4 — design_error, THREATENS CORE (adversary)

- Finding: With duplicate `--endpoints`, the deployed GC sweep can delete the only physical copy of a live fragment after a repair moves it between two ids that point at the same box, because the run-loop path skips the uniqueness refusals the restore path enforces.
- Where: crates/server/src/cli.rs:1040-1073 (refusals only at cli.rs:940-967); crates/server/src/custodian.rs:582; crates/custodian/src/gc.rs:124-153
- Why this kind: This is the third time across iterations that the fleet-completeness gate has been bypassed (partial reachable fleet, then startup-partial, now duplicate identities), so the brief is missing an invariant: GC runs only over a validated, uniquely identified, complete operator fleet, using the same validation as the restore path.
- Core or follow-up: It is a reachable path to silent loss of live committed data, which breaks the criterion that a live object loses nothing.
- [ ] right   - should be: 

## 4. issue_813-r3 — design_question, follow-up (gate)

- Finding: T4 batch review blocking finding (b): a staged chunk with a malformed (e.g. empty) part placement is skipped by scrub, yet the pass answers `Satisfied`, and `staged_scrub.rs:1091` pins that outcome.
- Where: crates/custodian/src/scrub.rs:303
- Why this kind: The brief does not say what scrub answers for a decodable but malformed staged placement; the reviewer wants `Blocked`, while the adversary and code-review point to the existing audit-and-skip rule for committed maps (ADR-0040), so someone has to choose.
- Core or follow-up: The leg A–F behaviours are unaffected, the record is still audited, and this edge case concerns only a damaged placement's status answer. — follow-up: "Decide whether scrub answers Blocked for malformed staged (and committed) placements"
- [ ] right   - should be: 

## 5. issue_406-r5 — design_question, follow-up (other)

- Finding: The brief's criterion (b) enumerates :type ∈ {:invoke,:ok,:fail}, but the patch adds :info per the iteration-4 carry-forward, leaving the brief and ADR text inconsistent with the shipped serializer.
- Where: brief.md (Success criterion b)
- Why this kind: The brief's interface statement conflicts with the carry-forward directive, and only the plan owner can settle the canonical op-type set.
- Core or follow-up: The :info mapping is the demanded tightening and standard Elle semantics, so the serializer behaviour is correct. — follow-up: "Update brief/ADR-0041 to include :info in the Elle :type set"
- [ ] right   - should be: 

## 6. issue_257-r9 — design_question, THREATENS CORE (reviewer)

- Finding: Under `network_mode: host` the `-s 127.0.0.2` OUTPUT rules likely miss tikv-1's outbound traffic, which typically sources from 127.0.0.1, so isolation may again be effectively one-way.
- Where: crates/metadata-tikv/tests/tier1_metadata_consistency.rs SymmetricPartition::rules
- Why this kind: This is the third recurrence of the non-symmetric-partition class, and fixing it means choosing a topology (netns per node, forced outbound bind, or accepting a guarded red) that the brief leaves undecided under host networking.
- Core or follow-up: The whole off-Check correctness proof rides on a partition that actually materializes, and a one-way cut yields only an honest red, never the required green.
- [ ] right   - should be: 

## 7. issue_508-r2 — design_question, follow-up (adversary)

- Finding: A multipart key mixed with a still-denylisted subresource (e.g. `GET /b?uploads&acl`, `POST /b/k?uploadId=U&partNumber=1`) routes to the multipart verb and ignores the extra key, where the base refused it with 501.
- Where: crates/gateway-s3/src/lib.rs:1581
- Why this kind: The brief does not say whether mixed multipart+unsupported-subresource queries should be refused or routed, so the builder decided it silently.
- Core or follow-up: There is no destructive fall-through, so the behaviour is harmless to the core flow. — follow-up: "Decide and document handling of multipart queries mixed with denylisted subresources"
- [ ] right   - should be: 

## 8. issue_668-r1 — design_question, follow-up (security-review)

- Finding: Every Abort, including an idempotent retry answered `AlreadyAborting`, spawns another detached drain of up to 4 store-wide passes, with no single-flight or aggregate cap.
- Where: crates/server/src/multipart.rs:148-160
- Why this kind: The brief does not say whether the inline drain is coalesced, limited, or skipped on `AlreadyAborting`; that is a concurrency and DoS trade-off it leaves open.
- Core or follow-up: Each drain is bounded, and the answers and records the criterion checks stay correct; this is an amplification and hardening concern. — follow-up: "Coalesce or bound gateway inline drains spawned by repeated Abort"
- [ ] right   - should be: 

## 9. issue_1083-r1 — implementation_defect, follow-up (code-review)

- Finding: The committed and pending walks fetch a 256-record page, stop at the first segmented root, then refetch the rest, so runs of segmented roots inflate metadata traffic up to 256-fold per window.
- Where: crates/custodian/src/orphan_identity.rs:1245
- Why this kind: The brief asks for bounded, paged reads; discarding and refetching pages is an inefficiency in the implementation, not in the design.
- Core or follow-up: This is a performance cost within the read-call bound, with no effect on correctness. — follow-up: "Stop refetching inode/retire pages after a segmented-root walk in the cleanup"
- [ ] right   - should be: 

## 10. issue_926-r3 — implementation_defect, follow-up (adversary)

- Finding: An empty body piece re-arms the body-idle deadline, so a client sending zero-byte pieces just inside the bound keeps its slot and leases indefinitely.
- Where: crates/core/src/multipart/stage.rs:1392-1401
- Why this kind: The iteration-2 carry-forward and the module and field docs already say a stalled client cannot hold its slot forever, and the code departs from that rule on empty pieces.
- Core or follow-up: The body-idle bound is hardening added at carry-forward and has no production caller yet; staging, fencing and renewal still behave correctly. — follow-up: "Measure the body-idle bound from the last non-empty piece and test empty-piece trickle"
- [ ] right   - should be: 

## 11. issue_257-r9 — implementation_defect, THREATENS CORE (reviewer)

- Finding: The live Tier-1/Tier-2 legs and the four-leg mutation acceptance run (real cut green, no-op control red, scratch `get_for_update` re-check mutation red, revert green) were not executed, and no logs were captured under `results/issue_257/evidence/`.
- Where: build-notes.md 'Honest limitations' item 2; brief Success criterion (d)
- Why this kind: The brief states that Do must run these legs and attach the logs before Check, and that without leg (3)'s captured log the slice does not pass; the patch skipped that required deliverable.
- Core or follow-up: Under Option B the only behavioural red→green against production commit code is this run, so without it the binding correctness evidence for the swap does not exist.
- [ ] right   - should be: 

## 12. issue_681-r2 — implementation_defect, THREATENS CORE (gate)

- Finding: The gating T4 batched multi-pass review failed with 4 blocking findings whose logs are not in the bundle, so neither reviewer could triage or contest them.
- Where: results/issue_681/review-b
- Why this kind: Last round's blockers from this gate were real code defects the rebuild fixed against the unchanged brief, so the remaining blockers most likely need code fixes too, though their content is unseen.
- Core or follow-up: A gating review on a data-durability surface reports blockers nobody has triaged, so it cannot be ruled out that they put repair or drain correctness at risk.
- [ ] right   - should be: 

## 13. issue_285-r1 — implementation_defect, THREATENS CORE (gate)

- Finding: The gating `cargo xtask ci` step failed: `cargo test --workspace --exclude wyrd-dst` exited 101, and no one has identified the failing test or tied it to this patch or to a pre-existing cause.
- Where: —
- Why this kind: A red gating test suite on the patched tree must be fixed or shown to be pre-existing; the brief's design is not in question, and the builder only ran `wyrd-core` lib tests and crate-scoped clippy, never the full workspace.
- Core or follow-up: Until the failing workspace test is identified, a regression in the read path cannot be ruled out, and the patch has not passed its required gate.
- [ ] right   - should be: 

## 14. issue_669-r3 — out_of_scope, follow-up (reviewer)

- Finding: The child scope leaves out existing tests that assert 501/NotImplemented and zero multipart dispatches, which contradict the new behaviour.
- Where: crates/server/tests/s3_multipart_routing.rs:703-710
- Why this kind: This is a scope gap (design_error) in the child brief that owns these operations, not something this split bundle builds or decides.
- Core or follow-up: The decomposition stands without it, but the owning child must widen its scope before its own build. — follow-up: "Add reconciliation of s3_multipart_routing and multipart_gateway_seam assertions to child brief scope"
- [ ] right   - should be: 

## 15. issue_697-r11 — out_of_scope, follow-up (gate)

- Finding: C5 reports 2 missed mutants (deleting the `size`/`state` fields in repair_chunk's InodeRecord expression), both equivalent because `..object.prior.clone()` re-supplies them.
- Where: crates/custodian/src/reconstruction.rs:868
- Why this kind: Already settled by the iteration-10 sign-off (item 6) and confirmed equivalent by the reviewer; the lines are byte-identical base lines.
- Core or follow-up: Equivalent mutants produce a byte-identical record, so no behaviour is unproven. — follow-up: "Drop redundant size/state fields in reconstruction repair_chunk record construction"
- [ ] right   - should be: 

## 16. issue_1083-r1 — out_of_scope, follow-up (reviewer)

- Finding: §6 re-lists three earlier plan-review findings (J5 pending-only exception, J3 incompatible outcomes, read ordering) that the brief already fixed in place with J5a, J3a-c and R2, all of which have passing legs.
- Where: brief.md:333-335
- Why this kind: These are earlier findings already resolved by the current brief's design and legs, not open issues of this round.
- Core or follow-up: The brief already settles these items, and the patch tests them. — follow-up: "Drop resolved plan-review items from the #1083 NEEDS-HUMAN list"
- [ ] right   - should be: 

## 17. issue_554-r4 — out_of_scope, follow-up (reviewer)

- Finding: Deployed GC treats logical-zero CLI leases and slow gateway PUTs as expired, which exposes in-flight writes on a shared backend before #490 lands.
- Where: crates/server/src/cli.rs:65
- Why this kind: The iteration-2 sign-off already accepted this as document-and-ship, with the residual race tracked as #557 and the fix in #490.
- Core or follow-up: It is an already-accepted limitation tracked elsewhere and covered by a PR sequencing note. — follow-up: "Confirm the PR description carries the 'do not run wyrd custodian against a shared write-taking backend before #490' sequencing note"
- [ ] right   - should be: 

## 18. issue_779-r2 — out_of_scope, follow-up (other)

- Finding: The `wyrd-gateway-s3` tracing log-capture unit tests flake under contention at the same rate (8/200) on both base and patched trees.
- Where: crates/gateway-s3/src/lib.rs:4313
- Why this kind: The flake predates this patch, is untouched by it, and is not tracked by any issue yet.
- Core or follow-up: The flake is unrelated test infrastructure flakiness, measured as identical on the base tree. — follow-up: "Flaky test: wyrd-gateway-s3 log-capture tests race under contention"
- [ ] right   - should be: 

## 19. issue_409-r1 — risk_acceptance, follow-up (other)

- Finding: The elle-cli release asset URL is unverified because the build had no network access, so a wrong URL would only surface at the first live run (it fails loudly via the sha256 pin).
- Where: .github/workflows/elle-register-verdict.yml
- Why this kind: This is a known, safe-failing gap in the deferred live leg that the human must accept or verify.
- Core or follow-up: The download step belongs to the deferred live execution, not to the Check-pinned criterion, and the sha256 check makes it fail loudly rather than silently. — follow-up: "Verify elle-cli 0.1.9 release asset URL resolves to the pinned sha256"
- [ ] right   - should be: 

## 20. issue_685-r1 — risk_acceptance, follow-up (other)

- Finding: deny.toml's AUDIT POLICY header never states the corpus boundary #685 asked about: a GHSA advisory with no RUSTSEC ID is not matched, and Dependabot triage is what covers that gap; the brief leaves this to the human with three options and no default.
- Where: deny.toml:1-57
- Why this kind: The brief records this element only as 'partially' met, so the human must choose between living with the undocumented ID-namespace gap, filing a docs follow-up, or reopening to a gate-change fix path.
- Core or follow-up: The five advisories are already caught under their RUSTSEC IDs in the all-features wall, so this is a wording question, not a coverage hole. — follow-up: "deny.toml header: document the GHSA-vs-RUSTSEC corpus boundary and Dependabot triage as its process guarantee"
- [ ] right   - should be: 

## 21. issue_926-r3 — risk_acceptance, follow-up (gate)

- Finding: C4 per-fix red→green is UNVERIFIABLE because the test cannot compile on the reverted base, as the brief pre-declares.
- Where: brief.md (Verification posture)
- Why this kind: This is a pre-declared net-new limitation the human must accept; 52 demonstrated reds in build-notes stand in for the behavioural red.
- Core or follow-up: The demonstrated reds and the adversary's 33 caught mutants supply the falsification evidence the gate cannot. — follow-up: "Accept net-new UNVERIFIABLE exception for 657.1"
- [ ] right   - should be: 

## 22. issue_697-r3 — risk_acceptance, follow-up (reviewer)

- Finding: Durability is proven only over in-memory MemMeta/MemDServer doubles; `cargo xtask disk-faults` and `kill-reconstruct` against a live topology were not run.
- Where: crates/custodian/tests/segmented_map_reconstruction.rs:36
- Why this kind: The brief deliberately scopes verification to in-memory doubles, so running live validation is a human acceptance call.
- Core or follow-up: The success criterion is defined over in-memory doubles and is met there. — follow-up: "Run disk-faults and kill-reconstruct validation for segmented-map reconstruction"
- [ ] right   - should be: 

## 23. issue_697-r11 — risk_acceptance, follow-up (reviewer)

- Finding: The reviewer asks the human to confirm it is operationally fit for healthy flat repairs to commit while the pass reports `Blocked` for unreadable or refused objects.
- Where: crates/custodian/src/reconstruction.rs:292
- Why this kind: The brief pins this behaviour in leg 3 and answer rule 3, so the open point is only whether the human accepts it operationally.
- Core or follow-up: This is the brief-specified behaviour and it is proven by legs 2 and 3. — follow-up: "Document operator meaning of Blocked-with-progress for reconstruction (with #701)"
- [ ] right   - should be: 

## 24. issue_1014-r3 — risk_acceptance, follow-up (reviewer)

- Finding: Whether rollout and restore operations can tolerate an indefinitely closed gate (including the blanket expired-lease GC pause while any retirement remains) needs operational acceptance.
- Where: docs/design/architecture/06-runtime-view.md:96
- Why this kind: This is a known conservative trade-off that only the human can accept.
- Core or follow-up: A closed gate defers reclamation and never makes it unsafe. — follow-up: "Document operational expectations for a long-closed migration gate"
- [ ] right   - should be: 

## 25. issue_696-r9 — risk_acceptance, follow-up (gate)

- Finding: The size backstop fired after 3+ rounds and recommends iterate-plan and a split, but the patch is 2 files, 67 production lines and 421 raw test lines, all within the brief's caps.
- Where: —
- Why this kind: The backstop counts rounds, not size, and the measured size is well inside budget, so this is a call on whether to keep iterating rather than a genuinely oversized slice.
- Core or follow-up: Recent rounds' carry-forwards were reviewer-context and narrow test-gap items, not findings against the containment core. — follow-up: "Review size-backstop heuristic: round count fired on an in-budget slice whose recent rounds were held open by reviewer-context items"
- [ ] right   - should be: 

## 26. issue_409-r1 — risk_acceptance, follow-up (reviewer)

- Finding: The reviewer's local rerun of the full `cargo xtask ci` stopped at `cargo deny` on a read-only advisory-DB lock, while the official C4 gate reports xtask ci all checks passed.
- Where: crates/dst/tests/commit_ambiguity.rs:1073
- Why this kind: The patch is not wrong here; the open point is whether the human accepts the Check gate's pass in place of a clean reviewer-side rerun limited by its environment.
- Core or follow-up: The C4 Wyrd gate passed and named red→green (0/5→5/5) plus `cargo xtask dst` passed, so the criterion's evidence is intact. — follow-up: "Re-run full cargo xtask ci for #409 on a host with a writable advisory DB"
- [ ] right   - should be: 

## 27. issue_854-r4 — risk_acceptance, follow-up (reviewer)

- Finding: The prior-art comparison against #741's unpublished attempts is still unresolved because those diffs are not in the reviewer's evidence.
- Where: brief.md:109; pdca-reviewer-854-evidence/prior-art.log:5
- Why this kind: The builder cannot supply another issue's bundle and the reviewer cannot reconstruct it, so only the human can judge or accept the gap.
- Core or follow-up: It concerns contribution provenance, not the behaviour of the patch. — follow-up: "Compare #854's patch with #741's unpublished iteration diffs"
- [ ] right   - should be: 

## 28. issue_636-r4 — slice_too_big, follow-up (gate)

- Finding: Production code is 414 KB over 9 files against a 150 KB budget, and the rubric review keeps finding a large number of blocking issues each round (51 → 38 → 21 → 31).
- Where: —
- Why this kind: The diff is nearly three times the size budget, and the recurring blocking count shows it cannot be reviewed and landed as one piece.
- Core or follow-up: Size hurts reviewability and convergence, but the success-criterion legs themselves pass. — follow-up: "Split multipart commit protocol (#636) into reviewable sub-slices (records/admission, staging, publish, drain/retire)"
- [ ] right   - should be: 

## 29. issue_1014-r3 — slice_too_big, follow-up (gate)

- Finding: Production code is 169 KB over 10 files against a 150 KB budget (the whole patch is 303 KB over 28 files), and every round keeps producing new implementation-shaped P1s.
- Where: —
- Why this kind: The size backstop is exceeded, and the cleanup walk, the routing and the restore binding are too wide to review and land as one piece.
- Core or follow-up: Size alone does not break behaviour, but it explains why new defects keep appearing each round. — follow-up: "Split #1014 into cleanup-walk/marker and routing-switch slices"
- [ ] right   - should be: 

## 30. issue_668-r1 — slice_too_big, follow-up (gate)

- Finding: The patch is 233 KB against a 75–90 KB budget and touches 15 production files, the backstop threshold; the size backstop recommends a split.
- Where: patch.diff
- Why this kind: The size gate and the mutation timeout flag the slice as too wide to review and land as one piece.
- Core or follow-up: Size hampers review but does not make the verbs behave wrongly; production code is 122 KB, inside its 150 KB budget. — follow-up: "Consider splitting the gateway inline drain and the alarm out of the multipart session verbs slice"
- [ ] right   - should be: 

## 31. issue_813-r3 — test_gap, follow-up (adversary)

- Finding: No test asserts that an empty repair queue performs no `mpu:`/`sidx:`/`part:` read; forcing a staged read there leaves all 206 custodian tests green.
- Where: crates/custodian/src/reconstruction.rs:214
- Why this kind: Scope (2) states this behaviour, the code satisfies it, and only the test is missing.
- Core or follow-up: The behaviour is correct today, and the gap only risks a future regression on an idle pass. — follow-up: "Extend the empty-queue reconstruction test to assert no staged-class reads"
- [ ] right   - should be: 

## 32. issue_813-r3 — test_gap, follow-up (gate)

- Finding: Scrub's session-listing page cursor in its part reader is reached by no test, because no fixture lists more than one page of sessions.
- Where: crates/custodian/src/gc.rs:1613
- Why this kind: The code is likely correct (it mirrors covered paging in `staged_fragments`), but its paging branch has no test.
- Core or follow-up: Paging is a scale edge case, and diff coverage passes at 94.3%. — follow-up: "Add multi-page session listing leg for scrub's staged part reader"
- [ ] right   - should be: 

## 33. issue_1083-r1 — test_gap, follow-up (gate)

- Finding: C5 mutation testing failed: 40 of 333 mutants survived; some are redundant with the exact re-encode checks, and the rest are covered by the test-gap findings above.
- Where: gate-logs/C5-mutants.log:53
- Why this kind: Surviving mutants mean weak tests, not proven defects in behaviour.
- Core or follow-up: The survivors point to missing regressions, and the reviewer notes they are not 40 defects. — follow-up: "Triage the remaining surviving mutants in orphan_identity.rs"
- [ ] right   - should be: 

## 34. issue_257-r9 — test_gap, follow-up (adversary)

- Finding: The run-verify C4 red is a compile-flip (the oracle functions and their tests are both added by the patch), and the only behavioural at-Check red is a manual quorum perturbation of pure arithmetic.
- Where: build-notes.md 'Honest limitations' item 3; crates/testkit/src/lib.rs:931-1033
- Why this kind: The recorded gate red is not the behavioural flip the iter-7 carry-forward required, though a behavioural pure-oracle flip was shown by hand.
- Core or follow-up: The pure-oracle red→green is demonstrated behaviourally, and the production-facing flip belongs to criterion (d), which is tracked separately. — follow-up: "Make run-verify record a behavioural pure-oracle perturbation rather than a compile-flip"
- [ ] right   - should be: 
