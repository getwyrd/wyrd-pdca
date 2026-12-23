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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.69s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #557: prevent expired-lease GC from publishing objects over reclaimed fragments; the focused fix passes red→green, but required CI remains red on a conflicting legacy DST expectation.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The safety invariant and five race legs plus three preservation legs are explicit and falsifiable; the existing-test constraint requires the decision recorded in T5 (`brief.md:21`, `brief.md:46`, `brief.md:70`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked patch while retaining the new test reproduced all five specified races: 10 failures and 3 passes on the base, including successful publication over deleted fragments (`review-rerun.log:12`, `review-rerun.log:253`). |
| C3 Change | PASS | The six changed files stay within the authorized GC, regression-test and documentation surfaces; writer behavior and existing test bodies are unchanged, and every base/patched blob matches the bundle (`review-target-state.log:19`, `brief.md:82`). |
| C4 Verification (red→green) | FAIL | The focused suite independently passes all 13 tests, but required CI fails at the legacy renewal-after-deletion reachability assertion; that verification conflict remains unresolved (`review-rerun.log:297`, `review-ci.log:5530`, `crates/dst/tests/network.rs:2122`). |
| C5 Causal adequacy | PASS | A committed leased writer retains its fragments, while revocation prevents both old in-flight batches and fresh readers from publishing after deletion, including clock zero; this removes the race rather than adding a capability probe (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:2058`, `crates/custodian/tests/gc_expired_lease_race.rs:195`, `crates/custodian/tests/gc_expired_lease_race.rs:668`). |
| T1 Structure | PASS | The existing metadata trait and atomic batch seam support the fix without a new dependency or shared mutable global; conditional writes retain the established operation budget (`crates/custodian/src/gc.rs:2042`, `crates/custodian/src/gc.rs:2117`, `crates/dst/tests/custodian.rs:8513`). |
| T2 Shape | PASS | Persisted zero-expiry semantics are documented in the living architecture, raw bytes remain the CAS identity, and malformed/noncanonical lease keys cannot authorize deletion (`docs/design/architecture/06-runtime-view.md:22`, `crates/custodian/src/gc.rs:2058`, `crates/custodian/src/gc.rs:2105`). |
| T3 Runtime | PASS | Executed tests preserve evidence across a failed delete, prohibit deletion after an unknown commit, isolate one losing lease, bound batches, and leave Defer untouched (`crates/custodian/tests/gc_expired_lease_race.rs:781`, `crates/custodian/tests/gc_expired_lease_race.rs:815`, `crates/custodian/tests/gc_expired_lease_race.rs:838`, `crates/custodian/tests/gc_expired_lease_race.rs:871`, `review-rerun.log:297`). |
| T4 Contribution | PASS | Prior-art checks cover merged history by all six paths and actual changed-file lists for all 28 closed/unmerged PRs; overlaps #647 and #336 concern unrelated work. Frozen multi-pass review reports no findings; contribution-artifact auditing is N/A until publish (`review-prior-art.json:2`, `review-prior-art-expanded.json:2`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Authorize a narrow exception to the ban on editing existing tests so the legacy reachability expectation can be updated while retaining successful-renewal and fail-closed coverage — it currently requires the unsafe ordering this fix must eliminate (`brief.md:70`, `crates/dst/tests/network.rs:2094`, `crates/dst/tests/network.rs:2122`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the opt-in Reclaim behavior and its stated scope for the intended deployment — mixed-clock producers still require the default Defer policy, and streaming renewal rechecks plus fragments arriving after reclamation remain excluded (`brief.md:93`, `crates/custodian/src/gc.rs:440`, `docs/design/architecture/06-runtime-view.md:22`). |

The CI failure requires a specification decision, not restoration of the unsafe ordering. The isolated legacy test passes on the pre-fix tree (`review-legacy-base.log:16`) and fails with the patch in the independent full run (`review-ci.log:5530`), confirming the incompatibility directly. Both stash/pop comparisons restored the original patch byte-for-byte (`review-rerun.log:275`, `review-legacy-base.log:37`). The network fixture records a renewal only after its transaction commits (`crates/dst/tests/network.rs:1424`, `crates/dst/tests/network.rs:1444`), then requires some committed late renewal to follow the first fragment deletion (`crates/dst/tests/network.rs:1854`, `crates/dst/tests/network.rs:2122`). GC now revokes the relevant lease before deletion, so the renewal must conflict. Changing timings or seeds cannot legitimately restore that outcome. The brief explicitly says “no existing test may be edited to pass” and requires NEEDS-HUMAN when an exception is needed (`brief.md:70`). No test was altered during this review.

The independent full run passed all 66 active custodian DST tests, including the new seeded race and its outcome-reachability check (`review-ci.log:5416`, `review-ci.log:5467`, `review-ci.log:5483`). It also reran formatting, clippy, build, documentation checks, repository guards, dependency-use scanning and conformance. Its final three failures comprise the legacy DST assertion and two consequences of the snapshot limitation below (`review-ci.log:5544`).

The reviewed source is current for this bundle. Every affected base and patched blob matches `patch.diff`; source citations above are relative to `$PDCA_TARGET`, not another checkout (`review-target-state.log:19`). The local snapshot does, however, omit `.github/advisory-db` from its Git index. That causes the independent full run's advisory fixture and database-pin checks to fail (`review-ci.log:4840`, `review-ci.log:4859`); it is a target-state caveat, not a patch defect. The frozen run actually passed that fixture and all dependency-wall checks (`gate-logs/C4-ci.log:10464`, `gate-logs/C4-ci.log:10924`, `gate-logs/C4-ci.log:10943`, `gate-logs/C4-ci.log:10946`).

The remaining gate evidence is accounted for:

- The frozen coverage run passed the focused 13-test suite, then failed on the same legacy DST assertion; it produced no usable coverage measurement. Its generic “shipped test did not pass” summary must not be read as a failure of the focused regression (`gate-logs/C4-diff-cov.log:43`, `gate-logs/C4-diff-cov.log:1215`, `gate-logs/C4-diff-cov.log:1227`).
- The TiKV feature checks genuinely compiled the backend and server selection arms in the frozen run; this review relies on that captured execution for this row (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- The contribution-artifact row is **N/A**: those artifacts are drafted later and the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). The mutation row is **N/A for this round**: it is scheduled for the settled round, and no mutation result is claimed (`check-gates.json:77`).
- Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted after the test-policy conflict is settled because this changes durable reclamation ordering; these remain complementary, non-gating follow-ups (`AGENTS.md:78`). The brief declares no external service dependency (`brief.md:102`), and the independent regression compiled and exercised the real production GC and writer operations.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 557, gc-expired-lease-reclaim-races-publish

**Result:** I could not refute the fix. The gating C4-ci red is caused by this patch, but it is not a
bug in the patch. An existing test requires the defect to be reachable, and the brief forbids editing
that test. More rebuilds cannot clear it.

## Findings

- NEEDS-HUMAN [human] — **The brief's criteria contradict each other, so C4-ci stays red for any
  correct fix.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`)
  asserts `reclaimed_first >= 1`: in some seed, GC must have deleted a fragment of the object *before*
  a late renewal of its leases commits. That is the #557 defect.
  - *Why no fix can satisfy it:* `InFlightLeases` renews every lease it holds in one batch
    (`crates/core/src/write.rs:726-728`). The brief's invariant says no batch pinning a chunk's lease
    can commit once GC may delete any byte of that chunk.
  - *Reproduced:* the test passes on the pre-fix source and fails on the patched source, with the same
    panic as both attempts in `gate-logs/C4-ci.log` (lines 6076 and 11156). It is not flaky and not an
    environment fault.
  - *The conflict:* the brief requires `cargo xtask ci` green, but also says "no existing test may be
    edited to pass", and calls any test that seems to need it a NEEDS-HUMAN item. This is that item.
    Iterations 1-3 list the same failing gate and were routed back to Do as implementation work.
  - *Decision needed:* allow this one assertion to change. In a scratch copy I changed it to
    `reclaimed_first == 0`; all 12 tests in `network.rs` then passed at `MADSIM_TEST_NUM=50`. That
    form also turns the leg into a regression guard for #557. The comments describing the old order
    should change with it (`network.rs:1513-1514`, `:1695-1696`, `:2084-2086`, `:2097-2098`).

- **C4-ci's red also hid three DST binaries (no action beyond a green rerun).** `cargo test` stops at
  the first failing binary, so `no_fdb_linkage`, `segmented_publication` and
  `tikv_await_commit_interleaving` never ran in the `wyrd-dst` leg. I ran the whole crate with
  `--no-fail-fast` at the default seed count: those three pass, and the brink assertion is the only
  failure. The C4-diff-cov row says "the shipped test did not pass", which is misleading: its log
  shows the same `network.rs:2122` panic, not a failure in the patch's own tests.

- **Two comments are now out of date (minor, not worth a rebuild alone).**
  `crates/server/src/custodian.rs:648-649` and `crates/server/src/cli/custodian_role.rs:177-179` still
  say an armed reclaim lets the writer commit over missing bytes. After this patch the writer is
  refused. The patch corrected the same claim at `crates/custodian/src/gc.rs:441-448`; the brief's
  scope list does not name these two copies. The operator warning itself still holds, because a healthy
  write is still lost.

## Refutation attempts that failed

- **Is the red-to-green proof real?** Yes. `C4-verify.log` shows legs (a)-(e) failing pre-fix with the
  writer answered `Committed` and 0 of 3 fragments left. They drive the production `reconcile_step`
  and `metadata::*_leased`, not a copy. The row's "13 test(s) ran red" is loose: 10 failed and 3
  passed, the 3 being guards (f)-(h), which the brief expects to be green before and after.
- **Does the DST property detect the defect?** Yes. Against pre-fix production code the coverage leg
  fails, and the campaign leg fails at 50 seeds (it passed on one single-seed run). Both pass with the
  fix at 2,000 seeds.
- **Do the tests pin the fix?** I hand-mutated `crates/custodian/src/gc.rs`. These were all caught by
  failing tests: revoking after the reference-set read (`:542` moved below `:569`),
  `REVOKED_EXPIRY_MILLIS = 1` (`:402`, the iteration-3 finding), an unconditional revoke (`:2052`), no
  per-lease retry after a conflict, one unbounded batch, `<` for `<=` at the expiry, not re-admitting
  an already revoked entry, a lost lease not answering `Partial`, and dropping the key-spelling
  filter. One survived: revoking after the staged read but before the reference-set read. I do not
  count it as a gap, because ordinary `pending:` leases and staged `sidx:`/`part:` records are separate
  classes and no batch that pins the former writes the latter.
- **Can a writer slip past on a real backend?** Not by reading the TiKV adapter: preconditions use the
  locking `get_for_update` (`crates/metadata-tikv/src/lib.rs:1391`), so a commit that only reads the
  lease still conflicts with the revocation. I did not run this against a live TiKV or FoundationDB.
- **Does another reader of `pending:` mishandle expiry 0?** No. The restore pass holds a chunk whatever
  its expiry (`crates/custodian/src/restore.rs:1551-1561`). `write::sweep_expired_leases` would drop a
  revoked entry at any clock, but I found no production caller.
- **Is evidence lost, or a delete licensed, by a fault or an unknown commit result?** No. A commit
  error propagates before any delete, and the revoked entry stays until the chunk's last fragment is
  gone.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [human] — `crates/custodian/src/gc.rs:543` revokes expired leases before reclamation, making the existing reach assertion at `crates/dst/tests/network.rs:2122` incompatible with the fix: it requires a successful late renewal after GC has already deleted a fragment. The frozen `C4-ci` log shows this assertion failing on both attempts, and `C4-diff-cov` stops there too. The brief forbids changing existing tests, so updating this assertion needs an explicit scope decision. Preserve the late-renewal coverage before revocation, and check that renewals after revocation are refused; do not weaken the reclamation ordering to recover the old schedule.

No additional introduced correctness bugs or actionable reuse, simplification, or efficiency findings found in this diff. Review used the target source and frozen gate evidence; no tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments, metadata/commit integrity, pending leases, and audit events; boundaries: custodian ↔ zonal metadata/coordination and D servers (§14.1–§14.2).

- Threat-model currency — `docs/design/architecture/14-threat-model.md:103` (§14.5 Premature GC) still describes expiry and orphan-ledger discipline without the new lease-revocation requirement. Record the exact-value swap to expiry zero before reading the protection sets (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:2052`), and link its regressions from `docs/design/architecture/14-threat-model.md:151` (§14.7 Premature GC). The runtime description already documents this change at `docs/design/architecture/06-runtime-view.md:22`.

No weakened defence or missing abuse-case test identified in this diff. The change strengthens §14.5 Premature GC and Torn write protections: revocation errors authorize no deletion, malformed records remain protected, and reader grace, retirement holds, fencing, and `Defer` remain in place. No dependency, unsafe-code, authentication, transport, or tenant-isolation change was found.

For §14.6–§14.7, the new regressions cover fresh and previously read leases, including a writer clock fixed at zero (`crates/custodian/tests/gc_expired_lease_race.rs:195`), interrupted deletion and unknown commit outcomes (`crates/custodian/tests/gc_expired_lease_race.rs:759`, `crates/custodian/tests/gc_expired_lease_race.rs:815`). Seeded races assert that successful publication or renewal retains every fragment and verify both outcomes are reached (`crates/dst/tests/custodian.rs:8700`, `crates/dst/tests/custodian.rs:8745`).

Frozen evidence: `C4-verify.log` reports all 13 new tests passing and 10 failing without the fix; `C4-ci.log` reports the new DST properties and existing GC protection tests passing. The overall gate remains failed at `crates/dst/tests/network.rs:2122`, whose reachability assertion requires a renewal to land after fragment deletion—the sequence the new revocation prevents. Diff coverage was not measured. This was a reading-only review; no build or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: C4 Wyrd gate: cargo xtask ci \(fmt/clippy/build/test/deny/conformance\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | The C4-ci gate is red because an existing DST test, \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\`, requires a renewal to commit after GC deletes a fragment, which is the #557 defect this fix removes; the brief forbids editing existing tests to make them pass. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci\); check-review T5; advisory adversary; advisory code-review; advisory security-review; build-notes |
| HUMAN | P2 | C4 diff coverage is unverifiable: llvm-cov stopped on the same legacy \`network.rs:2122\` panic, so coverage of the changed lines was never measured. | crates/dst/tests/network.rs:2122 | C4 diff coverage \(C4-diff-cov\) |
| HUMAN | P2 | On TiKV, GC now writes the \`pending:\` entry of a just-committed object, so the writer's release can conflict and a PUT whose object is published and whole can be answered with an error. | crates/custodian/src/gc.rs:538 | deferred finding from an earlier round; build-notes |
| IMPL | P3 | Operator-facing comments in crates/server still say an armed Reclaim lets a writer commit over missing bytes, which is no longer true after this patch. | crates/server/src/custodian.rs:648 | advisory adversary; build-notes |
| IMPL | P3 | A doc comment in an existing test, buffered\_lease\_renewal.rs, makes the same now-false claim about Reclaim. | crates/core/tests/buffered\_lease\_renewal.rs:498 | build-notes |
| IMPL | P3 | Threat model §14.5/§14.7 \(Premature GC\) does not describe the new revoke-to-expiry-0 step or link its regression tests. | docs/design/architecture/14-threat-model.md:103 | advisory security-review |
| IMPL | P3 | \`write::sweep\_expired\_leases\` would delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a half-reclaimed chunk. | crates/core/src/write.rs | build-notes; advisory adversary |
| IMPL | P3 | Tier-1 disk-fault and Tier-2 kill/reconstruct observation of the new reclamation ordering is recommended once the test-policy conflict is settled. | — | check-review |

Proposed follow-up issues (IMPL P3):

* Update stale Reclaim 'commit over missing bytes' comments in server custodian.rs and custodian\_role.rs
* Refresh stale Reclaim comment in buffered\_lease\_renewal.rs after #557
* Document GC lease revocation in threat model §14.5/§14.7
* Make sweep\_expired\_leases respect GC-revoked pending entries
* Run Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns on #557 revoke-then-reclaim GC

Notes: The new gc\_expired\_lease\_race.rs suite goes red to green \(C4-verify\), and the new DST property passes, but \`cargo xtask ci\` is red, so the brief's criterion is not met. The only failure is the legacy network.rs:2122 assertion, which demands the defect. Iterations 1–3 rebuilt against this same red gate without effect, and another rebuild cannot clear it. If the routing code rebuilds automatically on the red gating gate, that round is wasted: the human should decide on the network.rs exception, for which the build-notes appendix proposes a stricter assertion that has been verified green. The earlier deferred T5 items in §6 all duplicate that one decision. The Validation row's scope caveats \(mixed-clock producers keep Defer; #1276 and late fragments remain excluded\) are the standing sign-off reminder. Revoking an expired lease even when its chunk is kept is a defensible choice the patch already makes, so it is not listed.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Authorize a narrow exception to the ban on editing existing tests so the legacy reachability expectation can be updated while retaining successful-renewal and fail-closed coverage — it currently requires the unsafe ordering this fix must eliminate (`brief.md:70`, `crates/dst/tests/network.rs:2094`, `crates/dst/tests/network.rs:2122`).
- [ ] Validation — fitness-to-purpose — Accept the opt-in Reclaim behavior and its stated scope for the intended deployment — mixed-clock producers still require the default Defer policy, and streaming renewal rechecks plus fragments arriving after reclamation remain excluded (`brief.md:93`, `crates/custodian/src/gc.rs:440`, `docs/design/architecture/06-runtime-view.md:22`).
- [ ] **The brief's criteria contradict each other, so C4-ci stays red for any correct fix.** `crates/dst/tests/network.rs:2122-2125` (`the_brink_leg_reaches_every_outcome_of_the_race`) asserts `reclaimed_first >= 1`: in some seed, GC must have deleted a fragment of the object *before* a late renewal of its leases commits. That is the #557 defect.
- [ ] `crates/custodian/src/gc.rs:543` revokes expired leases before reclamation, making the existing reach assertion at `crates/dst/tests/network.rs:2122` incompatible with the fix: it requires a successful late renewal after GC has already deleted a fragment. The frozen `C4-ci` log shows this assertion failing on both attempts, and `C4-diff-cov` stops there too. The brief forbids changing existing tests, so updating this assertion needs an explicit scope decision. Preserve the late-renewal coverage before revocation, and check that renewals after revocation are refused; do not weaken the reclamation ordering to recover the old schedule.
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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FAILED (gating) — xtask: cargo test -p wyrd-dst (--cfg madsim): exited with exit status: 101. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 0 finding(s); brief revised: no (plan-advisory-*.md)
- (empty is the common case)
