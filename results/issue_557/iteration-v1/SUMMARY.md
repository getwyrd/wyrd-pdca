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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.79s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #557, preventing expired-lease GC from publishing objects over reclaimed fragments: the focused fix passes independent checks, but required CI remains red on an existing DST assertion that conflicts with the restored invariant.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The opt-in reclaim invariant is falsifiable for publication, renewal, interrupted deletion, and preservation of ledger evidence; no external dependency is declared (`brief.md:23`, `brief.md:45`, `brief.md:102`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the added test retained, 10 of 13 tests fail, including a committed writer losing all three fragments; the three preservation controls pass (`crates/custodian/tests/gc_expired_lease_race.rs:448`, `review-red.log:249`). |
| C3 Change | PASS | Production behavior changes stay in GC; writer semantics and the deployed Defer policy remain intact, and the living architecture explains the new ordering (`crates/custodian/src/gc.rs:538`, `docs/design/architecture/06-runtime-view.md:86`). |
| C4 Verification (red→green) | FAIL | Required CI is not green: the existing DST reachability assertion passes on the base and fails with the patch, independently reproduced; all 13 focused regressions pass after restoration (`crates/dst/tests/network.rs:2122`, `review-dst-base.log:248`, `review-dst-patched.log:33`, `review-green-custodian.log:209`). |
| C5 Causal adequacy | PASS | The destructive path cannot race a lease-pinning batch after revocation, earlier publications are included in subsequent protection reads, and remaining bytes retain their ledger evidence; this removes the ordering cause rather than masking a capability failure (`crates/custodian/src/gc.rs:538`, `crates/custodian/src/gc.rs:2050`, `crates/custodian/src/gc.rs:644`). |
| T1 Structure | PASS | The existing MetadataStore seam and reclaim-intent pattern suffice; no new backend dependency, writer API, or shared mutable global is introduced (`crates/custodian/src/gc.rs:968`, `crates/custodian/src/gc.rs:2084`, `review-scanners.log:22`). |
| T2 Shape | PASS | Exact stored bytes remain the CAS identity, malformed key aliases cannot authorize destruction, and the persisted expiry interpretation is documented without adding a wire field (`crates/custodian/src/gc.rs:2050`, `crates/custodian/src/gc.rs:2152`, `docs/design/architecture/06-runtime-view.md:86`). |
| T3 Runtime | PASS | Commits stay within the existing operation budget, a conflicting lease costs only its own reclaim, and an unknown commit outcome licenses no deletion; independent fault and batching tests pass (`crates/custodian/src/gc.rs:2090`, `crates/custodian/tests/gc_expired_lease_race.rs:588`, `crates/custodian/tests/gc_expired_lease_race.rs:638`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the reported path-based merged/closed prior-art disposition — the brief lists it, but the supplied single-commit target has no remote or search transcript with which to independently settle duplicate or rejected work (`brief.md:112`, `review-target-state.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Authorize a narrow exception to the prohibition on editing existing tests — the old DST reachability requirement demands the very renewal-after-deletion outcome this fix forbids, preventing the required green CI; decide how to preserve older-custodian compatibility coverage (`brief.md:70`, `crates/dst/tests/network.rs:2091`, `crates/dst/tests/network.rs:2122`, `docs/design/architecture/06-runtime-view.md:22`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the repaired opt-in reclamation behavior and its documented rollout limits — automated race and fault checks establish the tested safety properties, while deployment fitness and sign-off remain human decisions (`docs/design/architecture/06-runtime-view.md:22`, `docs/design/architecture/06-runtime-view.md:86`). |

The outstanding failure is a test-contract conflict, not evidence that the new GC still loses published bytes. `the_brink_leg_reaches_every_outcome_of_the_race` explicitly requires at least one successful late renewal after a fragment was reclaimed (`crates/dst/tests/network.rs:2091`, `crates/dst/tests/network.rs:2122`). The observer records only successful writer renewals, excluding GC's own writes (`crates/dst/tests/network.rs:1386`, `crates/dst/tests/network.rs:1426`, `crates/dst/tests/network.rs:1444`). Revocation now makes that required outcome impossible. The test passes without the fix and fails with it; the frozen CI fails there on both attempts. This is neither a missing-tool failure nor a stale-target compilation failure.

The brief explicitly reserves any existing-test change for human review (`brief.md:70`). T5 therefore carries plain NEEDS-HUMAN, not an autonomous builder-fixable [impl] verdict. The decision is whether to update the current-GC reachability obligation while retaining appropriate coverage of the documented older-custodian renewal fallback. Restoring the forbidden race to satisfy the old assertion would violate the task's invariant. No test or implementation was edited during this review.

The causal checks support the fix. Revocation pins raw lease bytes and writes expiry zero, which both renewal and publication reject at every representable writer time (`crates/core/src/metadata/pending.rs:240`, `crates/core/src/metadata/pending.rs:277`). A writer that committed earlier is visible because the staged and committed protection sets follow revocation, while their relative order and the retirement/window order are preserved (`crates/custodian/src/gc.rs:551`, `crates/custodian/src/gc.rs:566`, `crates/custodian/src/gc.rs:597`, `crates/custodian/src/gc.rs:602`). The retained ledger entry supports restart after partial deletion. The capability-probe/symptom-guard smell-test does not trigger. The excluded late-fragment and streaming-renewal work, including #1276, is not reopened here.

Independent executions used the disposable `$PDCA_TARGET`, the pinned Rust 1.96.0 toolchain, offline locked dependencies, and build/temp directories inside this review sandbox. `git stash push` restored the base while leaving the new untracked regression test available; `git stash pop` restored the patch before the green runs. The following commands produced the retained evidence:

| Execution | Observed result | Evidence |
|-----------|-----------------|----------|
| Base: `cargo test --offline --locked -p wyrd-custodian --test gc_expired_lease_race` | 3 passed, 10 failed; real assertion failures, not compile failures. | `review-red.log:249` |
| Base: `RUSTFLAGS='--cfg madsim' cargo test --offline --locked -p wyrd-dst --test network the_brink_leg_reaches_every_outcome_of_the_race -- --exact` | 1 passed. | `review-dst-base.log:248` |
| Patched: `cargo test --offline --locked -p wyrd-custodian` | 718 passed, 0 failed, 1 pre-existing Tier-1 disk-fault test ignored; all 13 new regressions and the existing ledger/retirement suites pass. | `review-green-custodian.log:209`, `review-green-custodian.log:227`, `review-green-custodian.log:657` |
| Patched: `RUSTFLAGS='--cfg madsim' cargo test --offline --locked -p wyrd-dst --test network` | 11 passed, 1 failed at the existing reachability assertion. | `review-dst-patched.log:25`, `review-dst-patched.log:33` |
| Patched: `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test --offline --locked -p wyrd-dst --test custodian gc_expired_lease` | Both new properties pass the 50-seed sweep, including explicit reachability of both outcomes. | `review-dst-50-seeds.log:8` |
| `cargo fmt --all -- --check`; `typos`; `python3 docs/publishing/tools/lint_docs.py` | All exit 0. | `review-format.log`, `review-typos.log`, `review-docs.log:1` |
| `cargo xtask ci-dry-run`; `cargo xtask statics` | Repository hygiene and shared-global scanners pass; the dry-run does not execute its printed build/test commands. | `review-scanners.log:17`, `review-scanners.log:22` |

The frozen gate rows were adjudicated from their full logs, not their summary strings. Instance-root wrappers and the batched review were not rerun here; the independent source-level executions above reproduce the decisive results.

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-verify | PASS | Frozen evidence shows 13 green, then 3 passing/10 failing on the base, matching the independent rerun (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:117`). |
| C4-ci | FAIL | Both attempts fail the same existing network DST assertion; the independently reproduced failure prevents claiming the required full gate is green (`gate-logs/C4-ci.log:6076`, `gate-logs/C4-ci.log:11160`). |
| C4-diff-cov | N/A | Coverage is unmeasured, not zero or verified: all 13 shipped regressions actually pass under llvm-cov, but the existing network DST failure leaves no usable report (`gate-logs/C4-diff-cov.log:55`, `gate-logs/C4-diff-cov.log:1257`, `gate-logs/C4-diff-cov.log:2387`). |
| C5-mutants | N/A | Configured as pending until the settled round; no mutation result is asserted for this round (`check-gates.json:77`). |
| T4-batch-review | PASS | The captured output records three clean passes and zero blocking findings; this is frozen review evidence, not an independent rerun (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The log shows actual feature-enabled clippy compilation of the metadata and server selections completing successfully; it does not claim a live TiKV deployment was exercised (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

The supplied prior-art record is correctly keyed by `crates/custodian/src/gc.rs` and names merged #565, #559, #1273 and closed-unmerged #647 (`brief.md:112`). Its search execution and completeness cannot be independently confirmed from these artifacts: the target has exactly one synthetic base commit and no remotes (`review-target-state.log:10`). T4 asks for confirmation of that disposition, not a new patch change. No `INTEGRATION.md` exists in the supplied target, so no additional enumerated human-only items could be applied. No unmet external dependency was found for this fix: the relevant code compiled and the test environment demonstrably exhibits the original forbidden failure.

A limited target-state caveat does not change the verification verdict. Seven of the eight patched files match their patch postimage hashes. `crates/server/src/custodian.rs` has a different base/postimage and its comment-only hunk starts one line earlier; the intended edit is grounded on `patch.diff:1483`. Every patch hunk remains present, as checked by reverse applicability (`review-target-state.log:8`, `review-target-state.log:12`). The actual GC and both changed test files match the patch exactly. No defect is attributed to the server-file baseline discrepancy.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 557 / gc-expired-lease-reclaim-races-publish

**Result:** I could not refute the core claim that no batch is answered `Committed` over bytes GC deleted. Two things do stand against the patch. The gating `C4-ci` failure is caused by the patch and is not a flake. The patch also adds a new wrong answer on TiKV: a PUT that published is reported to the client as failed.

I re-ran the evidence in scratch clones of `$PDCA_TARGET`, base and patched. Real TiKV was not run; the TiKV finding rests on the repo's simulated-TiKV model plus a read of the adapter.

## Findings

- NEEDS-HUMAN [human] — **The gating CI failure is caused by the fix, and no change to `gc.rs` that keeps the brief's invariant can clear it.** `the_brink_leg_reaches_every_outcome_of_the_race` fails at `crates/dst/tests/network.rs:2122` ("no seed's GC deleted a fragment before a late renewal landed").
  - **Evidence:** it passes on the base and fails on the patched tree. I raised its sweep from 64 to 3000 seeds, and 0 of 3000 reached the outcome it requires.
  - **Why:** the test requires at least one seed where GC deletes a fragment and a late renewal then still lands. That is the #557 defect itself. A renewal pins the exact bytes of every lease the write holds (`crates/core/src/metadata/pending.rs:244`), and GC now rewrites the lease before any delete (`crates/custodian/src/gc.rs:538`, `:2084`), so the outcome is unreachable by design.
  - **Decision needed:** the brief requires both "`cargo xtask ci` is green" and "no existing test may be edited to pass". Those two cannot both hold. The brief measured its rough version only against the `wyrd-custodian` tests, so it missed this one, and it says such a case goes to a human. Sending this back to Do without permission to edit the test would waste a round.
  - **Suggested edit if permitted:** turn the reach check into the new invariant (`reclaimed_first == 0`), keep the `committed` and `late_refused` checks, and correct the comments that describe the old order (`crates/dst/tests/network.rs:1514`, `:1696`, `:2086`; `crates/core/tests/buffered_lease_renewal.rs:499-501`).

- NEEDS-HUMAN [human] — **New failure on TiKV: a PUT whose object is published and whole can now be answered with an error.** GC now writes to the `pending:` entry of every expired lease before it reads the reference set (`crates/custodian/src/gc.rs:538`, `:2090`). That includes the lease of an object that has just committed and is about to release it. The base never wrote those keys, because a referenced chunk is never reclaimed.
  - **Mechanism:** the writer's release is a blind delete whose error is propagated (`crates/core/src/write.rs:416`, and the gateway at `crates/server/src/lib.rs:435`). On TiKV a blind batch that loses a write race is an `Err` (`crates/metadata-tikv/src/lib.rs:1418-1420`; modelled at `crates/dst/tests/support/mod.rs:328`).
  - **Concrete case:** I ran the production sequence `stream_write_data`, `commit_create`, `release` beside `Reclaim` passes on the simulated-TiKV store, with a 100 ms TTL, GC's clock 1 ms ahead, a fragment write of 97 ms and the first pass at 3 ms. The PUT answers `Err(... blind (precondition-free) batch lost a write-write lock race ...)` while the object is published and reads back whole.
  - **Frequency in the probe:** out of 345 timings per skew, this happened 0, 2, 6 and 16 times at a GC clock lead of 0, 1, 2 and 5 ms. The base never returned an error in the same runs.
  - **Weight:** the window is narrow, it needs `--gc-expired-pending`, and it is far milder than the data loss it replaces. `release` could already fail on a store fault; what is new is that GC can now cause it.
  - **Decision needed:** the natural fix is on the writer's side (retry the release, or do not fail a PUT that has already committed), and the brief puts changes to what writers commit out of scope. Either widen the scope or file a tracking issue. The new DST property cannot see this, because its writer stops at the create and never releases (`crates/dst/tests/custodian.rs:8111`).

- **`C4-ci` left part of the DST tier unrun, and `C4-diff-cov` is unmeasured for the same reason.** `cargo test -p wyrd-dst` runs without `--no-fail-fast` (`xtask/src/main.rs:1811-1814`), so the binaries after `network.rs` never ran in the gate. I ran the full suite on the patched tree at seeds 1, 7 and 23 with `--no-fail-fast`: the brink leg was the only failure each time. The `C4-diff-cov` row says "the shipped test did not pass", but its log shows the same brink leg failing, not the new test file.

- **The `T4-batch-review` pass should not be read as clearing the patch.** All three passes answered "NO FINDINGS" on a change that deterministically breaks an existing test.

## Attempted to refute, could not

- **Red to green evidence.** The new test file drives the real `reconcile_step`, not a copy. `gate-logs/C4-verify.log` shows 10 of 13 tests red on the base for the stated reason (`Committed`, 0 of 3 fragments left). The 3 that stay green are legs (f), (g) and (h), which the brief declares green before and after. The row's wording "13 test(s) ran red" overstates this.
- **The DST property is a real test.** Run against the base `gc.rs`, both new property 22 tests fail with a batch answered `Committed` over deleted fragments. They pass on the patch.
- **Data loss, end to end.** In the same probe (1380 timings per tree), the base published an object with missing bytes 17 times and the patch 0 times.
- **Order of reads.** The revocation comes before both the staged and the reference readings, and the `retire:bytes:` read and the ledger window still follow the reference set (`crates/custodian/src/gc.rs:538` onwards). I found no interleaving where a landed batch is missed.
- **Unknown or lost revocation commits.** An `Err` ends the pass before anything is judged, and a conflict drops only the changed chunk after a one-by-one retry. Neither licenses a delete.
- **Reviving a revoked lease.** An expiry of 0 is refused at every clock reading by both the renewal and the commit guards. The only blind writer of a lease, `put_pending`, is called once per freshly minted chunk id.
- **Evidence kept until the last byte.** The entry is still deleted only once no fragment is held, and the `wyrd-custodian` test binaries I ran on the patched tree showed no failure.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [human] — `crates/custodian/src/gc.rs:539`, `crates/dst/tests/network.rs:2122`: Revoking leases before deleting fragments makes the existing `the_brink_leg_reaches_every_outcome_of_the_race` expectation incompatible with this fix. It requires a renewal to commit after GC has deleted a fragment, but the deleted chunk's revoked lease now makes that renewal conflict; consequently `reclaimed_before_late_renewal` cannot reach the required outcome. Both frozen C4-ci attempts and C4-diff-cov fail at this exact assertion (`gate-logs/C4-ci.log`, `gate-logs/C4-diff-cov.log`). This needs a scope decision because the brief explicitly prohibits editing existing tests to pass. Authorize replacing the obsolete reach expectation with coverage of renewal rejection after GC wins, while retaining coverage of late renewals and the writer's post-renewal deadline check. More seeds cannot restore an outcome the fix deliberately excludes.

No additional introduced correctness defects or actionable reuse, simplification, or efficiency findings found. The new regression suite and seeded lease-race properties pass in the frozen evidence; tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: bulk fragments, metadata/commit authority, pending leases and durability audit events; custodian ↔ zonal metadata and custodian ↔ D-server deletion boundaries (§14.1–§14.2).

No security findings: this diff strengthens the premature-GC defence. Exact-value lease revocation precedes staged/reference reads (`crates/custodian/src/gc.rs:538`, `crates/custodian/src/gc.rs:2042`); an unknown commit result aborts before deletion (`crates/custodian/src/gc.rs:2094`). Reader grace, retirement protection and pending-ledger retention remain enforced (`crates/custodian/src/gc.rs:597`, `crates/custodian/src/gc.rs:637`, `crates/custodian/src/gc.rs:839`). These preserve §14.5 “Premature GC” and “Torn write / half-commit observable”. No new secret disclosure, unsafe code, dependency or trust-boundary expansion was identified.

The §14.6–§14.7 premature-GC/lease abuse cases gain deterministic race, interrupted-delete and unknown-result coverage (`crates/custodian/tests/gc_expired_lease_race.rs:443`, `crates/custodian/tests/gc_expired_lease_race.rs:537`, `crates/custodian/tests/gc_expired_lease_race.rs:588`) plus seeded DST (`crates/dst/tests/custodian.rs:8184`). Frozen logs show all 13 added tests and both new DST campaigns passing.

Validation caveat: frozen CI and coverage runs fail at `crates/dst/tests/network.rs:2122`, whose reachability assertion requires a late renewal to commit after GC has deleted fragments. Revocation now prevents that sequence. This is an existing abuse-case expectation that needs reconciliation, not evidence of weakened deletion protection (§14.5 “Premature GC”; §14.7 “Clock skew / lease expiry”). The full gate is not green; no builds or tests were run for this reading review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P0 | The gating \`cargo xtask ci\` fails at the existing DST assertion \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\`, which requires a late renewal to commit after GC deleted a fragment; the brief also forbids editing existing tests, so the two cannot both hold. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci\); reviewer T5 Judgment; advisory-adversary; advisory-code-review; advisory-security caveat |
| HUMAN | P1 | On TiKV, GC now CAS-rewrites the \`pending:\` entry of every expired lease, including the lease of a just-committed object, so the writer's blind release can lose a write race and a published, whole PUT is answered with an error. | crates/custodian/src/gc.rs:538 | advisory-adversary |
| IMPL | P2 | C4 diff coverage is unverifiable because the llvm-cov run aborted on the same network DST failure, so diff coverage of the changed lines was never measured. | gate-logs/C4-diff-cov.log:2387 | C4 diff coverage \(C4-diff-cov\) |
| IMPL | P3 | \`cargo xtask ci\` runs \`cargo test -p wyrd-dst\` without \`--no-fail-fast\`, so the DST binaries after \`network.rs\` never ran in the gate. | xtask/src/main.rs:1811 | advisory-adversary |
| IMPL | P3 | The audit line emitted when a lease revocation is lost \(\`emit\_lease\_changed\`\) has no test assertion. | crates/custodian/src/gc.rs:2084 | build-notes \(builder self-report\) |
| HUMAN | P3 | Confirm the brief's path-based prior-art disposition \(merged #565, #559, #1273; closed #647\), which the reviewer could not independently verify from a single-commit target with no remotes. | brief.md:112 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* xtask ci: run the wyrd-dst tier with --no-fail-fast so one failure does not hide later binaries
* Assert the emit\_lease\_changed audit line for a lost lease revocation in gc\_expired\_lease\_race

Notes: The core fix holds up under every reviewer: 10 of 13 new tests are red on the base and 13 of 13 green on the patch, both DST properties pass at 50 seeds and reach both outcomes, and the adversary found 0 publications over missing bytes versus 17 on the base. The only red gate is the existing DST reachability test, which asserts the very race this fix closes. Rebuilding without permission to edit it would waste a round. The builder's proposed edit \(in build-notes.md, not in patch.diff\) made the whole \`cargo xtask ci\` green in a scratch clone. The T4 batch review's three clean passes missed a change that deterministically breaks an existing test, so do not read that pass as clearing the patch. The C4-verify wording '13 test\(s\) ran red' overstates the result: 10 ran red. The builder's two other CI failures \(mermaid download, advisory DB fetch\) were sandbox network blocks and passed once those hosts were allowed. The reviewer saw a one-line hunk offset in crates/server/src/custodian.rs and attributes no defect to it.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the reported path-based merged/closed prior-art disposition — the brief lists it, but the supplied single-commit target has no remote or search transcript with which to independently settle duplicate or rejected work (`brief.md:112`, `review-target-state.log:10`).
- [ ] T5 Judgment — Authorize a narrow exception to the prohibition on editing existing tests — the old DST reachability requirement demands the very renewal-after-deletion outcome this fix forbids, preventing the required green CI; decide how to preserve older-custodian compatibility coverage (`brief.md:70`, `crates/dst/tests/network.rs:2091`, `crates/dst/tests/network.rs:2122`, `docs/design/architecture/06-runtime-view.md:22`).
- [ ] Validation — fitness-to-purpose — Accept the repaired opt-in reclamation behavior and its documented rollout limits — automated race and fault checks establish the tested safety properties, while deployment fitness and sign-off remain human decisions (`docs/design/architecture/06-runtime-view.md:22`, `docs/design/architecture/06-runtime-view.md:86`).
- [ ] **The gating CI failure is caused by the fix, and no change to `gc.rs` that keeps the brief's invariant can clear it.** `the_brink_leg_reaches_every_outcome_of_the_race` fails at `crates/dst/tests/network.rs:2122` ("no seed's GC deleted a fragment before a late renewal landed").
- [ ] **New failure on TiKV: a PUT whose object is published and whole can now be answered with an error.** GC now writes to the `pending:` entry of every expired lease before it reads the reference set (`crates/custodian/src/gc.rs:538`, `:2090`). That includes the lease of an object that has just committed and is about to release it. The base never wrote those keys, because a referenced chunk is never reclaimed.
- [ ] `crates/custodian/src/gc.rs:539`, `crates/dst/tests/network.rs:2122`: Revoking leases before deleting fragments makes the existing `the_brink_leg_reaches_every_outcome_of_the_race` expectation incompatible with this fix. It requires a renewal to commit after GC has deleted a fragment, but the deleted chunk's revoked lease now makes that renewal conflict; consequently `reclaimed_before_late_renewal` cannot reach the required outcome. Both frozen C4-ci attempts and C4-diff-cov fail at this exact assertion (`gate-logs/C4-ci.log`, `gate-logs/C4-diff-cov.log`). This needs a scope decision because the brief explicitly prohibits editing existing tests to pass. Authorize replacing the obsolete reach expectation with coverage of renewal rejection after GC wins, while retaining coverage of late renewals and the writer's post-renewal deadline check. More seeds cannot restore an outcome the fix deliberately excludes.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the reported path-based merged/closed prior-art disposition — the brief lists it, but the supplied single-commit target has no remote or search transcript with which to independently settle duplicate or rejected work (`brief.md:112`, `review-target-state.log:10`).; C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
