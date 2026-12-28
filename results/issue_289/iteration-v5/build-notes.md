# Build notes: issue 289 / no-expression-in-workflow-shell (iteration 5)

Base: `origin/main @ e343dac`. "Base" line numbers are on that commit, "new" ones are with the patch applied.

## What changed

| File | Base | New | Change |
|---|---|---|---|
| `.github/workflows/mutants.yml` | `:138`, `:139` | `:137`, `:139`, `:140` | `github.base_ref` goes through `env: BASE_REF`; the script uses `"$BASE_REF"` and `"origin/$BASE_REF"` |
| same | `:231` | `:225-227`, `:235` | `matrix.shard` goes through a new `env: SHARD`; the argument is `--shard "$SHARD/32"`, expanded before `sudo` runs |
| same | `:280` | `:278`, `:285` | `github.event_name` goes through `env: EVENT_NAME`, next to `RUN_URL` and `SHARDS` (the peer the brief cites) |
| `AGENTS.md` | after `:95` | `:96-97` | one bullet in § Workflows stating the rule and naming the test |
| `xtask/tests/workflow_run_expressions.rs` | new | 693 lines | the check and its fixtures |

A comparison of the parsed old and new workflow shows only these fields differ.

## How this attempt was built

My role limits my reading to `brief.md`, so I did not open `iteration-v1/` to `iteration-v4/`. The test file
is written new from the brief and the findings in its carry-forward blocks. **Expect a large diff against
v4's test file.**

## Why the test is a small YAML reader

Rounds 1 and 2 failed because scanning by line cannot tell a script from text that looks like one. So the
test tracks where a value sits, and only `jobs.*.steps[*].run` is a script. It has no YAML crate, as the
brief asks. Anything it cannot read is an error that fails the test, never a clean result.

| Carry-forward finding | Where it is covered |
|---|---|
| Quoted script continued at the key's own column | `quoted` (`:300`) ends only at the closing quote; fixture in `an_expression_in_a_script_is_reported` (`:542`) |
| `env.run` / `with.run` taken for scripts | path lookup in `script_expressions` (`:460`); fixtures in `an_expression_outside_a_script_is_allowed` (`:594`) |
| `{…}` step rejected for a sibling's expression, or an expression after `#` in quotes missed | flow mappings are parsed; fixtures on both sides |
| Quoted name whose next line starts with `run:` | fixture in `:594` |
| Keys written as expressions (`${{ 'run' }}`, also for `jobs` and `steps`) | `get` (`:438`) refuses them; fixtures in `a_workflow_the_check_cannot_read_is_an_error` (`:641`) |

**Known limit:** anchors, aliases, tags, `? key` and tabs between tokens are refused even where they are
valid YAML. No workflow uses them today. If one ever does, the test fails with the file, line and reason.

Ruled out: a check that only bans `${{` near `run:`, since that is the approach rounds 1 and 2 rejected.

## Refuting my own test

- **(a) Genuine red? Yes.** On a clean checkout of `e343dac` with the shipped patch applied: 4 passed. With
  `mutants.yml` and `AGENTS.md` reverted and the test kept: 1 failed, 3 passed, naming `mutants.yml:138`,
  `:139`, `:231` and `:280`.
- **(b) Production path? Yes.** `no_workflow_script_contains_an_expression` (`:495`) reads the committed
  files in `.github/workflows/`, the ones GitHub runs.
- **(c) Fixture includes the fault? Yes.** The red leg reads the original faulty workflow. The planted
  snippets each hold a real `${{` in a script, so a scanner that finds nothing fails `:542`.

## Other checks

- `engine/xtask.sh ci` (the project's gate wrapper): "all checks passed", including fmt, clippy, typos, the
  docs lint and the DST tier.
- **Cross-check against PyYAML** (scratch only, not shipped): about 440,000 generated and mutated documents
  plus every real workflow. In the roughly 158,000 where both sides gave a verdict, there was no missed
  script expression and no false report. PyYAML rejected most of the others, since the mutations break the
  YAML. My reader refused about 29,000 that PyYAML accepts; almost all hold an anchor, alias or tag, which
  the generator plants on purpose.
- The target's commit hooks (gitleaks, machine-local files) were not run. The patch holds no secrets and none
  of the forbidden file names.

## T3 Runtime: what is shown and what is not

The three edited steps have **not** run on GitHub. This finding has come back in every round and no rebuild
can close it: I am told not to push, and the brief says it can only be seen on the draft PR and the next
nightly.

NEEDS-HUMAN external dependency: GitHub Actions runner — the edited `mutants-pr`, `mutants-full` and `mutants-survivors` steps cannot be run on GitHub from Do, so their real fetch/diff, scoped shard run and report discovery are unproven until the draft PR and the next nightly or manual run

```toml
[[doctor.checks]]
id    = "GitHub Actions runner"
cmd   = "gh workflow view mutants.yml --repo getwyrd/wyrd"
hint  = "log in with `gh auth login`; this only shows that runs can be read, the run itself needs a pushed branch"
level = "WARN"
```

What I did instead was run the old and new step scripts locally with GitHub's default `bash -e`, replacing
the expressions as GitHub does, and compare exit code, output and commands issued:

| Step | Real parts | Stand-ins | Old and new |
|---|---|---|---|
| `mutants-pr` | git fetch and diff against a local remote, `cargo mutants --list` (15 mutants) | `sudo systemd-run` | identical |
| `mutants-full`, shards 0, 5, 31 | `cargo mutants --shard N/32` with a cleared environment | `sudo systemd-run`; mutants listed, not tested | identical (107, 107, 102 mutants) |
| `mutants-survivors`, reports missing for shards 3 and 17 | the whole script | `gh` | identical; the issue text names only 3 and 17 |

With the base branch named ``x$(touch${IFS}PWNED)``, a name git accepts, the old `mutants-pr` script ran the
`touch` command. The new one did not, and fetched and diffed that branch normally.

These rehearsals do not cover the real memory-capped scope, the runner image, or artifact upload/download.

**To confirm on GitHub** (both mutation steps have `continue-on-error`, so a green check proves nothing):

1. Draft PR, `mutants-pr` log: no git error, then `mutants in this diff: 0`.
2. After merge, start `mutants` by hand or wait for the nightly. In one `mutants-full` shard: mutants are
   being tested, there is no `--shard` error, and the report was uploaded.
3. Same run, `mutants-survivors`: "Incomplete: shard(s) …" lists only shards with no uploaded report. If it
   lists all 32, `EVENT_NAME` is wrong.
