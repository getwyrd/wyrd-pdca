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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #289 hardens workflow shell scripts against GitHub expression interpolation; independent checks pass with no implementation finding, while live Actions behavior and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Acceptance is locally falsifiable and distinguishes the interpolation rule from retained runtime behavior; `brief.md:15`, `brief.md:54`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix makes the repository scan fail on exactly the four original expressions while all eight fixture tests pass; `reviewer-red-green.log:46`, `reviewer-red-green.log:57`. |
| C3 Change | PASS | The affected jobs retain their triggers, permissions, matrix and artifact definitions; parsed comparison isolates the intended environment bindings and four substitutions; `reviewer-workflow-check.log:4`, `.github/workflows/mutants.yml:137`. |
| C4 Verification (red→green) | PASS | Restoring the patch makes all nine tests pass; independent formatting and targeted clippy checks also pass, with full CI supported by frozen output; `reviewer-red-green.log:93`, `reviewer-static-checks.log:14`, `gate-logs/C4-ci.log:6627`. |
| C5 Causal adequacy | PASS | Quoted environment data removes the script-text interpolation cause, including expansion before the privileged scope; no capability probe or fallback masks it; `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:237`, `.github/workflows/mutants.yml:287`. |
| T1 Structure | PASS | Enforcement runs in the existing xtask test target without adding a production dependency or changing runtime architecture; the new test root forbids unsafe code; `xtask/tests/workflow_run_expressions.rs:13`, `gate-logs/C4-ci.log:5695`. |
| T2 Shape | PASS | Failures identify the source file and line, and the documented unsupported YAML forms produce errors; formatting and lint checks pass; `xtask/tests/workflow_run_expressions.rs:485`, `xtask/tests/workflow_run_expressions.rs:767`, `reviewer-static-checks.log:1`. |
| T3 Runtime | NEEDS-HUMAN | Confirm fetch/diff, scoped shard execution and report discovery in real GitHub Actions — that runtime was not exercised, so local evidence establishes parsing and shell syntax only; `brief.md:54`, `reviewer-workflow-check.log:6`, `reviewer-prior-art.log:38`. |
| T4 Contribution | PASS | Merged history and closed/unmerged PR file lists were checked against all three affected paths; no rejected equivalent was found; contribution-artifact auditing is N/A until publish; `reviewer-prior-art.log:3`, `reviewer-prior-art.log:37`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | The regression cases now exercise the earlier script/data-boundary and structural-key concerns; no additional builder-fixable defect was established; `xtask/tests/workflow_run_expressions.rs:646`, `xtask/tests/workflow_run_expressions.rs:741`, `reviewer-red-green.log:93`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the no-interpolation policy and the guard's documented YAML subset for future workflow authoring — passing tests cannot decide whether those authoring constraints fit maintainers' needs; `AGENTS.md:96`, `xtask/tests/workflow_run_expressions.rs:7`, `brief.md:25`. |

Source citations resolve under `$PDCA_TARGET`; evidence citations resolve in this leaf directory. The disposable target matched `patch.diff` before and after the stash/pop rerun (`reviewer-red-green.log:1`, `reviewer-red-green.log:96`). No target-state caveat arose, and the patch was restored unchanged. No `INTEGRATION.md` was supplied or found under the target.

Independent verification used the actual Cargo test target, with no tool shim. A separate PyYAML scan found no expressions in 73 scripts across 21 workflow files, and all three edited scripts passed `bash -n` (`reviewer-workflow-check.log:1`). This supports local correctness, not live Actions execution. The broad instance-scoped gate wrappers were not rerun; their frozen logs were read:

- **C4-ci: PASS from captured execution.** The log includes the regression suite, dependency audits, conformance, statics checks and DST, ending successfully (`gate-logs/C4-ci.log:5695`, `gate-logs/C4-ci.log:5850`, `gate-logs/C4-ci.log:6627`).
- **C4-verify: PASS, independently corroborated.** The frozen red leg names the same four original expressions (`gate-logs/C4-verify.log:27`). **C4-diff-cov: N/A**, because no production Rust lines change (`gate-logs/C4-diff-cov.log:10`).
- **T4-batch-review: PASS from captured execution**, with three clean passes (`gate-logs/T4-batch-review.log:10`). **host-tikv: PASS from captured compilation**, for both the backend and server feature selection (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-contribution: N/A.** The description is drafted later, and the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). **C5-mutants remains pending**, explicitly assigned to the settled round; it supplies no green evidence here (`check-gates.json:70`).

The earlier prior-art uncertainty is resolved by direct investigation. Path-filtered main history returned 31 workflow commits, seven policy commits and no existing regression-test commits. All 28 closed/unmerged search candidates had their changed-file lists inspected; the five touching this workflow changed only install-action versions. Exact source URLs and relevant diffs are retained in `reviewer-prior-art.json`; the concise results are in `reviewer-prior-art.log:1`. The nine currently open PRs are Dependabot changes, so no open PR carrying this patch was available for runtime observation (`reviewer-prior-art.log:38`).

To discharge T3, inspect actual logs rather than job conclusions, because both mutation steps retain `continue-on-error` (`.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`):

1. Once the draft PR exists, locate its run with `gh run list -R getwyrd/wyrd --workflow mutants.yml --event pull_request`, then select it with `gh run view -R getwyrd/wyrd --log`. Verify its revision includes this patch, fetch/diff against `main` produce no Git errors, and `mutants in this diff: N` follows. Zero mutants alone is insufficient.
2. After merge, inspect the next nightly run, or launch the planned manual sweep with `gh workflow run mutants.yml -R getwyrd/wyrd --ref main`. Read one shard's log and confirm actual mutant execution, no shard-argument error, and an uploaded report.
3. In that same run, compare downloaded reports with the survivors result. Every downloaded shard must count as present; any `Incomplete: shard(s)` list must name only shards without reports (`.github/workflows/mutants.yml:271`, `.github/workflows/mutants.yml:287`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 289

**Result: I tried to refute the evidence, the fix and the verdict, and could not.** There are no
findings to route to the builder or the human. The bullets below say what I attacked, what
happened, and what stays unproven.

## Attempts that failed to refute

- **The red→green proof is genuine** (`xtask/tests/workflow_run_expressions.rs:470`). I re-ran it.
  With the fix, 9 of 9 pass. In a scratch clone of the unfixed base with only the test file added,
  exactly one test fails, and it names `mutants.yml:138`, `:139`, `:231` and `:280`. The test reads
  the committed workflow files, not a copy. PyYAML independently confirms that none of the 73 `run:`
  scripts in the 21 workflows holds an expression after the fix.
- **I found no input that slips past the reader** (`xtask/tests/workflow_run_expressions.rs:428`). I
  compared it with PyYAML on about 127,000 generated documents that PyYAML accepts, some of them
  mutated copies of the real workflows. About 26,000 had an expression in a script. The reader never
  returned "clean" for one of those: it reported the right lines or refused the file. The single
  false report was on a block script whose leading blank line is longer than its first text line,
  which YAML 1.2 forbids.
- **The fixtures pin the reader's logic** (`xtask/tests/workflow_run_expressions.rs:517-813`). I
  mutated the reader by hand: 126 mutants compiled, 124 were caught. The two survivors, both at
  `:350`, only affect an empty flow key such as `[a:,b]`, which cannot hold a script.
- **The workflow edit keeps its behaviour** (`.github/workflows/mutants.yml:137-140`, `:229-237`,
  `:280-287`). A structural diff shows only the three new `env:` entries and the four replaced
  expressions, with no duplicate `env:` key. Run locally against stubs, the full sweep passes
  `--shard 31/32` as one argument through `sudo`, the fetch and diff finish without a git error, and
  the survivors loop lists only the shards whose report is missing.

## Limits of the evidence

- **The edited jobs have not run on GitHub** (`.github/workflows/mutants.yml:120`, `:213`). My runs
  used stubs for `sudo` and `cargo`. Both mutation steps continue on error, so a green check proves
  nothing. The brief already assigns the log reading to the human, so I do not raise it again.
- **PyYAML is not GitHub's parser.** I could not install the YAML 1.2 `yaml` package from npm because
  the sandbox proxy refused it, so agreement with GitHub itself is not tested.
- **Two gate rows say nothing about this patch.** `C4-diff-cov` passed with no lines to measure.
  `C5-mutants` is pending and will also be empty: `cargo mutants --list` finds no mutants, because the
  patch's only Rust is under `xtask/tests/`. The hand mutation above is the only such evidence.
- **The guard is stricter than the rule in `AGENTS.md:96-97`.** It also rejects valid YAML it does not
  read, such as an anchor (`xtask/tests/workflow_run_expressions.rs:289`) or a leading `---`,
  anywhere in any workflow. It fails with a line number and a reason, the file's header documents it
  (`:9-11`), and no current workflow is affected, so I count this as a design choice, not a defect.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness findings in this diff. The environment bindings preserve the quoted fetch/diff arguments, expand the shard before invoking `sudo systemd-run`, and retain the uploaded-report naming convention (`.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:229`, `.github/workflows/mutants.yml:280`).
- No actionable reuse, simplification, or efficiency findings. The new scanner retains script comments, distinguishes script values from other fields, and reports unsupported structural forms (`xtask/tests/workflow_run_expressions.rs:195`, `xtask/tests/workflow_run_expressions.rs:412`, `xtask/tests/workflow_run_expressions.rs:448`). Existing line-oriented helpers omit comments and cannot directly replace it; the brief requires a self-contained test without a YAML dependency.

Validation: inspected the read-only target and frozen gate evidence. `C4-ci` records all nine scanner tests passing; `C4-verify` records the repository test failing on all four original expressions and passing with the fix. No tests were rerun, and no GitHub runtime verification is claimed. No NEEDS-HUMAN findings.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: CI execution and supply-chain integrity; GitHub workflow-context values → runner shell (§14.5 Supply-chain compromise). No storage-runtime assets or trust boundaries change.

- Threat-model documentation update — `AGENTS.md:96` and `xtask/tests/workflow_run_expressions.rs:470` introduce an enforced defense against workflow expression interpolation into scripts. Record that mitigation and its regression suite in `docs/design/architecture/14-threat-model.md:116` (§14.5 Supply-chain compromise) and `docs/design/architecture/14-threat-model.md:160` (§14.7 Threat → test map), consistent with §14.6's requirement to map defended attacks to tests. The current rows omit this newly added defense. This is a documentation finding only.

No weakened defense or missing abuse-case test identified by this reading review. The workflow changes at `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:229`, and `.github/workflows/mutants.yml:280` pass values through environment variables and consume them in quoted arguments. Shard expansion occurs before `sudo systemd-run`. Permissions, action pins, dependencies, and runtime security checks are unchanged (§14.5 Supply-chain compromise; §14.9 Build / release integrity; ADR-0030).

The guard turns parsing errors into failures (`xtask/tests/workflow_run_expressions.rs:492`); fixtures cover script comments, scalar styles, expression-bearing structural keys, and unsupported syntax (§14.6–§14.7). Frozen `gate-logs/C4-verify.log` records nine passing tests and rejection of all four original interpolations when the workflow fix is reverted; `gate-logs/C4-ci.log` confirms the suite runs in CI. No builds or tests were run for this review; live GitHub Actions behavior was not verified.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The edited \`mutants.yml\` jobs \(\`mutants-pr\` fetch/diff, \`mutants-full\` shard argument, survivors report discovery\) have not run on real GitHub Actions, so only local parsing, \`bash -n\` and stubbed runs support them. | .github/workflows/mutants.yml:120 | check-review T3 Runtime \(NEEDS-HUMAN\); build-notes NEEDS-HUMAN external dependency; §6 open items |
| IMPL | P3 | The threat model does not record the new workflow-expression guard as a §14.5 mitigation or as a row in the §14.7 threat-to-test map. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |

Proposed follow-up issues (IMPL P3):

* Record workflow run-script expression guard in threat model §14.5 and §14.7 test map

Notes: All gating gates pass, the three T4 review passes are clean, and red→green is independently confirmed: the test fails only on mutants.yml:138, :139, :231 and :280 before the fix, and 9 of 9 pass after it. The T3 runtime item has been sent back as IMPL for three rounds, and iteration 4's patch is byte-identical to iteration 3's. It cannot be fixed by rebuilding; it needs the human to read the GitHub logs as the brief describes. The three earlier deferred §6 human items \(script comments, masked-failure evidence, sibling-path repro\) are already resolved by the revised brief and the patch, so I did not relist them. Further context: - \*\*Guard stricter than the rule:\*\* the guard is a roughly 470-line YAML-subset reader, not the indentation scan the brief asked for. It refuses anchors, tags, \`---\` and expression keys, which is stricter than the AGENTS.md rule. Reviewers accept this as defensible, but the human should accept that authoring constraint. - \*\*New open PR:\*\* Dependabot PR #1357 now touches mutants.yml. The patch reportedly applies cleanly on top of it. - \*\*No mutation evidence from gates:\*\* C5-mutants will find no mutants, because the only Rust is under xtask/tests. The adversary's hand mutation \(124 of 126 caught\) is the only mutation evidence.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Confirm fetch/diff, scoped shard execution and report discovery in real GitHub Actions — that runtime was not exercised, so local evidence establishes parsing and shell syntax only; `brief.md:54`, `reviewer-workflow-check.log:6`, `reviewer-prior-art.log:38`.
- [ ] Validation — fitness-to-purpose — Accept the no-interpolation policy and the guard's documented YAML subset for future workflow authoring — passing tests cannot decide whether those authoring constraints fit maintainers' needs; `AGENTS.md:96`, `xtask/tests/workflow_run_expressions.rs:7`, `brief.md:25`.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] external dependency: a GitHub Actions run of the edited `mutants.yml` — a builder may not push, so there is no log showing that `mutants-pr`, `mutants-full` and the survivors step still work on a real runner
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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Confirm fetch/diff, scoped shard execution and report discovery in real GitHub Actions — that runtime was not exercised, so local evidence establishes parsing and shell syntax only; `brief.md:54`, `reviewer-workflow-check.log:6`, `reviewer-prior-art.log:38`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
