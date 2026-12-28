# Build notes: issue 289, no expression in a workflow `run:` script

Lines marked "base" are on `e343dac`; the others are after the patch.

## What changed

| Place (base) | Change |
|---|---|
| `.github/workflows/mutants.yml:138-139` | `BASE_REF` in the step's `env:` (:137 after); the script reads `"$BASE_REF"` (:139-140) |
| `.github/workflows/mutants.yml:231` | new `env: SHARD` (:229 after), `--shard "$SHARD/32"` (:237). The step's own shell expands it before `sudo` runs; a comment at :226-227 says so |
| `.github/workflows/mutants.yml:280` | `EVENT_NAME` next to `RUN_URL`/`SHARDS` (:280 after); path `reports/mutants-$EVENT_NAME-shard$i/…` (:287) |
| `AGENTS.md:94-95` | one new rule after this bullet, in "Workflows" |
| `xtask/tests/workflow_run_expressions.rs` | new test, scanner inside the file |

Expressions in `name:`, `with:` and `env:` stay (base :211, :245, :265): GitHub does not
hand those to a shell. The `continue-on-error` policy is unchanged.

## The scanner

It is longer than the peers' `run_script_lines` because dropping comments is wrong here and
a miss would pass silently. It keeps `#` lines inside a script, ignores YAML comments outside
one, and handles quoted, multi-line and `run:`-on-its-own-line values. It skips a `run:`
mapping (`defaults.run`) and block text of other keys that merely looks like `run:`.

Known limits: it does not follow a YAML alias (`run: *name`), and it does not recognise an
expression opener written with YAML escapes. No workflow uses either.

## Refute your own test

- **(a) Genuine red? Yes.** With `mutants.yml` put back to base, the repository test failed and
  named exactly lines 138, 139, 231 and 280. With the fix, 6 of 6 pass.
- **(b) Production path? Yes.** It reads the committed `.github/workflows/*.yml` files, which
  are what GitHub runs.
- **(c) Fixture includes the fault? Yes.** The red run used the real unpatched file, and the
  planted snippets hold the expression in each script form.

Extra one-off check, not shipped: using PyYAML to locate the scripts, I appended an expression
to every `run:` script line and to every YAML comment line in all the workflows. The scanner
reported the same 675 lines as PyYAML, with no miss and no false report. The files were restored
afterwards.

## Other checks run

All pass: every `xtask` test, `clippy -D warnings` on `xtask`, `cargo fmt --check`, `typos`, and
`shellcheck` on the three edited scripts.

Not run: the full `cargo xtask ci` (Check's gate) and the pre-commit secret scan (gitleaks).

## Leftover scratch

`$PDCA_SCRATCH/pdca-builder-289-wf` (copies of the workflow files, under 1 MB) is still there. The
command that would have removed it was denied, so I left it.

## For the human: not provable locally

That the edited steps still run shows only on GitHub, and a green check proves nothing because
of `continue-on-error`. Read the logs:

- PR, `mutants-pr`: no git error, then `mutants in this diff: N` (0 is expected).
- After merge, `mutants-full`: a shard tests its share with no `--shard` error, and uploads.
- After merge, survivors: "Incomplete" must not name all 32 shards.
