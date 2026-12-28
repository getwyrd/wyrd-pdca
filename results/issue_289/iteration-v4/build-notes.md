# Build notes: issue 289, no expression in a workflow `run:` script (iteration 4)

**The patch is the same as in iteration 3, byte for byte.** Neither finding that sent it back names a
defect in it. One asks for a run on GitHub, the other for prior-art evidence. This round supplies the
prior art, tests the edited steps locally as far as possible, and hands the GitHub run to you.

NEEDS-HUMAN external dependency: a GitHub Actions run of the edited `mutants.yml` — a builder may not push, so there is no log showing that `mutants-pr`, `mutants-full` and the survivors step still work on a real runner

I propose no `[[doctor.checks]]` row: nothing installed on this host could supply that run, and the
brief already names it under "Verification posture". The steps are under "For the human" below.

"Base" line numbers are on `e343dac`; "after" is with the patch applied.

## What changed

| Place (base) | Change |
|---|---|
| `.github/workflows/mutants.yml:138-139` | `BASE_REF` in the step's `env:` (after :137); the script reads `"$BASE_REF"` (:139-140) |
| `.github/workflows/mutants.yml:231` | new `env: SHARD` (after :229) and `--shard "$SHARD/32"` (:237). The step's own shell expands it before `sudo` runs |
| `.github/workflows/mutants.yml:280` | `EVENT_NAME` in the step's `env:` (after :280), used in the report path (:287) |
| `AGENTS.md:94-95` | the rule, added after this bullet in "Workflows" (after :96-97) |
| `xtask/tests/workflow_run_expressions.rs` | new test, scanner inside the file |

The scanner is a small YAML reader of about 470 lines, much more than the brief's "scan by
indentation". Rounds 1 and 2 found valid workflow forms that a simpler scanner missed or wrongly
reported. It refuses what it cannot read, with file and line: anchors, tags, `? ` keys, tabs between
tokens, and an expression in a key that decides what is a script. No workflow uses these today.

## Finding 1: runtime

I took the three steps out of `mutants.yml`, before and after the fix. I replaced the expressions as
GitHub does and ran each script with `bash -e`, against a local clone. `git` and `cargo-mutants` were
real. `sudo` and `gh` were stand-ins: `sudo` dropped the environment except for `--setenv`, and
listed the mutants instead of testing them.

| Step | Result |
|---|---|
| `mutants-pr` | Fetch and diff against `main` work. With one small function added, `mutants in this diff: 4`. Diff, command and mutant list are the same before and after |
| `mutants-full` | All 32 shards: same command and same mutants before and after. Shard 7 gets `--shard 7/32`. The shards add up to exactly the 3423 mutants of an unsharded list |
| survivors | For `schedule` and `workflow_dispatch`, with 0, 1 or all 32 reports missing: same `gh` calls and issue text. "Incomplete" names only the missing shards |

I also tried a base branch named `main$(touch${IFS}pwned)`, which git accepts. The old script ran the
`touch`, and the step still looked normal. The new script did not run it, and its fetch and diff worked.

This does not cover the real `sudo systemd-run`, the runner image, or artifact upload and download.

## Finding 2: prior art, by changed path

Sources: `git log e343dac -- <path>`, GitHub's public API, and the PR heads for the last nine PRs,
because the API limit ran out. Upstream `main` was still `e343dac`.

- **`.github/workflows/mutants.yml`, merged:** 31 commits: the original workflow, sharding, limits,
  skips, pinning and version bumps. None removes an expression from a script. The defect came in with
  `056b0c5` (`base_ref`), `a113b19` (`shard`) and `de5accf` (`event_name`).
- **Same rule elsewhere:** `925d66d` (`report-nightly-failure.yml`) already passes event fields through
  `env:` for this reason. No earlier change goes against it.
- **`AGENTS.md`, merged:** 7 commits. The "Workflows" rules come from `c61f122` and `d2bf479`.
  Neither mentions expressions.
- **`xtask/tests/workflow_run_expressions.rs`:** no history; the file is new.
- **Closed without merging:** 27 of 573 closed PRs. Five touch `mutants.yml` (#714, #781, #786, #794,
  #1077), all Dependabot bumps of `taiki-e/install-action`. None touches `AGENTS.md` or `xtask/tests/`.
- **Open:** the brief says no PR is open, but there is one now. #1357 (Dependabot) bumps
  `taiki-e/install-action` at `mutants.yml:115` and `:207`. This patch applies cleanly on top of it.

## Refute your own test

- **(a) Genuine red? Yes.** With only `mutants.yml` put back to base, the repository test fails and
  names exactly lines 138, 139, 231 and 280. The other 8 tests pass. With the fix, 9 of 9 pass.
- **(b) Production path? Yes.** It reads the committed `.github/workflows/*.yml` files, which are what
  GitHub runs. A change to workflows only still runs the `rust` job in `ci.yml`, so CI runs the test.
- **(c) Fixture includes the fault? Yes.** The red run used the real unpatched file.

A separate check with PyYAML agrees: 73 scripts in 21 workflows, 4 expressions before and 0 after.

## Other checks run

- `cargo xtask ci`: all checks passed.
- `typos` and `gitleaks` on the three files: clean.
- `mutants.yml` parsed before and after: only the four script lines and the three `env:` values differ.

## For the human

- **Read the logs on GitHub.** A green check proves nothing here, because of `continue-on-error`.
  - On the PR, `mutants-pr`: no git error, then `mutants in this diff: N` (0 is expected).
  - After merge, `mutants-full`: a shard tests its share with no `--shard` error, and uploads.
  - After merge, survivors: "Incomplete" must not name all 32 shards.
- **What I read.** The brief points at `iteration-v3/`. I read its `patch.diff` and `build-notes.md`,
  nothing else there. The mutation tests of the scanner and the large comparison with PyYAML described
  in those notes were done then. I did not repeat them, since the scanner is unchanged.
