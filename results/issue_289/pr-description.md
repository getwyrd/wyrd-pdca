## Summary
**User impact:** Someone who can push a branch to this repository could choose a branch name that runs their own commands in the mutation-testing job of a pull request aimed at that branch. People without push access cannot do this, so this is hardening and not an open hole.

This PR hands such values to the scripts as plain data instead of pasting them into the script text, and adds a test so the pattern cannot return unnoticed.

## What to look at
- `.github/workflows/mutants.yml`: four places changed in three steps. The jobs should behave as before.
- `xtask/tests/workflow_run_expressions.rs`: the new check, run with `cargo test -p xtask --test workflow_run_expressions`. To see it fail, add `echo "${{ github.head_ref }}"` to any workflow's script.
- **A choice you are accepting:** the check is a small, strict YAML reader written in the test file, with no new dependency. It fails on anything it cannot read, including some valid YAML (for example anchors, or tabs between tokens) and any step key it does not know. All current workflows pass. A future workflow edit could turn the test red until the workflow is rewritten or the reader is extended.

**Not yet proven on GitHub.** The edited steps were not run on a real runner while preparing this change. Both mutation steps have `continue-on-error: true`, so a green check does not show that they work. Please read the logs:

- [ ] On this PR, `mutants-pr`: no git error from the fetch or diff, followed by `mutants in this diff: N` (0 is expected here).
- [ ] After merge (nightly or manual run), one `mutants-full` shard: mutants are tested, there is no `--shard` error, and the report is uploaded.
- [ ] Same run, `mutants-survivors`: any "Incomplete: shard(s) …" line names only shards with no uploaded report. If it names all 32, the event name is not arriving.

## Root cause
GitHub expands `${{ … }}` before the shell parses a `run:` script, so the value becomes part of the script and shell quoting around it gives no protection. `mutants.yml` did this with `github.base_ref` (twice), `matrix.shard` and `github.event_name`.

## Fix
- Each value is set in the step's `env:` and read as `$BASE_REF`, `$SHARD` or `$EVENT_NAME`.
- In the full sweep, `"$SHARD/32"` is expanded by the step's shell before `sudo systemd-run` starts, so the variable does not need to pass through `sudo`.
- The new test reads every file in `.github/workflows/` and rejects `${{` in any step's `run:` script, including scripts under `parallel:` and comment lines inside a script. Expressions in `env:`, `with:`, `if:` and `name:` are still allowed.
- `AGENTS.md`, under Workflows, states the rule.

## Verification
- **Claim:** no workflow `run:` script contains a `${{` expression.
  - **Checked:** `.github/workflows/mutants.yml:139-140`, `:235` and `:285` now use variables, set at `:137`, `:227` and `:278`.
  - **Test:** `no_workflow_script_contains_an_expression` (`xtask/tests/workflow_run_expressions.rs:535`) fails with the old `mutants.yml`, naming lines 138, 139, 231 and 280, and passes with the fix.
- **Claim:** the check does not pass just because it finds nothing.
  - **Checked:** fixtures in the same file cover expressions that must be reported (`:582`), ones that must be allowed (`:641`) and workflows that must be refused as unreadable (`:697`).
- **Claim:** the edited scripts behave as before.
  - **Checked:** old and new scripts were run locally with `bash -e`, real git, and stand-ins for `sudo`, `cargo` and `gh`. Exit codes, commands and output matched for the PR diff, shards 0, 5 and 31, and a survivors run with two missing reports.
  - **Also:** with a base branch named `x$(touch${IFS}PWNED)`, the old PR script ran the `touch` and the new one did not.
  - **Limit:** this does not cover `cargo mutants` itself, the memory-capped scope, the runner image or artifact transfer.
- **Project checks:** `cargo xtask ci` passed.

Fixes #289
