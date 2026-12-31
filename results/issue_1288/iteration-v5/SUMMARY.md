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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 16 of 16 instrumentable changed lines executed (floor 80%); 16 of 76 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.97s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1288 patch preserves write success after a confirmed publishing commit when pending-entry removal fails; no implementation defect was found, and acceptance of the deliberately partial scope remains a human decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract distinguishes confirmed publication from failed or unknown publication, with cleanup explicitly deferred; the required outcomes are falsifiable (`brief.md:11`, `brief.md:50`, `docs/design/architecture/06-runtime-view.md:36`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the production fix while retaining its test produced five assertion failures after publication; both publishing-failure controls remained green (`reviewer-red.log:22`, `reviewer-red.log:54`). |
| C3 Change | PASS | All three in-scope post-publication paths preserve the committed result; the patch adds only the specified regression test under `tests/` (`crates/core/src/write.rs:703`, `crates/core/src/write.rs:776`, `crates/server/src/lib.rs:483`). |
| C4 Verification (red→green) | PASS | Independent restore produced seven passing tests after five pre-fix failures; frozen full CI passed, while the independent full replay has the target-copy caveat below (`reviewer-green-restored.log:18`, `gate-logs/C4-ci.log:6792`, `reviewer-ci.log:5348`). |
| C5 Causal adequacy | PASS | The secondary cleanup error can no longer override confirmed publication; applied and unapplied unknown outcomes are exercised, with no capability-probe workaround (`crates/core/src/write.rs:488`, `crates/server/tests/published_write_release_fault.rs:232`). |
| T1 Structure | PASS | Shared response policy stays behind the existing metadata trait seam, and callers needing cleanup errors retain the lower-level operation (`crates/core/src/write.rs:446`, `crates/core/src/write.rs:483`). |
| T2 Shape | PASS | The change stays within response handling, its regression coverage, and living documentation; independent formatting and documentation checks passed (`docs/design/architecture/05-building-block-view.md:309`, `reviewer-ci.log:7`, `reviewer-ci.log:24`). |
| T3 Runtime | PASS | Cleanup retains one awaited attempt and the existing backend-dependent wait; tests bound execution and abort their serving helper on drop (`crates/core/src/write.rs:457`, `crates/server/tests/published_write_release_fault.rs:394`, `crates/server/tests/published_write_release_fault.rs:600`). |
| T4 Contribution | PASS | History was checked by all five affected paths and against all 31 closed/unmerged PRs; no equivalent rejected fix was found, and the frozen batch review is clean (`reviewer-prior-art-remote.log:258`, `reviewer-prior-art-remote.log:291`, `gate-logs/T4-batch-review.log:13`). |
| T5 Judgment | PASS | Warning evidence distinguishes attempted removals from uncertain leftovers, and publishing errors remain errors even when applied; the known cleanup deferral is settled (`crates/core/src/write.rs:492`, `crates/core/src/write.rs:497`, `crates/server/tests/published_write_release_fault.rs:896`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept this response-correctness slice as sufficient for #1288 — default deployments retain leftover entries, cleanup belongs to #1301, and the documented #1314 GC interaction remains outside this patch (`brief.md:74`, `docs/design/architecture/06-runtime-view.md:38`). |

Source citations are relative to `$PDCA_TARGET`; evidence citations are relative to the review directory. The supplied patch applies exactly to the target, and stash/pop restored it unchanged (`reviewer-target-state.log:16`).

Independent verification used `cargo test --offline --locked -p wyrd-server --test published_write_release_fault`: five red assertions before the fix, seven green tests after restoration. These exercise buffered and streaming PUTs, overwrites, CopyObject, both core helpers, warning contents, subsequent reads/overwrites/deletes, and publishing-error controls. Both TiKV feature-clippy commands also passed (`reviewer-tikv.log:213`).

The full CI replay exited 1 because the disposable target lacks `.github/advisory-db` in both its pre-fix commit and index (`reviewer-target-state.log:4`). That causes the advisory-pin test and advisory-database preparation to fail (`reviewer-ci.log:5348`, `reviewer-ci.log:5366`); it is a target-copy limitation, not a patch defect. Formatting, docs, workspace lint/build, dependency-use scanning, conformance, statics, deployment guard, and the simulation suite passed. The original frozen log explicitly shows the missing-pin test passing, all dependency walls passing, and full CI completion (`gate-logs/C4-ci.log:5534`, `gate-logs/C4-ci.log:6037`, `gate-logs/C4-ci.log:6056`, `gate-logs/C4-ci.log:6059`, `gate-logs/C4-ci.log:6792`). Full green CI is therefore credited to that frozen run, not to the independent replay.

Additional gate adjudication:

- **C4-diff-cov: PASS from frozen evidence.** All 16 instrumentable changed lines executed; the remaining 60 changed production lines were unscored, not proven covered (`gate-logs/C4-diff-cov.log:1160`, `gate-logs/C4-diff-cov.log:1173`). The instance-scoped wrapper was not recreated.
- **T4-contribution: N/A.** Publication artifacts are intentionally absent; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants: pending, no result credited.** This row is scheduled for the settled round and supplies no executed mutation verdict (`check-gates.json:70`).

The prior-art investigation resolves the earlier evidence gap: complete current-path histories were retrieved from GitHub, and every closed/unmerged PR's filenames were compared. The only overlap, [PR #647](https://github.com/getwyrd/wyrd/pull/647), concerns segmented chunk maps and was closed for excessive scope; its overlapping changes do not handle release errors (`reviewer-prior-art-remote.log:291`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1288

I could not refute the fix. I found one comment that the patch makes false, in the file it edits.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:971-974`: the doc of `stream_write_data` is now wrong. It tells the caller to drive "phase 4 ([`release`]) exactly as the buffered path does". After this patch no write path in the tree does that: `write_new_object` (`:703`), `write_new_object_placed` (`:776`) and the gateway's shared commit step (`crates/server/src/lib.rs:483`) all call `release_published`. The new doc of `release` (`:444-445`) says the opposite of this one: a write that must answer its client goes through `release_published`. **Failing case:** a new front door follows this doc, calls `release(..).await?` after its commit, and answers an error for an object that exists, which is #1288 again. The effect today is on the comment only, since the one production caller is already right. Fix: name `release_published` there. This is the same kind of finding as round 3's, on another comment in the same file.

## Attempts that did not refute it

- **Red→green evidence.** I re-ran it in a scratch copy. With `write.rs` and `lib.rs` reverted, 5 of 7 tests fail, each because a published write answered the injected error (`crates/server/tests/published_write_release_fault.rs:570`, `:776`, `:807`). With the fix, 7 of 7 pass. The two (e) tests are green both ways, as the brief says. The tests drive the real `Gateway`, the S3 front door and the core functions; only the metadata store's answers are faked.
- **Weak assertions.** I made six wrong versions of the fix, and the new test caught each one: only `write_new_object_placed` reverted; the removal sent again after a failure; only the first cause logged; a wrong publication time answered; a message saying the entries "were" left; no early return for an empty object. The `C5-mutants` row is still `pending`, so this does not replace that sweep.
- **Flakiness**, because C5 failed in round 4 on an unmutated tree. The new test binary passed 150 runs with default threads, 60 with one thread, and 288 with 24 copies at once. `cargo test -p wyrd-core` with the fix exits 0 (879 passed). I did not find what failed in round 4.
- **A removal that fails without an error.** `release` drops the `CommitOutcome` (`crates/core/src/write.rs:447`), so an `Ok(Conflict)` would go unreported. The store contract rules it out: a batch without preconditions is never `Conflict` (`crates/traits/src/lib.rs:1969-1977`), and the TiKV and FoundationDB adapters say they follow that.
- **A write path the patch missed.** The only non-test callers of the removal are the three sites the patch changes. Nothing that can fail follows it in `stream_publish`, in the S3 copy handler (`crates/gateway-s3/src/copy.rs:247-250`) or in the CLI's `put`.
- **A warning nobody sees.** `wyrd put` installs the log subscriber before it dispatches (`crates/server/src/cli.rs:191`, `install_logging`), at level `info` by default, so the `wyrd.write` warning reaches stderr there too.
- **What the text says about a leftover entry** (`crates/core/src/write.rs:465-482`, `docs/design/architecture/06-runtime-view.md:36-38`). I checked each statement against `crates/custodian/src/gc.rs` (`reconcile`, `Sweep::judge`, `revoke_expired_leases`) and the pending-lease skip in `crates/custodian/src/restore.rs:855-862`. They hold.

## Known limits, not raised as findings

- **A slow removal still delays the answer.** The write waits for the removal as long as the store allows: by default 50 s on TiKV (`crates/metadata-tikv/src/lib.rs:175-181`), and 10 s per transaction on FoundationDB (`crates/metadata-fdb/src/lib.rs:383-397`). A client that gives up sooner may retry over a later write, which is the harm #1288 describes. The wait was there before the patch, the doc now states it, and relying on the store's own limit is this project's practice (`crates/custodian/src/gc.rs:2194-2196`), so I do not call it a defect.
- **The diagram that section 6.1 points to** still says "Crash 3→4 → custodian sweep" (`docs/design/architecture/diagrams/write-path-sequence.mermaid:22`). The patch corrected that same statement in `05-building-block-view.md:309`. The diagram's wording is older than this patch; it is worth one line if the docs are opened again.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the changed production paths, regression tests, and documentation against the read-only `$PDCA_TARGET`. Frozen gate evidence confirms `cargo xtask ci` passed, all seven regression tests passed (five fail with the production fix reverted), and all 16 instrumentable changed lines were exercised. Tests were not rerun during this review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, pending leases, fragments, and operational logs; boundaries: gateway (L1) → zonal metadata (L4), custodian/GC (indirect), and operator diagnostics (§14.1–§14.2).

No security findings. No adverse security effect or weakened defence identified in this diff.

- `crates/core/src/write.rs:701`, `crates/core/src/write.rs:774`, and `crates/server/src/lib.rs:480`: cleanup errors become non-fatal only after `Committed`. Publishing errors and conflicts still propagate; publication preconditions remain intact. The new tests preserve this distinction, including an applied publishing commit returning `CommitUnknownResult` (`crates/server/tests/published_write_release_fault.rs:861`, `crates/server/tests/published_write_release_fault.rs:913`). This preserves §14.5 **Torn write / half-commit observable** (ADR-0015).
- `crates/core/src/write.rs:488`: the helper calls the existing release operation; it changes no GC eligibility, lease expiry, fencing, or grace rule. Existing assertions still protect referenced and within-grace fragments (`crates/dst/tests/custodian.rs:1094`, `crates/dst/tests/custodian.rs:1118`), addressing §14.5 **Premature GC** and §14.6–§14.7 (ADR-0011). Cleanup #1301 and the existing GC race #1314 remain explicitly tracked (`docs/design/architecture/06-runtime-view.md:38`); they are not new findings here.
- `crates/core/src/write.rs:493`: the warning records the object name, attempted removals, and metadata error causes on the operator logging surface, consistent with existing request/error diagnostics (`crates/gateway-s3/src/lib.rs:494`, `crates/gateway-s3/src/error.rs:137`). No new credential, key-material, or object-body disclosure was identified (§14.4 **Information disclosure**). No dependency, build-script, or CI-action changes occur (§14.5 **Supply-chain compromise**).

Reading review only. Frozen `C4-ci` and `C4-verify` evidence reports the seven added tests passing, existing atomicity/GC checks passing, and five added tests failing without the fix. No build or test was run during this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | A published write still awaits the pending-entry removal before it answers. A removal that stalls withholds success until the store's own deadline \(50 s on TiKV, 10 s on FoundationDB\), so a client with a shorter timeout sees a failure and may retry. | crates/core/src/write.rs:484 | deferred findings \(earlier rounds, three duplicate entries\) |
| HUMAN | P2 | Closing #1288 with this patch accepts a deliberately partial fix. Leftover \`pending:\` entries are only cleaned up by #1301, and a default deployment \(no \`--gc-expired-pending\`\) never removes them. | brief.md:40-46 | open-items \(plan review\) / check-review Validation |
| IMPL | P3 | The doc of \`stream\_write\_data\` still tells callers to drive phase 4 with \`release\` as the buffered path does, but after this patch every write path calls \`release\_published\`, so the comment now contradicts the new doc of \`release\`. | crates/core/src/write.rs:971-974 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Point stream\_write\_data's phase-4 doc at release\_published instead of release

Notes: All gating gates pass; T4 batch review is clean; C5 mutants is pending and T4-contribution is deferred to publish. Two items in §6 look resolved this round and are left off the list. The earlier 'warning asserts confirmed leftovers' finding is resolved: the brief was revised and the patch's warning reports attempted removals as 'may have been left', tested in both unknown-result forms. The deferred prior-art finding is resolved: the reviewer checked remote history by all five paths and all 31 closed PRs \(T4 PASS\). The build notes add three points for the human. First, the brief's claim that 'no open PR touches these files' no longer holds, because #1416 \(issue 1274, already declared a conflict\) touches write.rs. Second, two of the brief's scope statements do not hold with \`--gc-expired-pending\` on \(see #1314\); the patch's text follows the code. Third, the mermaid write-path diagram still says 'Crash 3→4 → custodian sweep'. That wording predates the patch and is worth a line if the docs are reopened. The round has run 4 auto-iterations; the only build-level item left is a one-line doc fix, classified as a follow-up.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept this response-correctness slice as sufficient for #1288 — default deployments retain leftover entries, cleanup belongs to #1301, and the documented #1314 GC interaction remains outside this patch (`brief.md:74`, `docs/design/architecture/06-runtime-view.md:38`).
- [ ] `crates/core/src/write.rs:971-974`: the doc of `stream_write_data` is now wrong. It tells the caller to drive "phase 4 ([`release`]) exactly as the buffered path does". After this patch no write path in the tree does that: `write_new_object` (`:703`), `write_new_object_placed` (`:776`) and the gateway's shared commit step (`crates/server/src/lib.rs:483`) all call `release_published`. The new doc of `release` (`:444-445`) says the opposite of this one: a write that must answer its client goes through `release_published`. **Failing case:** a new front door follows this doc, calls `release(..).await?` after its commit, and answers an error for an object that exists, which is #1288 again. The effect today is on the comment only, since the one production caller is already right. Fix: name `release_published` there. This is the same kind of finding as round 3's, on another comment in the same file.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The warning criterion treats an unknown cleanup outcome as confirmed leftovers.** `brief.md:18-20` requires the same behavior for `CommitUnknownResult` and a warning reporting the leftover entries and their count. But the target contract explicitly says the batch “may or may not have been applied” (`crates/traits/src/lib.rs:208-216`), and it can even apply after the error returns (`:243-250`). Release submits the pending-key deletes as that batch (`crates/core/src/metadata/pending.rs:196-204`). A wrapper that only refuses the batch cannot verify the applied-but-unacknowledged case; a warning asserting that all entries remain would be false there. Revise the criterion to report cleanup uncertainty and the number of entries attempted, and require both apply-then-error and refuse-without-applying cases to return the published write's success without asserting a known residual count.
- [ ] **The scope leaves an explicit tracker requirement unresolved without a tracked disposition.** The expected behavior in `notes.json:1` is: “A published write answers success. The pending entries left behind are reported and cleaned up later.” `brief.md:40-46` excludes cleanup and acknowledges that nothing removes these entries while the object lives or in the default deployment. The target confirms that gap: deployment defaults to `ExpiredPendingPolicy::Defer` (`crates/server/src/cli/custodian_role.rs:184-187`); GC removes a pending entry only after reclaiming bytes of its chunk (`crates/custodian/src/gc.rs:672-680`), while referenced fragments are protected (`:850-864`). Read/overwrite/delete assertions in `brief.md:21-22` do not establish eventual entry cleanup. Preserve the single-fix scope by explicitly identifying this as a partial resolution and assigning the cleanup requirement to a concrete follow-up for human acceptance, or revise the scope and criterion to provide and verify that cleanup. Merely documenting the permanent residue does not fulfill the recorded expectation.
- [ ] T5 Judgment — Confirm merged-history and closed/rejected prior-art searches by affected file path — the one-commit snapshot cannot substantiate the brief’s assertion, so prior rejection or superseding work remains unverified (`brief.md:63`; `pdca-reviewer-1288-scratch/source-checks.log:11`).
- [ ] `crates/core/src/write.rs:484` (called at `:694`, `:767` and `crates/server/src/lib.rs:482`): the write still waits for the removal before it answers, so a removal that does not answer withholds the success. **Failing case:** the publishing commit lands and the store then stops answering. In a scratch run with a removal commit that never completes, neither a streaming PUT through `Gateway` nor an S3 `PutObject` had answered after 3 s. Both objects were readable, both writes' entries stayed, and nothing was logged. The S3 client had given up by then, so criterion (c)'s warning was missing too. In production the wait is limited by the store's own deadline, which is 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client whose timeout is shorter than that sees a failure and may retry over a later write, which is the harm #1288 describes. The wait is not new, and every removal fault in the patch's test answers at once, so the test does not show it. Decide whether "whatever happens to the removal" is meant to cover this. Closing it needs a shorter bound or a detached removal, and `core::write` is documented as runtime-agnostic (`crates/core/src/write.rs:30-32`), so it is a design choice and not a slip by the builder.
- [ ] `crates/core/src/write.rs:487`: a removal that never answers still keeps a published write from answering success. The success criterion says the write answers success "whatever happens to the removal", but the tests only cover removals that answer.
- [ ] `crates/core/src/write.rs:487`, `crates/server/src/lib.rs:483-484`: a removal that is **slow** rather than failed can still produce the symptom of #1288. The write awaits the removal before it answers. **Failing case:** on TiKV, the publishing commit answers `Committed`, then the region that holds the `pending:` keys loses its leader. The removal may take up to the store's 50 s default deadline (`crates/metadata-tikv/src/lib.rs:181`). An S3 client with a shorter read timeout, for example 30 s, gives up on a PUT that has landed and may send it again over a later write. This comes from reading the code; I did not run it on TiKV, and no test here covers a slow removal. It is not a regression: the base waited just as long. The patch says so openly (`docs/design/architecture/06-runtime-view.md:38`, "sets no limit of its own"). Decide whether that is acceptable for closing #1288, or whether a follow-up should bound the wait or answer first. It may repeat one of the three deferred findings, which I cannot see.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — `crates/core/src/write.rs:971-974`: the doc of `stream_write_data` is now wrong. It tells the caller to drive "phase 4 ([`release`]) exactly as the buffered path does". After this patch no write path in the tree does that: `write_new_object` (`:703`), `write_new_object_placed` (`:776`) and the gateway's shared commit step (`crates/server/src/lib.rs:483`) all call `release_published`. The new doc of `release` (`:444-445`) says the opposite of this one: a write that must answer its client goes through `release_published`. **Failing case:** a new front door follows this doc, calls `release(..).await?` after its commit, and answers an error for an object that exists, which is #1288 again. The effect today is on the comment only, since the one production caller is already right. Fix: name `release_published` there. This is the same kind of finding as round 3's, on another comment in the same file.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
