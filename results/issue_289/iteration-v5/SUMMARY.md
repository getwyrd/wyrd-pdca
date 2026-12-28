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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.27s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #289: remove GitHub expressions from workflow shell scripts and enforce that rule across workflows; no implementation defect found, with Actions runtime and fitness-to-purpose awaiting human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The hardening has a bounded, falsifiable criterion and correctly limits who controls the target branch; script contents and permitted sibling expressions are distinguished explicitly; `brief.md:12`, `brief.md:15`, `brief.md:22`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the workflow fix makes the actual repository test fail on all four original expressions, while its three fixture tests pass; `reviewer-red-green-pinned.log:25`, `reviewer-red-green-pinned.log:37`. |
| C3 Change | PASS | The three changed files fit the authorized scope; independent parsed comparison preserves triggers, permissions, matrix and error policy after accounting for the intended substitutions; `brief.md:33`, `reviewer-workflow-check.log:5`, `.github/workflows/mutants.yml:137`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives four passing tests with the pinned compiler; frozen Cargo evidence also shows the regression and full CI passing; `reviewer-red-green-pinned.log:65`, `gate-logs/C4-verify.log:40`, `gate-logs/C4-ci.log:6609`. |
| C5 Causal adequacy | PASS | Context values now reach the shell as data, removing the interpolation cause; unsupported scanner input fails explicitly, and no runtime capability probe masks a load-time cause; `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:235`, `xtask/tests/workflow_run_expressions.rs:515`. |
| T1 Structure | PASS | The guard is a self-contained integration test with no added dependency or production coupling, and the existing workspace test command includes it; `xtask/tests/workflow_run_expressions.rs:14`, `xtask/src/main.rs:1696`, `gate-logs/C4-ci.log:5686`. |
| T2 Shape | PASS | The supported YAML subset and refusal behavior are explicit, diagnostics retain source lines, and formatting passes with the repository's Rust version and edition; `xtask/tests/workflow_run_expressions.rs:7`, `xtask/tests/workflow_run_expressions.rs:511`, `reviewer-red-green-pinned.log:5`. |
| T3 Runtime | NEEDS-HUMAN | Confirm fetch/diff, scoped shard execution and report discovery in GitHub Actions — that runtime was not exercised; local parsing and shell syntax cannot establish these outcomes, especially with continue-on-error; `brief.md:54`, `reviewer-workflow-check.log:7`, `.github/workflows/mutants.yml:213`. |
| T4 Contribution | PASS | Exact-path merged-history and closed/rejected-PR checks found no conflicting precedent, and the frozen three-pass review is clean; the contribution-artifact audit is N/A until publish; `reviewer-prior-art.log:3`, `reviewer-prior-art.log:8`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | Explicit assertions distinguish script contents from sibling values and reject unreadable syntax, including the prior parser concerns; all pass independently, with no remaining implementation finding; `xtask/tests/workflow_run_expressions.rs:542`, `xtask/tests/workflow_run_expressions.rs:594`, `xtask/tests/workflow_run_expressions.rs:641`, `reviewer-red-green-pinned.log:60`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the hardening and documented YAML subset for ongoing workflow maintenance — automated exclusion checks cannot decide whether the syntax restrictions and operational results meet maintainers' needs; `xtask/tests/workflow_run_expressions.rs:7`, `brief.md:54`. |

Source citations resolve against the supplied `$PDCA_TARGET`; brief, gate and reviewer-log citations resolve in this review directory. The target matched the supplied patch, and all three changed files were restored byte-for-byte after both test legs (`reviewer-red-green-pinned.log:68`).

Independent verification establishes the specified exclusion property. I compiled the unchanged, standard-library-only integration-test source with `rustc +1.96.0 --edition=2021 --test`, setting `CARGO_MANIFEST_DIR` to the target's `xtask` directory. The test read the real workflow files: red was three fixture passes and one repository-test failure naming four expressions; green was four passes. This was an actual compile and execution, not a substitute scanner. The independent YAML comparison and `bash -n` checks passed for all three edited scripts, and all 21 workflow YAML files parsed (`reviewer-workflow-check.log:1`).

Frozen gate evidence supports the broader checks; I did not rerun the instance-scoped wrappers or the full workspace build:

- **C4-ci — PASS:** the log contains fmt, clippy, build, workspace tests, dependency checks, conformance and DST execution, ending successfully; the new test actually ran (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5686`, `gate-logs/C4-ci.log:5885`, `gate-logs/C4-ci.log:6609`).
- **C4-verify — PASS:** the captured Cargo invocation reports four green tests and the expected single red repository test with all four original locations (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:27`).
- **C4-diff-cov — N/A:** there are no changed production Rust lines to measure (`gate-logs/C4-diff-cov.log:10`).
- **T4-batch-review — PASS:** all three recorded passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** the PR description is deliberately not drafted yet; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS:** both requested feature-enabled clippy builds finish; this establishes compilation, not a live-service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

The C5-mutants row remains **pending** for the settled round and supplies no mutation log (`check-gates.json:69`). No mutation result is claimed here; C5's causal judgment rests on the inspected fix and executed regression. Production-code mutation coverage is inapplicable to this workflow/documentation/integration-test diff (`gate-logs/C4-diff-cov.log:10`).

The prior-art investigation is complete for the affected paths. The GitHub connector returned 31 historical commits for `.github/workflows/mutants.yml`, seven for `AGENTS.md`, and none for the new test; I inspected the 37 distinct commits' affected-file changes. I also checked changed-file lists for all 28 closed/unmerged search candidates. Only five genuinely unmerged PRs touched an affected path, each solely updating the workflow's install-action version. No rejected equivalent was found. Query URLs, commit references and matching patches are retained in `reviewer-prior-art.json`; the concise results are at `reviewer-prior-art.log:3`.

The remaining operational decision needs real Actions logs. The brief says external dependencies are “none” for the local regression, but preserving hosted job behavior still depends on GitHub Actions, `sudo systemd-run`, cargo-mutants and artifact transfer. None was exercised by this review. The open-PR investigation found nine Dependabot PRs and no PR for this patch, so no patched run was available to identify (`reviewer-prior-art.log:12`). A successful status alone cannot discharge this decision because the mutation steps tolerate errors (`.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`).

For human runtime validation:

1. On the patch's draft PR, list its runs with `gh run list --repo getwyrd/wyrd --workflow mutants.yml --branch "$PR_BRANCH" --event pull_request --json databaseId,headSha,conclusion`, setting `PR_BRANCH` to that branch. Select the matching commit and inspect `gh run view "$PR_RUN" --repo getwyrd/wyrd --log`. In `mutants-pr`, require successful fetch/diff against `main` and the subsequent `mutants in this diff: N` line. Zero mutants is expected here and proves nothing without the absence of git errors (`brief.md:60`).
2. After merge, observe the next nightly run or manually dispatch `gh workflow run mutants.yml --repo getwyrd/wyrd --ref main`. Inspect the selected run with `gh run view "$FULL_RUN" --repo getwyrd/wyrd --log`. Require a full-sweep shard to test its assigned mutants without a `--shard` error and upload its report. Compare uploaded reports and survivor reporting: every downloaded shard report must count as present; “Incomplete” may name only genuinely absent reports (`brief.md:63`, `.github/workflows/mutants.yml:249`, `.github/workflows/mutants.yml:285`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 289

**The workflow edit stands; the guard is refuted.** I could not break the four changes in `mutants.yml`. The new test misses a documented GitHub step type, so the success criterion "no `run:` script in any file … and a test checks that" is not met.

## Findings

- NEEDS-HUMAN [impl] — **A `run:` inside a `parallel:` step passes the guard silently.** `xtask/tests/workflow_run_expressions.rs:477` looks for `run` only directly in each entry of `jobs.<id>.steps`. GitHub also accepts `- parallel:`, whose value is a list of steps with their own `run:`. It is documented as `jobs.<job_id>.steps[*].parallel` in GitHub's workflow syntax reference, and `workflow-v1.0.json` in `actions/languageservices` defines `parallel-steps` as a sequence of `steps-item`.
  - Failing case: I planted this at the top of a job's `steps:` in `dco.yml`, in a scratch clone with the fix applied. All 4 tests stayed green.
    ```yaml
    - parallel:
        - name: n
          run: echo "${{ github.head_ref }}"
    ```
  - `github.head_ref` is chosen by the PR author, so this is the dangerous form of the defect, not the harmless one fixed here. The flow form `- parallel: [{run: '…'}]` is missed too.
  - No committed workflow uses `parallel:` today, so nothing is exposed now. The gap is in the "keep them out" half of the scope.
  - Fix: check the steps under `parallel` the same way as those under `steps`, and add block and flow fixtures. Rejecting step keys the check does not know would also cover the next step type GitHub adds.

- NEEDS-HUMAN [impl] — **`{?run: …}` is read as a key named `?run` and reported clean.** `xtask/tests/workflow_run_expressions.rs:252` treats `?` as a key marker only in front of a blank. Inside `{…}`, YAML 1.1 parsers need no blank.
  - Failing case: `- {?run: 'echo ${{ github.head_ref }}'}` gives no finding and no error. PyYAML (both loaders) reads the key as `run`. `?steps` inside a flow-form job is missed the same way.
  - YamlDotNet 5.3.0, the version `actions/runner` pins, has the same rule (`Scanner.cs:381`, `flowLevel > 0 || IsWhiteBreakOrZero(1)`). I read that source but did not run it, and I could not confirm which parser GitHub's server uses for workflow files.
  - Minor and contrived, but it breaks the file's own rule at `:11` ("what it cannot read, it must not report as clean"). The spaced form `{? run : …}` is already rejected at `:655`. Fix: make any leading `?` inside `{…}` / `[…]` an error, and add the fixture.

## Claims that are not warranted

- `AGENTS.md:97` says the test "enforces" the rule, and `xtask/tests/workflow_run_expressions.rs:7-12` says that what it cannot read is never reported as clean. Both are false until the `parallel:` case is fixed.
- The `T4-batch-review` pass ("0 blocking", three clean passes) does not show the guard is complete: all three passes missed `parallel:`.
- `C5-mutants` is pending and will say nothing about this patch. `cargo mutants --list --in-diff` on this diff answers "No mutants to filter", because the scanner lives in a test file. Do not read a later green C5 as evidence for the scanner.

## Attempted and not refuted

- **Red→green proof.** Reproduced independently. With `mutants.yml` reverted, `no_workflow_script_contains_an_expression` fails and names `mutants.yml:138`, `:139`, `:231` and `:280`. With the fix, all 4 tests pass. The test reads the committed workflow files, not copies.
- **The guard runs where it matters.** `ci.yml` skips the `rust` job only for `docs/*`, `*.md`, `LICENSE` and `NOTICE`, so a workflow-only PR still runs it. `gate-logs/C4-ci.log:5686-5692` shows it ran under `cargo xtask ci`.
- **The rest of the YAML reader.** I compared it with PyYAML on about 570,000 mutated workflows. Every silent miss I inspected was the `?` case above. The one false report was a malformed-looking block script and fails safe.
- **The edited steps.** `.github/workflows/mutants.yml:139-140`, `:235` and `:285` expand to the same text as before. `$SHARD` is expanded by the calling shell, before `sudo`. No step has a second `env:` key, and no `.rs`, `.sh`, `.toml` or `.yml` file elsewhere in the repository uses `BASE_REF`, `SHARD` or `EVENT_NAME`.
- **Not exercised:** the jobs on GitHub Actions. The brief already assigns that to the human reading the logs, so I raise no separate item.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness findings: the environment-variable substitutions preserve the fetch/diff arguments, expand the shard argument before `sudo`, and retain the report filename convention (`.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:235`, `.github/workflows/mutants.yml:285`). The scanner distinguishes script values from sibling fields and reports unsupported input as an error (`xtask/tests/workflow_run_expressions.rs:460`, `xtask/tests/workflow_run_expressions.rs:515`).
- No actionable reuse, simplification, or efficiency findings. The existing script-line helpers discard comments and cannot directly supply this guard's required semantics; keeping the scanner self-contained also satisfies the brief's red-leg compilation constraint (`xtask/tests/workflow_run_expressions.rs:362`, `xtask/tests/workflow_run_expressions.rs:542`).

Validation: inspected the target source and frozen gate logs. C4-ci ran all four new tests successfully; C4-verify passed after the fix and reported all four original expressions before it. No builds or GitHub Actions runs were performed during this advisory review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries touched: CI execution integrity and job credentials; workflow-context values crossing into runner shell execution (§14.5 Supply-chain compromise; §14.9 Build / release integrity). No storage-runtime assets or §14.2 boundaries change.

No weakened defence found. The patch strengthens script-injection protection: context values enter through `env:` and remain quoted shell arguments (`.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:227`, `.github/workflows/mutants.yml:278`). The shard expands before `sudo`. Permissions, action pins, dependencies and existing resource limits are unchanged.

- Threat-model currency — `AGENTS.md:96` introduces a repository-wide mitigation, enforced by `xtask/tests/workflow_run_expressions.rs:495` with abuse-case fixtures at `xtask/tests/workflow_run_expressions.rs:542` and unsupported-input rejection at `xtask/tests/workflow_run_expressions.rs:641`. Record this new workflow-context-to-shell defence and its tests in **§14.5 Supply-chain compromise** (`docs/design/architecture/14-threat-model.md:116`) and **§14.7 Threat → test map** (`docs/design/architecture/14-threat-model.md:160`); both currently omit it. This is a documentation finding, not a weakened defence or missing test.

Frozen `gate-logs/C4-verify.log` records all four tests passing with the fix and the repository guard rejecting all four original interpolations without it; `gate-logs/C4-ci.log` also records the four tests passing. Review was read-only; no build or tests were run. No NEEDS-HUMAN findings.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | A \`run:\` inside a \`parallel:\` step \(block or flow form\) is not scanned, so an expression there passes the guard silently. | xtask/tests/workflow\_run\_expressions.rs:477 | advisory adversary |
| IMPL | P2 | Inside a flow mapping, \`\{?run: …\}\` is read as a key named \`?run\` and reported clean instead of being refused. | xtask/tests/workflow\_run\_expressions.rs:252 | advisory adversary |
| HUMAN | P2 | The edited \`mutants-pr\`, \`mutants-full\` and survivors steps have not run on GitHub Actions, so fetch/diff, scoped shard execution and report discovery are unproven. | .github/workflows/mutants.yml:213 | reviewer \(T3 Runtime NEEDS-HUMAN\); also builder-declared external dependency, the deferred HUMAN item, and the REFUTED-dependency note |
| IMPL | P3 | The threat model's §14.5 and §14.7 do not record the new workflow-context-to-shell defence or its tests. | docs/design/architecture/14-threat-model.md:116 | advisory security review |

Proposed follow-up issues (IMPL P3):

* Record the workflow run-script expression guard in threat model §14.5 and §14.7

Notes: The literal criterion holds: no committed \`run:\` script contains \`$\{\{\`, the test proves red→green, and the gating T4 review is clean. The adversary nonetheless argues the guard is refuted by the \`parallel:\` gap, and AGENTS.md:97's claim that the test 'enforces' the rule overstates it until that gap is fixed. Three §6 HUMAN rows \(shell comments inside scripts, unspecified log evidence, the \`../wyrd\` sibling path\) are already resolved by the current brief text \(lines 15-22, 40-41, 47-60\), so the human can tick them. T3 Runtime was routed as \[impl\] in rounds 1–4 and drove rebuilds that could never close it; it is a human log check. C5-mutants will be vacuous for this diff because the scanner lives in a test file. This is auto-iter 4 and the patch is mostly test code.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Confirm fetch/diff, scoped shard execution and report discovery in GitHub Actions — that runtime was not exercised; local parsing and shell syntax cannot establish these outcomes, especially with continue-on-error; `brief.md:54`, `reviewer-workflow-check.log:7`, `.github/workflows/mutants.yml:213`.
- [ ] Validation — fitness-to-purpose — Accept the hardening and documented YAML subset for ongoing workflow maintenance — automated exclusion checks cannot decide whether the syntax restrictions and operational results meet maintainers' needs; `xtask/tests/workflow_run_expressions.rs:7`, `brief.md:54`.
- [ ] **A `run:` inside a `parallel:` step passes the guard silently.** `xtask/tests/workflow_run_expressions.rs:477` looks for `run` only directly in each entry of `jobs.<id>.steps`. GitHub also accepts `- parallel:`, whose value is a list of steps with their own `run:`. It is documented as `jobs.<job_id>.steps[*].parallel` in GitHub's workflow syntax reference, and `workflow-v1.0.json` in `actions/languageservices` defines `parallel-steps` as a sequence of `steps-item`.
- [ ] **`{?run: …}` is read as a key named `?run` and reported clean.** `xtask/tests/workflow_run_expressions.rs:252` treats `?` as a key marker only in front of a blank. Inside `{…}`, YAML 1.1 parsers need no blank.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] external dependency: GitHub Actions runner — the edited `mutants-pr`, `mutants-full` and `mutants-survivors` steps cannot be run on GitHub from Do, so their real fetch/diff, scoped shard run and report discovery are unproven until the draft PR and the next nightly or manual run
- [ ] builder-declared external dependency `GitHub Actions runner` was REFUTED deterministically — its detect cmd (`gh workflow view mutants.yml --repo getwyrd/wyrd`) exited 0, so the dependency is present and full Check ran (#341); weigh the builder's claim against the review before accept
- [ ] **The scanner contract permits a false green for script comments.** `brief.md:15-22` promises to reject every expression in a `run:` script, but its required scanner fixtures omit shell-comment lines; `brief.md:45-46` directs Do toward the existing indentation scanners. At `$PDCA_TARGET`, `xtask/tests/consistency_ci_job.rs:119-123` and `xtask/tests/fdb_harness.rs:664-668` explicitly discard those lines. Following that precedent can satisfy the listed fixtures while violating the promised invariant: comments inside a YAML block scalar are still script text, and expression expansion precedes shell parsing (`brief.md:8`). Revise the brief to require retaining all block-scalar content and a fixture distinguishing shell comments inside `run:` from YAML comments outside it.
- [ ] **The behavioral verification leaves masked failures unaccounted for.** `brief.md:32` promises the same fetch, diff, shard and report paths, but `brief.md:47-50` only asks the human to confirm that the workflow “still runs.” At `$PDCA_TARGET`, `.github/workflows/mutants.yml:120` and `:212` set `continue-on-error: true`; the survivors script treats missing report paths as absent shards (`:280`) and reports that condition without failing (`:295-310`). Thus a successful job/run is compatible with broken variable wiring, and the expression-absence test cannot distinguish it. Specify the evidence the human must inspect: successful fetch/diff commands, the intended shard argument, and discovery of the artifacts actually downloaded. Preserve the existing non-gating policy; make the observation criteria explicit.
- [ ] **The reproduction instruction selects an undeclared checkout.** `brief.md:40` hardcodes `git -C ../wyrd`, whereas this run supplies the target through `$PDCA_TARGET` at `/var/tmp/pdca/wyrd-pdca-9c587031/issue_289/pdca-plan-target-9gaa1tpj/target`. That command can fail or inspect a different checkout instead of the resolved source. Replace the sibling-path assumption with the supplied target variable. The declared repository/base itself does resolve: the target remote is `getwyrd/wyrd`, and target HEAD, `main`, and `origin/main` all resolve to `e343dac513e6a2908fc2078859f56b74cea8630b`.
- [ ] external dependency: a GitHub Actions run of the edited `mutants.yml` — a builder may not push, so there is no log showing that `mutants-pr`, `mutants-full` and the survivors step still work on a real runner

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Confirm fetch/diff, scoped shard execution and report discovery in GitHub Actions — that runtime was not exercised; local parsing and shell syntax cannot establish these outcomes, especially with continue-on-error; `brief.md:54`, `reviewer-workflow-check.log:7`, `.github/workflows/mutants.yml:213`.; **A `run:` inside a `parallel:` step passes the guard silently.** `xtask/tests/workflow_run_expressions.rs:477` looks for `run` only directly in each entry of `jobs.<id>.steps`. GitHub also accepts `- parallel:`, whose value is a list of steps with their own `run:`. It is documented as `jobs.<job_id>.steps[*].parallel` in GitHub's workflow syntax reference, and `workflow-v1.0.json` in `actions/languageservices` defines `parallel-steps` as a sequence of `steps-item`.; **`{?run: …}` is read as a key named `?run` and reported clean.** `xtask/tests/workflow_run_expressions.rs:252` treats `?` as a key marker only in front of a blank. Inside `{…}`, YAML 1.1 parsers need no blank.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
