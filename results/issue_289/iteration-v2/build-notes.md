# Build notes: issue 289, no expression in a workflow `run:` script (iteration 2)

"Base" line numbers are on `e343dac`; "after" is with the patch applied.

## What changed

| Place (base) | Change |
|---|---|
| `.github/workflows/mutants.yml:138-139` | `BASE_REF` in the step's `env:` (after :137); the script reads `"$BASE_REF"` (:139-140) |
| `.github/workflows/mutants.yml:231` | new `env: SHARD` (after :229) and `--shard "$SHARD/32"` (:237). The step's own shell expands it before `sudo` runs; the comment at :226 says so |
| `.github/workflows/mutants.yml:280` | `EVENT_NAME` next to `RUN_URL`/`SHARDS` (after :280); the path is `reports/mutants-$EVENT_NAME-shard$i/…` (:287) |
| `AGENTS.md:94-95` | one new rule after this bullet, in "Workflows" (after :96-97) |
| `xtask/tests/workflow_run_expressions.rs` | new test, scanner inside the file |

The workflow and `AGENTS.md` edits are the same as in iteration 1, where no reviewer objected to
them. A parsed comparison of `mutants.yml` before and after shows only these substitutions and the
three `env:` values.

## What is different this time: the scanner

Iteration 1 went line by line and guessed at the YAML around each `run:`. It missed some scripts
and flagged some compliant steps. This version reads the workflow's structure and looks only at
`run:` below `jobs.<id>.steps`, except inside `env:` and `with:`. YAML it cannot read is an error
with file and line, never a silent pass.

| Finding carried forward | Now | Test |
|---|---|---|
| Quoted script continued at the key's own column | caught | `an_expression_on_a_later_line_…` |
| Flow-form step: `#` in quotes, `{"run":"…"}`, script on the next line, `steps: [{…}]` | caught | `an_expression_in_a_flow_form_script_…` |
| `$` written as a YAML escape (`\x24`, `\u0024`) | caught | `an_expression_in_a_one_line_script_…` |
| `run: *alias` | refused with an error | `yaml_that_the_scanner_cannot_read_…` |
| `env.run`, `with.run` | not flagged | `an_expression_in_another_field_…` |
| Flow-form step with the expression only in `name`, `env` or `if` | not flagged | same |
| Quoted name or input whose next line looks like `run:` | not flagged | same |
| Three hand-made breakages that left the tests green | tests now fail on each | see below |

**Cost.** The scanner is about 420 lines including comments, against about 200 in iteration 1. I
considered refusing flow-form steps, as the adversary suggested. That saves at most the 59 lines of
`flow_value`, `flow_next` and `flow_map_value`, and part of that would come back, because lists such as
`branches: [main]` and the shard matrix still have to be skipped correctly. It would also refuse
compliant steps, which three of the findings object to.

**What the test refuses:** anchors, aliases, tags, `? ` keys, `---`, and tabs between tokens. GitHub
accepts aliases, so someone who starts using them will see this test fail and will have to write the
value out or extend the scanner. No workflow uses any of these today.

## Refute your own test

- **(a) Genuine red? Yes.** With `mutants.yml` put back to base, the repository test failed and
  named exactly lines 138, 139, 231 and 280; the other 10 tests passed. With the fix, 11 of 11 pass.
- **(b) Production path? Yes.** It reads the committed `.github/workflows/*.yml` files, which are
  what GitHub runs.
- **(c) Fixture includes the fault? Yes.** The red run used the real unpatched file, and the
  planted snippets hold the expression in each script form.

Two extra one-off checks, not shipped:

- **Against PyYAML.** On random YAML fragments (five seeds, about 150,000 parses that PyYAML
  accepts, counting its C and Python loaders separately) and on 25,010 valid variants of the real
  workflows with an expression placed at or below each line: no miss, no false report, no wrong
  line number. In the random set about 1% were refused, roughly nine in ten for an anchor, alias or tag;
  none of the workflow variants were.
- **Breaking the scanner on purpose.** 51 single changes; the tests catch 50. The other one drops
  `is_key` in `block_value` and cannot change which scripts are found. The first run of this check
  let 22 of 49 through, so I added fixtures and deleted the redundant code it exposed.

## Other checks run

All pass: every `xtask` test, `clippy -D warnings` on `xtask`, `cargo fmt --all --check`, `typos`,
`shellcheck` on every script in `mutants.yml`, and `gitleaks` on the three files.

Not run: the full `cargo xtask ci` (Check's gate).

## For the human

- **Not provable locally.** That the edited steps still run shows only on GitHub, and a green check
  proves nothing because of `continue-on-error`. Read the logs:
  - PR, `mutants-pr`: no git error, then `mutants in this diff: N` (0 is expected).
  - After merge, `mutants-full`: a shard tests its share with no `--shard` error, and uploads.
  - After merge, survivors: "Incomplete" must not name all 32 shards.
- **Not done.** The security reviewer suggested describing this rule in the threat model
  (`docs/design/architecture/14-threat-model.md`). It is not in the brief's scope, so I left it.
- **Leftover scratch.** `$PDCA_SCRATCH/pdca-builder-289-red` (comparison scripts, their output and
  two small binaries) is still there: the command to remove it was denied, so I left it.
