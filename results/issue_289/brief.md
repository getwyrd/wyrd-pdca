# Brief — issue 289 / no-expression-in-workflow-shell

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** no-expression-in-workflow-shell
- **Track:** alpha
- **Defect:** the mutation-testing workflow pastes GitHub expressions into shell scripts. GitHub expands
  `${{ … }}` before the shell parses the script, so quoting does not protect against a value that holds
  shell syntax. `.github/workflows/mutants.yml:138-139` does this with `github.base_ref` on a
  `pull_request` trigger. A scan of every workflow on `e343dac` found two more, in the same file and
  nowhere else: `matrix.shard` in the full-sweep step and `github.event_name` in the survivors step.
  **Real exposure, smaller than the issue says:** `base_ref` is the branch the PR targets, which must
  already exist in this repository, so only someone who can push a branch here controls it. The other
  two values are fixed by the workflow or by GitHub. This is hardening, not an open hole.
- **Success criterion:** no `run:` script in any file under `.github/workflows/` contains a `${{`
  expression, and a test in the repository checks that. RED on `origin/main` (it names `mutants.yml` and
  the offending lines), GREEN with the fix.
- **Falsifiability:** RED on the plain cargo runner: the test reads the committed workflow files, as
  `xtask/tests/consistency_ci_job.rs` does. No GitHub run is needed. The same test runs its scanner over
  small planted snippets, so that a scanner that finds nothing cannot pass: a block script (`|`, `>`,
  with and without a chomping mark), a one-line `run: …`, and a `- run:` list item must be caught; an
  expression in `env:`, `with:`, `if:` or `name:` must not. **Comments count by where they are:** a
  `# … ${{ … }}` line **inside** a `run:` block must be caught, because GitHub expands it before the
  shell sees a comment, and the value may hold a line break. A YAML comment outside the script must not.
- **Invariant to restore:** a value from the workflow context reaches a shell only as an environment
  variable, never as script text (GitHub's documented rule for script injection, "use an intermediate
  environment variable"). This holds for every workflow, not only the flagged line.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no `Depends on` / `Conflicts with`. 284 edits another workflow, `ci.yml`, and is told
  to put no expression in a `run:` script, so this brief's test holds whichever lands first.
- **Surfaces:** data
- **Difficulty:** low (one workflow file, four expressions, one test)
- **Scope:** remove expressions from every workflow `run:` script and keep them out. Included:
  - The four places in `mutants.yml`: `github.base_ref` twice, `matrix.shard`, `github.event_name`.
    Behaviour stays the same: the same fetch, diff, shard and report paths.
  - The full-sweep step runs `cargo mutants` through `sudo systemd-run`, which does not pass the
    environment on. The shell that calls `sudo` expands the variable first, so an argument such as
    `--shard "$SHARD/32"` is safe. Do not read the variable inside the scope.
  - One line in AGENTS.md § *Workflows* stating the rule, since a test now enforces it. /
  **out of scope:** pinning actions to commit hashes (done already: every `uses:` is pinned); running
  semgrep, zizmor or actionlint in CI; expressions outside `run:`; `with: script:` inputs of
  `actions/github-script`; any other change to the mutation workflow.
- **Repro instruction:** in the target checkout the driver supplies (`$PDCA_WORKTREE` at Do,
  `$PDCA_TARGET` for a reviewer; never a sibling path),
  `git grep -n 'github.base_ref' e343dac -- .github/workflows/mutants.yml`.
  As a test: `cargo test -p xtask --test workflow_run_expressions`.
- **External dependencies:** none
- **Test file:** `xtask/tests/workflow_run_expressions.rs` (NEW file, `#![forbid(unsafe_code)]`). Keep the
  scanner inside the test file: imported from `xtask`'s library it would not exist on C4-verify's red
  leg, which then could not compile. Do not add a YAML crate for it; scan by indentation, as the other
  `xtask/tests` files do. **Do not copy their `run_script_lines` as it is:** it drops every line that
  starts with `#` (`consistency_ci_job.rs:119-123`, `fdb_harness.rs:664-668`), which is right for
  "what does this step run" and wrong here. Keep every line of a `run:` block.
- **Verification posture:** the regression test flips red to green at Check. That the edited workflow
  still **runs** can only be seen on GitHub: `mutants-pr` runs on the draft PR itself, and
  `mutants-full` plus the survivors step on the next nightly or a manual dispatch.
  **A green check is not evidence.** Both mutation steps have `continue-on-error: true`
  (`mutants.yml:120`, `:212`), and the survivors step only reports missing shard files (`:280`,
  `:295-310`). That policy stays. The human reads the logs instead:
  - **On the PR, `mutants-pr`:** the fetch and the diff ran against `main` with no git error, and the
    line `mutants in this diff: N` follows. N is expected to be 0 here, since the PR changes no crate
    it tests, so an empty result alone proves nothing: look for the absence of a git error.
  - **After merge, `mutants-full`:** one shard's log shows `cargo mutants` testing its share of the
    mutants, with no error about `--shard`, and that shard uploaded its report.
  - **After merge, survivors:** every shard whose report was downloaded counts as present. The issue's
    "Incomplete: shard(s) …" line names only shards with no uploaded report. If it names all 32, the
    variable is wrong.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer in the same
  file: the survivors step already passes `RUN_URL` and `SHARDS` through `env:`.
- **Prior-art check (triage cycles):** searched by path (`.github/workflows/mutants.yml`) over merged
  history and closed PRs. The merged changes are shard, skip and version bumps; the closed-unmerged PRs
  are Dependabot bumps. None touches the interpolation. No PR is open.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local YAML comparison and shell syntax checks cannot establish successful fetch/diff, shard execution or report discovery; `brief.md:54`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.; T5 Judgment — Correct the scanner's script-boundary classification — four valid fixtures with expression-free scripts are rejected, contradicting the requirement to allow expressions in other fields and causing spurious CI failures; `xtask/tests/workflow_run_expressions.rs:182`, `xtask/tests/workflow_run_expressions.rs:189`, `xtask/tests/workflow_run_expressions.rs:196`.; **The guard passes silently on step shapes it cannot read; it should fail on them.** `xtask/tests/workflow_run_expressions.rs:179` says of a one-line flow mapping "not taken apart, so any expression counts". That is false. I ran the committed scanner on each snippet below. It reports nothing, and PyYAML shows the expression inside `run`:; **A quoted script continued at the key's own column is missed.** For `- run: "echo one` followed by ` # ${{ x }}"` (same column as `run`), `indent > v.key_indent` at `:123` drops the open value and the scanner reports nothing. PyYAML accepts the snippet and puts the expression in the script. One column deeper is caught. Strict YAML 1.2 asks for the deeper indent, and I could not check which rule GitHub's parser follows. A quoted value ends at its closing quote, not at an indent, so the indent test should not apply to `Scalar::Quoted`.; `xtask/tests/workflow_run_expressions.rs:123`: The indentation filter discards an open quoted scalar before `Scalar::Quoted` can process it. Valid YAML quoted continuations can align with the `run` key, so subsequent script content is then treated as workflow structure and goes unchecked. Preserve quoted-scalar state until the closing delimiter; add coverage for continuations at the key's indentation, beyond the more-indented cases currently tested.; `xtask/tests/workflow_run_expressions.rs:189`: Identifying scripts solely with `key == "run"` also classifies environment variables and action inputs named `run` as scripts. A compliant step with `env.run: ${{ github.ref }}` and an actual script of `echo ok` therefore fails the new repository test. Track the enclosing mapping and restrict script checks to step-level `run` values; cover `env.run` and `with.run` as negative cases.; `xtask/tests/workflow_run_expressions.rs:182`: The flow-mapping branch checks the entire step instead of its `run` value. A valid step such as `- {name: '${{ github.ref }}', run: 'echo ok'}` is rejected even though its script contains no expression. Extract the script value with quote-aware field boundaries and test expressions confined to sibling `name`, `env`, and `if` fields.; `xtask/tests/workflow_run_expressions.rs:196`: Continuation state for non-script quoted scalars is discarded. Consequently, a multiline quoted step name or action input whose continuation starts with `run:` is reparsed as a script key, falsely rejecting expressions that belong entirely to that name/input. Retain quoted-scalar state for other fields, suppress script checks while consuming them, and add a multiline negative fixture.; **The new guard misses expressions in quoted flow-form scripts.** `xtask/tests/workflow_run_expressions.rs:182` applies `strip_comment` to the entire flow mapping, but the helper at `xtask/tests/workflow_run_expressions.rs:39` ignores quote state. A whitespace-prefixed `#` inside a quoted script therefore truncates the text being checked, hiding any later expression in that script. This leaves the new repository-wide defence incompletely enforced. Make flow-scalar handling quote-aware or reject unsupported representations explicitly. Add an abuse-case fixture requiring an expression inside a quoted flow-form script's shell comment to be reported; the existing flow fixture at `xtask/tests/workflow_run_expressions.rs:268` does not cover this. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 15 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 15 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct structural-key interpretation before treating the guard as complete — its literal-name traversal differs from GitHub's normalization and can overlook a script covered by the invariant; `xtask/tests/workflow_run_expressions.rs:241`, `xtask/tests/workflow_run_expressions.rs:427`, `gate-logs/T4-batch-review.log:13`.; T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and shell syntax checks cannot establish successful fetch/diff, shard execution, or report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.; **A key written as an expression gets past the guard silently.** `xtask/tests/workflow_run_expressions.rs:427` compares the raw key text with `"run"`, and `:408` does the same for `"steps"`. GitHub first turns a key such as `${{ 'run' }}` into the plain string `run`.; `xtask/tests/workflow_run_expressions.rs:427`: Handle expression-derived structural keys before literal matching. The frozen `gate-logs/T4-batch-review.log` records that GitHub normalizes constant-expression mapping keys, while this reader retains their source text and only collects a scalar under the literal key `run`. Consequently, a script can be omitted from the new guard without a parsing error. Reject unsupported expression-bearing structural keys explicitly, or normalize supported keys before traversal, and cover that behavior with a regression test. The literal `jobs`/`steps` lookups at `xtask/tests/workflow_run_expressions.rs:405` and `xtask/tests/workflow_run_expressions.rs:408` need the same treatment. This corroborates the frozen T4 finding; it is not an additional gate.; `xtask/tests/workflow_run_expressions.rs:427`: the new guard silently skips scripts behind expression-bearing structural keys. Mapping readers retain the key text (`:186`, `:241`), traversal matches literal names, and unmatched scalar values are ignored (`:421`). GitHub's [workflow parser](https://github.com/actions/languageservices/blob/main/workflow-parser/src/templates/template-reader.ts) parses mapping keys through its expression reader and folds constant-string expressions into literal keys. Consequently, a supported script representation can contain forbidden interpolation while this guard reports no violations. This corroborates the frozen `T4-batch-review.log` finding; it is an incomplete new defence, not a regression in the four edited commands. Reject expression-bearing structural keys before traversal and add an abuse-case fixture asserting rejection or a reported script expression, never an empty success. The current fixtures at `:503` and `:626` do not cover this case. Threat model: **§14.5 Supply-chain compromise; §14.6 Abuse-case tests**.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-b. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_289/review-b
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T3 Runtime — Confirm the edited jobs on GitHub Actions — that runtime was not exercised, so local parsing and Bash syntax checks cannot establish successful fetch/diff, scoped shard execution, or uploaded-report discovery; `brief.md:54`, `reviewer-workflow-check.log:1`, `.github/workflows/mutants.yml:120`, `.github/workflows/mutants.yml:213`.; T4 Contribution — Corroborate merged and closed/rejected prior art by affected path — the brief records workflow-path triage, but this bundle supplies neither its source results nor historical evidence for the other changed paths; the target contains only one synthetic base commit; `brief.md:70`, `reviewer-history-check.log:1`, `reviewer-history-check.log:9`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Confirm fetch/diff, scoped shard execution and report discovery in real GitHub Actions — that runtime was not exercised, so local evidence establishes parsing and shell syntax only; `brief.md:54`, `reviewer-workflow-check.log:6`, `reviewer-prior-art.log:38`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Confirm fetch/diff, scoped shard execution and report discovery in GitHub Actions — that runtime was not exercised; local parsing and shell syntax cannot establish these outcomes, especially with continue-on-error; `brief.md:54`, `reviewer-workflow-check.log:7`, `.github/workflows/mutants.yml:213`.; **A `run:` inside a `parallel:` step passes the guard silently.** `xtask/tests/workflow_run_expressions.rs:477` looks for `run` only directly in each entry of `jobs.<id>.steps`. GitHub also accepts `- parallel:`, whose value is a list of steps with their own `run:`. It is documented as `jobs.<job_id>.steps[*].parallel` in GitHub's workflow syntax reference, and `workflow-v1.0.json` in `actions/languageservices` defines `parallel-steps` as a sequence of `steps-item`.; **`{?run: …}` is read as a key named `?run` and reported clean.** `xtask/tests/workflow_run_expressions.rs:252` treats `?` as a key marker only in front of a blank. Inside `{…}`, YAML 1.1 parsers need no blank.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
