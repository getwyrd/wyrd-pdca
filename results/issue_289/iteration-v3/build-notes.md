# Build notes: issue 289, no expression in a workflow `run:` script (iteration 3)

"Base" line numbers are on `e343dac`; "after" is with the patch applied.

## What changed

| Place (base) | Change |
|---|---|
| `.github/workflows/mutants.yml:138-139` | `BASE_REF` in the step's `env:` (after :137); the script reads `"$BASE_REF"` (:139-140) |
| `.github/workflows/mutants.yml:231` | new `env: SHARD` (after :229) and `--shard "$SHARD/32"` (:237). The step's own shell expands it before `sudo` runs; the comment at :226 says so |
| `.github/workflows/mutants.yml:280` | `EVENT_NAME` next to `RUN_URL`/`SHARDS` (after :280); the path is `reports/mutants-$EVENT_NAME-shard$i/…` (:287) |
| `AGENTS.md:94-95` | one new rule after this bullet, in "Workflows" (after :96-97) |
| `xtask/tests/workflow_run_expressions.rs` | new test, scanner inside the file |

The workflow and `AGENTS.md` edits are the same as in iterations 1 and 2, where no reviewer
objected to them.

## What is different this time

The one blocking finding: GitHub evaluates an expression in a **key**, so `${{ 'run' }}:` is `run:`.
The scanner compared the raw text with `run`, `steps` and `jobs`, and skipped such an entry silently.

Now the test **refuses** an expression in any key that decides what is a script: top-level keys, job
ids, job keys, and keys in a step (`entries`, :412). It fails with file and line. Keys inside
`env:` and `with:` may still hold one, because they never decide that.

I refuse such a key instead of evaluating it. Evaluating needs GitHub's expression language: literals
and `format()` at least, and any function GitHub folds later. Refusing takes one `if` (3 lines), and
no workflow has such a key.

While there I closed three other ways to be skipped silently:

- a merge key (`<<:`) at those same places;
- `jobs:` or a job that is not a mapping;
- a byte order mark, a lone carriage return and similar characters. Some YAML parsers end a line at
  these and others do not, so a "comment" could hide a script.

The earlier findings stay fixed, and each has a fixture: quoted scripts continued at the key's column,
flow-form steps, `env.run` / `with.run`, and quoted names that look like `run:`.

**Size.** The scanner is about 470 lines with comments, the fixtures about 340.

**What the test refuses** that GitHub may accept: anchors, aliases, tags, `? ` keys, `---`, tabs
between tokens, a byte order mark, and the keys above. No workflow uses any of these today. Someone who
starts to will see this test fail with the line, and must rewrite it or extend the scanner.

## Refute your own test

- **(a) Genuine red? Yes.** With `mutants.yml` put back to base, the repository test failed and named
  exactly lines 138, 139, 231 and 280; the other 8 tests passed. With the fix, 9 of 9 pass.
- **(b) Production path? Yes.** It reads the committed `.github/workflows/*.yml` files, which are what
  GitHub runs.
- **(c) Fixture includes the fault? Yes.** The red run used the real unpatched file. I also put the
  reviewers' two cases into the real `mutants.yml`: a `${{ 'run' }}:` step and a `${{ 'steps' }}:` job
  key. Both now fail the test, at the right line.

Two one-off checks, not shipped:

- **Against PyYAML** (its Python and C loaders counted separately). On generated steps: about 438,000
  valid parses, 191,000 of them with an expression in a script. On random fragments: about 104,000
  more. On variants of all 21 real workflows with an expression put at each line or as each key: also
  compared. No miss, no false report, no wrong line. Every expression-written key was refused. The
  generated steps had no other refusal; about 2,000 random fragments did, for the forms listed above
  and other oddities.
- **Breaking the scanner on purpose.** Of 154 automatic single changes, 1 does not compile and the
  tests catch 150. The 3 others cannot change which scripts are found. 12 further changes to the walk
  itself are all caught. The first run let 35 of 155 through, so I added fixtures and removed one
  redundant line.

## Other checks run

- `cargo xtask ci`: all checks passed.
- `cargo fmt --all --check`, `clippy -D warnings` on `xtask`, `typos` and `gitleaks` on the three
  files: clean.
- Parsed `mutants.yml` before and after: only the four replaced lines and the three `env:` values differ.
- `bash -n` and `shellcheck` on every script in `mutants.yml`: clean.
- With a stub `sudo`, `SHARD=7` arrives as `--shard 7/32`. With 31 of 32 fake shard reports, the
  survivors step names only the missing one.

## For the human

- **Not provable locally.** That the edited steps still run shows only on GitHub, and a green check
  proves nothing because of `continue-on-error`. Read the logs:
  - PR, `mutants-pr`: no git error, then `mutants in this diff: N` (0 is expected).
  - After merge, `mutants-full`: a shard tests its share with no `--shard` error, and uploads.
  - After merge, survivors: "Incomplete" must not name all 32 shards.
- **Key evaluation is not confirmed on GitHub.** That GitHub evaluates expressions in keys comes from
  the reviewers' reading of its public parser source. I did not run it. If they are wrong, the refusal
  is harmless.
- **Not done.** The security reviewer suggested describing this rule in the threat model
  (`docs/design/architecture/14-threat-model.md`). It is not in the brief's scope, so I left it.
- **What I read of iteration 2.** The brief's carry-forward points at `iteration-v2/`, so I read its
  build notes, its findings, and lines 1-420 of its patch, and built on those. Reading the rest of the
  patch was denied. I did not fetch it another way: the end of the scanner and all fixtures are new.
