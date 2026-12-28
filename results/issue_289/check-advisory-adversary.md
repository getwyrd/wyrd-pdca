# Adversarial review: issue 289

**Result: I tried to refute the fix and could not.** The red→green proof is real, the edited steps behave as before, and I found no input where the guard reports a script expression as clean. Two items need a human; neither can be fixed by another build round.

## For the human

- NEEDS-HUMAN [human] — **No GitHub run has been seen, and rebuilding cannot supply one.** `.github/workflows/mutants.yml:139`, `:235` and `:285` have only been exercised locally. Both mutation steps carry `continue-on-error: true` (`:120`, `:213`), so a green check proves nothing. Read the logs as `brief.md` § Verification posture describes: `mutants-pr` on the draft PR, then `mutants-full` and the survivors step after merge. My stubbed comparison below lowers the risk but does not replace those logs.
- NEEDS-HUMAN [human] — **Decide whether the project wants to own this YAML reader.** The brief rated the work "low" and asked for a scan by indentation. The result is a 759-line test file with a hand-written YAML reader (`xtask/tests/workflow_run_expressions.rs:48-436`). It rejects what it cannot read, which is the safe choice, but the cost is that some valid YAML turns `cargo xtask ci` red. I confirmed this for an anchor anywhere in a workflow, `--- # comment` on the first line, a tab after a quoted value, and any step key missing from `OTHER_STEP_KEYS` (`:440`). All current workflows pass. The alternative is a YAML crate used only by tests, which the brief ruled out.

## Weak spot in the tests (optional, not worth a round by itself)

- **The fixtures do not pin where an empty or explicitly indented value ends.** The current code handles all three cases below correctly. However, each one-token slip makes the guard miss the expression silently while all four tests stay green. I ran each one:
  - `:160`, `>` changed to `>=`: `- env:` followed by `  run: echo ${{ x }}` is reported clean.
  - `:395`, `.max(parent + 1)` dropped: `- name: |` followed by `  run: echo ${{ x }}` is reported clean.
  - `:372`, `parent + digit` changed to `parent - digit`: `- name: |2`, `    a`, `  run: echo ${{ x }}` is reported clean.

  Adding those three snippets to `an_expression_in_a_script_is_reported` (`:582`) closes the gap. It is not tagged for a rebuild because the shipped behaviour is right. The pending `C5-mutants` row will not show this: the `C4-diff-cov` row records that no production Rust lines changed.

## What I attacked, and what held

- **Red→green evidence: holds.** I compiled the test file on its own and ran it against both versions of the workflow. Before the fix, `no_workflow_script_contains_an_expression` (`xtask/tests/workflow_run_expressions.rs:535`) fails and names `mutants.yml:138`, `:139`, `:231` and `:280`. After it, all four tests pass. The test reads the committed workflow files, not a copy. The other three tests exercise only the scanner, so they pass on both legs, as expected.
- **Changed workflow behaviour: none found.** A structural comparison shows that only the three intended steps changed. I ran the old and new scripts with stubbed `git`, `cargo`, `sudo` and `gh`, using shards 0, 10 and 31, two event names, a base branch containing `/`, and full, partial and missing reports. Exit code, output, every command's arguments and the issue body were identical. `--shard "$SHARD/32"` (`mutants.yml:235`) reaches `sudo` already expanded, as `31/32`.
- **The injection itself: closed.** With a base branch named `a$(touch${IFS}pwned)`, the old PR step runs the command and the new one (`mutants.yml:139-140`) does not.
- **Getting an expression past the scanner: not achieved.** I compared it with PyYAML, libyaml, ruamel, `yaml` and `js-yaml` on about 1.4 million mutated workflows. It rejected most of them and accepted about 120,000. The only disagreements (135) were `js-yaml` dropping a line break after `"$\` and a blank line. The other parsers keep that line break or reject the file, so no expression forms. I did not have GitHub's own parser to test against.
- **Script-bearing step keys: complete.** `OTHER_STEP_KEYS` (`:440`) matches the step definitions in GitHub's current `workflow-v1.0.json`. There, only `run` holds a script and only `parallel` nests steps, and the scanner handles both.
- **CI blind spot: none.** `ci.yml` skips its Rust job only for docs, Markdown and licence files, so a PR that edits only a workflow still runs this test. The repository has no composite actions that the guard would miss.

<!-- pdca:leaf-complete -->
