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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (11 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.14s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #289 — remove GitHub expressions from workflow shell scripts and prevent recurrence: the existing violations are fixed, but the scanner needs one implementation correction.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The hardening scope has a falsifiable repository-wide invariant, positive and negative scanner cases, and explicit runtime acceptance checks; `brief.md:15`, `brief.md:33`, `brief.md:54`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new test produced the expected four workflow diagnostics: 10 tests passed and the repository scan failed; `reviewer-red-green.log:42`, `reviewer-red-green.log:54`. |
| C3 Change | PASS | The workflow change stays within the specified behavior: parsed YAML differs only in three environment bindings and four substitutions; the corresponding policy is documented; `reviewer-workflow-check.log:4`, `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:229`, `.github/workflows/mutants.yml:280`, `AGENTS.md:96`. |
| C4 Verification (red→green) | PASS | Restoring the fix independently made all 11 compiled tests pass; frozen CI evidence also records success, while local fmt/clippy reruns lack those components; `reviewer-red-green.log:92`, `gate-logs/C4-ci.log:6616`, `reviewer-fmt.log:1`, `reviewer-clippy.log:1`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Correct structural-key interpretation before treating the guard as complete — its literal-name traversal differs from GitHub's normalization and can overlook a script covered by the invariant; `xtask/tests/workflow_run_expressions.rs:241`, `xtask/tests/workflow_run_expressions.rs:427`, `gate-logs/T4-batch-review.log:13`. |
| T1 Structure | PASS | The regression compiles independently of production changes, stays within the test crate, and introduces no dependency or production interface change; `xtask/tests/workflow_run_expressions.rs:12`, `xtask/tests/workflow_run_expressions.rs:14`, `brief.md:48`. |
| T2 Shape | PASS | The three changed files match the planned workflow, convention, and regression-test surfaces; job triggers, path filters, feature matrices, permissions, and report naming remain unchanged in parsed YAML; `patch.diff:1`, `reviewer-workflow-check.log:4`. |
| T3 Runtime | NEEDS-HUMAN | Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and shell syntax checks cannot establish successful fetch/diff, shard execution, or report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`. |
| T4 Contribution | FAIL | Resolve or record a reasoned disposition of the outstanding batch-review finding — its captured result remains red with one unresolved item; the later contribution-artifact audit is N/A at Check; `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`, `AGENTS.md:223`. |
| T5 Judgment | PASS | Removing interpolation addresses the stated cause without a capability probe or fallback; affected-path history and all 28 closed-unmerged PR file lists reveal no competing interpolation fix; `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:237`, `reviewer-prior-art.json:356`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the supported-YAML policy and the required Actions observation at sign-off — the scanner rejects unsupported representations, and a passing local guard cannot establish useful mutation-job results; `xtask/tests/workflow_run_expressions.rs:457`, `brief.md:54`. |

Source citations above resolve within `$PDCA_TARGET` (`target/`); evidence citations resolve within this review directory. The supplied patch reverse-checks cleanly against the target. Stash/pop verification restored all three changed files byte-for-byte (`reviewer-red-green.log:96`); no target-state caveat applies.

The remaining implementation concern is the existing batch-review finding, independently supported by source comparison. The scanner preserves mapping names as decoded YAML text and selects script fields using literal names (`xtask/tests/workflow_run_expressions.rs:186`, `xtask/tests/workflow_run_expressions.rs:241`, `xtask/tests/workflow_run_expressions.rs:425`). GitHub's parser processes mapping keys through its scalar parser and converts supported constant string expressions to literal strings before property lookup ([mapping-key processing](https://github.com/actions/languageservices/blob/main/workflow-parser/src/templates/template-reader.ts#L175-L205), [literal normalization](https://github.com/actions/languageservices/blob/main/workflow-parser/src/templates/template-reader.ts#L584-L591)). The guard must reject unsupported expression-bearing structural keys or normalize supported forms consistently before traversal, with regression coverage. This is a scanner-completeness defect; the four existing workflow substitutions are correct. The current 11-test suite does not establish that missing behavior.

Verification supports the existing edits and distinguishes local results from frozen gate evidence:

- Independent `cargo test --offline --locked -p xtask --test workflow_run_expressions`: exit 101 before the fix, exit 0 afterward; the same new test remained present throughout (`reviewer-red-green.log:58`, `reviewer-red-green.log:95`).
- Independent PyYAML parsing found 21 workflows and 73 script values with no expressions in the patched tree. All three edited scripts passed `bash -n`; the parsed workflow comparison confirmed only the planned environment substitutions (`reviewer-workflow-check.log:1`). These are syntax and structure checks, not Actions execution.
- C4-ci: PASS from its captured execution. The log contains fmt, clippy, build, tests, dependency checks and DST, ending with all checks passed (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5686`, `gate-logs/C4-ci.log:6616`). This reviewer could compile and run the regression, but rustfmt and clippy components are unavailable locally; their failed rerun attempts are host limitations, not patch failures (`reviewer-fmt.log:1`, `reviewer-clippy.log:1`).
- C4-verify: PASS, independently reproduced and consistent with the frozen log (`gate-logs/C4-verify.log:40`). C4-diff-cov: N/A because no production Rust lines changed (`gate-logs/C4-diff-cov.log:10`).
- host-tikv: PASS from the captured compilation of both requested feature selections; it is compile evidence, not service execution (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- T4-batch-review: FAIL as captured, with two clean passes and one unresolved finding; no additional batch was launched (`gate-logs/T4-batch-review.log:10`). T4-contribution: N/A because the contribution artifacts are drafted after Check and the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`).
- C5-mutants is pending under its settled-round scheduling; no mutation result is claimed (`check-gates.json:73`).

The prior-art investigation confirms the brief's path-based check. The GitHub commits API returned 31 changes for `.github/workflows/mutants.yml`, seven for `AGENTS.md`, and none for the new test at the stated base. Examining the file lists of all 28 closed-unmerged PRs found only five overlaps: install-action version bumps in [#1077](https://github.com/getwyrd/wyrd/pull/1077), [#794](https://github.com/getwyrd/wyrd/pull/794), [#786](https://github.com/getwyrd/wyrd/pull/786), [#781](https://github.com/getwyrd/wyrd/pull/781), and [#714](https://github.com/getwyrd/wyrd/pull/714). None changes interpolation. Counts, paths and commit identifiers are recorded in `reviewer-prior-art.json:1`.

Actual Actions observation remains owed. No open PR matching issue 289 was found, and this bundle supplies no run for the patched revision (`reviewer-prior-art.json:357`). To discharge T3:

1. On the draft PR, inspect the `mutants-pr` job with `gh run view <pr-run-id> --repo getwyrd/wyrd --log`. Verify that fetching and diffing against `main` produce no Git error and that `mutants in this diff: N` follows; zero alone is insufficient.
2. After merge, inspect the next scheduled run, or dispatch `gh workflow run mutants.yml --repo getwyrd/wyrd --ref main` and view its logs. Verify that one full-sweep shard actually tests mutants, accepts its shard argument, and uploads its report.
3. In the same run, compare downloaded shard reports with the survivors job's incomplete-shard list. Every downloaded report must count as present; listing all 32 as missing despite uploaded reports fails this check. Do not substitute a green workflow badge for these observations (`brief.md:57`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 289

One refutation landed, on the new guard. The workflow edit and the red→green evidence held up.

## Findings

- NEEDS-HUMAN [impl] — **A key written as an expression gets past the guard silently.** `xtask/tests/workflow_run_expressions.rs:427` compares the raw key text with `"run"`, and `:408` does the same for `"steps"`. GitHub first turns a key such as `${{ 'run' }}` into the plain string `run`.
  - **Failing case:** I added the step `- ${{ 'run' }}: echo "${{ github.head_ref }}"` to a copy of the fixed `mutants.yml`. All 11 tests still pass. Renaming a job's `steps:` to `${{ 'steps' }}:` also gives `Ok([])`, and that hides every script in the job.
  - **Why GitHub would run it:** in the public `actions/languageservices` source, `template-reader.ts` passes mapping keys through `parseScalar`, which returns a plain string for a single string literal. `TemplateReader.cs` in `actions/runner` has the same literal conversion. I read this in the source and did not run it on GitHub.
  - **Claim it breaks:** the module doc at `:9` says anything the reader does not cover is "an error, never a silent pass".
  - **Fix:** return an error when a mapping key at job or step level contains `${{`, and add both cases to `yaml_that_the_scanner_cannot_read_is_an_error` (`:625`). No current workflow has such a key there.
  - **Severity:** low. Nobody writes this by accident, and anyone who can edit a workflow can already run code in it. This is the same defect as the one blocking T4 finding; the `steps` form is new here.

## Attempted, could not refute

- **Red→green evidence.** I reproduced it outside the gate. Against the pre-fix workflows the test fails and names `mutants.yml:138`, `:139`, `:231` and `:280`; with the fix, 11 of 11 pass. Putting back any one of the four expressions alone also turns it red, on the right line. The test reads the committed workflow files, not a copy.
- **Scanner accuracy on ordinary YAML.** I compared it with libyaml and PyYAML on 280,000 mutated step lists. About 97,700 were valid YAML, and about 83,000 of those had an expression in a script. There were no missed expressions and no false reports. It refused 448 cases that at least one of the two libraries accepts; the ones I looked at were tabs, anchors, tags and similar odd forms.
- **Scanner accuracy on the real workflows.** I inserted an expression at every line of all 21 files, three ways each (8,412 variants). Each one inside a script was reported at the right line, and none outside a script was reported.
- **Byte order mark in mid-file.** libyaml skips a U+FEFF at the start of a line, so a `run:` after one is missed. I found no such rule in the current source of YamlDotNet or the `yaml` npm package, which GitHub's own tools use, so I do not count this as a defect.
- **Workflow behaviour** (`.github/workflows/mutants.yml:137-140`, `:229`, `:237`, `:280`, `:287`). Comparing the parsed file before and after shows only the three new `env:` entries and the four replaced lines. All three edited scripts pass `bash -n`. With a stub `sudo`, `SHARD=7` arrives as `--shard 7/32`. With 31 of 32 fake shard reports present, the survivors loop names only the missing one.
- **Side effects.** Nothing else in the repository reads `BASE_REF`, `EVENT_NAME` or `SHARD`. The `ci` workflow always starts and skips its Rust job only for docs-only changes, so a workflow-only PR still runs this test.

## Not verified

- The edited jobs were not run on GitHub. The brief already assigns that to the human reading the `mutants-pr` and nightly logs, so I raise no new item for it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `xtask/tests/workflow_run_expressions.rs:427`: Handle expression-derived structural keys before literal matching. The frozen `gate-logs/T4-batch-review.log` records that GitHub normalizes constant-expression mapping keys, while this reader retains their source text and only collects a scalar under the literal key `run`. Consequently, a script can be omitted from the new guard without a parsing error. Reject unsupported expression-bearing structural keys explicitly, or normalize supported keys before traversal, and cover that behavior with a regression test. The literal `jobs`/`steps` lookups at `xtask/tests/workflow_run_expressions.rs:405` and `xtask/tests/workflow_run_expressions.rs:408` need the same treatment. This corroborates the frozen T4 finding; it is not an additional gate.

No additional correctness findings or actionable reuse/simplification findings. All 11 committed tests passed when compiled directly from the read-only target; the three edited workflow scripts passed `bash -n`. These checks do not establish GitHub runtime behavior.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: CI execution integrity and job-token authority; GitHub workflow context → runner shell (§14.5 Supply-chain compromise; §14.9 Build/release integrity). No storage-runtime assets or boundaries change.

- NEEDS-HUMAN [impl] — `xtask/tests/workflow_run_expressions.rs:427`: the new guard silently skips scripts behind expression-bearing structural keys. Mapping readers retain the key text (`:186`, `:241`), traversal matches literal names, and unmatched scalar values are ignored (`:421`). GitHub's [workflow parser](https://github.com/actions/languageservices/blob/main/workflow-parser/src/templates/template-reader.ts) parses mapping keys through its expression reader and folds constant-string expressions into literal keys. Consequently, a supported script representation can contain forbidden interpolation while this guard reports no violations. This corroborates the frozen `T4-batch-review.log` finding; it is an incomplete new defence, not a regression in the four edited commands. Reject expression-bearing structural keys before traversal and add an abuse-case fixture asserting rejection or a reported script expression, never an empty success. The current fixtures at `:503` and `:626` do not cover this case. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.
- `AGENTS.md:96`, `docs/design/architecture/14-threat-model.md:116`, `docs/design/architecture/14-threat-model.md:160`: the patch introduces an enforced context-to-shell isolation rule, but the living catalog and test map omit this new mitigation. Record the environment-variable rule and `workflow_run_expressions` regression test under **§14.5 Supply-chain compromise / §14.7 Threat → test map**, including its workflow-script scope. This is a model-currency finding.

No weakened defence was found in the workflow substitutions at `.github/workflows/mutants.yml:139`, `:237`, and `:287`: variable expansions remain quoted, including expansion before `sudo systemd-run`. The patch adds no dependencies, action pins, permissions, or unsafe code. Frozen C4 evidence records all 11 guard tests passing and the repository test failing on the four original interpolations. Review was read-only; no builds, tests, or GitHub jobs were run. These findings are advisory.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The new guard silently skips scripts behind expression-bearing structural keys such as \`$\{\{ 'run' \}\}:\` or \`$\{\{ 'steps' \}\}:\`, which GitHub folds into literal keys; this keeps the gating T4 batch review red. | xtask/tests/workflow\_run\_expressions.rs:427 | T4-batch-review \(gating\); reviewer C5; advisory adversary, code-review and security-review |
| HUMAN | P2 | The edited \`mutants-pr\`, \`mutants-full\` and survivors jobs have not been run on GitHub Actions, so fetch/diff, shard execution and report discovery are unconfirmed. | .github/workflows/mutants.yml:120 | reviewer T3 Runtime |
| IMPL | P3 | The threat model's catalog and threat→test map do not record the new rule that workflow context reaches a shell only through \`env:\`, nor its regression test. | docs/design/architecture/14-threat-model.md:116 | advisory security-review |

Proposed follow-up issues (IMPL P3):

* Record workflow env-var script-injection rule and workflow\_run\_expressions test in threat model §14.5/§14.7

Notes: The four \`mutants.yml\` substitutions are correct and C4-verify independently confirms red→green, so the success criterion holds for the committed workflows. One defect remains: expression keys get past the guard, which is low severity but keeps T4 red. The adversary suggests a cheap fix: reject \`$\{\{\` in job- or step-level mapping keys and add both forms to the existing cannot-read fixture. The three \[human\] rows in §6 \(comment-line fixtures, log-observation criteria, \`$PDCA\_TARGET\` repro path\) are carried over from iteration 1. The revised brief already addresses each one, so the human can tick them. The reviewer's Validation row also asks the human to accept the scanner's policy of refusing anchors, aliases, tags and similar forms, even though GitHub accepts aliases. That is a defensible choice the patch has already made, so it is not listed as a finding. C5-mutants is pending to the settled round, and T4-contribution is deferred to publish. The builder also left scratch files behind in \`$PDCA\_SCRATCH/pdca-builder-289-red\`.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Correct structural-key interpretation before treating the guard as complete — its literal-name traversal differs from GitHub's normalization and can overlook a script covered by the invariant; `xtask/tests/workflow_run_expressions.rs:241`, `xtask/tests/workflow_run_expressions.rs:427`, `gate-logs/T4-batch-review.log:13`.
- [ ] T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and shell syntax checks cannot establish successful fetch/diff, shard execution, or report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.
- [ ] Validation — fitness-to-purpose — Accept the supported-YAML policy and the required Actions observation at sign-off — the scanner rejects unsupported representations, and a passing local guard cannot establish useful mutation-job results; `xtask/tests/workflow_run_expressions.rs:457`, `brief.md:54`.
- [ ] **A key written as an expression gets past the guard silently.** `xtask/tests/workflow_run_expressions.rs:427` compares the raw key text with `"run"`, and `:408` does the same for `"steps"`. GitHub first turns a key such as `${{ 'run' }}` into the plain string `run`.
- [ ] `xtask/tests/workflow_run_expressions.rs:427`: Handle expression-derived structural keys before literal matching. The frozen `gate-logs/T4-batch-review.log` records that GitHub normalizes constant-expression mapping keys, while this reader retains their source text and only collects a scalar under the literal key `run`. Consequently, a script can be omitted from the new guard without a parsing error. Reject unsupported expression-bearing structural keys explicitly, or normalize supported keys before traversal, and cover that behavior with a regression test. The literal `jobs`/`steps` lookups at `xtask/tests/workflow_run_expressions.rs:405` and `xtask/tests/workflow_run_expressions.rs:408` need the same treatment. This corroborates the frozen T4 finding; it is not an additional gate.
- [ ] `xtask/tests/workflow_run_expressions.rs:427`: the new guard silently skips scripts behind expression-bearing structural keys. Mapping readers retain the key text (`:186`, `:241`), traversal matches literal names, and unmatched scalar values are ignored (`:421`). GitHub's [workflow parser](https://github.com/actions/languageservices/blob/main/workflow-parser/src/templates/template-reader.ts) parses mapping keys through its expression reader and folds constant-string expressions into literal keys. Consequently, a supported script representation can contain forbidden interpolation while this guard reports no violations. This corroborates the frozen `T4-batch-review.log` finding; it is an incomplete new defence, not a regression in the four edited commands. Reject expression-bearing structural keys before traversal and add an abuse-case fixture asserting rejection or a reported script expression, never an empty success. The current fixtures at `:503` and `:626` do not cover this case. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-b
- [ ] **The scanner contract permits a false green for script comments.** `brief.md:15-22` promises to reject every expression in a `run:` script, but its required scanner fixtures omit shell-comment lines; `brief.md:45-46` directs Do toward the existing indentation scanners. At `$PDCA_TARGET`, `xtask/tests/consistency_ci_job.rs:119-123` and `xtask/tests/fdb_harness.rs:664-668` explicitly discard those lines. Following that precedent can satisfy the listed fixtures while violating the promised invariant: comments inside a YAML block scalar are still script text, and expression expansion precedes shell parsing (`brief.md:8`). Revise the brief to require retaining all block-scalar content and a fixture distinguishing shell comments inside `run:` from YAML comments outside it.
- [ ] **The behavioral verification leaves masked failures unaccounted for.** `brief.md:32` promises the same fetch, diff, shard and report paths, but `brief.md:47-50` only asks the human to confirm that the workflow “still runs.” At `$PDCA_TARGET`, `.github/workflows/mutants.yml:120` and `:212` set `continue-on-error: true`; the survivors script treats missing report paths as absent shards (`:280`) and reports that condition without failing (`:295-310`). Thus a successful job/run is compatible with broken variable wiring, and the expression-absence test cannot distinguish it. Specify the evidence the human must inspect: successful fetch/diff commands, the intended shard argument, and discovery of the artifacts actually downloaded. Preserve the existing non-gating policy; make the observation criteria explicit.
- [ ] **The reproduction instruction selects an undeclared checkout.** `brief.md:40` hardcodes `git -C ../wyrd`, whereas this run supplies the target through `$PDCA_TARGET` at `/var/tmp/pdca/wyrd-pdca-9c587031/issue_289/pdca-plan-target-9gaa1tpj/target`. That command can fail or inspect a different checkout instead of the resolved source. Replace the sibling-path assumption with the supplied target variable. The declared repository/base itself does resolve: the target remote is `getwyrd/wyrd`, and target HEAD, `main`, and `origin/main` all resolve to `e343dac513e6a2908fc2078859f56b74cea8630b`.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct structural-key interpretation before treating the guard as complete — its literal-name traversal differs from GitHub's normalization and can overlook a script covered by the invariant; `xtask/tests/workflow_run_expressions.rs:241`, `xtask/tests/workflow_run_expressions.rs:427`, `gate-logs/T4-batch-review.log:13`.; T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and shell syntax checks cannot establish successful fetch/diff, shard execution, or report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.; **A key written as an expression gets past the guard silently.** `xtask/tests/workflow_run_expressions.rs:427` compares the raw key text with `"run"`, and `:408` does the same for `"steps"`. GitHub first turns a key such as `${{ 'run' }}` into the plain string `run`.; `xtask/tests/workflow_run_expressions.rs:427`: Handle expression-derived structural keys before literal matching. The frozen `gate-logs/T4-batch-review.log` records that GitHub normalizes constant-expression mapping keys, while this reader retains their source text and only collects a scalar under the literal key `run`. Consequently, a script can be omitted from the new guard without a parsing error. Reject unsupported expression-bearing structural keys explicitly, or normalize supported keys before traversal, and cover that behavior with a regression test. The literal `jobs`/`steps` lookups at `xtask/tests/workflow_run_expressions.rs:405` and `xtask/tests/workflow_run_expressions.rs:408` need the same treatment. This corroborates the frozen T4 finding; it is not an additional gate.; `xtask/tests/workflow_run_expressions.rs:427`: the new guard silently skips scripts behind expression-bearing structural keys. Mapping readers retain the key text (`:186`, `:241`), traversal matches literal names, and unmatched scalar values are ignored (`:421`). GitHub's [workflow parser](https://github.com/actions/languageservices/blob/main/workflow-parser/src/templates/template-reader.ts) parses mapping keys through its expression reader and folds constant-string expressions into literal keys. Consequently, a supported script representation can contain forbidden interpolation while this guard reports no violations. This corroborates the frozen `T4-batch-review.log` finding; it is an incomplete new defence, not a regression in the four edited commands. Reject expression-bearing structural keys before traversal and add an abuse-case fixture asserting rejection or a reported script expression, never an empty success. The current fixtures at `:503` and `:626` do not cover this case. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-b. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
