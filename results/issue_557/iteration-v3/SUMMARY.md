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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.74s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #557: the patch fixes expired-lease GC reclaim racing a successful publication or renewal in the exercised cases, but full verification remains red because an existing DST test requires the interleaving the fix removes.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required safety and crash-recovery outcomes are falsifiable, including retained garbage evidence, unrelated-chunk progress and unchanged Defer behavior; the existing-test constraint needs the separate T5 decision (`brief.md:18`, `brief.md:47`, `brief.md:70`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production changes while retaining the new test reproduces 10 failures, including successful publication/renewal over deleted fragments; three preservation controls remain green (`review-red.log:35`, `review-red.log:91`). |
| C3 Change | PASS | The patch stays within the specified GC behavior, regression coverage and current documentation; writer operations and existing test assertions retain their contracts (`patch.diff:1`, `patch.diff:49`, `patch.diff:1333`, `target/docs/design/architecture/06-runtime-view.md:22`). |
| C4 Verification (red→green) | FAIL | The added regression becomes 13/13 green, but the required full-green condition is unmet: the existing network witness passes on the base and fails with the patch at its post-deletion renewal requirement (`review-custodian-green.log:209`, `review-network-base.log:256`, `review-network-patched.log:15`). |
| C5 Causal adequacy | PASS | The exercised publication/deletion window is closed at the lease transaction: earlier winners remain referenced, later pinned batches lose authority, and interrupted deletion retains evidence; this removes the cause without a capability probe (`target/crates/custodian/src/gc.rs:542`, `target/crates/custodian/src/gc.rs:2058`, `target/crates/custodian/tests/gc_expired_lease_race.rs:737`). |
| T1 Structure | PASS | The existing metadata trait and bounded-commit seam suffice; no backend dependency or shared mutable global is introduced, and the independent DST statics scan passes (`target/crates/custodian/src/gc.rs:2094`, `review-statics.log:3`). |
| T2 Shape | PASS | Exact stored bytes remain the CAS identity, zero expiry is rejected by existing lease readers, and the persisted meaning is documented; formatting, spelling and clippy pass (`target/crates/custodian/src/gc.rs:2058`, `target/crates/core/src/metadata/pending.rs:278`, `target/docs/design/architecture/06-runtime-view.md:22`, `review-commands.log:14`). |
| T3 Runtime | PASS | The tested runtime preserves Defer, bounded batches, independent-chunk progress and fail-closed unknown commits; all 718 custodian tests pass and both new DST properties pass with the CI setting of 50 seeds (`target/crates/custodian/tests/gc_expired_lease_race.rs:758`, `target/crates/custodian/tests/gc_expired_lease_race.rs:781`, `review-dst-50-green.log:8`). |
| T4 Contribution | PASS | Path-based history and closed-work checks corroborate the relevant predecessors and the unrelated closed-unmerged #647; the recorded multi-pass review is clean, while contribution-document auditing is N/A until publish (`review-prior-art-history.log:1`, `review-prior-art.json:555`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Authorize a Plan exception to revise the existing DST reachability expectation while preserving its safety checks — requiring a successful renewal after deletion conflicts with this fix, and the brief forbids editing existing tests without human review (`target/crates/dst/tests/network.rs:2122`, `brief.md:70`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the opt-in Reclaim behavior meets the operational need and choose Tier-1/Tier-2 durability follow-up — automated evidence establishes the lease-boundary invariant, while deployment fitness and follow-up remain owner decisions (`brief.md:18`, `target/AGENTS.md:78`, `target/AGENTS.md:81`). |

**The remaining CI failure needs a test-contract decision.** The independent comparison uses the unchanged `the_brink_leg_reaches_every_outcome_of_the_race` test: base passes, patched source fails. Its `late_renewal` evidence records only committed renewals (`target/crates/dst/tests/network.rs:1424`, `target/crates/dst/tests/network.rs:1444`), and the failing witness requires a fragment deletion before such a renewal (`target/crates/dst/tests/network.rs:1854`, `target/crates/dst/tests/network.rs:2122`). Revoking the pinned lease before deletion makes that witness unavailable. The failure is therefore a mismatch between the old reachability requirement and the restored safety invariant. T5 is plain NEEDS-HUMAN because `brief.md:70` explicitly reserves changes to existing tests for human review.

The decision should preserve coverage of timely successful renewal, late renewal before GC wins, and refusal after GC wins, then require a fresh full CI and coverage run. The exact independently failing command is:

```sh
cd "$PDCA_TARGET"
RUSTFLAGS="--cfg madsim" cargo test -p wyrd-dst --test network \
  the_brink_leg_reaches_every_outcome_of_the_race --offline -- --exact
```

**Independent execution supports the fix's causal argument.** After `git stash`, the new regression compiled against the base API and produced 10 failures/3 passes. After `git stash pop`, the entire custodian suite produced 718 passes, zero failures and one expected privileged Tier-1 skip; this includes all 13 new tests, the ledger-window tests and retirement-routing tests (`review-red.log:91`, `review-custodian-green.log:209`, `review-custodian-green.log:955`). The new DST tests also passed with `MADSIM_TEST_NUM=50`, including their assertions that both writer and GC wins are reached (`review-commands.log:12`, `review-dst-50-green.log:5`, `target/crates/dst/tests/custodian.rs:8742`). Independent formatting, affected-file spelling, documentation lint, clippy with warnings denied and the statics scanner all passed; commands and exit statuses are recorded in `review-commands.log:14`.

The safety review checks the ordering as well as the sentinel: revocation precedes staged protection, committed references, retirement obligations and the orphan window, retaining the relative order of those protection reads (`target/crates/custodian/src/gc.rs:542`, `target/crates/custodian/src/gc.rs:554`, `target/crates/custodian/src/gc.rs:569`, `target/crates/custodian/src/gc.rs:600`, `target/crates/custodian/src/gc.rs:605`). Conditional batches retain the existing operation bound, conflicts retry individually, and errors return before deletion (`target/crates/custodian/src/gc.rs:212`, `target/crates/custodian/src/gc.rs:2117`). No new clock source is introduced. Existing tracked deferrals, including #660 and the brief's excluded #1276 work, remain settled/out of scope.

**The frozen gate evidence has the following limits.** The instance-scoped wrappers were not invoked from the target; their captured logs were inspected, and the relevant underlying tests and scanners were independently rerun as described above.

| Gate | Adjudication | Evidence |
|------|--------------|----------|
| C4-verify | PASS | Frozen output shows 10 failures/3 passes on base and 13 passes patched; independently reproduced (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:100`). |
| C4-ci | FAIL | Both attempts fail the same network reachability assertion; independently reproduced, with successful compilation and a passing base comparison (`gate-logs/C4-ci.log:3665`, `gate-logs/C4-ci.log:8747`). |
| C4-diff-cov | Unmeasured | The added regression itself passes under llvm-cov; the later DST network assertion aborts collection, so no diff-coverage percentage is established (`gate-logs/C4-diff-cov.log:43`, `gate-logs/C4-diff-cov.log:1213`, `gate-logs/C4-diff-cov.log:1231`). |
| C5-mutants | N/A this round | Explicitly pending until the settled round; no mutation result is claimed (`check-gates.json:73`). |
| T4-batch-review | PASS, frozen evidence | Three recorded passes report no findings; the log supports that result (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive audit is required again at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS, compile evidence | The log shows actual feature-enabled clippy compilation, including tikv-client and the metadata crate; it establishes compilation, not a live-service race test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:205`, `gate-logs/host-tikv.log:213`). |

CI's first attempt also contains a gateway access-log assertion failure, which passes on the second attempt; it is recorded without attributing an unrelated defect to this patch (`gate-logs/C4-ci.log:2926`, `gate-logs/C4-ci.log:6025`). The brief declares no external dependencies, and the local functional and simulator tests compiled and ran without a tool substitute. Privileged disk faults and deployed-service behavior were not exercised here; Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted as durability follow-up under `target/AGENTS.md:78`.

**The prior-art check is independently corroborated.** GitHub searches used each affected path, with an explicit closed-unmerged query for `crates/custodian/src/gc.rs`; the GC commit-history query was pinned to the target base (`review-prior-art.json:6`, `review-prior-art.json:169`, `review-prior-art-history.log:1`). PR metadata and changed-file lists confirm merged [#565](https://github.com/getwyrd/wyrd/pull/565), [#559](https://github.com/getwyrd/wyrd/pull/559), and [#1273](https://github.com/getwyrd/wyrd/pull/1273), and closed-unmerged [#647](https://github.com/getwyrd/wyrd/pull/647), whose subject is segmented maps (`review-prior-art.json:555`). The primary GC/write path searches found no open PR match (`review-prior-art.json:545`). These checks support the reported disposition; text searches are not a claim that every historical PR mentions every changed path.

All source citations above refer to the supplied `$PDCA_TARGET`, represented by `target/`. Its synthetic base is `3e2b5565336bc810fee682320e909d6b94936038`; reverse-apply validation and `git diff --check` pass, and the patch is restored with no reviewer stash remaining (`review-target-state.log:1`). No target-state caveat or production-source edit was needed. This report is advisory; the existing deterministic CI failure remains with its gate.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 557

**Result:** I could not refute the GC fix. The bundle still cannot pass: its one red gating row is caused by the fix, and another rebuild under the brief's current rules cannot clear it (first finding).

All runs were in a scratch copy byte-identical to the target's changed files, offline, on toolchain 1.96.0.

## Findings

- NEEDS-HUMAN [human] — **The red `C4-ci` gate needs a decision, not another rebuild.** `crates/dst/tests/network.rs:2122` (`the_brink_leg_reaches_every_outcome_of_the_race`) requires that in at least one seed GC deletes a fragment of the object *before* a late renewal of that object's leases applies. That is the interleaving this fix exists to forbid, and the brief's leg (e) requires that such a renewal be refused.
  - Why no seed can satisfy it: a renewal pins every lease the PUT holds (`crates/core/src/write.rs`, `renew_if_due`). GC now revokes a chunk's lease before it deletes any of its bytes (`crates/custodian/src/gc.rs:543`). So once any fragment of the object is gone, the renewal conflicts.
  - Measured: with the base `gc.rs` the test passes. With the fix it fails at its 64 seeds, and still fails with the count raised to 3000. Both gate attempts and the `C4-diff-cov` run fail at the same line.
  - The conflict is inside the brief: "`cargo xtask ci` is green" and "no existing test may be edited to pass" cannot both hold. The brief says such a case is a NEEDS-HUMAN item. Rounds 1 and 2 were also sent back on this DST step.
  - Decision needed: allow an edit to this test. I suggest replacing the `reclaimed_first >= 1` reach check with its opposite (no late renewal ever applies after a reclaim), plus a check that some seed's renewal was *refused* after GC had revoked the lease. Simply deleting the assertion would lose coverage of that window.
  - The same permission is needed for test prose the fix makes false: `crates/dst/tests/network.rs:1696`, `:2086`, `:2097-2098`, and `crates/core/tests/buffered_lease_renewal.rs:500`. All describe GC deleting bytes while the entry still satisfies the renewal.

- NEEDS-HUMAN [impl] — **No test pins the value that makes a revoked lease dead to the CLI writer.** `REVOKED_EXPIRY_MILLIS` must be 0 (`crates/custodian/src/gc.rs:402`), because the CLI stamps and commits on a clock fixed at 0 (`crates/server/src/cli.rs:109`). The new tests only use a writer 1 ms behind the pass (`crates/custodian/tests/gc_expired_lease_race.rs`, `WRITER_NOW = EXPIRY - 1`; the DST property does the same).
  - Concrete case: change the constant to 1 and all 13 new tests pass, as does the whole `wyrd-custodian` suite (718 tests). Set the writer's clock to 0 as well and 5 of the 13 fail, for example `Create at Deleted ... answered Committed, and the raced pass left 0 of the chunk's 3 fragments`. That is the original data loss.
  - The shipped fix is correct here: with the writer's clock at 0, all 13 tests pass. Only the regression test is missing. Running the existing race legs at writer clock 0 as well as `EXPIRY - 1` closes it.

- Minor, no decision needed: two new operator signals have no assertion. Disabling the `lease-changed` skip (`crates/custodian/src/gc.rs:928`) or removing the warning for a key no writer spells (`crates/custodian/src/gc.rs:2108`) leaves all 718 `wyrd-custodian` tests green. Neither affects which bytes are deleted. They may show up as survivors when the deferred `C5-mutants` row runs.

## Gate evidence that reads wrongly

- `C4-diff-cov` says "the shipped test did not pass under llvm-cov". The shipped test did pass there, 13 of 13 (`gate-logs/C4-diff-cov.log:43`). The failure was the `network.rs` test above (`:1215`). Coverage of the fix is unmeasured, not failed.
- `C4-ci` stopped at the `network` suite, so `no_fdb_linkage`, `segmented_publication` and `tikv_await_commit_interleaving` never ran in the gate. I ran them with the fix and all pass (9, 3 and 1 tests).

## Attempted to refute, could not

- **Red to green is real and uses production code.** I re-ran the green leg: 13 of 13. The red leg in `gate-logs/C4-verify.log` fails 10 of 13, with (a) to (e) each reporting `Committed` over 0 of 3 fragments; the other three are the guard legs (f), (g) and (h). The tests drive the real `reconcile_step` and the real `create_leased`, `renew_pending` and leased-overwrite functions.
- **The DST property has teeth.** Both new DST tests fail on the base `gc.rs` and pass with the fix at 50 seeds. The both-outcomes test fails on the rule itself. In my base run the seeded test failed on a GC pass error (a blind batch losing a lock race), not on the rule.
- **Read order and compare-and-swap are pinned.** Revoking after the reference set is read fails (a), (b) and the overwrite leg. Revoking without the exact-value precondition fails (d) and the lost-lease leg. Treating a whole conflicted batch as lost fails (g).
- **No publisher bypasses the lease.** Every production commit in `crates/core/src/write.rs:319`, `:368` and `:398` goes through a leased function.
- **Revoked entries reaped early.** `write::sweep_expired_leases` would delete a revoked entry on any clock, which could strand fragments of a half-reclaimed chunk. It has no production caller, and the brief puts it out of scope.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [human] — `crates/custodian/src/gc.rs:543`, `crates/custodian/src/gc.rs:2059`, `crates/dst/tests/network.rs:2122`: The new revocation-before-reclaim ordering makes the existing DST reachability assertion obsolete: it requires GC to delete a fragment before a late renewal successfully commits, whereas revocation now makes that renewal conflict. The frozen `gate-logs/C4-ci.log` and `gate-logs/C4-diff-cov.log` both fail at this assertion. The brief explicitly prohibits changing existing tests without human adjudication; approve a narrow exception to update this reachability expectation while preserving the deadline and publication safety assertions. This explains the existing gate failure; it is not an additional production defect.
- No additional introduced correctness bugs or actionable reuse, simplification, or efficiency findings. Reviewed the exact-byte conditional revocation and bounded conflict fallback (`crates/custodian/src/gc.rs:2052`, `crates/custodian/src/gc.rs:2117`), the fault/unknown-result regressions (`crates/custodian/tests/gc_expired_lease_race.rs:724`, `crates/custodian/tests/gc_expired_lease_race.rs:758`), and the seeded race assertions (`crates/dst/tests/custodian.rs:8697`, `crates/dst/tests/custodian.rs:8742`). Frozen evidence confirms all 13 new integration tests pass, 10 fail without the fix, and both new DST tests pass. No tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace and commit integrity, pending-lease authority; boundaries: fenced custodian (L4) → authoritative metadata and D-server deletion (§14.1–§14.2).

- No security findings. The diff strengthens **§14.5 Premature GC** and **Torn write / half-commit observable**: exact-value lease revocation precedes the staged/reference reads (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:2052`), and an uncertain commit result ends the pass before deletion (`crates/custodian/src/gc.rs:2121`). Reference protection, reader grace, retirement holds and retention of evidence across partial reclamation remain intact (`crates/custodian/src/gc.rs:805`, `crates/custodian/src/gc.rs:840`, `crates/custodian/src/gc.rs:874`, `crates/custodian/src/gc.rs:646`). Malformed leases remain skipped and noncanonical keys are additionally rejected (`crates/custodian/src/gc.rs:2098`). No new clock source, disclosure, dependency, transport or tenant boundary is introduced.

Abuse-case coverage (§14.6–§14.7): the new scripted races, interrupted-deletion and unknown-commit tests assert preservation/refusal (`crates/custodian/tests/gc_expired_lease_race.rs:598`, `crates/custodian/tests/gc_expired_lease_race.rs:702`, `crates/custodian/tests/gc_expired_lease_race.rs:758`); seeded DST asserts fragment preservation and reaches both winners (`crates/dst/tests/custodian.rs:8697`, `crates/dst/tests/custodian.rs:8742`). Frozen logs show these and the existing grace/retirement/ledger-retention tests passing. No missing abuse-case test identified for the changed defence.

Validation limitation: C4-ci remains failed and diff coverage unmeasured. Both logs identify the existing reachability assertion at `crates/dst/tests/network.rs:2122`, which requires a late renewal to land after fragment deletion; the new revocation prevents that outcome. This is recorded as gate evidence, not an additional security finding. No builds or tests were run for this review. Additional Tier-1 disk-fault/Tier-2 kill-reconstruct runs are not necessary for this metadata-ordering review beyond scheduled coverage.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: C4 Wyrd gate: cargo xtask ci \(fmt/clippy/build/test/deny/conformance\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | The gating C4-ci gate is red because the existing DST test \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\` requires a renewal to commit after GC deletes a fragment, which is exactly what the fix and leg \(e\) forbid; the brief bans editing existing tests to make them pass. | crates/dst/tests/network.rs:2122 | C4-ci gate; reviewer T5 Judgment; advisory adversary; advisory code-review; build-notes |
| IMPL | P2 | No test pins \`REVOKED\_EXPIRY\_MILLIS\` to 0, the value that makes a revoked lease dead to the CLI writer, whose clock is fixed at 0. Changing it to 1 leaves all 718 custodian tests green but brings back the data loss. | crates/custodian/src/gc.rs:402 | advisory adversary |
| HUMAN | P2 | C4 diff coverage is unverifiable: the llvm-cov run aborted on the same network.rs:2122 assertion, so coverage of the changed lines was never measured. | crates/dst/tests/network.rs:2122 | C4-diff-cov gate |
| HUMAN | P2 | Deferred from an earlier round: GC now writes to the \`pending:\` entry of a just-committed object's expired lease, so on TiKV the writer's release can conflict and a PUT whose object is published and whole can be answered with an error. | crates/custodian/src/gc.rs:538 | deferred finding \(earlier round\) |
| IMPL | P3 | Two new operator signals have no assertion: the \`lease-changed\` skip and the warning for a non-canonical \`pending:\` key. Disabling either leaves the suite green. | crates/custodian/src/gc.rs:928 | advisory adversary |
| IMPL | P3 | Two comments in crates/server still say a writer can commit over missing bytes under \`Reclaim\`, which is no longer true. | crates/server/src/custodian.rs:649 | build-notes |
| IMPL | P3 | \`write::sweep\_expired\_leases\` would delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a half-reclaimed chunk. | — | advisory adversary |
| HUMAN | P3 | Existing test prose that the fix makes false still describes GC deleting bytes while a renewal's preconditions hold, and editing it needs the same test-edit authorization. | crates/dst/tests/network.rs:1696 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Assert the GC lease-changed skip and the non-canonical pending-key warning
* Update stale Reclaim comments in crates/server custodian role
* Make sweep\_expired\_leases keep revoked pending entries until GC has reclaimed their fragments

Notes: This is the third round in a row that fails on the same DST assertion. Every reviewer agrees the GC fix itself is correct: 13/13 new tests are green, 10 are red on the base, the new DST properties pass, and the custodian suite is green. Another automatic rebuild cannot clear C4-ci without the human's test-edit exception. The build notes' appendix contains a stricter, already-tested replacement for the network.rs reachability check \(it asserts no renewal lands after a reclaim and that some renewal is refused after revocation\); approving it is the likely path to green. Because the IMPL P2 test gap would route to another rebuild, the human may prefer to decide the exception first so that rebuild can also apply the approved edit. The first CI attempt also showed a gateway access-log flake that passed on retry and was not attributed to this patch. The validation row suggests Tier-1/Tier-2 durability follow-up as an owner decision.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Authorize a Plan exception to revise the existing DST reachability expectation while preserving its safety checks — requiring a successful renewal after deletion conflicts with this fix, and the brief forbids editing existing tests without human review (`target/crates/dst/tests/network.rs:2122`, `brief.md:70`).
- [ ] Validation — fitness-to-purpose — Confirm the opt-in Reclaim behavior meets the operational need and choose Tier-1/Tier-2 durability follow-up — automated evidence establishes the lease-boundary invariant, while deployment fitness and follow-up remain owner decisions (`brief.md:18`, `target/AGENTS.md:78`, `target/AGENTS.md:81`).
- [ ] **The red `C4-ci` gate needs a decision, not another rebuild.** `crates/dst/tests/network.rs:2122` (`the_brink_leg_reaches_every_outcome_of_the_race`) requires that in at least one seed GC deletes a fragment of the object *before* a late renewal of that object's leases applies. That is the interleaving this fix exists to forbid, and the brief's leg (e) requires that such a renewal be refused.
- [ ] **No test pins the value that makes a revoked lease dead to the CLI writer.** `REVOKED_EXPIRY_MILLIS` must be 0 (`crates/custodian/src/gc.rs:402`), because the CLI stamps and commits on a clock fixed at 0 (`crates/server/src/cli.rs:109`). The new tests only use a writer 1 ms behind the pass (`crates/custodian/tests/gc_expired_lease_race.rs`, `WRITER_NOW = EXPIRY - 1`; the DST property does the same).
- [ ] `crates/custodian/src/gc.rs:543`, `crates/custodian/src/gc.rs:2059`, `crates/dst/tests/network.rs:2122`: The new revocation-before-reclaim ordering makes the existing DST reachability assertion obsolete: it requires GC to delete a fragment before a late renewal successfully commits, whereas revocation now makes that renewal conflict. The frozen `gate-logs/C4-ci.log` and `gate-logs/C4-diff-cov.log` both fail at this assertion. The brief explicitly prohibits changing existing tests without human adjudication; approve a narrow exception to update this reachability expectation while preserving the deadline and publication safety assertions. This explains the existing gate failure; it is not an additional production defect.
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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — **No test pins the value that makes a revoked lease dead to the CLI writer.** `REVOKED_EXPIRY_MILLIS` must be 0 (`crates/custodian/src/gc.rs:402`), because the CLI stamps and commits on a clock fixed at 0 (`crates/server/src/cli.rs:109`). The new tests only use a writer 1 ms behind the pass (`crates/custodian/tests/gc_expired_lease_race.rs`, `WRITER_NOW = EXPIRY - 1`; the DST property does the same).; C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
