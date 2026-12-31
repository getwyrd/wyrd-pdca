# Result — issue 1288 / published-write-answers-success

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a write that has taken effect can answer an error. Once the publishing commit lands, the
  write deletes its `pending:` entries in a second commit, `write::release`, and passes that commit's
  failure on with `?` (`crates/server/src/lib.rs:479-482`). A client told that its PUT or CopyObject
  failed may retry it over a later write. The same `?` follows the publishing commit in both functions
  behind `wyrd put`: `write_new_object` (`crates/core/src/write.rs:569`) and `write_new_object_placed`
  (`:641`).
- Success criterion: once the publishing commit has answered `Committed`, the write answers success,
  whatever happens to the removal of its pending entries. A new test,
  `crates/server/tests/published_write_release_fault.rs`, uses a metadata store that fails every commit
  that only deletes `pending:` keys:
  (a) a buffered PUT, a streaming PUT (new key and overwrite of each) and a CopyObject through
  `Gateway`, and `write_new_object` and `write_new_object_placed`, all answer success. The
  PUT and copy answers carry the same facts as with a healthy store, and the object reads back whole;
  (b) the same when the removal answers `CommitUnknownResult`, in both forms that error can take: the store
  did not apply the batch, and the store **did** apply it and then answered the error;
  (c) the failed removal is reported: one warning event per write, naming the key or the write, the number
  of entries whose removal was **attempted**, and the cause. It says that they may have been left behind.
  It does not say that they were, nor how many: after `CommitUnknownResult` nobody knows
  (`crates/traits/src/lib.rs:208-216`, `:243-250`). The text holds in both forms of (b);
  (d) entries left behind do no harm: the object is still readable, and an overwrite and a delete of it
  succeed afterwards;
  (e) a **publishing** commit that fails or loses still answers its error or conflict, exactly as today.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the answer of every write path that removes pending entries after a winning commit: the
  gateway's shared commit step and the two whole-write functions in core. `write::release` itself may
  keep reporting failure to callers that want to know. / out of scope: retrying the removal; how expired
  pending entries are removed. State the leftover's fate truthfully in the comment at the call. It costs no
  bytes: GC never reclaims a fragment a committed object names, and after a delete the grace mark
  outranks the expired lease (`crates/custodian/src/gc.rs:903-912`, `:945-957`). But nothing removes it
  while the object lives. Where the operator arms `--gc-expired-pending`, GC deletes the entry together
  with the chunk's last fragment (`gc.rs:671-682`); in the default deployment nothing ever does. A crash
  between the two commits leaves the same entry today, so this adds no new kind of leftover.
  **This is a partial fix of the issue, on purpose.** The issue also expects the entries to be "cleaned up
  later". #1301 (open) owns that: its first case is an object published by a writer that failed to release
  its leases, and it names #1288. It covers a custodian run with `--gc-expired-pending`; without the flag,
  the default, GC does not touch these entries by design (#557). Put `// deferred: #1301` at each site
  where the failed removal is reported, and name #1301 in the PR text.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 12 of 12 instrumentable changed lines executed (floor 80%); 12 of 61 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.83s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1288: published PUT, CopyObject, and core whole-object writes must retain success when pending-ledger release fails.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract distinguishes successful publication from cleanup failure and preserves publication errors; cleanup is explicitly separate work (brief.md:11, brief.md:41, brief.md:50). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining its test independently yields five failures after publication and two passing publication-error controls (reviewer-red.log:262, reviewer-red.log:307; crates/server/tests/published_write_release_fault.rs:491). |
| C3 Change | PASS | Client answers now remain authoritative across the gateway and both whole-write entry points, while other callers retain the fallible release API (crates/server/src/lib.rs:479; crates/core/src/write.rs:446, crates/core/src/write.rs:692, crates/core/src/write.rs:765). |
| C4 Verification (red→green) | PASS | Independent regression is five red → seven green; frozen full CI passes, while local full CI is limited by the snapshot's missing advisory gitlink (reviewer-red.log:307; reviewer-green.log:16; reviewer-ci.log:6304; gate-logs/C4-ci.log:6792). |
| C5 Causal adequacy | PASS | The false failure originates after publication; tests exercise both applied and unapplied ambiguous removals while preserving failed/conflicting publication outcomes (crates/server/tests/published_write_release_fault.rs:186, crates/server/tests/published_write_release_fault.rs:777; crates/core/src/write.rs:484). |
| T1 Structure | PASS | Shared response policy belongs in core and depends only on MetadataStore; the gateway preserves the existing dependency direction (crates/core/src/write.rs:479; crates/server/src/lib.rs:482). |
| T2 Shape | PASS | Scope stays within response semantics, one standalone regression file, and current architecture documentation; no persisted or wire format changes are introduced (patch.diff:131; docs/design/architecture/05-building-block-view.md:309; docs/design/architecture/06-runtime-view.md:36). |
| T3 Runtime | PASS | The exercised fault matrix preserves object bytes and response metadata, and retained entries permit subsequent read, overwrite, and delete; cleanup remains one attempt (crates/server/tests/published_write_release_fault.rs:474, crates/server/tests/published_write_release_fault.rs:730; reviewer-green.log:8). |
| T4 Contribution | NEEDS-HUMAN | Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote/history evidence to substantiate the brief's clearance (reviewer-prior-art.log:9, reviewer-prior-art.log:18, reviewer-prior-art.log:22; brief.md:63). |
| T5 Judgment | NEEDS-HUMAN [impl] | Fixture teardown must stop its S3 helper — World drops its temporary directory without stopping the detached serving task, violating the standing abort-on-drop rule (crates/server/tests/published_write_release_fault.rs:322, crates/server/tests/published_write_release_fault.rs:380; AGENTS.md:198). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the response-only delivery and its operational scope — closing #1288 leaves cleanup assigned to #1301 and retained entries in default deployments; the tracked #1314 race is unchanged (brief.md:50, brief.md:74; docs/design/architecture/06-runtime-view.md:36). |

The response correction is supported by independent execution; one test-fixture lifecycle defect remains for the builder. Human sign-off must settle fitness and the unconfirmed prior-art clearance. This review is advisory.

The fixture defect is the single concern behind both entries in the frozen batch-review FAIL. `World` owns its temporary directory but retains no task handle (`crates/server/tests/published_write_release_fault.rs:322`). Its discarded `tokio::spawn` handle leaves the S3 serve future detached (`:380`); that future serves until stopped (`crates/gateway-s3/src/lib.rs:345`). Dropping `World` therefore removes the directory without aborting the helper. Retain the handle and abort it on fixture drop, including unwinding. Runtime teardown eventually cancels it, but the explicit fixture-lifecycle convention still requires abort-on-drop (`AGENTS.md:198`). This is one builder-fixable test concern, not two production defects (`gate-logs/T4-batch-review.log:13`).

Evidence and gate adjudication:

- **C4-verify — PASS, independently reproduced.** The identical command, `cargo test --offline --locked -p wyrd-server --test published_write_release_fault`, ran against the real Rust toolchain, in-memory redb and loopback S3 fixture. The new test was retained while the tracked fix was stashed: five tests failed and the two publication-error controls passed. With the stash restored, all seven passed (`reviewer-red.log:262`, `reviewer-red.log:307`, `reviewer-green.log:7`). These results match `gate-logs/C4-verify.log:14` and `:62`.
- **C4-ci — frozen PASS; independent rerun has a target-state caveat.** Ran `CARGO_NET_OFFLINE=true WYRD_TIKV_TOOLCHAIN=1 cargo xtask ci`, with Cargo caches, build output and temporary files inside this review directory. Formatting, docs lint/render, clippy, build, conformance, statics and the DST checks passed. The run exited 1 because the disposable snapshot omits the `.github/advisory-db` gitlink: its index assertion fails and advisory preparation cannot proceed (`reviewer-ci.log:5344`, `:5571`, `:6304`; `xtask/tests/advisory_db.rs:65`). Both `git ls-files -s` and `git ls-tree HEAD` returned no entry for that path. The frozen log actually shows the index test passing, the pinned database being loaded, the dependency audits succeeding, and full CI completion (`gate-logs/C4-ci.log:5533`, `:6014`, `:6037`, `:6056`, `:6059`, `:6792`). The independent full-CI run is not claimed green, and its snapshot limitation is not attributed to this patch.
- **host-tikv — PASS.** Both feature-check commands completed in the independent CI run (`reviewer-ci.log:5358`, `:5465`, `:5564`), consistent with the frozen compile evidence (`gate-logs/host-tikv.log:114`, `:213`). This is compile evidence, not a live TiKV deployment test.
- **C4-diff-cov — PASS on frozen evidence.** The instance-scoped wrapper was not rerun. Its log shows 12/12 instrumentable changed lines executed, with 49 other changed lines unscored and 886 tests passing; it does not establish coverage of all 61 changed lines (`gate-logs/C4-diff-cov.log:1160`, `:1173`).
- **T4-batch-review — FAIL confirmed, deduplicated and routed to T5 [impl].** Both logged entries concern the same discarded server handle; source inspection confirms the defect described above (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution — N/A.** Publication artifacts are intentionally absent at Check; the substantive audit runs at publish (`gate-logs/T4-contribution.log:10`). Their absence creates no human action here.
- **C5-mutants — pending.** The input schedules this scan for the settled round; no mutation result is claimed (`check-gates.json:69`).

The revised leftover-entry description is grounded in the target. GC removes the pending entry only after reclaiming eligible fragments and finding none still held (`crates/custodian/src/gc.rs:674`); restore skips marking chunks present in the pending ledger (`crates/custodian/src/restore.rs:859`). The known move race already carries `deferred: #1314` (`crates/custodian/src/gc.rs:990`). Cleanup #1301 and that race remain settled deferrals, not renewed implementation findings. The new empty-plan branch handles valid zero-chunk input; the C5 capability-probe/load-time-guard trigger does not apply (`crates/core/src/write.rs:479`).

Prior-art investigation is incomplete for a concrete reason: path-filtered history across all five affected files returns only the synthetic base commit, and the target has neither remote refs nor a remote URL (`reviewer-prior-art.log:9`, `:18`, `:22`). The brief reports a prior search, but supplies no merged or closed/rejected history output (`brief.md:63`). Human clearance needs that path-based evidence.

All repository citations refer to the supplied `$PDCA_TARGET`; log and brief citations refer to this review directory. Final `git diff --check` and reverse-application checks passed, and the original four modified files plus the single new test remain unchanged. No implementation edits were made.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1288, round 2

**Result:** I could not refute the fix against the brief's success criterion. The red→green proof
reproduces. Two findings remain: one false sentence in the living doc, and one case the patch leaves
open (a removal that never answers).

## Findings

- NEEDS-HUMAN [impl] — `docs/design/architecture/06-runtime-view.md:36` claims too much: "Once its commit has **landed**, a PUT or a CopyObject answers success, whatever happens afterwards". **Failing case:** the publishing commit is applied and the store answers `CommitUnknownResult`. The write then answers an error although its commit landed. I ran this in a scratch copy, with the store wrapper applying the publishing batch and then returning the error: the streaming PUT answered `Err`, the object read back, 3 `pending:` entries stayed, and no warning was logged. The behaviour itself is what the brief asks for in (e). The sentence is what is wrong, because it promises that #1288's symptom is gone where it can still occur. The brief's own wording is right: "once the publishing commit has **answered** `Committed`". Say that, and add that a publishing commit whose outcome is unknown still answers its error, even if it landed. The patch's test leaves this case out: `Publishing::Unknown` is only the "Not applied" form (`crates/server/tests/published_write_release_fault.rs:94-95`), while the removal is tested in both forms (`:74-77`). A `Publishing` variant that applies the batch and then answers the error would pin it.

- NEEDS-HUMAN [human] — `crates/core/src/write.rs:484` (called at `:694`, `:767` and `crates/server/src/lib.rs:482`): the write still waits for the removal before it answers, so a removal that does not answer withholds the success. **Failing case:** the publishing commit lands and the store then stops answering. In a scratch run with a removal commit that never completes, neither a streaming PUT through `Gateway` nor an S3 `PutObject` had answered after 3 s. Both objects were readable, both writes' entries stayed, and nothing was logged. The S3 client had given up by then, so criterion (c)'s warning was missing too. In production the wait is limited by the store's own deadline, which is 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client whose timeout is shorter than that sees a failure and may retry over a later write, which is the harm #1288 describes. The wait is not new, and every removal fault in the patch's test answers at once, so the test does not show it. Decide whether "whatever happens to the removal" is meant to cover this. Closing it needs a shorter bound or a detached removal, and `core::write` is documented as runtime-agnostic (`crates/core/src/write.rs:30-32`), so it is a design choice and not a slip by the builder.

## The gate evidence

- **C4-verify holds.** I re-ran it in a scratch copy: 7 of 7 tests pass with the patch. With `write.rs` and `lib.rs` reverted, 5 fail and 2 pass. The 5 fail on the injected error with the object already published, and the 2 that pass are the (e) legs, as the brief predicts. The tests drive the real `Gateway`, the S3 front door and the two core functions, not a copy of them.
- **The red `T4-batch-review` row is not evidence against the fix.** Both blocking items are the same remark about the discarded server handle at `crates/server/tests/published_write_release_fault.rs:380`. Each `#[tokio::test]` owns its runtime, and dropping that runtime at the end of the test aborts the task, so nothing outlives the test. Existing tests discard the handle in the same way (`crates/server/tests/s3_copy_object.rs:95`, `crates/server/tests/s3_object_metadata.rs:74`). The row still gates, so it has to be fixed or rejected with a reason.
- **`C5-mutants` is still pending**, so no gate result covers mutants yet. I tried three by hand and the new test caught each: the empty-plan guard removed (`crates/core/src/write.rs:481`), `write_new_object_placed` put back to `release(..).await?` (`:767`), and the removal skipped but still reported (`:484`).

## Attempted and not refuted

- **A removal that answers `Ok(Conflict)` and is dropped silently.** `release` discards the `CommitOutcome` (`crates/core/src/write.rs:447`). The removal batch has no preconditions, and both distributed backends document that such a batch never answers `Conflict` (`crates/metadata-tikv/src/lib.rs:915-919`, `crates/metadata-fdb/src/lib.rs:17-18`).
- **Another fallible step after the commit.** I found none on the paths in scope. `commit_written` returns directly, both of its callers only build their answer (`crates/server/src/lib.rs:354`, `:724`), and `copy_result` cannot fail (`crates/gateway-s3/src/copy.rs`).
- **The rewritten account of a leftover entry** (`crates/core/src/write.rs:463-478`), which was the reason for the last rebuild. I checked it against the revocation (`crates/custodian/src/gc.rs:2214-2253`), the entry's deletion (`:680-684`), the reclaim arms in `Sweep::judge`, and the post-restore pass (`crates/custodian/src/restore.rs:855-862`). It matches the code.
- **Harm to a live object under `--gc-expired-pending`.** The patch states this hazard, and it is already deferred in code to #1314 (`crates/custodian/src/gc.rs:990`), so I do not raise it again.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/published_write_release_fault.rs:380`: Retain the spawned S3 server's `JoinHandle` in `World` and abort it in `Drop`. Discarding the handle detaches the indefinitely running server, so dropping `World` removes its temporary chunk directory while leaving the listener and gateway alive until runtime teardown. This violates the rubric's requirement to abort spawned helper tasks on drop. The existing fixture at `crates/server/tests/s3_key_length_limit.rs:118` provides the pattern. Both entries in the frozen T4 batch-review log describe this same issue; count it once.

No additional correctness findings or actionable reuse, simplification, or efficiency findings in this diff. Validation uses the frozen gate evidence: CI passed; the regression suite passed all seven tests with the fix and failed five without it. No gates were re-run and the target source was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, pending leases, fragment integrity and event log. Boundaries: client → L1 gateway → L4 metadata; custodian → D servers indirectly through retained pending entries.

No security findings. No adverse security effect identified in this diff.

- `crates/core/src/write.rs:692`, `crates/core/src/write.rs:765`, `crates/server/src/lib.rs:479`: cleanup errors are suppressed only after `Committed`. Publication errors, conflicts, lease checks and namespace preconditions remain intact; the patch does not weaken **§14.5 Torn write / half-commit observable** (ADR-0015). `crates/server/tests/published_write_release_fault.rs:778` explicitly preserves publication-error/conflict handling and the prior object's bytes.
- `crates/core/src/write.rs:484`: failed cleanup leaves the same ledger state as the existing failure/crash path. GC authority, grace and clock rules are unchanged (**§14.5 Premature GC; Clock skew**). Cleanup is explicitly deferred to #1301; the documented #1314 race is pre-existing. The unchanged abuse assertions still reject hybrid publication (`crates/dst/tests/commit_ambiguity.rs:162`) and referenced-fragment reclamation (`crates/custodian/tests/gc.rs:348`), as required by **§14.6–§14.7**.
- `crates/core/src/write.rs:486`: the warning records object identity, attempted removals and the store error through existing provider-side diagnostics. S3 already records the request path (`crates/gateway-s3/src/lib.rs:494`) and backend errors. No new credential/content exposure or recipient boundary was identified (**§14.4 Information disclosure; §14.8 Single-provider operator trust**).

Reading review only; no builds or tests run. Frozen C4 evidence reports all seven new tests passing and five failing without the fix. No dependencies, features, CI actions or unsafe code are added.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batch review is red: the test fixture discards the spawned S3 server's JoinHandle, so dropping \`World\` deletes its temp directory while the helper task keeps running. | crates/server/tests/published\_write\_release\_fault.rs:380 | T4-batch-review \(gate\); also check-review T5 and check-advisory-code-review \(same issue, counted once\) |
| DESIGN | P1 | The write still awaits the pending-entry removal before it answers, so a removal commit that hangs withholds the success until the store's deadline \(50 s on TiKV, 10 s on FDB\), and no warning is logged. | crates/core/src/write.rs:484 | check-advisory-adversary |
| IMPL | P2 | The living doc says a write answers success once its commit has 'landed', but a publishing commit that lands and then answers CommitUnknownResult still answers an error, and the test does not cover that apply-then-error publishing case. | docs/design/architecture/06-runtime-view.md:36 | check-advisory-adversary |
| HUMAN | P2 | Prior-art clearance is unverified: the one-commit synthetic snapshot has no history or remote, so path-based merged and closed/rejected searches across the five affected files cannot be confirmed. | brief.md:63 | check-review T4 Contribution; also the deferred T5 item from an earlier round \(same concern\) |
| HUMAN | P2 | Closing #1288 with this patch is a deliberate partial fix: cleanup of leftover pending entries is left to #1301 \(never done without \`--gc-expired-pending\`\), and leftovers still expose live objects to the #1314 move race where GC is armed. | brief.md:40-46 | open-items §6 \(plan-review finding\); build-notes.md 'For the human at sign-off' |

Notes: The fix itself is independently reproduced: 5 tests red without it and 7 green with it, \`cargo xtask ci\` passes, and the adversary could not refute it against criteria \(a\)–\(e\). The red T4 row is only the fixture-lifecycle convention. The adversary argues the runtime drop already aborts the task, so the builder may record-reject it with a reason instead of fixing it, though AGENTS.md:198 favours fixing it. The plan-review finding that the warning treats an unknown outcome as confirmed leftovers is resolved: brief \(c\) was revised, and the patch's \`entries\_attempted\` / 'may have been left behind' wording and both CommitUnknownResult forms are tested. The build notes report that two statements in the brief's own Scope are false where \`--gc-expired-pending\` is armed: 'nothing removes it while the object lives' and 'it costs no bytes'. The patch's text states the correct account, but the brief should be corrected. C5 mutants is pending and the contribution check is deferred to publish. The PR text must name #1301 and should name #1314.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote/history evidence to substantiate the brief's clearance (reviewer-prior-art.log:9, reviewer-prior-art.log:18, reviewer-prior-art.log:22; brief.md:63).
- [ ] T5 Judgment — Fixture teardown must stop its S3 helper — World drops its temporary directory without stopping the detached serving task, violating the standing abort-on-drop rule (crates/server/tests/published_write_release_fault.rs:322, crates/server/tests/published_write_release_fault.rs:380; AGENTS.md:198).
- [ ] Validation — fitness-to-purpose — Accept the response-only delivery and its operational scope — closing #1288 leaves cleanup assigned to #1301 and retained entries in default deployments; the tracked #1314 race is unchanged (brief.md:50, brief.md:74; docs/design/architecture/06-runtime-view.md:36).
- [ ] `docs/design/architecture/06-runtime-view.md:36` claims too much: "Once its commit has **landed**, a PUT or a CopyObject answers success, whatever happens afterwards". **Failing case:** the publishing commit is applied and the store answers `CommitUnknownResult`. The write then answers an error although its commit landed. I ran this in a scratch copy, with the store wrapper applying the publishing batch and then returning the error: the streaming PUT answered `Err`, the object read back, 3 `pending:` entries stayed, and no warning was logged. The behaviour itself is what the brief asks for in (e). The sentence is what is wrong, because it promises that #1288's symptom is gone where it can still occur. The brief's own wording is right: "once the publishing commit has **answered** `Committed`". Say that, and add that a publishing commit whose outcome is unknown still answers its error, even if it landed. The patch's test leaves this case out: `Publishing::Unknown` is only the "Not applied" form (`crates/server/tests/published_write_release_fault.rs:94-95`), while the removal is tested in both forms (`:74-77`). A `Publishing` variant that applies the batch and then answers the error would pin it.
- [ ] `crates/core/src/write.rs:484` (called at `:694`, `:767` and `crates/server/src/lib.rs:482`): the write still waits for the removal before it answers, so a removal that does not answer withholds the success. **Failing case:** the publishing commit lands and the store then stops answering. In a scratch run with a removal commit that never completes, neither a streaming PUT through `Gateway` nor an S3 `PutObject` had answered after 3 s. Both objects were readable, both writes' entries stayed, and nothing was logged. The S3 client had given up by then, so criterion (c)'s warning was missing too. In production the wait is limited by the store's own deadline, which is 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client whose timeout is shorter than that sees a failure and may retry over a later write, which is the harm #1288 describes. The wait is not new, and every removal fault in the patch's test answers at once, so the test does not show it. Decide whether "whatever happens to the removal" is meant to cover this. Closing it needs a shorter bound or a detached removal, and `core::write` is documented as runtime-agnostic (`crates/core/src/write.rs:30-32`), so it is a design choice and not a slip by the builder.
- [ ] `crates/server/tests/published_write_release_fault.rs:380`: Retain the spawned S3 server's `JoinHandle` in `World` and abort it in `Drop`. Discarding the handle detaches the indefinitely running server, so dropping `World` removes its temporary chunk directory while leaving the listener and gateway alive until runtime teardown. This violates the rubric's requirement to abort spawned helper tasks on drop. The existing fixture at `crates/server/tests/s3_key_length_limit.rs:118` provides the pattern. Both entries in the frozen T4 batch-review log describe this same issue; count it once.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- [ ] **The warning criterion treats an unknown cleanup outcome as confirmed leftovers.** `brief.md:18-20` requires the same behavior for `CommitUnknownResult` and a warning reporting the leftover entries and their count. But the target contract explicitly says the batch “may or may not have been applied” (`crates/traits/src/lib.rs:208-216`), and it can even apply after the error returns (`:243-250`). Release submits the pending-key deletes as that batch (`crates/core/src/metadata/pending.rs:196-204`). A wrapper that only refuses the batch cannot verify the applied-but-unacknowledged case; a warning asserting that all entries remain would be false there. Revise the criterion to report cleanup uncertainty and the number of entries attempted, and require both apply-then-error and refuse-without-applying cases to return the published write's success without asserting a known residual count.
- [ ] **The scope leaves an explicit tracker requirement unresolved without a tracked disposition.** The expected behavior in `notes.json:1` is: “A published write answers success. The pending entries left behind are reported and cleaned up later.” `brief.md:40-46` excludes cleanup and acknowledges that nothing removes these entries while the object lives or in the default deployment. The target confirms that gap: deployment defaults to `ExpiredPendingPolicy::Defer` (`crates/server/src/cli/custodian_role.rs:184-187`); GC removes a pending entry only after reclaiming bytes of its chunk (`crates/custodian/src/gc.rs:672-680`), while referenced fragments are protected (`:850-864`). Read/overwrite/delete assertions in `brief.md:21-22` do not establish eventual entry cleanup. Preserve the single-fix scope by explicitly identifying this as a partial resolution and assigning the cleanup requirement to a concrete follow-up for human acceptance, or revise the scope and criterion to provide and verify that cleanup. Merely documenting the permanent residue does not fulfill the recorded expectation.
- [ ] T5 Judgment — Confirm merged-history and closed/rejected prior-art searches by affected file path — the one-commit snapshot cannot substantiate the brief’s assertion, so prior rejection or superseding work remains unverified (`brief.md:63`; `pdca-reviewer-1288-scratch/source-checks.log:11`).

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote/history evidence to substantiate the brief's clearance (reviewer-prior-art.log:9, reviewer-prior-art.log:18, reviewer-prior-art.log:22; brief.md:63).; T5 Judgment — Fixture teardown must stop its S3 helper — World drops its temporary directory without stopping the detached serving task, violating the standing abort-on-drop rule (crates/server/tests/published_write_release_fault.rs:322, crates/server/tests/published_write_release_fault.rs:380; AGENTS.md:198).; `docs/design/architecture/06-runtime-view.md:36` claims too much: "Once its commit has **landed**, a PUT or a CopyObject answers success, whatever happens afterwards". **Failing case:** the publishing commit is applied and the store answers `CommitUnknownResult`. The write then answers an error although its commit landed. I ran this in a scratch copy, with the store wrapper applying the publishing batch and then returning the error: the streaming PUT answered `Err`, the object read back, 3 `pending:` entries stayed, and no warning was logged. The behaviour itself is what the brief asks for in (e). The sentence is what is wrong, because it promises that #1288's symptom is gone where it can still occur. The brief's own wording is right: "once the publishing commit has **answered** `Committed`". Say that, and add that a publishing commit whose outcome is unknown still answers its error, even if it landed. The patch's test leaves this case out: `Publishing::Unknown` is only the "Not applied" form (`crates/server/tests/published_write_release_fault.rs:94-95`), while the removal is tested in both forms (`:74-77`). A `Publishing` variant that applies the batch and then answers the error would pin it.; `crates/server/tests/published_write_release_fault.rs:380`: Retain the spawned S3 server's `JoinHandle` in `World` and abort it in `Drop`. Discarding the handle detaches the indefinitely running server, so dropping `World` removes its temporary chunk directory while leaving the listener and gateway alive until runtime teardown. This violates the rubric's requirement to abort spawned helper tasks on drop. The existing fixture at `crates/server/tests/s3_key_length_limit.rs:118` provides the pattern. Both entries in the frozen T4 batch-review log describe this same issue; count it once.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
