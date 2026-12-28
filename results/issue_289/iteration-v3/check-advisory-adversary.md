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
