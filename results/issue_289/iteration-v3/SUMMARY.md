# Result — issue 289 / no-expression-in-workflow-shell

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the mutation-testing workflow pastes GitHub expressions into shell scripts. GitHub expands
  `${{ … }}` before the shell parses the script, so quoting does not protect against a value that holds
  shell syntax. `.github/workflows/mutants.yml:138-139` does this with `github.base_ref` on a
  `pull_request` trigger. A scan of every workflow on `e343dac` found two more, in the same file and
  nowhere else: `matrix.shard` in the full-sweep step and `github.event_name` in the survivors step.
  **Real exposure, smaller than the issue says:** `base_ref` is the branch the PR targets, which must
  already exist in this repository, so only someone who can push a branch here controls it. The other
  two values are fixed by the workflow or by GitHub. This is hardening, not an open hole.
- Success criterion: no `run:` script in any file under `.github/workflows/` contains a `${{`
  expression, and a test in the repository checks that. RED on `origin/main` (it names `mutants.yml` and
  the offending lines), GREEN with the fix.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: remove expressions from every workflow `run:` script and keep them out. Included:
  - The four places in `mutants.yml`: `github.base_ref` twice, `matrix.shard`, `github.event_name`.
    Behaviour stays the same: the same fetch, diff, shard and report paths.
  - The full-sweep step runs `cargo mutants` through `sudo systemd-run`, which does not pass the
    environment on. The shell that calls `sudo` expands the variable first, so an argument such as
    `--shard "$SHARD/32"` is safe. Do not read the variable inside the scope.
  - One line in AGENTS.md § *Workflows* stating the rule, since a test now enforces it. /
  **out of scope:** pinning actions to commit hashes (done already: every `uses:` is pinned); running
  semgrep, zizmor or actionlint in CI; expressions outside `run:`; `with: script:` inputs of
  `actions/github-script`; any other change to the mutation workflow.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (9 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.84s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #289: remove GitHub expressions from workflow shell scripts and prevent recurrence; local checks pass, with runtime, prior-art, and fitness decisions still owed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The invariant, exclusions, and observable failure are explicit; GitHub execution is separately owed rather than inferred from a green local test; `brief.md:15`, `brief.md:33`, `brief.md:54`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the regression test produced exactly one failing test naming all four original sites; the eight scanner tests still passed; `reviewer-rerun.log:39`, `reviewer-rerun.log:47`, `reviewer-rerun.log:58`. |
| C3 Change | PASS | Parsed configuration comparison confirms the intended four substitutions and three environment bindings without other workflow behavior changes; the policy is documented; `reviewer-workflow-check.log:4`, `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:229`, `.github/workflows/mutants.yml:280`, `AGENTS.md:96`. |
| C4 Verification (red→green) | PASS | Restoring the patch independently gives nine passing tests; formatting, focused Clippy, spelling, and diff checks pass; the full CI result is supported by frozen evidence, not claimed as independently rerun; `reviewer-rerun.log:98`, `reviewer-checks.log:5`, `reviewer-checks.log:21`, `gate-logs/C4-ci.log:6616`. |
| C5 Causal adequacy | PASS | The changed commands remove expression substitution from shell source, addressing the stated cause without a capability probe or symptom guard; shell expansion occurs before the scoped command starts; `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:237`, `.github/workflows/mutants.yml:287`. |
| T1 Structure | PASS | The guard is a self-contained integration test with unsafe code forbidden and no new dependency or production coupling; `xtask/tests/workflow_run_expressions.rs:13`, `xtask/tests/workflow_run_expressions.rs:470`, `xtask/Cargo.toml:11`. |
| T2 Shape | PASS | Current workflow coverage is complete, unsupported syntax becomes an explicit error, and the added test is reached by the existing workspace test gate; no path filter or feature-matrix change is introduced; `reviewer-workflow-check.log:5`, `xtask/tests/workflow_run_expressions.rs:472`, `xtask/tests/workflow_run_expressions.rs:492`, `.github/workflows/ci.yml:74`, `gate-logs/C4-ci.log:5688`. |
| T3 Runtime | NEEDS-HUMAN | Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and Bash syntax checks cannot establish successful fetch/diff, scoped shard execution, or uploaded-report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`. |
| T4 Contribution | NEEDS-HUMAN | Corroborate merged and closed/rejected prior art by affected path — the brief records workflow-path triage, but this bundle supplies neither its source results nor historical evidence for the other changed paths; the target contains only one synthetic base commit; `brief.md:70`, `reviewer-history-check.log:1`, `reviewer-history-check.log:9`. |
| T5 Judgment | PASS | No additional implementation defect was established: the scanner distinguishes script content from sibling fields and explicitly rejects expression-bearing structural keys, with passing regression coverage for the previously raised classes; `xtask/tests/workflow_run_expressions.rs:412`, `xtask/tests/workflow_run_expressions.rs:448`, `xtask/tests/workflow_run_expressions.rs:646`, `xtask/tests/workflow_run_expressions.rs:741`, `reviewer-rerun.log:88`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the hardening scope and the guard's deliberately restricted YAML support as fit for repository use — passing tests establish today's invariant, while maintenance cost and rejection of otherwise valid YAML remain a policy judgment; `brief.md:33`, `brief.md:48`, `xtask/tests/workflow_run_expressions.rs:7`, `xtask/tests/workflow_run_expressions.rs:767`. |

No new builder-fixable finding is established. Source citations above are grounded in the supplied `$PDCA_TARGET`; evidence and brief citations are relative to the review directory. The disposable target matched the patch, so no stale-target qualification was needed. Stash/pop restored all three changed files byte-for-byte (`reviewer-rerun.log:101`). No builder notes or other checkout were consulted.

The independent checks establish the local invariant. `cargo test --locked --offline -p xtask --test workflow_run_expressions` compiled and ran on both legs: eight pass/one fail before the workflow fix, nine pass afterward. A separate PyYAML scan found zero script expressions across 21 workflow files and 73 scripts. All three edited scripts passed `bash -n`; the parsed workflow matched the base plus only the expected bindings and replacements (`reviewer-workflow-check.log:1`). This is syntax and configuration evidence, not a substitute for GitHub execution.

The supplied gate evidence supports the following dispositions. Instance-root gate orchestration was assessed from its frozen logs; the change-focused checks above were rerun independently.

| Gate | Disposition | Evidence |
|------|-------------|----------|
| C4-ci | PASS (frozen evidence) | The captured output includes formatting, Clippy, build, workspace tests, dependency checks, conformance, and DST, ending with all checks passed; `gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5838`, `gate-logs/C4-ci.log:5892`, `gate-logs/C4-ci.log:6616`. |
| C4-verify | PASS | The frozen failure names the same four sites and its green leg runs nine tests; independently reproduced above; `gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:27`, `reviewer-rerun.log:98`. |
| C4-diff-cov | N/A | No production Rust lines changed; the log explicitly reports nothing to measure; `gate-logs/C4-diff-cov.log:10`. |
| C5-mutants | N/A for this round | The row is pending for the settled round, not an executed green gate; no mutation result is claimed; `check-gates.json:70`. |
| T4-batch-review | PASS (frozen evidence) | All three recorded passes are clean and the aggregate reports zero blocking findings; `gate-logs/T4-batch-review.log:10`. |
| T4-contribution | N/A | Contribution artifacts are intentionally drafted later; the substantive audit must rerun at publish; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS (frozen compile evidence) | Both feature-specific Clippy invocations finish successfully; this establishes compilation, not a TiKV service test; `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`. |

The remaining human work is concrete:

- **Confirm GitHub execution.** On the draft PR, open the `mutants` run, then `mutants-pr` → `cargo mutants (PR diff)`. Confirm fetch and diff complete without a Git error before `mutants in this diff: N`; zero mutants alone proves nothing. After merge, use Actions → mutants → Run workflow → `main` (or observe the nightly run). Inspect one full-sweep shard for actual mutant execution, a valid shard argument, and its uploaded report. Compare downloaded report directories with the survivors issue: its incomplete list must contain only shards without reports. Both mutation steps permit errors, so job color is insufficient (`brief.md:57`, `.github/workflows/mutants.yml:247`, `.github/workflows/mutants.yml:268`, `.github/workflows/mutants.yml:302`). No such execution log is in this bundle.
- **Corroborate prior art.** Supply the merged-history and closed/rejected-PR results for `.github/workflows/mutants.yml`, `AGENTS.md`, and `xtask/tests/workflow_run_expressions.rs`, or explicitly accept the remaining evidence gap. The investigation found one synthetic base commit and no remotes, rather than a usable historical checkout (`reviewer-history-check.log:4`). The triage statement is acknowledged, not contradicted.
- **Accept fitness.** Decide whether the explicit YAML subset is an acceptable long-term guard for this repository. No `INTEGRATION.md` exists in the supplied target, so no additional project-specific human-only checklist could be applied (`reviewer-history-check.log:11`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 289 / no-expression-in-workflow-shell

**Result: I tried to refute the evidence, the fix and the guard, and could not.** There are no NEEDS-HUMAN items. The notes at the end are for information only.

## Refutation attempts that failed

- **The red→green proof holds.** I compiled `xtask/tests/workflow_run_expressions.rs` with plain `rustc --test`, outside the gate.
  - With the committed pre-fix `mutants.yml`, only `no_workflow_script_contains_an_expression` (`:470`) fails. It names exactly the four offending lines (138, 139, 231, 280).
  - With the patched file, 9 of 9 pass. The target's test file and workflow match `patch.diff`.
  - The test reads the real workflow files, not a copy. The other 8 tests exercise the reader inside the test file, so they are green on both legs, as the brief intends.
- **The guard missed no expression** (`xtask/tests/workflow_run_expressions.rs:428`, `:448`).
  - I compared its reader with PyYAML on all 21 workflows. The parsed trees match, apart from whitespace folding.
  - I then ran about 1 million randomly mutated workflows built from its own fixtures. Both parsers accepted about 265,000 of them. There were 0 missed script expressions and 0 false reports.
  - I also read a sample of the inputs that PyYAML rejects but the reader accepts. None held an expression under a real `jobs.*.steps[*].run`.
  - Limit: PyYAML is not GitHub's parser, so a difference specific to GitHub's parser stays untested.
- **The round 1 and round 2 defects are closed.** Quoted continuations at the key's column, `env.run` / `with.run`, flow-form steps, `#` inside quoted flow scripts, and keys written as expressions (`:412`, `:741`) are all reported, ignored or refused correctly.
- **The fixtures are not tautological.** I made 21 hand-written changes to the reader and the file filter, and the tests caught 18. The three survivors are harmless in the current code:
  - the same-line check in `ends_key` (`:159`);
  - `.or(content_col)` in the block-header parsing (`:196`);
  - the `.yaml` half of the extension filter (`:476`), since the repository has no `.yaml` workflow.
- **The edited steps behave as before** (`.github/workflows/mutants.yml:139-140`, `:237`, `:287`). I ran the old and new scripts with stubbed `git`, `cargo`, `sudo` and `gh`, using base `release/1.x`, shard `0` and event `schedule`.
  - Arguments, output and exit codes were identical.
  - `$SHARD` is expanded before `sudo`, so the scope receives `0/32`.
  - With two shard reports removed, the survivors step named exactly those two (3 and 9), not all 32.
- **The guard runs where it matters.** `.github/workflows/ci.yml` treats a workflow-only change as code, so the `rust` job runs the test and the required `gate` job (`:251`) depends on it.

## Notes (no action requested)

- `check-gates.json` "overall: pass" does not cover the edited jobs running on GitHub. T3 has no gate, C5-mutants is pending and T4-contribution is deferred. My stubbed run does not replace the log checks in the brief's "Verification posture".
- `xtask/tests/workflow_run_expressions.rs:289`, `:118`: the reader also refuses valid YAML that has nothing to do with scripts. An anchor or alias under `env:`, or a leading `---`, fails this test and therefore the required `gate` check. This is deliberate and loud, giving the line and the reason. However, the message still opens with "a `run:` script must not contain…" (`:497`), and `AGENTS.md:96-97` does not mention the limit. No current workflow is affected.
- `xtask/tests/workflow_run_expressions.rs:450`: `steps: ${{ … }}`, a bare `- ${{ … }}` step and `run: [ … ]` return "clean" instead of being refused. As far as I know GitHub rejects these shapes, so no script would run. I could not confirm that here.
- The guard covers `.github/workflows/` only, as the brief's criterion states. The repository has no composite `action.yml` today. If one is added, its `run:` steps will be unguarded.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: introduced correctness bugs, or actionable reuse, simplification, and efficiency issues.

Reviewed the environment-variable substitutions at `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:237`, and `.github/workflows/mutants.yml:287`, plus the scanner and fixtures in `xtask/tests/workflow_run_expressions.rs:43`. The existing script-line helpers discard comments and are not equivalent replacements.

Validation evidence: frozen C4-ci and C4-verify logs show all nine regression tests passing and the pre-fix run identifying the four removed expressions. No gates or GitHub workflows were rerun for this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: CI execution integrity; workflow-context data → runner shell (supply-chain surface, §14.5 and §14.9). No storage-runtime assets or boundaries change.

No weakened defence found. The four substitutions use quoted environment-variable expansions (`.github/workflows/mutants.yml:139`, `:140`, `:237`, `:287`). The new guard reports parsing errors as failures (`xtask/tests/workflow_run_expressions.rs:492`), and its fixtures cover script comments, quoted/flow forms, and expression-derived structural keys. No dependencies, action pins, permissions, or runtime security checks change.

- Threat-model documentation — `AGENTS.md:96` introduces the repository-wide no-expression-in-script rule, enforced by `xtask/tests/workflow_run_expressions.rs:470`, but the model does not record this new mitigation or its regression tests. Update **§14.5 Supply-chain compromise** (`docs/design/architecture/14-threat-model.md:116`) and **§14.7 Supply-chain** (`docs/design/architecture/14-threat-model.md:160`) to include the environment-variable boundary and the workflow guard. This is a documentation finding only.

Evidence: frozen `C4-verify` output records all nine tests passing with the fix and the repository scan rejecting all four original interpolations without it; frozen `C4-ci` also records the nine tests passing. Review was read-only; no build or tests were run. GitHub job execution was not established by this evidence.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The edited mutants jobs \(fetch/diff, scoped shard run, survivors report discovery\) have not been exercised on GitHub Actions, and a green job proves nothing because of continue-on-error. | .github/workflows/mutants.yml:120 | check-review T3 Runtime \(NEEDS-HUMAN\) |
| IMPL | P3 | The threat model does not yet record the new no-expression-in-run rule or its regression guard under §14.5/§14.7. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |
| IMPL | P3 | The guard refuses valid YAML unrelated to scripts \(anchors/aliases under env:, a leading ---\), but its failure message opens with "a run: script must not contain…" and AGENTS.md does not mention the supported subset. | xtask/tests/workflow\_run\_expressions.rs:497 | check-advisory-adversary |
| IMPL | P3 | Step shapes such as steps: $\{\{ … \}\}, a bare - $\{\{ … \}\} step and run: \[ … \] are reported clean instead of refused. | xtask/tests/workflow\_run\_expressions.rs:450 | check-advisory-adversary |
| IMPL | P3 | The guard covers only .github/workflows/, so run: steps in any future composite action.yml would be unguarded. | xtask/tests/workflow\_run\_expressions.rs:476 | check-advisory-adversary |
| HUMAN | P3 | Prior-art corroboration by affected path \(mutants.yml, AGENTS.md, the new test file\) is not backed by source results in the bundle, because the target holds only one synthetic base commit. | brief.md:70 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Record the workflow env-var boundary and run-expression guard in threat model §14.5/§14.7
* Clarify the workflow guard's unsupported-YAML message and document its YAML subset in AGENTS.md
* Refuse non-mapping steps and non-scalar run values in the workflow expression guard
* Extend the run-expression guard to composite action.yml files

Notes: All gating gates pass. C4-verify shows a genuine red→green: the pre-fix run names the four sites, and 9/9 tests pass with the fix. The 3-pass batch review is clean, and the adversary's PyYAML differential and mutation probing found no misses. C5-mutants is pending and T4-contribution is deferred to publish. The three \[human\] rows in §6 came from plan review and look resolved by the current brief text: comments inside run: blocks must be caught \(brief Falsifiability\); the verification posture now spells out which log evidence to inspect; the repro instruction uses $PDCA\_TARGET/$PDCA\_WORKTREE. The human should confirm and tick them rather than treat them as new work. The Validation row asks the human to accept the deliberately restricted YAML subset \(anchors, aliases, tags, ---, expression keys are refused\) as a long-term guard. That is the standing fitness judgment, not a separate finding. Test code is about 27 KB against about 3.5 KB of logic.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and Bash syntax checks cannot establish successful fetch/diff, scoped shard execution, or uploaded-report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.
- [ ] T4 Contribution — Corroborate merged and closed/rejected prior art by affected path — the brief records workflow-path triage, but this bundle supplies neither its source results nor historical evidence for the other changed paths; the target contains only one synthetic base commit; `brief.md:70`, `reviewer-history-check.log:1`, `reviewer-history-check.log:9`.
- [ ] Validation — fitness-to-purpose — Accept the hardening scope and the guard's deliberately restricted YAML support as fit for repository use — passing tests establish today's invariant, while maintenance cost and rejection of otherwise valid YAML remain a policy judgment; `brief.md:33`, `brief.md:48`, `xtask/tests/workflow_run_expressions.rs:7`, `xtask/tests/workflow_run_expressions.rs:767`.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The scanner contract permits a false green for script comments.** `brief.md:15-22` promises to reject every expression in a `run:` script, but its required scanner fixtures omit shell-comment lines; `brief.md:45-46` directs Do toward the existing indentation scanners. At `$PDCA_TARGET`, `xtask/tests/consistency_ci_job.rs:119-123` and `xtask/tests/fdb_harness.rs:664-668` explicitly discard those lines. Following that precedent can satisfy the listed fixtures while violating the promised invariant: comments inside a YAML block scalar are still script text, and expression expansion precedes shell parsing (`brief.md:8`). Revise the brief to require retaining all block-scalar content and a fixture distinguishing shell comments inside `run:` from YAML comments outside it.
- [ ] **The behavioral verification leaves masked failures unaccounted for.** `brief.md:32` promises the same fetch, diff, shard and report paths, but `brief.md:47-50` only asks the human to confirm that the workflow “still runs.” At `$PDCA_TARGET`, `.github/workflows/mutants.yml:120` and `:212` set `continue-on-error: true`; the survivors script treats missing report paths as absent shards (`:280`) and reports that condition without failing (`:295-310`). Thus a successful job/run is compatible with broken variable wiring, and the expression-absence test cannot distinguish it. Specify the evidence the human must inspect: successful fetch/diff commands, the intended shard argument, and discovery of the artifacts actually downloaded. Preserve the existing non-gating policy; make the observation criteria explicit.
- [ ] **The reproduction instruction selects an undeclared checkout.** `brief.md:40` hardcodes `git -C ../wyrd`, whereas this run supplies the target through `$PDCA_TARGET` at `/var/tmp/pdca/wyrd-pdca-9c587031/issue_289/pdca-plan-target-9gaa1tpj/target`. That command can fail or inspect a different checkout instead of the resolved source. Replace the sibling-path assumption with the supplied target variable. The declared repository/base itself does resolve: the target remote is `getwyrd/wyrd`, and target HEAD, `main`, and `origin/main` all resolve to `e343dac513e6a2908fc2078859f56b74cea8630b`.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and Bash syntax checks cannot establish successful fetch/diff, scoped shard execution, or uploaded-report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.; T4 Contribution — Corroborate merged and closed/rejected prior art by affected path — the brief records workflow-path triage, but this bundle supplies neither its source results nor historical evidence for the other changed paths; the target contains only one synthetic base commit; `brief.md:70`, `reviewer-history-check.log:1`, `reviewer-history-check.log:9`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
