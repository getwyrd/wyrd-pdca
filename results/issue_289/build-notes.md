# Build notes: issue 289 / no-expression-in-workflow-shell (iteration 6)

Base: `origin/main @ e343dac`. "Base" line numbers are on that commit, "new" ones are with the patch applied.

## What changed

| File | Base | New | Change |
|---|---|---|---|
| `.github/workflows/mutants.yml` | `:138`, `:139` | `:137`, `:139`, `:140` | `github.base_ref` goes through `env: BASE_REF` |
| same | `:231` | `:225-227`, `:235` | `matrix.shard` goes through a new `env: SHARD`; `"$SHARD/32"` is expanded before `sudo` runs |
| same | `:280` | `:278`, `:285` | `github.event_name` goes through `env: EVENT_NAME`, next to `RUN_URL` and `SHARDS` (the peer the brief cites) |
| `AGENTS.md` | after `:95` | `:96-97` | one bullet in § Workflows with the rule and the test's name |
| `xtask/tests/workflow_run_expressions.rs` | new | 759 lines | the check and its fixtures |

A comparison of the parsed old and new workflow shows only those `env:` and `run:` fields differ.

## This round

I started from the round 5 patch, which the carry-forward block points to. The workflow and AGENTS.md changes
are the same as in round 5. Only the test changed.

| Finding | Fix (new line) | Fixtures |
|---|---|---|
| A `run:` inside `parallel:` was not checked | `check_steps` (`:478`) checks the steps under `parallel` like those under `steps`, at any depth | block, nested and `[…]` forms at `:582`; allowed neighbours at `:641` |
| `{?run: …}` was read as a key named `?run` | `plain_starts` (`:246`) refuses a leading `?` inside `{…}` and `[…]` | `:697` |

**The wider fix: unknown keys are now errors.** Both findings had the same cause: the check ignored what it did
not recognise. Now a step key must be `run`, `parallel` or one of the 14 in `OTHER_STEP_KEYS` (`:440`), and a job
must have `steps:` or `uses:`. The list comes from GitHub's own schema, `workflow-v1.0.json` in
`actions/languageservices`, which I fetched. In it, `parallel` is the only step type that holds more steps.

**The cost:** if GitHub adds a step key and a workflow uses it, this test fails until someone adds the key. The
message says so.

I also repaired five older fixtures for unreadable files. They used `jobs: {}`, which is now an error by itself,
so they would have passed for the wrong reason. I printed the reason for every refusal and checked each one.

## Why the test is a small YAML reader

The brief asks for a scan by indentation and no YAML crate. Rounds 1 and 2 showed that a line scan cannot tell a
script from text that looks like one. So the test tracks where a value sits. It is much longer than the brief's
"low difficulty" suggests: about 530 lines of reader and check, and 230 of tests and fixtures.

**Known limit:** anchors, aliases, tags, `? key` and tabs between tokens are refused even where they are valid.
No workflow uses them today.

## Refuting my own test

- **(a) Genuine red? Yes.** With `mutants.yml` put back to `e343dac`: 1 failed, 3 passed, naming `mutants.yml:138`,
  `:139`, `:231` and `:280`. With the fix: 4 passed.
- **(b) Production path? Yes.** `no_workflow_script_contains_an_expression` (`:535`) reads the committed files in
  `.github/workflows/`, the ones GitHub runs.
- **(c) Fixture includes the fault? Yes.** The red leg reads the original faulty workflow. I also planted round 5's
  two missed cases in `dco.yml`, with `github.head_ref`. The test failed on both.

Each new rule is needed: I disabled them one at a time (parallel, `?`, unknown key, job without steps, no job),
and a fixture failed every time.

## Other checks

- `engine/xtask.sh ci` on the final tree: "all checks passed". The first run failed on a clippy style error in my
  new line, which I fixed before the second.
- **Random documents against other YAML parsers** (scratch only): 430,000 documents, compared with libyaml, PyYAML
  and ruamel. In the 66,800 or so where both sides gave a verdict, no script expression was missed. Three were
  reported wrongly, all the same shape: a script whose blank first line is indented deeper than its text, which the
  YAML specification calls an error. A 40,000-document run finds 257 misses in round 5's scanner, so the method
  can see this kind of fault.
- Commit hooks: I ran gitleaks on each of the three files (no leaks). The other hook only forbids certain file
  names, and none of them are touched.

## Not proven: the jobs on GitHub

The three edited steps have **not** run on GitHub. This has come back every round and no rebuild can close it: I am
told not to push, and the brief already assigns it to you, by reading the logs. I raise no new dependency
item for it, because the brief names it and round 5's version was only answered with "refuted".

What I could do was run the old and new scripts locally with `bash -e`, with real git and stand-ins for `sudo`,
`cargo` and `gh`:

| Step | Old and new |
|---|---|
| `mutants-pr`, base `main` | same exit code, output, commands and `pr.diff` |
| `mutants-full`, shards 0, 5, 31 | same commands: `--shard 0/32`, `5/32`, `31/32` |
| `mutants-survivors`, reports missing for shards 3 and 17 | same commands and issue text, naming only 3 and 17 |

With the base branch named `x$(touch${IFS}PWNED)`, which git accepts, the old `mutants-pr` script ran the `touch`.
The new one did not, and fetched and diffed that branch normally.

This does not cover the real memory-capped scope, `cargo mutants` itself, the runner image, or artifact transfer.

**To confirm on GitHub** (both mutation steps have `continue-on-error`, so a green check proves nothing):

1. Draft PR, `mutants-pr` log: no git error, then `mutants in this diff: 0`.
2. After merge, start `mutants` by hand or wait for the nightly. In one `mutants-full` shard: mutants are being
   tested, there is no `--shard` error, and the report was uploaded.
3. Same run, `mutants-survivors`: "Incomplete: shard(s) …" lists only shards with no uploaded report. If it lists
   all 32, `EVENT_NAME` is wrong.

## Left out

Round 5's security review asked to record this defence in the threat model
(`docs/design/architecture/14-threat-model.md`, §14.5 and §14.7). The brief's scope does not include it, so it
needs its own issue.
