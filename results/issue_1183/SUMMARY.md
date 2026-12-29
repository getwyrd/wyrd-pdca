# Result — issue 1183 / k3-steady-marks-ahead-of-the-lap

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: test K3 of the orphan-identity cleanup claims to check the cleanup's bound while new marks
  keep arriving ahead of it, but they stop arriving ahead. The cleanup walks the mark ledger in key order,
  `orphan:<server>:<chunk>:<index>`. The marks K3 adds before each pass sit on servers 0 to 2 with chunk
  ids below the stale ones (`crates/custodian/src/orphan_identity/tests.rs:594-635`), so once the walk
  passes a server they land behind it. Measured when the issue was filed: 6, 4, 2, 0 marks ahead on
  passes 1 to 4. The bound at `:618` assumes 6 on every pass, so it is not tested under steady load.
- Success criterion: in K3, exactly `K3_ADDED` marks land ahead of the walk's stored position before
  **every** pass, up to the one that writes the marker. The test asserts that number on each pass, by
  comparing the keys of the marks just added with the position stored in the lap record (the start of the
  ledger while there is none). The marker is written within `⌈L / (W − a)⌉ + 1` = 5 passes and **not**
  within the bound that ignores the added marks, `⌈L / W⌉ + 1` = 4. The test asserts both, for each of the
  two namespace sizes, and that both take the same number of passes. Every added mark still comes from a
  production delete and a production overwrite. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the fixture and assertions of K3. / out of scope: any production change; the bound itself; the
  other tests of the module. If steady marks show that the documented bound does **not** hold, stop and say
  so in `build-notes.md` with the numbers: that is a new defect, not something to tune the constants around.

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
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1183/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.78s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1183: correct K3’s steady-ahead orphan-mark fixture and verify its five-pass bound; no implementation defect found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Acceptance is falsifiable: six fresh marks ahead before every pass, including certification, and exactly five passes at both namespace sizes; production changes are excluded (`brief.md:11`, `brief.md:31`). |
| C2 Reproduction (red pre-fix) | PASS | Restoring the original server placement while retaining the assertion fails on pass two: four marks ahead instead of six (`crates/custodian/src/orphan_identity/tests.rs:688`; `pdca-reviewer-1183-checks/red-old-placement-runtime.log:12`). |
| C3 Change | PASS | The patch stays within K3 and its creation helper; other callers retain servers 0–2 and production code is unchanged (`crates/custodian/src/orphan_identity/tests.rs:83`, `patch.diff:1`). |
| C4 Verification (red→green) | PASS | Both required negative controls fail at runtime, then the restored library passes all 141 tests; the frozen full CI log also passes (`pdca-reviewer-1183-checks/red-four-pass-bound.log:12`, `pdca-reviewer-1183-checks/green-library.log:152`, `gate-logs/C4-ci.log:6714`). |
| C5 Causal adequacy | PASS | The old fixture’s ordering defect is removed and the new assertion checks actual newly stored keys against the persisted cursor, so behind-cursor arrivals cannot satisfy the steady-load premise (`crates/custodian/src/orphan_identity/tests.rs:614`, `crates/custodian/src/orphan_identity/tests.rs:679`). |
| T1 Structure | PASS | Private test helpers retain the production metadata writers, pass function, and real redb backend; dependency direction and production interfaces remain intact (`crates/custodian/src/orphan_identity/tests.rs:88`, `crates/custodian/src/orphan_identity/tests.rs:126`, `crates/custodian/src/orphan_identity.rs:2161`). |
| T2 Shape | PASS | The changed Rust passes independent formatting, clippy with tests, spelling, and whitespace checks; the bounds and text-key ordering are explicit (`crates/custodian/src/orphan_identity/tests.rs:603`, `crates/custodian/src/orphan_identity/tests.rs:609`). |
| T3 Runtime | PASS | All 141 library tests pass in 0.82 seconds after restoration; the added scans are test-only and the production clock lifecycle is unchanged (`pdca-reviewer-1183-checks/green-library.log:152`, `crates/custodian/src/orphan_identity/tests.rs:126`). |
| T4 Contribution | N/A | Commit/PR contribution artifacts are absent by design at Check; their substantive audit is owed to the mandatory publish rerun (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | File-path prior-art inspection found no previous K3 repair: the three later commits preserve its placement, and none of 31 closed-unmerged search candidates touches this path; the fix remains within the stated test-only scope (`pdca-reviewer-1183-checks/prior-art.json:2`, `brief.md:31`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the deterministic, production-writer-backed K3 scenario as sufficient evidence for sustained arrivals ahead of the cleanup cursor — both namespace sizes now require five passes, while broader workload fitness remains a sign-off judgment (`crates/custodian/src/orphan_identity/tests.rs:707`, `brief.md:11`). |

Independent evidence supports the specified behavior. Source citations above were checked against the supplied disposable `$PDCA_TARGET`; its final diff matches `patch.diff` byte-for-byte. No builder notes were consulted.

- **Old placement is genuinely red.** With both K3 creations temporarily using `k3_servers(0)` (servers 0–2), the new per-pass assertion reports `left: 4`, `right: 6` on pass two. The assertions were retained because reverting this entire test-only patch would also remove the detector. An initial variant made the helper unused and failed compilation; that attempt is not counted as reproduction. The corrected runtime failure is captured in `pdca-reviewer-1183-checks/red-old-placement-runtime.log:11`.
- **The smaller bound is genuinely red.** Temporarily substituting `⌈40 / 16⌉ + 1 = 4` for `K3_BOUND` reaches the explicit failure `no marker within 4 passes over 12 objects` (`pdca-reviewer-1183-checks/red-four-pass-bound.log:12`). With the original patch restored, K3 and all 141 library tests pass. K3’s assertions require both the 12-object and 48-object runs to be greater than four and at most five (`crates/custodian/src/orphan_identity/tests.rs:708`). All temporary variants were restored.
- **Independent validators pass.** From the target root, `cargo fmt --all -- --check`, `cargo clippy --locked --offline -p wyrd-custodian --tests`, `typos crates/custodian/src/orphan_identity/tests.rs`, and `git diff --check` succeeded. The initial formatting invocation from outside the target selected a different toolchain without rustfmt; rerunning from the target selected the pinned toolchain and passed.

The frozen gates support their actual recorded outcomes, with these limits:

- `C4-ci`: PASS from the captured full gate, including K3 (`gate-logs/C4-ci.log:2130`) and the final all-checks-passed result (`gate-logs/C4-ci.log:6714`). The instance-scoped wrapper was adjudicated from its log; the complete workspace gate was not independently repeated.
- `C4-verify`: PASS **green-only**, exactly as its output states (`gate-logs/C4-verify.log:244`); the independent negative controls above supply the missing red evidence.
- `C4-diff-cov`: **unverifiable**, with no coverage records for any of the 84 changed lines (`gate-logs/C4-diff-cov.log:1318`). The log executes K3 successfully (`gate-logs/C4-diff-cov.log:281`), but establishes no numeric changed-line coverage. This is a measurement limitation, not a patch defect or a coverage pass.
- `C5-mutants`: pending for the settled round, not run or claimed green in this round (`check-gates.json`, row `C5-mutants`).
- `T4-batch-review`: the frozen log records three clean review passes (`gate-logs/T4-batch-review.log:10`). `host-tikv` records both requested feature compilations completing (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`); it is compile evidence, not a live TiKV exercise. `T4-contribution` remains N/A until its required publish audit.

Prior art was checked by the affected path, beyond keyword matching. GitHub’s path-filtered history at the frozen base and current main returned the same four commits, beginning with [the orphan-cleanup change](https://github.com/getwyrd/wyrd/commit/acf0ad5f26809bd5ded8d8f2808d6f145ece69a1). Inspection of each later file patch found no K3 placement repair. Every file list returned for the 31 closed-unmerged PR search candidates was inspected; none contains `crates/custodian/src/orphan_identity/tests.rs`. Queries, commits, and per-PR results are retained in `pdca-reviewer-1183-checks/prior-art.json`.

The supplied standing rubric was applied. No capability probe, production clock read, persisted field, API change, new dependency, or new destructive/concurrent production path is introduced. The brief declares no external dependencies, and the relevant Rust test was compiled and exercised against redb. No `INTEGRATION.md` was supplied or found in the target; no additional project-specific human-only item could be identified. No extra Tier-1/Tier-2 run is warranted by this fixture-only change.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1183 (K3 steady marks ahead of the lap)

**Not refuted.** I found no defect that needs a rebuild or a human decision, so there are no NEEDS-HUMAN items. I re-ran everything below in a scratch copy of the target. The target's `tests.rs` is byte-identical to its HEAD plus `patch.diff`.

## Refutation attempts that failed

- **Red with the old keys: reproduced.** With `k3_servers` (`crates/custodian/src/orphan_identity/tests.rs:614`) forced to `[0, 1, 2]`, K3 fails at `tests.rs:688`: "marks added ahead of the lap before pass 2 over 12 objects, left: 4, right: 6". That is the red the brief predicted.
- **Red with the bound that ignores the marks: reproduced.** With `K3_BOUND` (`tests.rs:604`) set to `⌈L / W⌉ + 1`, K3 fails at `tests.rs:698`: "no marker within 4 passes over 12 objects".
- **Green for the wrong reason: no.** I traced both sizes. Each has 6 marks ahead on passes 1 to 5, over ledgers of 46, 52, 58, 64 and 70. Pass 4 ends on `orphan:62:5000004:2`, the last key of an exactly full 64-entry read, and pass 5 finds the end. This matches the brief's arithmetic and the documented reason for the `+ 1` (`crates/custodian/src/orphan_identity.rs:206-210`).
- **Parallel re-implementation: no.** The marks come from `metadata::unlink` and `commit_overwrite`, and the pass is the production `run`. The only fixture shortcut is setting the public `placement` field before the production commit.
- **Is the new fixture more sensitive than the old one? Yes.** I made `read_window` (`orphan_identity.rs:1127`) read two entries too few per pass. The patched K3 fails with "no marker within 5 passes", and the pre-patch K3 stays green on the same mutant.
- **Side effect on the module's other tests: none.** `create` now sets `[0, 1, 2]` explicitly (`tests.rs:84`), and I confirmed that `plan_write` already gives that placement. All module tests pass, and K3 passed on five repeat runs.

## Notes (no action required)

- `tests.rs:711`: `assert!(passes <= K3_BOUND)` can never fail, because `passes_to_the_marker` either returns a count from `1..=K3_BOUND` or panics. The upper bound is still enforced, by the panic at `tests.rs:698`. The pre-patch `small <= 5` had the same property.
- `tests.rs:704`: "a namespace with four times the committed objects" is inaccurate. The 20 `doomed-*` objects (`tests.rs:655`) are committed too, so the sizes are 32 and 68 objects, about 2.1 times. Only the `kept-*` objects are 12 and 48. The old comment had the same slip. Fix it if the file is touched again; it does not justify a round.
- `tests.rs:712-715`: the `> 4` assertion depends on the exact fit at 64 entries. If production later learned to end a lap on a full window that drains the ledger, K3 would fail with "cost it no pass: 4 passes" although the documented bound still held (I tried this mutant). The brief chose this on purpose, so it is only a hint for whoever meets that failure.
- `check-gates.json`, row `C4-verify`: its title says "red pre-fix, green post-fix", but its log says "PASS (green-only)". The row is not evidence of a red. The evidence is the two reproductions above. The brief declared this in advance.
- `check-gates.json`, row `C5-mutants`: still pending. The mutants I tried are a few targeted ones, not a replacement for that sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. `crates/custodian/src/orphan_identity/tests.rs:614` places all six new marks beyond preceding rounds; `crates/custodian/src/orphan_identity/tests.rs:679` checks newly added keys against the persisted cursor before every pass, including the certifying pass. The assertions at `crates/custodian/src/orphan_identity/tests.rs:710` require exactly five passes for both namespace sizes.
- No actionable reuse, simplification, or efficiency findings. `crates/custodian/src/orphan_identity/tests.rs:83` preserves existing callers through the shared creation helper; `crates/custodian/src/orphan_identity/tests.rs:624` correctly follows capped-page continuation cursors. The ledger comparisons operate on a small, bounded test fixture.

Validation: both diff hunks match `$PDCA_TARGET`. Frozen `C4-ci` evidence records K3 passing and all CI checks passing. Tests were not rerun. The verification gate is green-only; diff coverage is unmeasured.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: metadata/orphan-ledger integrity and fragment durability (§14.1); custodian GC authority and the metadata boundary (§14.2), exercised only through test coverage.

- No security findings; no production security effect. The changed code is test-only (`crates/custodian/src/orphan_identity.rs:2161`). The shared helper preserves existing placement (`crates/custodian/src/orphan_identity/tests.rs:84`); K3 still obtains marks from production delete and overwrite operations, checks six new keys ahead of the persisted cursor before every pass (`crates/custodian/src/orphan_identity/tests.rs:671`), and requires five passes at both namespace sizes (`crates/custodian/src/orphan_identity/tests.rs:707`). This strengthens coverage of orphan-ledger progress without weakening §14.5 Premature GC or its ADR-0011 mitigation.
- Existing protection assertions remain intact: `crates/custodian/src/orphan_identity/tests.rs:415` still refuses reclamation before the certification grace expires and for stale or malformed fence/marker records (§14.6–§14.7 Premature GC). No missing abuse-case test or threat-model update is introduced by this diff.

Read-only review against the target threat model, SECURITY.md, ADR-0011 and ADR-0015. Frozen `gate-logs/C4-ci.log` records K3 and existing GC regressions passing. C4-verify provides green-only evidence; diff coverage was not measured. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | C4 diff coverage could not be measured: no changed line of the 84 carries an lcov record. | gate-logs/C4-diff-cov.log:1318 | C4-diff-cov gate \(unverifiable\) |
| IMPL | P3 | \`assert\!\(passes &lt;= K3\_BOUND\)\` can never fail, because \`passes\_to\_the\_marker\` returns at most K3\_BOUND or panics. | crates/custodian/src/orphan\_identity/tests.rs:711 | advisory adversary |
| IMPL | P3 | K3's doc comment says the second namespace has four times the committed objects, but with the 20 doomed objects the sizes are 32 and 68. | crates/custodian/src/orphan\_identity/tests.rs:704 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* run-diff-cov.sh: produce lcov records for in-module #\[cfg\(test\)\] test files so test-only patches get a measured diff coverage
* K3: drop or reword the vacuous \`passes &lt;= K3\_BOUND\` assertion
* K3 doc comment: say "four times the kept objects" \(12 vs 48\), not all committed objects

Notes: All gating gates pass: xtask ci, the batch review and the tikv compile. Both falsifiers the brief requires were reproduced independently by the reviewer and the adversary: 4 marks instead of 6 on pass 2 with the old keys, and 'no marker within 4 passes' with the bound that ignores the marks. K3 asserts more than 4 and at most 5 passes at both sizes. That resolves the §6 plan-review item 'Tighten the pass-count falsifier': the brief was revised and the patch implements it, so the human can tick it. C4-verify is green-only, as the brief declared in advance. The adversary also notes that the '&gt; 4' assertion depends on the exact 64-entry fit. The brief chose this on purpose, so it is not listed as a finding. Some review text calls C5-mutants pending, but the gate row shows pass with no mutants to filter.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the deterministic, production-writer-backed K3 scenario as sufficient evidence for sustained arrivals ahead of the cleanup cursor — both namespace sizes now require five passes, while broader workload fitness remains a sign-off judgment (`crates/custodian/src/orphan_identity/tests.rs:707`, `brief.md:11`).
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — no changed line carries an lcov record, so diff coverage was not measured
- [x] Tighten the pass-count falsifier. `brief.md:19-20` allows the no-arrivals bound of four passes to be “exceeded or met with nothing to spare” as evidence that `a` matters. But `notes.json` already reports the defective fixture: “The lap certified in 4 passes against a bound of 5.” Accepting four does not distinguish those outcomes. The target fixes `W=16`, `L=40`, and `a=6` (`crates/custodian/src/orphan_identity/tests.rs:584-590`). With six fresh marks ahead before every pass, four windows consume exactly `40 + 4×6 = 64` entries. A full redb page still returns a cursor (`crates/metadata-redb/src/lib.rs:322-326`), and exhausting the window budget with that cursor does not finish the lap (`crates/custodian/src/orphan_identity.rs:1159-1174`); certification therefore needs pass five. Revise the brief to require a count strictly above four and within five for both namespace sizes, and explicit failure with the no-arrivals bound substituted. Do not accept four as successful evidence.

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
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
