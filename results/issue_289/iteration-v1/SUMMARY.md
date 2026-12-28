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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 15 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.81s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of issue #289, removing expressions from workflow shell scripts: the workflow fix passes its regression test, but the new scanner needs correction.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The hardening scope, four affected expressions, permitted non-script expressions and observable red→green criterion are explicit; `brief.md:14`, `brief.md:19`, `brief.md:31`. |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining its test produces exit 101: five fixtures pass and the repository scan reports all four original expressions; `pdca-reviewer-289-checks/red-green.log:4`, `gate-logs/C4-verify.log:26`. |
| C3 Change | PASS | The three changed files fit the brief; parsed workflow comparison confirms only the intended substitutions and environment values, preserving triggers, permissions, the shard matrix and other commands; `.github/workflows/mutants.yml:137`, `.github/workflows/mutants.yml:229`, `.github/workflows/mutants.yml:280`, `AGENTS.md:96`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives six passing tests and identical restored inputs; full CI is supported by frozen evidence, while this snapshot lacks the advisory-db gitlink; `pdca-reviewer-289-checks/red-green.log:63`, `gate-logs/C4-ci.log:6612`. |
| C5 Causal adequacy | PASS | The existing interpolation cause is removed at script construction; quoted environment expansion supplies the arguments without a capability probe or runtime fallback; `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:237`, `.github/workflows/mutants.yml:287`. |
| T1 Structure | PASS | The regression oracle is self-contained on the pre-fix tree, adds no crate dependency and forbids unsafe code; `xtask/tests/workflow_run_expressions.rs:12`, `xtask/tests/workflow_run_expressions.rs:14`. |
| T2 Shape | PASS | Formatting and whitespace checks pass; diagnostics identify workflow paths and lines, and the standing convention documents the enforced rule; `xtask/tests/workflow_run_expressions.rs:232`, `AGENTS.md:96`. |
| T3 Runtime | NEEDS-HUMAN | Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local YAML comparison and shell syntax checks cannot establish successful fetch/diff, shard execution or report discovery; `brief.md:54`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`. |
| T4 Contribution | FAIL | The frozen batch gate remains red with no recorded rejections, and independently confirmed scanner defects remain; the standing protocol requires findings to be fixed or explicitly disposed of; `gate-logs/T4-batch-review.log:13`, `AGENTS.md:223`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Correct the scanner's script-boundary classification — four valid fixtures with expression-free scripts are rejected, contradicting the requirement to allow expressions in other fields and causing spurious CI failures; `xtask/tests/workflow_run_expressions.rs:182`, `xtask/tests/workflow_run_expressions.rs:189`, `xtask/tests/workflow_run_expressions.rs:196`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the corrected guard and observed Actions logs meet issue #289's hardening goal — local red→green proves removal of today's four expressions, while successful operation and acceptable future-workflow coverage still need sign-off; `brief.md:14`, `brief.md:54`. |

Source citations without an evidence-directory prefix are relative to `$PDCA_TARGET`. The supplied source is readable and matches the patch; the disposable Git index omits an unrelated advisory-database gitlink, as detailed below. The stash was popped successfully and all three reviewed files were checked against their original hashes. The findings below are advisory; the harness owns acceptance.

The scanner has three independently confirmed classification defects. These are implementation concerns, not a request to broaden the workflow hardening scope:

- **Restrict inspection to the script value in flow mappings.** At `xtask/tests/workflow_run_expressions.rs:182`, the scanner searches an entire step mapping, including `env` and `name`. Two valid fixtures with expressions confined to those fields each report line 2 although their decoded scripts contain no expression. This rejects the very environment-variable pattern the brief requires.
- **Distinguish step scripts from unrelated keys named `run`.** At `xtask/tests/workflow_run_expressions.rs:189`, any matching key becomes a script. A valid step using an environment variable named `run` reports its environment assignment on line 4. Recognizing the key without its mapping context makes a compliant workflow fail CI.
- **Preserve non-script quoted-scalar context.** At `xtask/tests/workflow_run_expressions.rs:196`, continuation state for a quoted step name is discarded. A continuation inside that name resembling a `run` key is then reported on line 3. Text belonging to a name must remain outside the script scan.

These results use an unchanged copy of the supplied Rust scanner, compiled with four additional assertion tests outside the target. PyYAML independently parsed each fixture and confirmed that every actual script was expression-free. The six supplied tests passed; all four added tests failed (`pdca-reviewer-289-checks/scanner-probes.log:45`). The supplied negative fixture does not cover these cases (`xtask/tests/workflow_run_expressions.rs:293`). The frozen batch log also contains other syntax/alias concerns; its 15 entries overlap and are not 15 independently verified defects.

The direct red→green rerun used `cargo test -p xtask --test workflow_run_expressions --offline`, retaining the new test across `git stash push` / `git stash pop`. An independent decoded-YAML scan found no expressions in 73 scripts across 21 workflow files. `bash -n` accepted every script in `mutants.yml`. These are local verification results, not substitutes for an Actions run (`pdca-reviewer-289-checks/workflow-check.log:4`).

The full local CI rerun encountered a **target-state caveat**, not a patch defect. `git ls-files --stage .github/advisory-db` returns no entry. The existing advisory-db integration test therefore fails with “not a submodule gitlink in the index”, and the advisory preparation step fails for the same reason (`pdca-reviewer-289-checks/ci-attempt.log:5286`, `pdca-reviewer-289-checks/ci-attempt.log:5304`). The rerun completed with exit 1 and exactly two reported failures, both caused by that missing gitlink (`pdca-reviewer-289-checks/ci-attempt.log:6019`). Formatting, workspace clippy, build, conformance and the subsequent DST checks passed; the ordinary workspace-test invocation stopped at the unrelated advisory-db test. The frozen gate genuinely fetched the pinned database and passed its default and all-feature audits (`gate-logs/C4-ci.log:5840`, `gate-logs/C4-ci.log:5864`, `gate-logs/C4-ci.log:5883`, `gate-logs/C4-ci.log:5886`); the missing snapshot metadata does not overturn that evidence or the independent per-fix red→green.

The remaining gate evidence is accounted for:

- **C4-diff-cov: N/A.** No production Rust line changes; the frozen log explicitly reports nothing to measure (`gate-logs/C4-diff-cov.log:10`).
- **C5-mutants: N/A for this diff's production-code mutation coverage.** The recorded row is pending for the settled round, not passed (`check-gates.json:70`). An independent `cargo mutants --list --in-diff <patch.diff> --package xtask` returns exit 0 with “No mutants to filter” and zero candidates; this supplies no evidence about the scanner's semantic adequacy (`pdca-reviewer-289-checks/mutation-list.log:2`).
- **T4-contribution: N/A.** The contribution artifacts are absent by design; the substantive audit is required at publish (`gate-logs/T4-contribution.log:10`). This deferral is not a missing-evidence finding.
- **host-tikv: PASS, independently rerun.** Both requested feature-specific clippy invocations returned exit 0 with `WYRD_TIKV_TOOLCHAIN=1`, agreeing with the frozen log; this is compilation evidence, not a live TiKV integration result (`pdca-reviewer-289-checks/tikv-rerun.log:107`, `pdca-reviewer-289-checks/tikv-rerun.log:208`, `gate-logs/host-tikv.log:213`).

The prior-art check was independently repeated by affected path. Main-branch history returned 31 commits for `.github/workflows/mutants.yml`, seven for `AGENTS.md`, and none for the new test. Changed-file lists were inspected for all 28 returned closed-unmerged PRs. Five touched the workflow ([#1077](https://github.com/getwyrd/wyrd/pull/1077), [#794](https://github.com/getwyrd/wyrd/pull/794), [#786](https://github.com/getwyrd/wyrd/pull/786), [#781](https://github.com/getwyrd/wyrd/pull/781), [#714](https://github.com/getwyrd/wyrd/pull/714)); their workflow patches only bump install-action. None touched either other affected path. This corroborates the brief's prior-art conclusion; query results are retained in `pdca-reviewer-289-checks/prior-art.json`. No `INTEGRATION.md` exists in the supplied target, so no additional §4 human-only items could be identified there.

For runtime sign-off, inspect the draft PR's `mutants-pr` log: fetch and diff must succeed against `main` without git errors before `mutants in this diff: N`. A zero count alone is insufficient. After merge, inspect the next scheduled run, or launch `gh workflow run mutants.yml --repo getwyrd/wyrd --ref main` and open its logs with `gh run list --repo getwyrd/wyrd --workflow mutants.yml` followed by `gh run view <run-id> --repo getwyrd/wyrd --log`. Verify that a full-sweep shard actually tests mutants without a shard-argument error and uploads its report; compare downloaded reports against the survivors issue's missing-shard list. Uploaded shards must count as present. Overall green status is insufficient because both mutation steps continue on error (`brief.md:57`). A read-only search for open PRs mentioning #289 returned none, so no matching draft-PR run was available to inspect. No workflow dispatch or issue mutation was performed during this review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 289

**Result:** I could not refute the workflow fix or the red→green proof. I did refute one claim of the
new guard: it silently passes some `run:` scripts that hold an expression, including shapes its own
comment says it covers. No current workflow uses those shapes.

## Findings

- NEEDS-HUMAN [impl] — **The guard passes silently on step shapes it cannot read; it should fail on
  them.** `xtask/tests/workflow_run_expressions.rs:179` says of a one-line flow mapping "not taken
  apart, so any expression counts". That is false. I ran the committed scanner on each snippet below.
  It reports nothing, and PyYAML shows the expression inside `run`:
  - `- { name: a, run: "echo a # ${{ x }}" }` and `- { name: "a # b", run: "echo ${{ x }}" }`:
    `strip_comment(line)` at `:182` cuts at a `#` inside quotes. The first is the shell-comment case
    the brief singles out.
  - `- { name: a, run: "echo one` with `${{ x }}" }` on the next line: `:183` continues without keeping
    the open value.
  - `- {"run":"echo ${{ x }}"}`: `split_key` (`:94-98`) wants a space after the colon.
  - `steps: [{ run: "echo ${{ x }}" }]`: `:181` only looks at lines that start with `{`. T4 did not
    report this one.
  - `run: *name`: the header (`:10`) admits it, but the test still passes. The header names no other
    limit.

  This is the rubric's "absent or unsupported entries: explicit error, never silent skip" class.
  Suggested fix, a few lines: report any flow-style step and any `run: *alias` as "write this step in
  block style", instead of teaching the scanner more YAML. All 73 `run:` values in the 21 workflows
  are one-line plain or block scalars, so nothing existing would trip. Add one planted snippet per
  rejected shape.

- NEEDS-HUMAN [impl] — **A quoted script continued at the key's own column is missed.** For
  `- run: "echo one` followed by `  # ${{ x }}"` (same column as `run`), `indent > v.key_indent` at
  `:123` drops the open value and the scanner reports nothing. PyYAML accepts the snippet and puts the
  expression in the script. One column deeper is caught. Strict YAML 1.2 asks for the deeper indent,
  and I could not check which rule GitHub's parser follows. A quoted value ends at its closing quote,
  not at an indent, so the indent test should not apply to `Scalar::Quoted`.

## Weak spots in the planted snippets (fold in if the file is reopened)

I broke the scanner by hand, one change at a time. These three breaks change real results, yet all six
tests stay green:

- Ignoring the block-indent digit (`:76-77`). The `|2-` header at `:248` is only tried with a first
  line at the minimum indent. `run: |2` with a deeper first line and `${{ x }}` on a shallower one
  would then be missed.
- Not skipping an anchor (`:68`). `&x |` at `:248` still passes because the script is read as a plain
  value. A `# ${{ x }}` line under `run: &a |` would then be missed.
- Taking the dash's column as the key's (`:188`). `- run: echo one` with a sibling
  `env: A: ${{ x }}` would then be flagged. The negative snippet has a comment line in between that
  hides this.

The shipped code handles all three correctly; only the tests fail to pin them.

## The T4 row (`check-gates.json`: 15 blocking)

The 15 are nine distinct points. Everything I re-ran reproduces, but they do not weigh the same:

- **Worth fixing:** the flow-mapping misses (`:98`, `:182`, `:183`), the alias (`:87`), and the
  same-column quoted script (`:123`). See above.
- **Fair to reject with a recorded reason:** a `\x24{{` escape (`:116`) is deliberate evasion, and
  anyone who can commit it can edit the test too. The false alarms are an `env.run` or `with.run` key
  (`:189`), a quoted text whose continuation looks like `run:` (`:195-196`), and an expression only in
  the `env` of a one-line flow step (`:181`). They fail loudly and block nothing in the repository
  today. The last one does go against the brief's "an expression in `env:` must not be caught";
  rejecting flow-style steps settles it.

## Attempted and could not refute

- **Red→green.** I compiled the test file on its own with `rustc` and ran it against both trees. Before
  the fix it fails and names `mutants.yml:138`, `:139`, `:231` and `:280`; after it, 6 of 6 pass. It
  reads the committed workflow files, not a copy. `gate-logs/C4-ci.log:5686-5696` shows it also runs
  inside `cargo xtask ci`, and a PR that edits only a workflow still triggers that job
  (`.github/workflows/ci.yml:73-81` skips docs and legal files only).
- **Scanner on the repository's own style.** I inserted `${{ x }}` at or below every line of all 21
  workflows, one place at a time, and compared the scanner with PyYAML on whether any step script held
  an expression. Over 12,045 variants that were still valid YAML (2,957 with an expression in a
  script) there were no misses and no false alarms. The findings above need a style nobody uses here
  yet.
- **Workflow behaviour.** I ran the three edited steps before and after the fix with stubbed `git`,
  `sudo`, `timeout`, `cargo` and `gh`, using `main`, shard `7` and `schedule`. Exit code, output, every
  command's arguments and the survivors issue body were identical. `--shard "$SHARD/32"`
  (`.github/workflows/mutants.yml:237`) expands before `sudo`, and `$EVENT_NAME-shard$i` (`:287`)
  finds the shard reports that are present.
- **Not shown here:** the steps running on GitHub. The brief already assigns those log checks to the
  human, and `continue-on-error` means a green check there proves nothing.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `xtask/tests/workflow_run_expressions.rs:123`: The indentation filter discards an open quoted scalar before `Scalar::Quoted` can process it. Valid YAML quoted continuations can align with the `run` key, so subsequent script content is then treated as workflow structure and goes unchecked. Preserve quoted-scalar state until the closing delimiter; add coverage for continuations at the key's indentation, beyond the more-indented cases currently tested.
- NEEDS-HUMAN [impl] — `xtask/tests/workflow_run_expressions.rs:189`: Identifying scripts solely with `key == "run"` also classifies environment variables and action inputs named `run` as scripts. A compliant step with `env.run: ${{ github.ref }}` and an actual script of `echo ok` therefore fails the new repository test. Track the enclosing mapping and restrict script checks to step-level `run` values; cover `env.run` and `with.run` as negative cases.
- NEEDS-HUMAN [impl] — `xtask/tests/workflow_run_expressions.rs:182`: The flow-mapping branch checks the entire step instead of its `run` value. A valid step such as `- {name: '${{ github.ref }}', run: 'echo ok'}` is rejected even though its script contains no expression. Extract the script value with quote-aware field boundaries and test expressions confined to sibling `name`, `env`, and `if` fields.
- NEEDS-HUMAN [impl] — `xtask/tests/workflow_run_expressions.rs:196`: Continuation state for non-script quoted scalars is discarded. Consequently, a multiline quoted step name or action input whose continuation starts with `run:` is reparsed as a script key, falsely rejecting expressions that belong entirely to that name/input. Retain quoted-scalar state for other fields, suppress script checks while consuming them, and add a multiline negative fixture.

The workflow substitutions introduce no additional correctness finding, and no reuse, simplification, or efficiency cleanup is warranted. Validation used target-source inspection, in-memory YAML parsing of compliant examples, and the frozen gate evidence: C4-ci and C4-verify pass, including all six existing tests; T4-batch-review reports failures. The target was not modified and gates were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: CI runner integrity and workflow-token authority; GitHub context → runner shell (supply-chain surface, §14.5/§14.9). No direct change to §14.1 storage assets or §14.2 runtime boundaries.

The replacements at `.github/workflows/mutants.yml:139`, `.github/workflows/mutants.yml:237` and `.github/workflows/mutants.yml:287` strengthen this boundary: context values enter through environment variables and are expanded as quoted arguments. Shard expansion occurs before `sudo systemd-run`. The patch adds no dependencies or token permissions and changes no action pins or runtime storage defences.

- NEEDS-HUMAN [impl] — **The new guard misses expressions in quoted flow-form scripts.** `xtask/tests/workflow_run_expressions.rs:182` applies `strip_comment` to the entire flow mapping, but the helper at `xtask/tests/workflow_run_expressions.rs:39` ignores quote state. A whitespace-prefixed `#` inside a quoted script therefore truncates the text being checked, hiding any later expression in that script. This leaves the new repository-wide defence incompletely enforced. Make flow-scalar handling quote-aware or reject unsupported representations explicitly. Add an abuse-case fixture requiring an expression inside a quoted flow-form script's shell comment to be reported; the existing flow fixture at `xtask/tests/workflow_run_expressions.rs:268` does not cover this. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.
- **Document the new mitigation and its test.** `AGENTS.md:96` introduces the environment-variable rule and `xtask/tests/workflow_run_expressions.rs:215` enforces it, but `docs/design/architecture/14-threat-model.md:115` and `docs/design/architecture/14-threat-model.md:158` omit both. Update **§14.5 Supply-chain compromise and §14.7 Threat → test map** to describe the context-to-shell boundary, the mitigation and the regression test. This is documentation for the defence added by this diff, not a request to close the pre-existing §14.9 gaps.

Evidence: read-only source review against SECURITY.md and ADR-0008/ADR-0030. Frozen C4-ci and C4-verify logs show six tests passing and rejection of the four original interpolation sites before the fix. The failed T4-batch-review log also identifies the flow-comment coverage gap. No builds or tests were run for this advisory.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 4 IMPL P0-P2 finding\(s\); 2 AI-decided DESIGN P2/P3 to build; gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched rubric review is red: 15 blocking entries \(about nine distinct scanner points\), none fixed or recorded-rejected. | results/issue\_289/review-batch.md | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P2 | A quoted \`run\` value whose continuation line sits at the key's own column is dropped by the indent test, so an expression on that line goes unreported. | xtask/tests/workflow\_run\_expressions.rs:123 | advisory adversary; advisory code-review; T4 batch |
| IMPL | P2 | Any key named \`run\` is treated as a script, so an expression in \`env.run\` or \`with.run\` fails a compliant workflow. | xtask/tests/workflow\_run\_expressions.rs:189 | T5 reviewer; advisory code-review; T4 batch |
| IMPL | P2 | Continuation state for multiline quoted values outside scripts is discarded, so a continuation line in a name or input that looks like \`run:\` is scanned as a script. | xtask/tests/workflow\_run\_expressions.rs:196 | T5 reviewer; advisory code-review; T4 batch |
| DESIGN | P2 | The scanner does not handle flow-style steps and \`run: \*alias\`. It misses expressions behind a quoted \` #\`, on a multiline flow value, after \`"run":\` with no space, and in \`steps: \[\{...\}\]\`. It also wrongly flags expressions that sit only in sibling \`name\` or \`env\` fields. | xtask/tests/workflow\_run\_expressions.rs:182 | T5 reviewer; advisory adversary; advisory code-review; advisory security-review; T4 batch \(:98, :181, :182, :183, :87\) |
| DESIGN | P2 | An expression opener written with YAML escapes \(for example \`\\u0024\{\{\`\) in a double-quoted run value is not detected. | xtask/tests/workflow\_run\_expressions.rs:116 | T4 batch; advisory adversary |
| HUMAN | P2 | The edited mutants-pr, mutants-full and survivors steps have not run on GitHub Actions; the human must read their logs as the brief specifies. | .github/workflows/mutants.yml:120 | T3 Runtime \(reviewer\) |
| IMPL | P3 | The planted snippets do not pin three behaviours: the block-indent digit, anchor skipping, and taking the key's column rather than the dash's. Breaking any of them leaves all six tests green. | xtask/tests/workflow\_run\_expressions.rs:248 | advisory adversary |
| IMPL | P3 | The threat model's §14.5 and the §14.7 threat-to-test map omit the new context-to-shell mitigation and its regression test. | docs/design/architecture/14-threat-model.md:115 | advisory security-review |

AI-decided (DESIGN P2/P3):

* The scanner does not handle flow-style steps and \`run: \*alias\`. It misses expressions behind a quoted \` #\`, on a multiline flow value, after \`"run":\` with no space, and in \`steps: \[\{...\}\]\`. It also wrongly flags expressions that sit only in sibling \`name\` or \`env\` fields. → Reject every flow-style step and every \`run: \*alias\` with an explicit "write this step in block style" error, and add one planted snippet per rejected shape. No existing workflow uses these shapes, and an explicit error is safer than teaching an indentation scanner more YAML.
* An expression opener written with YAML escapes \(for example \`\\u0024\{\{\`\) in a double-quoted run value is not detected. → Record-reject it in review-rejected.md with the reason that this is deliberate evasion by someone who can commit and could equally edit the test, and that the build notes already list it as a known limit. Decoding YAML escapes by hand would add complexity for no real threat reduction.

Proposed follow-up issues (IMPL P3):

* Add planted snippets pinning block-indent digit, anchor skip and dash-column handling in workflow\_run\_expressions
* Document workflow context-to-shell mitigation and its test in threat model §14.5/§14.7

Notes: The success criterion holds as stated. C4-verify shows the test red on main naming mutants.yml:138, :139, :231 and :280, and 6/6 green with the fix. Independent PyYAML scans found no expressions in any of the 73 scripts across 21 workflows, and no misses or false alarms on the repository's own style. The open scanner gaps all involve YAML shapes no workflow uses yet. Two kinds of item are left out of the list. First, the three \[human\] rows in §6, which ask for the brief's comment-fixture requirement, its explicit log-evidence criteria and the $PDCA\_TARGET repro path. The current brief already contains all three, so they look like stale plan-review items the human can tick. Second, the reviewer's local-CI failure, which comes from a missing advisory-db gitlink in the snapshot, not from the patch; the frozen C4-ci gate passed. The builder also left a small scratch directory \($PDCA\_SCRATCH/pdca-builder-289-wf\) behind.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local YAML comparison and shell syntax checks cannot establish successful fetch/diff, shard execution or report discovery; `brief.md:54`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.
- [ ] T5 Judgment — Correct the scanner's script-boundary classification — four valid fixtures with expression-free scripts are rejected, contradicting the requirement to allow expressions in other fields and causing spurious CI failures; `xtask/tests/workflow_run_expressions.rs:182`, `xtask/tests/workflow_run_expressions.rs:189`, `xtask/tests/workflow_run_expressions.rs:196`.
- [ ] Validation — fitness-to-purpose — Decide whether the corrected guard and observed Actions logs meet issue #289's hardening goal — local red→green proves removal of today's four expressions, while successful operation and acceptable future-workflow coverage still need sign-off; `brief.md:14`, `brief.md:54`.
- [ ] **The guard passes silently on step shapes it cannot read; it should fail on them.** `xtask/tests/workflow_run_expressions.rs:179` says of a one-line flow mapping "not taken apart, so any expression counts". That is false. I ran the committed scanner on each snippet below. It reports nothing, and PyYAML shows the expression inside `run`:
- [ ] **A quoted script continued at the key's own column is missed.** For `- run: "echo one` followed by `  # ${{ x }}"` (same column as `run`), `indent > v.key_indent` at `:123` drops the open value and the scanner reports nothing. PyYAML accepts the snippet and puts the expression in the script. One column deeper is caught. Strict YAML 1.2 asks for the deeper indent, and I could not check which rule GitHub's parser follows. A quoted value ends at its closing quote, not at an indent, so the indent test should not apply to `Scalar::Quoted`.
- [ ] `xtask/tests/workflow_run_expressions.rs:123`: The indentation filter discards an open quoted scalar before `Scalar::Quoted` can process it. Valid YAML quoted continuations can align with the `run` key, so subsequent script content is then treated as workflow structure and goes unchecked. Preserve quoted-scalar state until the closing delimiter; add coverage for continuations at the key's indentation, beyond the more-indented cases currently tested.
- [ ] `xtask/tests/workflow_run_expressions.rs:189`: Identifying scripts solely with `key == "run"` also classifies environment variables and action inputs named `run` as scripts. A compliant step with `env.run: ${{ github.ref }}` and an actual script of `echo ok` therefore fails the new repository test. Track the enclosing mapping and restrict script checks to step-level `run` values; cover `env.run` and `with.run` as negative cases.
- [ ] `xtask/tests/workflow_run_expressions.rs:182`: The flow-mapping branch checks the entire step instead of its `run` value. A valid step such as `- {name: '${{ github.ref }}', run: 'echo ok'}` is rejected even though its script contains no expression. Extract the script value with quote-aware field boundaries and test expressions confined to sibling `name`, `env`, and `if` fields.
- [ ] `xtask/tests/workflow_run_expressions.rs:196`: Continuation state for non-script quoted scalars is discarded. Consequently, a multiline quoted step name or action input whose continuation starts with `run:` is reparsed as a script key, falsely rejecting expressions that belong entirely to that name/input. Retain quoted-scalar state for other fields, suppress script checks while consuming them, and add a multiline negative fixture.
- [ ] **The new guard misses expressions in quoted flow-form scripts.** `xtask/tests/workflow_run_expressions.rs:182` applies `strip_comment` to the entire flow mapping, but the helper at `xtask/tests/workflow_run_expressions.rs:39` ignores quote state. A whitespace-prefixed `#` inside a quoted script therefore truncates the text being checked, hiding any later expression in that script. This leaves the new repository-wide defence incompletely enforced. Make flow-scalar handling quote-aware or reject unsupported representations explicitly. Add an abuse-case fixture requiring an expression inside a quoted flow-form script's shell comment to be reported; the existing flow fixture at `xtask/tests/workflow_run_expressions.rs:268` does not cover this. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 15 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-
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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local YAML comparison and shell syntax checks cannot establish successful fetch/diff, shard execution or report discovery; `brief.md:54`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.; T5 Judgment — Correct the scanner's script-boundary classification — four valid fixtures with expression-free scripts are rejected, contradicting the requirement to allow expressions in other fields and causing spurious CI failures; `xtask/tests/workflow_run_expressions.rs:182`, `xtask/tests/workflow_run_expressions.rs:189`, `xtask/tests/workflow_run_expressions.rs:196`.; **The guard passes silently on step shapes it cannot read; it should fail on them.** `xtask/tests/workflow_run_expressions.rs:179` says of a one-line flow mapping "not taken apart, so any expression counts". That is false. I ran the committed scanner on each snippet below. It reports nothing, and PyYAML shows the expression inside `run`:; **A quoted script continued at the key's own column is missed.** For `- run: "echo one` followed by ` # ${{ x }}"` (same column as `run`), `indent > v.key_indent` at `:123` drops the open value and the scanner reports nothing. PyYAML accepts the snippet and puts the expression in the script. One column deeper is caught. Strict YAML 1.2 asks for the deeper indent, and I could not check which rule GitHub's parser follows. A quoted value ends at its closing quote, not at an indent, so the indent test should not apply to `Scalar::Quoted`.; `xtask/tests/workflow_run_expressions.rs:123`: The indentation filter discards an open quoted scalar before `Scalar::Quoted` can process it. Valid YAML quoted continuations can align with the `run` key, so subsequent script content is then treated as workflow structure and goes unchecked. Preserve quoted-scalar state until the closing delimiter; add coverage for continuations at the key's indentation, beyond the more-indented cases currently tested.; `xtask/tests/workflow_run_expressions.rs:189`: Identifying scripts solely with `key == "run"` also classifies environment variables and action inputs named `run` as scripts. A compliant step with `env.run: ${{ github.ref }}` and an actual script of `echo ok` therefore fails the new repository test. Track the enclosing mapping and restrict script checks to step-level `run` values; cover `env.run` and `with.run` as negative cases.; `xtask/tests/workflow_run_expressions.rs:182`: The flow-mapping branch checks the entire step instead of its `run` value. A valid step such as `- {name: '${{ github.ref }}', run: 'echo ok'}` is rejected even though its script contains no expression. Extract the script value with quote-aware field boundaries and test expressions confined to sibling `name`, `env`, and `if` fields.; `xtask/tests/workflow_run_expressions.rs:196`: Continuation state for non-script quoted scalars is discarded. Consequently, a multiline quoted step name or action input whose continuation starts with `run:` is reparsed as a script key, falsely rejecting expressions that belong entirely to that name/input. Retain quoted-scalar state for other fields, suppress script checks while consuming them, and add a multiline negative fixture.; **The new guard misses expressions in quoted flow-form scripts.** `xtask/tests/workflow_run_expressions.rs:182` applies `strip_comment` to the entire flow mapping, but the helper at `xtask/tests/workflow_run_expressions.rs:39` ignores quote state. A whitespace-prefixed `#` inside a quoted script therefore truncates the text being checked, hiding any later expression in that script. This leaves the new repository-wide defence incompletely enforced. Make flow-scalar handling quote-aware or reject unsupported representations explicitly. Add an abuse-case fixture requiring an expression inside a quoted flow-form script's shell comment to be reported; the existing flow fixture at `xtask/tests/workflow_run_expressions.rs:268` does not cover this. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 15 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
