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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.41s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #289 review: removing GitHub expressions from workflow shell scripts passes local verification; GitHub runtime confirmation and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The hardening invariant, four affected expressions, permitted context fields and behavior-preservation requirement are explicit and testable; `brief.md:15`, `brief.md:33`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the workflow fix while retaining the regression test produced exactly four original interpolation diagnostics and one failing test; `reviewer-red-green.log:20`, `reviewer-red-green.log:31`. |
| C3 Change | PASS | All four script interpolations are removed within the specified three-file scope, and the standing workflow rule is documented; `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:235`, `.github/workflows/mutants.yml:285`, `AGENTS.md:96`. |
| C4 Verification (red→green) | PASS | Restoring the patch produced four passing tests; independent formatting, focused Clippy and parsed workflow checks also passed, consistent with the frozen full-gate evidence; `reviewer-red-green.log:62`, `reviewer-validation.log:14`, `gate-logs/C4-ci.log:6609`. |
| C5 Causal adequacy | PASS | The change removes context substitution from shell source, addressing the stated cause without a capability probe or symptom guard; the shard argument expands before the scoped command starts; `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:235`. |
| T1 Structure | PASS | The regression remains independently compilable on the pre-fix tree, introduces no library dependency, and scans both workflow extensions with explicit parse failures; `xtask/tests/workflow_run_expressions.rs:14`, `xtask/tests/workflow_run_expressions.rs:535`, `xtask/tests/workflow_run_expressions.rs:555`. |
| T2 Shape | PASS | Parsed comparison confirms that triggers, filters, permissions, the feature/shard matrix and other step fields retain their base values; all three edited scripts pass Bash syntax checking; `reviewer-workflow-check.log:2`, `reviewer-workflow-check.log:5`. |
| T3 Runtime | NEEDS-HUMAN | Confirm fetch/diff, scoped shard execution and report discovery in GitHub Actions — that runtime was not exercised; local checks and the observed unpatched-base run cannot establish those outcomes, especially with continue-on-error; `brief.md:54`, `reviewer-runtime.log:15`, `.github/workflows/mutants.yml:213`. |
| T4 Contribution | PASS | Prior art was independently checked by all three affected paths against merged history and all 28 closed/unmerged PR file lists; the five workflow overlaps are version bumps, and frozen multi-pass review is clean; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:4`, `gate-logs/T4-batch-review.log:13`. |
| T5 Judgment | PASS | No implementation defect was established in the specified cases: rerun tests distinguish script comments from other fields, cover nested steps, and reject unsupported structures explicitly; `xtask/tests/workflow_run_expressions.rs:582`, `xtask/tests/workflow_run_expressions.rs:641`, `xtask/tests/workflow_run_expressions.rs:697`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the hardening benefit, ownership of the deliberately limited YAML reader, and the T3 follow-up obligation — regression success alone does not establish operational or maintenance fitness; `brief.md:54`, `xtask/tests/workflow_run_expressions.rs:10`. |

No patch defect was established. The independent regression result supports the fix, the parsed workflow comparison supports its narrow scope, and the remaining uncertainty concerns execution on GitHub Actions.

Source citations resolve inside the supplied disposable `$PDCA_TARGET`; evidence-log and brief citations resolve in this review directory. The target base identifies `e343dac513e6a2908fc2078859f56b74cea8630b`, matching the brief. Stash/pop restored all three patch files byte-for-byte (`reviewer-red-green.log:50`), and the final whitespace check passed. The independent PyYAML scan found zero expressions across 73 scripts in 21 workflow files (`reviewer-workflow-check.log:6`).

The broader gates are supported by frozen logs; they were not independently rerun through the instance-scoped wrappers. Their dispositions are:

- **C4-ci — PASS, recorded evidence:** the log contains formatting, workspace Clippy/build/tests, dependency checks, conformance and DST; all 280 test-result summaries report zero failures, and the final result is successful (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5885`, `gate-logs/C4-ci.log:6609`). Independent reruns covered the changed test, formatting and focused Clippy.
- **C4-verify — PASS, independently reproduced:** the frozen four-test red→green agrees with the independent rerun (`gate-logs/C4-verify.log:40`, `reviewer-red-green.log:62`).
- **C4-diff-cov — N/A:** no production Rust lines changed; the log expressly declines a coverage measurement (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants — N/A this round:** the row is pending for the settled round; no mutation result is claimed (`check-gates.json:73`).
- **T4-batch-review — PASS, recorded evidence:** all three review passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** contribution artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This is not a missing-evidence finding.
- **host-tikv — PASS, recorded compile evidence:** both requested feature-enabled Clippy commands finish successfully; this establishes compilation, not a live TiKV test (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

Prior-art investigation is complete for the affected paths. The API returned 31 workflow-history commits, seven AGENTS.md commits and no history for the new test path. All 28 closed/unmerged PRs were inspected by changed filename; the five matching patches only update install-action versions. Queries, commit titles, filenames and matching patches are preserved in `reviewer-prior-art.log:9`.

Runtime sign-off needs logs from a run containing this exact patch. The recent [mutation run](https://github.com/getwyrd/wyrd/actions/runs/52098523834) uses the unpatched base and supplies no patch verification (`reviewer-runtime.log:7`). No patch-specific run evidence was obtained. To discharge T3:

1. On the draft PR, select its exact-head mutation run using `gh run list -R getwyrd/wyrd --workflow mutants.yml --event pull_request --branch BRANCH --json databaseId,headSha,conclusion`, then inspect it with `gh run view RUN_ID -R getwyrd/wyrd --log`. In `mutants-pr`, verify successful fetch and diff against the target branch, no git error, and the following `mutants in this diff: N` line. A zero count by itself is insufficient (`brief.md:60`).
2. After merge, inspect the next scheduled mutation run with `gh run list -R getwyrd/wyrd --workflow mutants.yml --event schedule --json databaseId,headSha,conclusion` and `gh run view RUN_ID -R getwyrd/wyrd --log`. Verify that a full-sweep shard tests mutants without a shard-argument error and uploads its report (`brief.md:63`).
3. In the same run, compare downloaded shard reports with the survivors output: every downloaded report must count as present, and the incomplete-shards list must name only absent reports (`brief.md:65`). These observations remain human follow-up, not builder-fixable findings.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 289

**Result: I tried to refute the fix and could not.** The red→green proof is real, the edited steps behave as before, and I found no input where the guard reports a script expression as clean. Two items need a human; neither can be fixed by another build round.

## For the human

- NEEDS-HUMAN [human] — **No GitHub run has been seen, and rebuilding cannot supply one.** `.github/workflows/mutants.yml:139`, `:235` and `:285` have only been exercised locally. Both mutation steps carry `continue-on-error: true` (`:120`, `:213`), so a green check proves nothing. Read the logs as `brief.md` § Verification posture describes: `mutants-pr` on the draft PR, then `mutants-full` and the survivors step after merge. My stubbed comparison below lowers the risk but does not replace those logs.
- NEEDS-HUMAN [human] — **Decide whether the project wants to own this YAML reader.** The brief rated the work "low" and asked for a scan by indentation. The result is a 759-line test file with a hand-written YAML reader (`xtask/tests/workflow_run_expressions.rs:48-436`). It rejects what it cannot read, which is the safe choice, but the cost is that some valid YAML turns `cargo xtask ci` red. I confirmed this for an anchor anywhere in a workflow, `--- # comment` on the first line, a tab after a quoted value, and any step key missing from `OTHER_STEP_KEYS` (`:440`). All current workflows pass. The alternative is a YAML crate used only by tests, which the brief ruled out.

## Weak spot in the tests (optional, not worth a round by itself)

- **The fixtures do not pin where an empty or explicitly indented value ends.** The current code handles all three cases below correctly. However, each one-token slip makes the guard miss the expression silently while all four tests stay green. I ran each one:
  - `:160`, `>` changed to `>=`: `- env:` followed by `  run: echo ${{ x }}` is reported clean.
  - `:395`, `.max(parent + 1)` dropped: `- name: |` followed by `  run: echo ${{ x }}` is reported clean.
  - `:372`, `parent + digit` changed to `parent - digit`: `- name: |2`, `    a`, `  run: echo ${{ x }}` is reported clean.

  Adding those three snippets to `an_expression_in_a_script_is_reported` (`:582`) closes the gap. It is not tagged for a rebuild because the shipped behaviour is right. The pending `C5-mutants` row will not show this: the `C4-diff-cov` row records that no production Rust lines changed.

## What I attacked, and what held

- **Red→green evidence: holds.** I compiled the test file on its own and ran it against both versions of the workflow. Before the fix, `no_workflow_script_contains_an_expression` (`xtask/tests/workflow_run_expressions.rs:535`) fails and names `mutants.yml:138`, `:139`, `:231` and `:280`. After it, all four tests pass. The test reads the committed workflow files, not a copy. The other three tests exercise only the scanner, so they pass on both legs, as expected.
- **Changed workflow behaviour: none found.** A structural comparison shows that only the three intended steps changed. I ran the old and new scripts with stubbed `git`, `cargo`, `sudo` and `gh`, using shards 0, 10 and 31, two event names, a base branch containing `/`, and full, partial and missing reports. Exit code, output, every command's arguments and the issue body were identical. `--shard "$SHARD/32"` (`mutants.yml:235`) reaches `sudo` already expanded, as `31/32`.
- **The injection itself: closed.** With a base branch named `a$(touch${IFS}pwned)`, the old PR step runs the command and the new one (`mutants.yml:139-140`) does not.
- **Getting an expression past the scanner: not achieved.** I compared it with PyYAML, libyaml, ruamel, `yaml` and `js-yaml` on about 1.4 million mutated workflows. It rejected most of them and accepted about 120,000. The only disagreements (135) were `js-yaml` dropping a line break after `"$\` and a blank line. The other parsers keep that line break or reject the file, so no expression forms. I did not have GitHub's own parser to test against.
- **Script-bearing step keys: complete.** `OTHER_STEP_KEYS` (`:440`) matches the step definitions in GitHub's current `workflow-v1.0.json`. There, only `run` holds a script and only `parallel` nests steps, and the scanner handles both.
- **CI blind spot: none.** `ci.yml` skips its Rust job only for docs, Markdown and licence files, so a PR that edits only a workflow still runs this test. The repository has no composite actions that the guard would miss.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the environment-variable substitutions at `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:225`, and `.github/workflows/mutants.yml:278`; the scanner, traversal, and regression fixtures at `xtask/tests/workflow_run_expressions.rs:48`, `xtask/tests/workflow_run_expressions.rs:478`, and `xtask/tests/workflow_run_expressions.rs:582`; and the convention at `AGENTS.md:96`.

Validation evidence: the frozen C4-ci log reports all checks passed. C4-verify records four passing tests with the fix and a failing repository scan identifying all four original expressions without it. Gates were not rerun; target source was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: CI runner and build integrity; GitHub workflow-context values → shell execution (§14.5 Supply-chain compromise; §14.9 Build / release integrity). No runtime storage or tenant boundary changes (§14.1–§14.2).

No implementation security findings or weakened defences found. The four substitutions now use quoted environment variables (`.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:227`, `.github/workflows/mutants.yml:278`); the shard argument expands before `sudo`. The diff adds no dependencies, action pins, permissions, credential exposure, or unsafe code.

- Threat-model currency — `AGENTS.md:96` establishes a new supply-chain mitigation, enforced by `xtask/tests/workflow_run_expressions.rs:535`, but `docs/design/architecture/14-threat-model.md:116` (§14.5 Supply-chain compromise) and `docs/design/architecture/14-threat-model.md:160` (§14.7 Supply-chain) omit it. Record the prohibition on expression interpolation in workflow scripts, the environment-variable boundary, and this regression test in those living entries. This is a documentation update, not a weakened defence or missing test.

The guard turns parsing errors into failures (`xtask/tests/workflow_run_expressions.rs:555`) and includes script-expression, non-script, and unsupported-input fixtures (§14.6 Abuse-case tests). Frozen C4 logs record all four tests passing and the repository scan failing on all four original substitutions when the workflow fix is reverted. This was a reading review; no builds or tests were run, and GitHub job execution was not independently verified.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The edited mutants-pr, mutants-full and mutants-survivors steps have never run on GitHub Actions, so fetch/diff, scoped shard execution and report discovery are unproven on a real runner. | .github/workflows/mutants.yml:139 | check-review T3 Runtime \(NEEDS-HUMAN\); also check-advisory-adversary, §6 \[impl\] T3 row and three deferred external-dependency rows |
| HUMAN | P2 | The project must decide whether to own a 759-line hand-written YAML reader in the test, which fails CI on some valid YAML: anchors, \`--- # comment\`, tabs, and step keys not in OTHER\_STEP\_KEYS. | xtask/tests/workflow\_run\_expressions.rs:48-436 | check-advisory-adversary |
| IMPL | P3 | Fixtures do not pin where an empty or explicitly indented value ends: three one-token mutations at :160, :395 and :372 would make the guard miss expressions while all tests stay green. | xtask/tests/workflow\_run\_expressions.rs:582 | check-advisory-adversary |
| IMPL | P3 | The threat model's §14.5 and §14.7 do not record the new no-expression-in-run rule, the environment-variable boundary, or the regression test enforcing them. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |

Proposed follow-up issues (IMPL P3):

* Add fixtures pinning value-end detection \(empty value, block scalar, explicit indent\) in workflow\_run\_expressions
* Record workflow script-expression prohibition and its test in threat model §14.5/§14.7

Notes: All gating gates pass. C4-verify shows red→green, naming mutants.yml:138, :139, :231 and :280. T4 batch review is clean, and the reviewer and adversary found no patch defect. C5-mutants is pending and T4-contribution is deferred to publish; neither is a finding. Three §6 human items from plan review are already resolved in the current brief, so they are not listed: script comments \(brief now requires keeping all run-block lines, plus fixtures\), masked-failure evidence \(Verification posture now lists what to read in the logs\), and the sibling-path repro \(now uses $PDCA\_TARGET\). The human may tick them off. The 'external dependency REFUTED' row only shows that the workflow exists on GitHub, not that the patch has run there; it is folded into the runtime finding. This is the sixth build round \(5 auto-iterations, test file about 28 KB versus about 3.4 KB of logic\). The remaining items are human-only, so another rebuild would not help.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T3 Runtime — Confirm fetch/diff, scoped shard execution and report discovery in GitHub Actions — that runtime was not exercised; local checks and the observed unpatched-base run cannot establish those outcomes, especially with continue-on-error; `brief.md:54`, `reviewer-runtime.log:15`, `.github/workflows/mutants.yml:213`.
- [x] Validation — fitness-to-purpose — Accept the hardening benefit, ownership of the deliberately limited YAML reader, and the T3 follow-up obligation — regression success alone does not establish operational or maintenance fitness; `brief.md:54`, `xtask/tests/workflow_run_expressions.rs:10`.
- [x] **No GitHub run has been seen, and rebuilding cannot supply one.** `.github/workflows/mutants.yml:139`, `:235` and `:285` have only been exercised locally. Both mutation steps carry `continue-on-error: true` (`:120`, `:213`), so a green check proves nothing. Read the logs as `brief.md` § Verification posture describes: `mutants-pr` on the draft PR, then `mutants-full` and the survivors step after merge. My stubbed comparison below lowers the risk but does not replace those logs.
- [x] **Decide whether the project wants to own this YAML reader.** The brief rated the work "low" and asked for a scan by indentation. The result is a 759-line test file with a hand-written YAML reader (`xtask/tests/workflow_run_expressions.rs:48-436`). It rejects what it cannot read, which is the safe choice, but the cost is that some valid YAML turns `cargo xtask ci` red. I confirmed this for an anchor anywhere in a workflow, `--- # comment` on the first line, a tab after a quoted value, and any step key missing from `OTHER_STEP_KEYS` (`:440`). All current workflows pass. The alternative is a YAML crate used only by tests, which the brief ruled out.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The scanner contract permits a false green for script comments.** `brief.md:15-22` promises to reject every expression in a `run:` script, but its required scanner fixtures omit shell-comment lines; `brief.md:45-46` directs Do toward the existing indentation scanners. At `$PDCA_TARGET`, `xtask/tests/consistency_ci_job.rs:119-123` and `xtask/tests/fdb_harness.rs:664-668` explicitly discard those lines. Following that precedent can satisfy the listed fixtures while violating the promised invariant: comments inside a YAML block scalar are still script text, and expression expansion precedes shell parsing (`brief.md:8`). Revise the brief to require retaining all block-scalar content and a fixture distinguishing shell comments inside `run:` from YAML comments outside it.
- [x] **The behavioral verification leaves masked failures unaccounted for.** `brief.md:32` promises the same fetch, diff, shard and report paths, but `brief.md:47-50` only asks the human to confirm that the workflow “still runs.” At `$PDCA_TARGET`, `.github/workflows/mutants.yml:120` and `:212` set `continue-on-error: true`; the survivors script treats missing report paths as absent shards (`:280`) and reports that condition without failing (`:295-310`). Thus a successful job/run is compatible with broken variable wiring, and the expression-absence test cannot distinguish it. Specify the evidence the human must inspect: successful fetch/diff commands, the intended shard argument, and discovery of the artifacts actually downloaded. Preserve the existing non-gating policy; make the observation criteria explicit.
- [x] **The reproduction instruction selects an undeclared checkout.** `brief.md:40` hardcodes `git -C ../wyrd`, whereas this run supplies the target through `$PDCA_TARGET` at `/var/tmp/pdca/wyrd-pdca-9c587031/issue_289/pdca-plan-target-9gaa1tpj/target`. That command can fail or inspect a different checkout instead of the resolved source. Replace the sibling-path assumption with the supplied target variable. The declared repository/base itself does resolve: the target remote is `getwyrd/wyrd`, and target HEAD, `main`, and `origin/main` all resolve to `e343dac513e6a2908fc2078859f56b74cea8630b`.
- [x] external dependency: a GitHub Actions run of the edited `mutants.yml` — a builder may not push, so there is no log showing that `mutants-pr`, `mutants-full` and the survivors step still work on a real runner
- [x] external dependency: GitHub Actions runner — the edited `mutants-pr`, `mutants-full` and `mutants-survivors` steps cannot be run on GitHub from Do, so their real fetch/diff, scoped shard run and report discovery are unproven until the draft PR and the next nightly or manual run
- [x] builder-declared external dependency `GitHub Actions runner` was REFUTED deterministically — its detect cmd (`gh workflow view mutants.yml --repo getwyrd/wyrd`) exited 0, so the dependency is present and full Check ran (#341); weigh the builder's claim against the review before accept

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
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: add three fixtures to `workflow_run_expressions.rs` that pin where an empty, block or explicitly indented value ends (adversary, round 6; each one-token slip leaves all tests green)
- Follow-up issue: record the no-expression-in-`run:` rule and its test in the threat model, §14.5 and §14.7
