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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.0% — 49 of 50 instrumentable changed lines executed (floor 80%); 50 of 188 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 22 mutants tested in 4m: 21 caught, 1 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_557/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.72s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #557's expired-lease GC/publication race: no new implementation defect found; acceptance of the restored data-safety behavior remains human.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The byte-preservation rule is falsifiable across publication, renewal, interrupted deletion and contention, with an explicit service-free acceptance test and unchanged default policy (`brief.md:21`, `brief.md:38`, `brief.md:102`). |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix runs compiled and reproduced the defect: 10 of 14 new regression tests failed, and two updated network tests detected renewal after deletion (`reviewer-rerun.log:245`, `reviewer-network.log:29`, `reviewer-network.log:46`). |
| C3 Change | PASS | The changes address the specified GC race and its documentation; the existing network-test edit has explicit human authorization, and the living architecture describes the resulting behavior (`brief.md:158`, `crates/custodian/src/gc.rs:542`, `docs/design/architecture/06-runtime-view.md:22`). |
| C4 Verification (red→green) | PASS | Independent patched runs passed 14/14 regressions and 12/12 network tests; frozen full CI passed. The independent full-CI attempt has the target-copy caveat detailed below (`reviewer-rerun.log:289`, `reviewer-network.log:89`, `gate-logs/C4-ci.log:6108`, `reviewer-ci.log:5566`). |
| C5 Causal adequacy | PASS | A publication preceding revocation is visible to the later reference read; a lease-pinned batch following revocation cannot succeed, and interrupted reclamation retains its evidence. This repairs the ordering cause without a capability probe (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:569`, `crates/custodian/src/gc.rs:640`, `crates/custodian/src/gc.rs:2058`). |
| T1 Structure | PASS | The existing metadata trait and conditional-batch convention support the change without widening the dependency boundary; the reclaim-intent peer uses the same conflict isolation (`crates/custodian/src/gc.rs:975`, `crates/custodian/src/gc.rs:2094`). |
| T2 Shape | PASS | Revoked entries remain ordinary decodable leases, zero is expired even for a writer clock at zero, and conditional writes compare the exact stored bytes (`crates/custodian/src/gc.rs:402`, `crates/custodian/src/gc.rs:2052`, `crates/core/src/metadata/pending.rs:278`). |
| T3 Runtime | PASS | Unknown commit outcomes authorize no deletion; bounded commits and per-entry conflict fallback preserve uncontested progress, while partial-delete recovery retains remaining-byte evidence (`crates/custodian/src/gc.rs:2117`, `crates/custodian/tests/gc_expired_lease_race.rs:782`, `crates/custodian/tests/gc_expired_lease_race.rs:843`, `crates/custodian/tests/gc_expired_lease_race.rs:866`). |
| T4 Contribution | PASS | History was checked by all seven affected paths and against every closed/unmerged PR's file list; no duplicate or rejected equivalent was found. The frozen multi-pass review is clean; the publish-artifact audit is N/A below (`reviewer-prior-art.log:3`, `reviewer-prior-art.log:10`, `gate-logs/T4-batch-review.log:13`). |
| T5 Judgment | PASS | The authorized network oracle detects the forbidden renewal and preserves committed, late-refused and revocation-refused reach checks; deterministic regressions also exercise zero-clock writers and interrupted deletion (`crates/dst/tests/network.rs:1866`, `crates/dst/tests/network.rs:2128`, `crates/custodian/tests/gc_expired_lease_race.rs:196`, `reviewer-network.log:46`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the restored safety behavior for opt-in expired-lease reclamation — the automated evidence establishes the race invariant, while suitability for the intended deployment remains the owner's decision (`brief.md:21`, `crates/custodian/src/gc.rs:441`, `docs/design/architecture/06-runtime-view.md:22`). |

Source citations under `crates/`, `docs/` and `AGENTS.md` were checked in `$PDCA_TARGET` (`./target`, supplied base `3e2b556`). Evidence-file citations refer to this review directory. The supplied patch was restored after both red legs; its reverse-application check and whitespace check pass, and no reviewer stash remains.

The evidence supports the safety fix, with one limitation on independently repeating full CI:

- **Independent red→green:** `cargo test --offline --locked -p wyrd-custodian --test gc_expired_lease_race` produced 10 failures before the fix and 14 passes afterward. Retaining the authorized network-test change while stashing only GC, `RUSTFLAGS='--cfg madsim' cargo test --offline --locked -p wyrd-dst --test network` produced two failures at the new renewal-after-deletion assertion and then 12 passes after restoration (`reviewer-rerun.log:248`, `reviewer-rerun.log:291`, `reviewer-network.log:49`, `reviewer-network.log:91`). The independent DST campaign also passed both new lease-race properties, including outcome reachability (`reviewer-ci.log:5415`, `reviewer-ci.log:5466`).
- **Full-CI target-copy caveat:** the synthetic base and current index both omit the `.github/advisory-db` gitlink, although `.gitmodules` declares it (`reviewer-target-state.log:9`). Consequently, independent `cargo xtask ci` exited 1: the index-pin test failed and the dependency-audit pin could not be resolved (`reviewer-ci.log:4838`, `reviewer-ci.log:5566`). This is a target-state limitation, not a patch defect. The frozen gate actually fetched the pinned database, passed the dependency checks and completed full CI successfully (`gate-logs/C4-ci.log:5352`, `gate-logs/C4-ci.log:5378`, `gate-logs/C4-ci.log:6108`). The local run independently passed formatting, documentation lint/render, clippy, build, conformance, statics and DST; it is not represented as a locally green full-CI run.
- **Coverage and feature compilation:** an independent LLVM-instrumented run passed all 14 regressions and recorded execution of both revocation functions (`reviewer-coverage.log:165`, `reviewer-coverage.json`). The frozen diff scorer reports 49/50 instrumentable changed lines covered (98%); 138 additional changed lines were unscored, so the percentage is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1244`, `gate-logs/C4-diff-cov.log:1258`). Both TiKV and server `tikv,etcd` clippy invocations also passed independently (`reviewer-host-tikv.log:107`, `reviewer-host-tikv.log:209`). These are feature-compilation checks, not live TiKV integration results.

The contribution and scope decisions are accounted for:

- **Prior art:** affected-path merged history confirms the lease-guard, deployed-default and buffered-renewal predecessors. All 28 closed/unmerged PR file lists were inspected; overlapping #647 concerns segmented maps, and #336 concerns DST global-state policy. Neither is a rejected equivalent of this fix (`reviewer-prior-art.log:10`, `reviewer-prior-art.log:14`; query results in `reviewer-prior-art.json`).
- **T4-contribution — N/A:** publication artifacts are absent by design at Check. The frozen gate explicitly defers their substantive audit to publish; that required rerun remains due (`gate-logs/T4-contribution.log:10`).
- **C5 mutation evidence remains pending:** the input schedules this non-gating scan for the settled round, and supplies no completed mutant result. This review makes no claim that mutation testing passed (`check-gates.json:70`).
- **Settled scope stays settled:** the network-test exception and the TiKV-release/server-comment follow-ups are explicitly decided in the brief (`brief.md:158`, `brief.md:166`). The brief declares no external dependency (`brief.md:102`); the executed regressions can exhibit the forbidden failure, as their red legs demonstrate. Follow-up observation of the non-gating Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns is warranted for this durability change (`AGENTS.md:78`, `AGENTS.md:81`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Advisory review — adversary — NOT COMPLETED

<!-- pdca:leaf-status human-empty -->

Failure class: **substantive — needs a human.** The leaf ran but did not yield a usable verdict; do not assume an infra blip. See `check-advisory-adversary.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — advisory leaf 'adversary' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'claude', '-p', '--agent', 'adversary', '--permission-mode', 'auto', '--allowedTools', 'Read,Bash,Grep,Glob', '--model', 'opus', '--effort', 'xhigh', '--setting-sources', 'project', '--output-format', 'stream-json', '--verbose']' returned non-zero exit status 143.); re-run it or adjudicate by hand.

### Advisory — code-review

- Correctness: no introduced bugs found in this diff. Reviewed revocation-before-reference ordering, conflict isolation, unknown commit outcomes, and retry evidence (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:2094`), plus the regression and DST assertions (`crates/custodian/tests/gc_expired_lease_race.rs:647`, `crates/dst/tests/custodian.rs:8700`, `crates/dst/tests/network.rs:1866`).
- Reuse, simplification, and efficiency: no actionable findings. Revocation follows the existing bounded conditional-batch pattern and avoids rewriting already-revoked entries (`crates/custodian/src/gc.rs:975`, `crates/custodian/src/gc.rs:2111`).

Validation used the frozen gate evidence: `cargo xtask ci` passed, including the new DST properties and revised network race tests. The regression file passed all 14 tests with the fix; 10 failed against the base. Checks were not rerun. Settled follow-ups in the brief were not reopened.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/commit integrity, pending leases; boundaries: fenced custodian maintenance authority, authoritative metadata, and D-server storage (§14.1–§14.2).

No security findings. This diff strengthens the premature-GC defence; no weakened defence or missing abuse-case test was identified within scope.

- Lease revocation precedes staged and committed reference reads (`crates/custodian/src/gc.rs:542`). Exact-byte conditional writes revoke authority at expiry zero; commit errors stop the pass before deletion, and malformed values or noncanonical keys authorize no reclaim (`crates/custodian/src/gc.rs:2052`, `crates/custodian/src/gc.rs:2094`). Reader grace, retirement protection, and ledger retention remain enforced (`crates/custodian/src/gc.rs:840`, `crates/custodian/src/gc.rs:874`, `crates/custodian/src/gc.rs:646`). These preserve §14.5 Premature GC and Torn write / half-commit mitigations.
- Abuse-case coverage includes stale batches and zero-clock writers, interrupted deletion, unknown commit outcomes, and seeded commit/renewal races (`crates/custodian/tests/gc_expired_lease_race.rs:196`, `crates/custodian/tests/gc_expired_lease_race.rs:760`, `crates/custodian/tests/gc_expired_lease_race.rs:843`, `crates/dst/tests/custodian.rs:8729`). The revised network test asserts refusal of renewal after reclamation and retains publication-integrity checks (`crates/dst/tests/network.rs:1866`, `crates/dst/tests/network.rs:1871`), supporting §14.6–§14.7 Premature GC and lease-expiry coverage.

Reading review only; no builds or tests run. Frozen evidence reports CI success and all 14 new regression tests passing, with 10 failing when the production fix is reverted (`gate-logs/C4-ci.log`, `gate-logs/C4-verify.log`).
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The advisory 'adversary' review leaf was killed \(exit status 143, SIGTERM under its systemd memory scope\) and gave no verdict, so the adversarial review of this round never ran. | check-advisory-adversary.md | advisory adversary |
| IMPL | P3 | With revocation to expiry 0, \`write::sweep\_expired\_leases\` would delete a revoked \`pending:\` entry on any clock, which could strand the remaining fragments of a half-reclaimed chunk with no durable record naming them. | crates/core/src/write.rs \(sweep\_expired\_leases\) | build-notes.md \(builder's sign-off note\) |
| IMPL | P3 | The reviewer recommends running the non-gating Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns for this durability change. | AGENTS.md:78 | check-review \(reviewer\) |

Proposed follow-up issues (IMPL P3):

* sweep\_expired\_leases can delete a GC-revoked pending: entry before its chunk's fragments are fully reclaimed
* Run Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns against the #557 GC lease-revocation change

Notes: All gating gates pass, including \`cargo xtask ci\` after six rounds. C4-verify shows 14 tests red→green, and the network.rs edit falls under the human's explicit exception. The reviewer and the code-review and security advisories found no defects. The only blocking item is the adversary leaf that failed to run; the human should re-run it or adjudicate it by hand before accepting. The reviewer could not repeat full CI because the target copy lacks the advisory-db gitlink, which is a target-state limitation and not a patch defect. Two follow-ups were already settled by the human and are not re-raised here: the TiKV release-vs-revocation false error and the stale \`crates/server\` comments. The builder also notes that leases are now revoked even when their chunk is kept in that pass; this is a deliberate, defensible trade-off.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the restored safety behavior for opt-in expired-lease reclamation — the automated evidence establishes the race invariant, while suitability for the intended deployment remains the owner's decision (`brief.md:21`, `crates/custodian/src/gc.rs:441`, `docs/design/architecture/06-runtime-view.md:22`).
- [x] leaf produced no usable verdict (needs a human) — advisory leaf 'adversary' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'claude', '-p', '--agent', 'adversary', '--permission-mode', 'auto', '--allowedTools', 'Read,Bash,Grep,Glob', '--model', 'opus', '--effort', 'xhigh', '--setting-sources', 'project', '--output-format', 'stream-json', '--verbose']' returned non-zero exit status 143.); re-run it or adjudicate by hand.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
- Two crates/server comments still say an armed cleanup lets a writer commit over missing bytes (#557 follow-up).
- write::sweep_expired_leases can delete a revoked lease entry before its fragments are gone; only tests call it today (#557 follow-up).
