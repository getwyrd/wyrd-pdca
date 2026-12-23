# Result — issue 557 / gc-expired-lease-reclaim-races-publish

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a GC pass that reclaims expired-lease garbage (`ExpiredPendingPolicy::Reclaim`) can
  delete the bytes of an object whose lease-conditional commit succeeds during that pass. The
  object is then published over missing fragments. In `gc::reconcile`
  (`crates/custodian/src/gc.rs:493`) the pass:
  1. reads the committed reference set (`referenced_fragments`, called at `:527`, scan `:1388`);
  2. then reads which leases have expired (`expired_pending_chunks`, `:553-556`, `:2001-2021`);
  3. deletes the bytes of an unreferenced chunk with an expired lease (`:883`);
  4. only at the end deletes that chunk's `pending:` entry (`:613-617`).
  The writer's commit pins the exact bytes of each `pending:` entry (`live_lease_guards`,
  `crates/core/src/metadata/pending.rs:264-285`; `create_leased`, `metadata/ops.rs:48-77`). GC does
  not change those bytes until step 4, so nothing GC does in steps 1–3 can make the commit fail. A
  lease renewal (`renew_pending`, `pending.rs:221-248`) pins the same bytes and has the same hole.
  The deployed role defaults to `Defer` and does not run this input; `--gc-expired-pending` arms it.
- Success criterion: `crates/custodian/tests/gc_expired_lease_race.rs` passes, RED on the base
  and GREEN with the change. It drives `reconcile_step` with `ExpiredPendingPolicy::Reclaim` over
  test-local stores that let a writer act at a chosen point inside the pass. The writer's clock reads
  one millisecond before its lease's expiry; the pass runs at the expiry. The rule each leg asserts:
  **if the writer's batch answered `Committed`, every fragment of that chunk is still on disk after
  the pass; if the bytes are gone, the writer was answered `Conflict`.** Legs:
  (a) `create_leased` lands right after the pass's `inode:` scan;
  (b) `create_leased` lands right after the pass's `pending:` scan;
  (c) `create_leased` is tried once the pass has deleted the chunk's first fragment;
  (d) `renew_pending` lands right after the pass's `pending:` scan;
  (e) `renew_pending` is tried once the pass has deleted the chunk's first fragment.
  Three more legs guard what the fix must not break (green before and after):
  (f) **no evidence lost:** with several fragments of one chunk, a store fault on the second delete
  ends the pass; every fragment still on disk is still named by the ledger, and a later pass with no
  fault reclaims all of them and then removes the entry;
  (g) **one loser costs only itself:** when one chunk's writer wins, the other expired chunks of the
  same pass are still reclaimed;
  (h) **`Defer` is unchanged:** the pass writes nothing to any `pending:` entry.
  A seeded property in `crates/dst/tests/custodian.rs` races a commit and a renewal against a pass at
  the expiry boundary, asserts the same rule, and shows its seeds reach both outcomes (writer wins,
  GC wins). `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: remove the race between GC's expired-lease reclaim and every batch that pins a lease, in
  `crates/custodian/src/gc.rs`. Also in scope, because the change makes them false:
  the arm's comment (`gc.rs:874-877`) and module doc; `InFlightLeases`' reason
  (`crates/core/src/write.rs:669-670`, comment only); the stale citation at
  `crates/core/src/metadata/pending.rs:261` (comment only); and
  `docs/design/architecture/06-runtime-view.md:22`, which says "GC retires the pending entry only
  after the fragments, the renewal's preconditions still hold" (`AGENTS.md`, "Docs currency").
  Ledger writes stay in bounded commits (`CLEANUP_BATCH`, `CONDITIONAL_BATCH`), and a commit whose
  result is unknown licenses no delete. The order the module doc sets for the staged class, the
  reference set, the `retire:bytes:` read and the window must still hold; argue it in
  `build-notes.md` for any read that moves. /
  out of scope: changing the default from `Defer`, or the `--gc-expired-pending` flag; the
  streaming PUT's missing clock re-check (#1276; leave its "yet" wording); a fragment write that
  lands after its chunk was reclaimed (known gap, stated in `06-runtime-view.md:22`);
  `write::sweep_expired_leases`, which deletes no bytes; the `orphan:` path; any change to what the
  writers commit or pin.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): fail — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (13 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_557/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.68s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review issue #557: prevent expired-lease GC from deleting fragments that a lease-pinned publication or renewal can still commit against.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The durability invariant, crash cases and opt-in policy have falsifiable acceptance criteria; the conflicting existing-test restriction is addressed under T5 (`brief.md:19`, `brief.md:46`, `brief.md:70`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production change reproduces acknowledged publication over deleted fragments: 10 assertion failures and 3 passes, including all five required race legs (`review-red.log:170`, `review-red.log:243`; `target/crates/custodian/tests/gc_expired_lease_race.rs:668`). |
| C3 Change | PASS | The change stays within the requested GC safety boundary and required documentation; writer behavior and the deployed policy remain within the brief's limits (`target/crates/custodian/src/gc.rs:542`, `target/crates/core/src/write.rs:668`, `target/docs/design/architecture/06-runtime-view.md:22`). |
| C4 Verification (red→green) | FAIL | The independent regression suite becomes 13/13 green, but full verification remains red: the existing network reach assertion passes on the base and fails with the fix, matching both frozen CI attempts (`review-green.log:24`, `review-network-base.log:261`, `review-network-fixed.log:18`; `target/crates/dst/tests/network.rs:2122`). |
| C5 Causal adequacy | PASS | Both publication orderings preserve durability: earlier winners are visible to GC, later lease pins fail, and interrupted deletion retains reclamation evidence; no capability probe masks the cause (`target/crates/custodian/src/gc.rs:537`, `target/crates/custodian/src/gc.rs:640`, `target/crates/custodian/src/gc.rs:2052`). |
| T1 Structure | PASS | The existing metadata trait and bounded conditional-commit conventions support the change without a new backend dependency or clock source (`target/crates/custodian/src/gc.rs:198`, `target/crates/custodian/src/gc.rs:2094`, `review-statics.log:6`). |
| T2 Shape | PASS | Existing lease readers remain compatible, and exact stored-byte preconditions preserve writer/GC arbitration; the persisted meaning is documented and the new test root forbids unsafe code (`target/crates/custodian/src/gc.rs:2052`, `target/crates/core/src/metadata/pending.rs:44`, `target/crates/custodian/tests/gc_expired_lease_race.rs:33`). |
| T3 Runtime | PASS | Faults, unknown outcomes and losing revocations preserve bytes or evidence while unrelated chunks progress; all 718 custodian tests pass and both new DST properties pass across 50 seeds (`target/crates/custodian/tests/gc_expired_lease_race.rs:781`, `target/crates/custodian/tests/gc_expired_lease_race.rs:815`, `target/crates/custodian/tests/gc_expired_lease_race.rs:838`, `review-dst-50-seeds.log:12`). |
| T4 Contribution | PASS | Independent affected-path history and closed-work searches support the brief's prior-art disposition: merged #565/#559/#1273 are antecedents and unmerged #647 concerns segmented maps; the contribution-artifact audit is N/A until publish (`review-prior-art.log:42`, `review-prior-art.log:78`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Authorize a narrow revision of the obsolete network reach oracle, or revise the acceptance contract — it demands a renewal commit after reclamation, which this fix must prevent, while the brief forbids editing existing tests (`target/crates/dst/tests/network.rs:2122`, `brief.md:70`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the opt-in reclamation policy's safety/availability trade-off — revocation prevents publication over missing bytes but can refuse an active writer whose clock lags GC; confirm that this meets the intended operational use (`target/crates/custodian/src/gc.rs:439`, `target/docs/design/architecture/06-runtime-view.md:22`). |

The fix satisfies the targeted durability tests; the outstanding failure is a test-contract conflict requiring the T5 decision, not evidence that publication still loses bytes. C4 records the actual non-green suite and does not attribute it to a host fault or stale target.

The incompatible assertion is specifically about **committed** renewals. The network fixture returns immediately on `Conflict` (`target/crates/dst/tests/network.rs:1426`), records only successful renewals (`:1444`), then requires a reclamation timestamp before such a renewal (`:1854`, `:2122`). Independent execution confirms the base passes and the patched tree fails this assertion. The new DST reach test instead proves both winners and a writer response between fragment deletions (`target/crates/dst/tests/custodian.rs:8745`). Preserve the existing late-renewal fail-closed checks when deciding how to revise its obsolete reach requirement; weakening revocation to satisfy that requirement would restore the defect.

Independent checks used the actual pinned Rust toolchain in the disposable target, with no tool aliases or service substitutes. The newly added regression file remained present during `git stash`; `git stash pop` restored the fix. All six patched file hashes and a reverse-apply check match the supplied bundle (`review-target-final.log:12`). Formatting, Clippy with warnings denied, spelling, documentation lint, and the repository's shared-state scanner passed. The complete custodian suite passed 718 tests with one existing ignored test (`review-custodian-suite.log`). The seeded run explicitly used `MADSIM_TEST_NUM=50` and `RUSTFLAGS='--cfg madsim'` (`review-dst-50-seeds.log:3`).

Frozen gate dispositions:

- **C4-ci — FAIL:** both captured attempts fail only the network reach assertion; the independent base/patched comparison reproduces it (`gate-logs/C4-ci.log:6076`, `gate-logs/C4-ci.log:11156`). The full workspace gate was not rerun here; its unaffected checks are supported by the captured output.
- **C4-verify — PASS:** captured 13/13 green and 10/13 assertion-red, independently reproduced (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:108`).
- **C4-diff-cov — not verified:** the same existing network test stops the instrumented run; no usable coverage report exists. This does not negate the passing new regression suite (`gate-logs/C4-diff-cov.log:1215`, `gate-logs/C4-diff-cov.log:1227`).
- **C5-mutants — N/A this round:** scheduled for the settled round, currently pending; no mutation result is claimed (`check-gates.json`, row `C5-mutants`).
- **T4-batch-review — PASS from frozen evidence:** three completed passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS from frozen compile evidence:** both requested feature builds finish; this is compilation evidence, not a live-service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).

The brief names no external dependency, and the required in-process and simulated races were exercised. Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted as the standing rubric's non-gating durability follow-up (`target/AGENTS.md:78`, `target/AGENTS.md:81`). Existing tracked deferrals, including #1276 and the late-fragment gap, remain outside this review's requested fix.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 557

I tried to refute the fix and could not. No input I tried published an object over missing bytes. The gating red is real, but it comes from a conflict between the brief and an existing test, not from a defect in the patch. Another rebuild under the same brief will fail the same way.

I re-ran the evidence in scratch clones of the target. The toolchain was available, so nothing below is provisional.

## Needs a decision

- NEEDS-HUMAN [human] — **The brief cannot be satisfied as written: an existing test requires the bug to be reachable.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`) asserts `reclaimed_first >= 1`. That means some seed must have GC delete a fragment before a renewal pinning the same leases lands. The brief's invariant forbids exactly that ("once GC may delete any byte of a chunk, no batch that pins that chunk's lease can commit any more"). A renewal pins every lease the PUT holds in one batch (`crates/core/src/write.rs:726-736`), so any correct fix drives this count to zero.
  - **Measured:** the count is 20 of 64 seeds on the base, 0 of 64 with the patch, and 0 of 2,000 with the patch when I raised the seed count. The other two outcomes the test wants are still reached with the patch (11 committed, 25 refused late).
  - **Why iterating does not help:** the brief demands a green `cargo xtask ci` and also says "no existing test may be edited to pass". Plan checked its rough version only against the `wyrd-custodian` tests, so it did not see this one. All four earlier rounds were sent back for a `wyrd-dst` failure of this gate. This round's failure is this one assertion, in both attempts (`gate-logs/C4-ci.log`).
  - **Decision needed:** allow this one test to change. I suggest asserting `reclaimed_first == 0`, which turns it into a regression check for #557, and correcting the comments at `:1513-1514`, `:2083-2087` and `:2094-2098`, which describe the old order. With that assertion inverted in a scratch clone, both brink tests pass.

## What else the red gate hides

- **Three DST test binaries never ran in the gate.** `cargo test -p wyrd-dst` (`xtask/src/main.rs:1811-1814`) stops at the first failing binary, so `no_fdb_linkage`, `segmented_publication` and `tikv_await_commit_interleaving` have no gate evidence this round. I ran those three on the patch at the gate's 50 seeds, and all pass. A run of the whole tier with `--no-fail-fast`, at one seed per test, fails only on the assertion above. The unverifiable diff-coverage row has the same cause.

## Observations that need no decision

- **A writer can now lose its commit in a pass that reclaims nothing.** Leases are revoked at `crates/custodian/src/gc.rs:542`, before the pass learns that a retirement is owed (`:600`) or that the reference set is incomplete (`:569`).
  - **Concrete case:** one expired lease, one `retire:bytes:` record present, and a writer whose clock is behind. The pass keeps every fragment in both versions, but the later `create_leased` is answered `Committed` on the base and `Conflict` with the patch.
  - **Why I do not count it against the fix:** it fails closed, the invariant needs the revocation before those reads, and `--gc-expired-pending` already requires that no writers are running. The cost is only partly stated at `gc.rs:443-446`, which describes the write being lost along with its fragments.
- **Two production comments still describe the old data loss.** `crates/server/src/custodian.rs:647-649` says reclaiming "lets the writer commit over missing bytes", and `crates/server/src/cli/custodian_role.rs:177-179` says "silent data loss". With the patch the writer is refused instead. The patch corrected the same claim at `crates/custodian/src/gc.rs:443-446` but not these. The comment at `crates/core/tests/buffered_lease_renewal.rs:498-501` is stale in the same way. The brief did not list these files, so they can be fixed together with the test change above.
- **One claim has no test.** `crates/custodian/src/gc.rs:2073-2074` says an already revoked entry "is written no second time". Removing that branch (`:2111-2112`) leaves all 13 new tests passing. The only effect is an extra write per pass, so correctness is not at stake.

## Attempted to refute; could not

- **Red to green:** the new test file passes 13 of 13 with the patch. In the gate's red leg 10 fail on the base; the 3 that pass are (f), (g) and (h), which the brief says hold before and after. The gate's "13 test(s) ran red" counts tests run, not tests that failed.
- **Production path:** the tests drive the real `reconcile_step`, `create_leased`, both leased overwrites and `renew_pending`, not copies of them.
- **The DST property detects the bug:** both new properties (`crates/dst/tests/custodian.rs:8729`, `:8745`) fail when run against the base `gc.rs`. C4-verify does not check this.
- **Tests that would miss a broken fix:** I broke the fix in eight other ways and the new tests caught each one. These were a revoked expiry of 1, treating a lost swap as revoked, giving up on a whole batch after one loss, unbounded batches, double-sized batches, ignoring an unknown commit result, shifting the expiry boundary, and revoking after the reference set is read.
- **Write skew on the networked stores:** a commit that only reads the `pending:` key still conflicts with the revocation. TiKV takes a locking read (`crates/metadata-tikv/src/lib.rs:1391`) and FoundationDB a non-snapshot read (`crates/metadata-fdb/src/lib.rs:1489`). This is from reading the code; I did not run either backend.
- **Re-leasing a revoked chunk:** `put_pending` writes blindly and could revive a revoked entry if a chunk id were reused. The gateway and CLI PUT paths mint fresh ids under a random epoch (`crates/server/src/lib.rs:575-624`), so I found no way to reach it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No additional diff-scoped findings in either advisory lens: introduced correctness bugs, or reuse/simplification/efficiency improvements. Reviewed the revocation and read ordering (`crates/custodian/src/gc.rs:543`), exact-value conditional batches and conflict/error handling (`crates/custodian/src/gc.rs:2052`, `crates/custodian/src/gc.rs:2117`), and the new regression and seeded race tests.

Frozen validation context: `gate-logs/C4-verify.log` confirms all 13 regression tests pass with the fix and 10 fail without it; the new DST properties also pass in `gate-logs/C4-ci.log`. Both CI attempts still fail at `crates/dst/tests/network.rs:2122`: the existing reachability assertion requires a late renewal to commit after fragment deletion, which revocation now prevents. The same failure prevents diff-coverage measurement. This is the already-reported gate/scope issue, not an additional advisory finding; the gate remains failed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment integrity/durability, metadata/namespace, commit authority and pending leases; boundaries: custodian delete authority ↔ metadata authority ↔ D-server storage (§14.1–§14.2).

No security findings. The diff strengthens the premature-GC defence; no weakened mitigation or threat-model mismatch identified.

- Lease revocation pins the exact stored bytes and precedes protection-set reads (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:2058`). Invalid entries are skipped, commit errors abort before deletion, and unfinished reclamation retains its ledger evidence (`crates/custodian/src/gc.rs:2097`, `crates/custodian/src/gc.rs:2121`, `crates/custodian/src/gc.rs:646`). Reader grace, retirement holds and the default `Defer` policy remain intact. Rubric: §14.5 Premature GC and Torn write / half-commit.
- Abuse-case coverage exercises publication and renewal with fresh/stale reads and a zero-valued writer clock, interrupted deletion, unknown commit outcomes and canonical-key validation (`crates/custodian/tests/gc_expired_lease_race.rs:195`, `crates/custodian/tests/gc_expired_lease_race.rs:759`, `crates/custodian/tests/gc_expired_lease_race.rs:815`, `crates/custodian/tests/gc_expired_lease_race.rs:885`). Seeded DST asserts byte preservation and reaches both winners (`crates/dst/tests/custodian.rs:8700`, `crates/dst/tests/custodian.rs:8745`). Rubric: §14.6–§14.7 Premature GC / lease expiry.

Frozen evidence: `C4-verify` reports all 13 added tests passing with the fix; `C4-ci` records both new DST tests passing. Overall CI remains failed at the network reach assertion (`crates/dst/tests/network.rs:2122`), and diff coverage is unavailable. This advisory does not override those gate results. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P0 | The brief contradicts itself: an existing DST test asserts that GC deletes a fragment before a late renewal commits, the very interleaving this fix must forbid, while the brief demands green \`cargo xtask ci\` and forbids editing existing tests, so C4-ci stays red for any correct fix. | crates/dst/tests/network.rs:2122 | C4-ci gate \(gating, fail\); T5 Judgment \(reviewer\); advisory adversary; advisory code-review; deferred findings from rounds 1–4 |
| HUMAN | P1 | On TiKV, a PUT whose object is already published and whole can be answered with an error, because GC's revocation write can collide with the writer's lease release. | crates/custodian/src/gc.rs:538 | deferred finding \(earlier round\); build-notes 'Behaviour to weigh' |
| IMPL | P2 | Diff coverage could not be measured because the instrumented run stops on the same failing network reach assertion. | crates/dst/tests/network.rs:2122 | C4-diff-cov gate \(unverifiable\) |
| HUMAN | P2 | Revoking leases before the pass knows whether anything will be reclaimed means a writer whose clock lags GC can be refused even in a pass that deletes nothing. | crates/custodian/src/gc.rs:542 | Validation — fitness-to-purpose \(reviewer, concrete objection\); advisory adversary |
| IMPL | P3 | Production comments and one existing test's doc comment still say that Reclaim lets a writer commit over missing bytes, which is no longer true. | crates/server/src/custodian.rs:647 | advisory adversary; build-notes |
| IMPL | P3 | No test pins the claim that an already-revoked \`pending:\` entry is not written a second time; removing that branch leaves all new tests green. | crates/custodian/src/gc.rs:2073 | advisory adversary |
| IMPL | P3 | \`write::sweep\_expired\_leases\` will delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a chunk that GC has only partly reclaimed. | — | build-notes \(review findings not acted on\) |

Proposed follow-up issues (IMPL P3):

* Update stale 'commit over missing bytes' comments after #557 lease revocation
* Test that GC does not rewrite an already-revoked pending entry
* Check sweep\_expired\_leases against revoked leases of half-reclaimed chunks

Notes: The new regression file passes 13/13 \(10 red on the base\), and every reviewer found the fix itself sound. The only red is the existing \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\` assertion, which requires the #557 defect. patch.diff is byte-identical to round 4's, so another automatic rebuild cannot clear the gate. The human must decide on the network.rs edit. The builder proposes one in the build-notes appendix and measured \`xtask ci\` green with it; the base plus the edit is red. The adversary suggests asserting \`reclaimed\_first == 0\` instead. Three later DST binaries \(no\_fdb\_linkage, segmented\_publication, tikv\_await\_commit\_interleaving\) have no gate evidence because the tier stops at the first failure; the adversary ran them by hand and they pass. Expect a full CI run after the decision.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Authorize a narrow revision of the obsolete network reach oracle, or revise the acceptance contract — it demands a renewal commit after reclamation, which this fix must prevent, while the brief forbids editing existing tests (`target/crates/dst/tests/network.rs:2122`, `brief.md:70`).
- [ ] Validation — fitness-to-purpose — Accept the opt-in reclamation policy's safety/availability trade-off — revocation prevents publication over missing bytes but can refuse an active writer whose clock lags GC; confirm that this meets the intended operational use (`target/crates/custodian/src/gc.rs:439`, `target/docs/design/architecture/06-runtime-view.md:22`).
- [ ] **The brief cannot be satisfied as written: an existing test requires the bug to be reachable.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`) asserts `reclaimed_first >= 1`. That means some seed must have GC delete a fragment before a renewal pinning the same leases lands. The brief's invariant forbids exactly that ("once GC may delete any byte of a chunk, no batch that pins that chunk's lease can commit any more"). A renewal pins every lease the PUT holds in one batch (`crates/core/src/write.rs:726-736`), so any correct fix drives this count to zero.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101
- [ ] T5 Judgment — Authorize a narrow exception to the prohibition on editing existing tests — the old DST reachability requirement demands the very renewal-after-deletion outcome this fix forbids, preventing the required green CI; decide how to preserve older-custodian compatibility coverage (`brief.md:70`, `crates/dst/tests/network.rs:2091`, `crates/dst/tests/network.rs:2122`, `docs/design/architecture/06-runtime-view.md:22`).
- [ ] **The gating CI failure is caused by the fix, and no change to `gc.rs` that keeps the brief's invariant can clear it.** `the_brink_leg_reaches_every_outcome_of_the_race` fails at `crates/dst/tests/network.rs:2122` ("no seed's GC deleted a fragment before a late renewal landed").
- [ ] **New failure on TiKV: a PUT whose object is published and whole can now be answered with an error.** GC now writes to the `pending:` entry of every expired lease before it reads the reference set (`crates/custodian/src/gc.rs:538`, `:2090`). That includes the lease of an object that has just committed and is about to release it. The base never wrote those keys, because a referenced chunk is never reclaimed.
- [ ] `crates/custodian/src/gc.rs:539`, `crates/dst/tests/network.rs:2122`: Revoking leases before deleting fragments makes the existing `the_brink_leg_reaches_every_outcome_of_the_race` expectation incompatible with this fix. It requires a renewal to commit after GC has deleted a fragment, but the deleted chunk's revoked lease now makes that renewal conflict; consequently `reclaimed_before_late_renewal` cannot reach the required outcome. Both frozen C4-ci attempts and C4-diff-cov fail at this exact assertion (`gate-logs/C4-ci.log`, `gate-logs/C4-diff-cov.log`). This needs a scope decision because the brief explicitly prohibits editing existing tests to pass. Authorize replacing the obsolete reach expectation with coverage of renewal rejection after GC wins, while retaining coverage of late renewals and the writer's post-renewal deadline check. More seeds cannot restore an outcome the fix deliberately excludes.
- [ ] T5 Judgment — Authorize a narrow exception to the ban on existing-test edits: requiring a renewal to commit after reclamation contradicts the restored invariant, so preserving that assertion prevents green CI (`brief.md:70`, `crates/dst/tests/network.rs:2122`).
- [ ] `crates/dst/tests/network.rs:2122-2125`: **an existing test requires the defect this patch removes, so three of the brief's terms cannot all hold.** `the_brink_leg_reaches_every_outcome_of_the_race` asserts that in some seed GC deleted one of the object's fragments and a late renewal pinning its leases then still *applied*. Leg (e) of the brief forbids exactly that.
- [ ] `crates/custodian/src/gc.rs:539` makes the existing reachability requirement at `crates/dst/tests/network.rs:2122` impossible: that assertion requires a successful late renewal after GC deletes a fragment, whereas the new revocation prevents that renewal from committing. Both frozen C4-ci attempts fail there, and C4-diff-cov stops on the same assertion. The brief explicitly prohibits editing existing tests, so a scope decision is needed to update this expectation while preserving the checks that late renewals fail the write closed.
- [ ] T5 Judgment — Authorize a Plan exception to revise the existing DST reachability expectation while preserving its safety checks — requiring a successful renewal after deletion conflicts with this fix, and the brief forbids editing existing tests without human review (`target/crates/dst/tests/network.rs:2122`, `brief.md:70`).
- [ ] **The red `C4-ci` gate needs a decision, not another rebuild.** `crates/dst/tests/network.rs:2122` (`the_brink_leg_reaches_every_outcome_of_the_race`) requires that in at least one seed GC deletes a fragment of the object *before* a late renewal of that object's leases applies. That is the interleaving this fix exists to forbid, and the brief's leg (e) requires that such a renewal be refused.
- [ ] `crates/custodian/src/gc.rs:543`, `crates/custodian/src/gc.rs:2059`, `crates/dst/tests/network.rs:2122`: The new revocation-before-reclaim ordering makes the existing DST reachability assertion obsolete: it requires GC to delete a fragment before a late renewal successfully commits, whereas revocation now makes that renewal conflict. The frozen `gate-logs/C4-ci.log` and `gate-logs/C4-diff-cov.log` both fail at this assertion. The brief explicitly prohibits changing existing tests without human adjudication; approve a narrow exception to update this reachability expectation while preserving the deadline and publication safety assertions. This explains the existing gate failure; it is not an additional production defect.
- [ ] T5 Judgment — Authorize a narrow exception to the ban on editing existing tests so the legacy reachability expectation can be updated while retaining successful-renewal and fail-closed coverage — it currently requires the unsafe ordering this fix must eliminate (`brief.md:70`, `crates/dst/tests/network.rs:2094`, `crates/dst/tests/network.rs:2122`).
- [ ] **The brief's criteria contradict each other, so C4-ci stays red for any correct fix.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`) asserts `reclaimed_first >= 1`: in some seed, GC must have deleted a fragment of the object *before* a late renewal of its leases commits. That is the #557 defect.
- [ ] `crates/custodian/src/gc.rs:543` revokes expired leases before reclamation, making the existing reach assertion at `crates/dst/tests/network.rs:2122` incompatible with the fix: it requires a successful late renewal after GC has already deleted a fragment. The frozen `C4-ci` log shows this assertion failing on both attempts, and `C4-diff-cov` stops there too. The brief forbids changing existing tests, so updating this assertion needs an explicit scope decision. Preserve the late-renewal coverage before revocation, and check that renewals after revocation are refused; do not weaken the reclamation ordering to recover the old schedule.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
