# Result — issue 1271 / bulk-delete-test-pins-absent-key-order

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `d2_a_bulk_delete_never_removes_from_a_bucket_created_again_while_it_runs`
  (`crates/server/tests/s3_bucket_delete.rs`, assertion `:2139`) fails now and then, and fails CI on
  unrelated PRs: `photos/absent-0` answers `NoSuchContainer` where the test expects `Ok(false)`.
  **The test is wrong, not the gateway.** An absent key makes the gateway read the container again
  before it answers (`Gateway::delete_pinned`, `crates/server/src/lib.rs:1012-1026`): still the pinned
  creation is `Ok(false)`, anything else is `NoSuchContainer`. That is the documented rule
  (`c135fc1`). The test holds only the removal of `photos/first`, then deletes and re-creates the
  bucket. Nothing makes the 15 absent keys finish that second read first, so on a busy machine some
  read the new bucket and correctly answer `NoSuchContainer`.
- Success criterion: the test deletes the bucket only once all 15 absent keys have finished
  reading the container again, observed at the store and never assumed from elapsed time. Shown by
  three runs recorded in `build-notes.md`, with commands and counts:
  (1) **forced, before the fix:** a temporary delay on the absent keys' second container read makes
  the unfixed test fail in most of 20 runs;
  (2) **forced, after the fix:** with the same delay, 0 of 20 fail;
  (3) **natural, after the fix, delay removed:** 0 of 300 runs of the whole test binary fail under
  `taskset -c 0,1`.
  Every assertion the test makes today is still made, with the same expected values.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: make this one test control the order its assertions depend on. The wait is bounded by the
  file's `DEADLINE`, and fails with a message naming what was missing, including when the bulk delete
  ends early. Correct the test's doc comment so it says why the absent keys answer `Ok(false)`. /
  out of scope: any production file; accepting either answer for an absent key, retries, `#[ignore]`,
  a fixed sleep, `--test-threads=1` or a smaller `FANOUT` (each hides the race or drops coverage); the
  other tests in the file. If Do finds a sibling test with the same gap, name it in `build-notes.md`
  and leave it.
  If the evidence shows the gateway wrong after all, stop and record it as NEEDS-HUMAN.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1271/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.82s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No patch defects found in #1271's fix for the flaky bulk-delete bucket-recreation test, which must finish all 15 absent-key rechecks before deleting the bucket.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required ordering, unchanged outcomes, bounded wait, and 20/20/300 verification criteria are explicit and match the gateway contract; `brief.md:17`, `target/crates/server/src/lib.rs:985`. |
| C2 Reproduction (red pre-fix) | PASS | Independently reproduced the reported absent-key mismatch in 20/20 pre-fix runs with delayed container rechecks; `pdca-reviewer-1271-runtime/forced-red.log:15`, `pdca-reviewer-1271-runtime/forced-red.log:445`. |
| C3 Change | PASS | The regression retains every original outcome and replacement-object assertion, with no production change or reduced fan-out; `target/crates/server/tests/s3_bucket_delete.rs:2128`, `target/crates/server/tests/s3_bucket_delete.rs:2191`, `patch.diff:1`. |
| C4 Verification (red→green) | PASS | The same delay yields 0/20 failures after the fix, and the uninstrumented binary yields 0/300; frozen full CI passed, while the independent full-CI attempt has the snapshot caveat below; `pdca-reviewer-1271-runtime/forced-green.log:145`, `pdca-reviewer-1271-runtime/natural-green.log:2105`, `gate-logs/C4-ci.log:6030`. |
| C5 Causal adequacy | PASS | The observed final read establishes the missing ordering: one initial pin plus 15 absent-key rechecks, with later keys blocked behind the held first removal; no capability fallback masks the cause; `target/crates/core/src/metadata.rs:243`, `target/crates/server/src/lib.rs:965`, `target/crates/server/tests/s3_bucket_delete.rs:2162`. |
| T1 Structure | PASS | Synchronization remains per-store test state; production traits, dependency direction, public contracts, and persisted data are unaffected; `target/crates/server/tests/s3_bucket_delete.rs:215`, `patch.diff:1`. |
| T2 Shape | PASS | Missing progress and premature task completion produce contextual failures within the existing deadline, consistent with the established gate helper; formatting and workspace Clippy passed; `target/crates/server/tests/s3_bucket_delete.rs:234`, `target/crates/server/tests/s3_bucket_delete.rs:278`. |
| T3 Runtime | PASS | The real gateway/redb test binary passed 300 runs on CPUs 0,1 with all 30 tests enabled, covering 9,000 test executions without the temporary delay; `pdca-reviewer-1271-runtime/natural-green.log:1`, `pdca-reviewer-1271-runtime/natural-green.log:2105`. |
| T4 Contribution | PASS | Independent affected-path history and closed/rejected-work checks confirm the prior-art account; the frozen three-pass review is clean, and contribution-artifact auditing is N/A until publish; `pdca-reviewer-1271-runtime/prior-art.json:2`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Exact absent-key outcomes and protection of the new bucket remain the oracle; no retries, sleeps, ignored tests, or production workaround weaken that coverage; `target/crates/server/tests/s3_bucket_delete.rs:2191`, `patch.diff:110`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the preserved bucket-recreation coverage as sufficient to close the CI-flakiness issue, acknowledging that full-CI confirmation uses the frozen original-worktree run because the disposable copy lacks its advisory-db gitlink; `brief.md:8`, `target/crates/server/tests/s3_bucket_delete.rs:2196`, `pdca-reviewer-1271-runtime/ci.log:4639`. |

No implementation defect was found. The independent forced comparison establishes the ordering defect and its correction; the natural stress run supports stability without changing the original assertions.

The full-CI re-run has a target-copy caveat, not a patch defect. Both `git ls-files --stage .github/advisory-db` and `git ls-tree HEAD .github/advisory-db` returned empty, so the missing gitlink predates this patch (`pdca-reviewer-1271-runtime/snapshot-check.log:1`). This makes the index test at `target/xtask/tests/advisory_db.rs:65` fail and prevents the pinned dependency audit (`pdca-reviewer-1271-runtime/ci.log:4639`, `pdca-reviewer-1271-runtime/ci.log:4658`). The frozen original-worktree log shows that same index test passing, the pinned dependency audit passing, and the whole gate completing successfully (`gate-logs/C4-ci.log:4862`, `gate-logs/C4-ci.log:5302`, `gate-logs/C4-ci.log:6030`). The independent run completed with exit 1 and exactly two failed checks, both caused by that missing gitlink; its remaining conformance, static checks, and simulation tests completed successfully (`pdca-reviewer-1271-runtime/ci.log:4659`, `pdca-reviewer-1271-runtime/ci.log:5332`). The local full-CI attempt is not reported as green.

The forced runs used Rust 1.96.0 and the real test binary. After stashing the fix, reviewer-only instrumentation delayed each bulk task's `bucket:photos` read after its initial pin by 300 ms. The same instrumentation ran after restoring the fix. Each leg ran the exact regression test 20 times on CPUs 0,1; the red failures were the expected `NoSuchContainer` versus `Ok(false)` mismatch. All instrumentation was then removed before the 300 whole-binary runs. The restored target diff equals the supplied `patch.diff` byte-for-byte (`pdca-reviewer-1271-runtime/inject-delay.py:1`, `pdca-reviewer-1271-runtime/repeat.py:1`, `pdca-reviewer-1271-runtime/snapshot-check.log:13`).

Other gate evidence was adjudicated within its actual limits:

- **C4-verify:** its frozen result is green-only, not a red→green demonstration; the independent runs above supply that demonstration (`gate-logs/C4-verify.log:374`).
- **C4-diff-cov — N/A:** there are no changed production Rust lines (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants — N/A for this test-only patch:** the row is pending for the settled round, not a completed mutation result; no production implementation changed (`check-gates.json:69`, `patch.diff:1`).
- **T4-batch-review:** the frozen log records three clean passes; no additional batch was commissioned (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** the PR description is absent by design; the substantive artifact audit runs at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS:** independently re-ran both specified feature-enabled Clippy commands successfully (`pdca-reviewer-1271-runtime/host-tikv.log:204`); the frozen log also contains successful compilation (`gate-logs/host-tikv.log:213`).

The prior-art investigation queried merged commits by `crates/server/tests/s3_bucket_delete.rs` and recovered `218dd48`, `6e45fc3`, `c135fc1`, and `3333bee`. The closed-PR page spans back before this file's introduction; none of its eight unmerged PRs changes the affected path. There are no open PRs, and closed issue #1283 explicitly duplicates #1271 (`pdca-reviewer-1271-runtime/prior-art.json:22`, `pdca-reviewer-1271-runtime/prior-art.json:79`). No prior rejection or tracked deferral was re-raised.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1271

**Verdict: attempted to refute the evidence, the fix and the gate verdicts; could not.** Nothing here needs a human decision or another build round. I re-ran everything below on scratch copies of `$PDCA_TARGET`; the forced delay was temporary code in those copies only.

## The evidence

- **Forced red→green reproduces.** I delayed only the bulk task's reads after its first by 300 ms, inside the store wrapper's `get` (`crates/server/tests/s3_bucket_delete.rs:412`). The unfixed failures are the reported one: `photos/absent-0` answers `NoSuchContainer` where `Ok(false)` is expected.

  | Read delayed | Unfixed, failed | Fixed, failed |
  |---|---|---|
  | `bucket:photos` | 20/20 | 0/20 |
  | `bucket-creation:photos` | 20/20 | 0/20 |
  | `bucket-deleting:photos`, before the read | 0/20 | 0/20 |
  | `bucket-deleting:photos`, after the read | 0/20 | 0/20 |

  The last two rows show no red on the unfixed test, so they are not proof of the fix. They only show the wait does not break when the fence read is slow.
- **Natural runs agree.** Whole test binary, two CPUs: unfixed 13 of 150 failed (`taskset -c 2,3`), fixed 0 of 300 failed (`taskset -c 0,1`).
- **The C4-verify `pass` is not evidence of the fix.** `gate-logs/C4-verify.log` says `PASS (green-only)`, as the brief predicted for a test-only change. The evidence is the forced runs above. `gate-logs/C4-ci.log:3924` shows the edited test ran and passed, and `:6030` shows `xtask ci: all checks passed`.

## The fix

- **Tried: the count of 16 is reached by some other read, so the wait returns early. Could not.** The count is one read up front plus 15 absent keys (`crates/server/tests/s3_bucket_delete.rs:2169`). `unlink` makes no bucket read before its commit (`crates/core/src/metadata/ops.rs:162`), and the held first key keeps the last two keys from starting. I read the count when the wait returned and again 500 ms later: exactly 16 both times, in 20 of 20 runs on two CPUs.
- **Tried: the count moves before an absent key's answer is settled. Could not.** The fence is the last of `read_name`'s three reads (`crates/core/src/metadata.rs:243-246`), and the counter moves only after the inner read returns.
- **Tried: the new wait hides a real gateway regression. Could not, for two mutants.**
  - Removing under no pin (`crates/server/src/lib.rs:985`) still fails, on `photos/last`: `Ok(true)` instead of `NoSuchContainer`.
  - Skipping the absent key's second read (`crates/server/src/lib.rs:989`) fails after 30 s with `1 of 16 reads of bucket-deleting:photos finished, and no more within 30s`. That also exercises the deadline message.
- **Not exercised: the "it ended first" branch** of `until_fence_reads` (`crates/server/tests/s3_bucket_delete.rs:278-296`). By reading, it is sound: the held first removal means the bulk delete can end there only by panicking, and the branch then prints the join error.
- **Scope and assertions hold.** The diff touches one test file, removes or loosens no assertion, and adds no sleep, retry, `#[ignore]` or smaller `FANOUT`.

## Notes, no action needed

- The wait counts fence reads in total, not per key. If the gateway later reads the fence once more before the held commit, the wait could return one absent key early and the rare failure could come back. The comment above the wait states the assumption, and it is true of today's code.
- The `fence_reads` field doc (`crates/server/tests/s3_bucket_delete.rs:218-221`) says each counted read is a whole read of the bucket. That holds for a gateway pinning `photos`, which is all this test counts. DeleteBucket also reads the fence directly (`crates/server/src/container_delete.rs:130`), so a future user of the counter should not rely on that sentence across a delete.

## Not checked

- `build-notes.md` is withheld from this review, so I did not confirm that it records the brief's three runs, or names any sibling test with the same gap.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues. In `crates/server/tests/s3_bucket_delete.rs:412`, the counter advances after the fence value is captured; at `crates/server/tests/s3_bucket_delete.rs:2167`, the wait accounts for the initial pin and all 15 absent-key rechecks while the first removal remains held. The wait at `crates/server/tests/s3_bucket_delete.rs:278` handles early task completion and the existing deadline. All original outcome assertions remain intact.

Validation: inspected the target source and frozen gate evidence. `gate-logs/C4-ci.log` records all 30 tests in this binary passing and the complete CI gate passing. No tests were rerun; C4-verify provides green-only evidence, as expected for this test-only patch.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (§14.1); boundaries: gateway (L1) → metadata commit authority (§14.2), exercised through test coverage only.

- No security findings; this test-only diff has no production security effect. The counter at `crates/server/tests/s3_bucket_delete.rs:412` observes completed fence reads while preserving the underlying result. The bounded wait at `crates/server/tests/s3_bucket_delete.rs:278`, used before bucket deletion at `crates/server/tests/s3_bucket_delete.rs:2167`, establishes the absent-key ordering. The unchanged assertions at `crates/server/tests/s3_bucket_delete.rs:2196` and `crates/server/tests/s3_bucket_delete.rs:2206` still require refusal under the old bucket pin and preservation of the new bucket's object. This retains the defence and abuse-case coverage in §14.5 and §14.7, “A write racing a bucket's deletion” (ADR-0046 decisions 2 and 5). No threat-model update is needed.

Reading review only. Frozen C4-ci evidence records the affected test passing; C4-verify reports green-only. No builds or tests were run during this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The new \`fence\_reads\` field doc says each counted read is a whole read of the bucket, which is not true during a DeleteBucket, since that also reads the fence directly. | crates/server/tests/s3\_bucket\_delete.rs:218-221 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Clarify s3\_bucket\_delete fence\_reads doc: DeleteBucket also reads the fence directly

Notes: No gate is red, and all three batch-review passes and every reviewer row passed. T4-contribution is deferred to publish. The reviewer's NEEDS-HUMAN validation row gives one caveat for the human: its independent full-CI re-run failed two checks only because the disposable copy lacks the \`.github/advisory-db\` gitlink, which predates this patch. The frozen original-worktree \`cargo xtask ci\` is green. The adversary's other note is left as context, not a finding: the wait counts fence reads in total rather than per key, so a future extra fence read before the held commit could reopen the race. The assumption is stated in the wait's comment and holds today. \`build-notes.md\` records the three required runs: forced 20/20 red before the fix, 0/20 with the fix, and 0/300 natural. The reviewer and adversary reproduced the forced runs independently, and the notes provoke both wait failure messages once.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the preserved bucket-recreation coverage as sufficient to close the CI-flakiness issue, acknowledging that full-CI confirmation uses the frozen original-worktree run because the disposable copy lacks its advisory-db gitlink; `brief.md:8`, `target/crates/server/tests/s3_bucket_delete.rs:2196`, `pdca-reviewer-1271-runtime/ci.log:4639`.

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
- Clarify the `fence_reads` doc in `crates/server/tests/s3_bucket_delete.rs`: DeleteBucket also reads the fence directly, so a counted read is not always a whole bucket read.
