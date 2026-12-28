# Adversarial review — issue 289

**Result:** I could not refute the workflow fix or the red→green proof. I did refute one claim of the
new guard: it silently passes some `run:` scripts that hold an expression, including shapes its own
comment says it covers. No current workflow uses those shapes.

## Findings

- NEEDS-HUMAN [impl] — **The guard passes silently on step shapes it cannot read; it should fail on
  them.** `xtask/tests/workflow_run_expressions.rs:179` says of a one-line flow mapping "not taken
  apart, so any expression counts". That is false. I ran the committed scanner on each snippet below.
  It reports nothing, and PyYAML shows the expression inside `run`:
  - `- { name: a, run: "echo a # ${{ x }}" }` and `- { name: "a # b", run: "echo ${{ x }}" }`:
    `strip_comment(line)` at `:182` cuts at a `#` inside quotes. The first is the shell-comment case
    the brief singles out.
  - `- { name: a, run: "echo one` with `${{ x }}" }` on the next line: `:183` continues without keeping
    the open value.
  - `- {"run":"echo ${{ x }}"}`: `split_key` (`:94-98`) wants a space after the colon.
  - `steps: [{ run: "echo ${{ x }}" }]`: `:181` only looks at lines that start with `{`. T4 did not
    report this one.
  - `run: *name`: the header (`:10`) admits it, but the test still passes. The header names no other
    limit.

  This is the rubric's "absent or unsupported entries: explicit error, never silent skip" class.
  Suggested fix, a few lines: report any flow-style step and any `run: *alias` as "write this step in
  block style", instead of teaching the scanner more YAML. All 73 `run:` values in the 21 workflows
  are one-line plain or block scalars, so nothing existing would trip. Add one planted snippet per
  rejected shape.

- NEEDS-HUMAN [impl] — **A quoted script continued at the key's own column is missed.** For
  `- run: "echo one` followed by `  # ${{ x }}"` (same column as `run`), `indent > v.key_indent` at
  `:123` drops the open value and the scanner reports nothing. PyYAML accepts the snippet and puts the
  expression in the script. One column deeper is caught. Strict YAML 1.2 asks for the deeper indent,
  and I could not check which rule GitHub's parser follows. A quoted value ends at its closing quote,
  not at an indent, so the indent test should not apply to `Scalar::Quoted`.

## Weak spots in the planted snippets (fold in if the file is reopened)

I broke the scanner by hand, one change at a time. These three breaks change real results, yet all six
tests stay green:

- Ignoring the block-indent digit (`:76-77`). The `|2-` header at `:248` is only tried with a first
  line at the minimum indent. `run: |2` with a deeper first line and `${{ x }}` on a shallower one
  would then be missed.
- Not skipping an anchor (`:68`). `&x |` at `:248` still passes because the script is read as a plain
  value. A `# ${{ x }}` line under `run: &a |` would then be missed.
- Taking the dash's column as the key's (`:188`). `- run: echo one` with a sibling
  `env: A: ${{ x }}` would then be flagged. The negative snippet has a comment line in between that
  hides this.

The shipped code handles all three correctly; only the tests fail to pin them.

## The T4 row (`check-gates.json`: 15 blocking)

The 15 are nine distinct points. Everything I re-ran reproduces, but they do not weigh the same:

- **Worth fixing:** the flow-mapping misses (`:98`, `:182`, `:183`), the alias (`:87`), and the
  same-column quoted script (`:123`). See above.
- **Fair to reject with a recorded reason:** a `\x24{{` escape (`:116`) is deliberate evasion, and
  anyone who can commit it can edit the test too. The false alarms are an `env.run` or `with.run` key
  (`:189`), a quoted text whose continuation looks like `run:` (`:195-196`), and an expression only in
  the `env` of a one-line flow step (`:181`). They fail loudly and block nothing in the repository
  today. The last one does go against the brief's "an expression in `env:` must not be caught";
  rejecting flow-style steps settles it.

## Attempted and could not refute

- **Red→green.** I compiled the test file on its own with `rustc` and ran it against both trees. Before
  the fix it fails and names `mutants.yml:138`, `:139`, `:231` and `:280`; after it, 6 of 6 pass. It
  reads the committed workflow files, not a copy. `gate-logs/C4-ci.log:5686-5696` shows it also runs
  inside `cargo xtask ci`, and a PR that edits only a workflow still triggers that job
  (`.github/workflows/ci.yml:73-81` skips docs and legal files only).
- **Scanner on the repository's own style.** I inserted `${{ x }}` at or below every line of all 21
  workflows, one place at a time, and compared the scanner with PyYAML on whether any step script held
  an expression. Over 12,045 variants that were still valid YAML (2,957 with an expression in a
  script) there were no misses and no false alarms. The findings above need a style nobody uses here
  yet.
- **Workflow behaviour.** I ran the three edited steps before and after the fix with stubbed `git`,
  `sudo`, `timeout`, `cargo` and `gh`, using `main`, shard `7` and `schedule`. Exit code, output, every
  command's arguments and the survivors issue body were identical. `--shard "$SHARD/32"`
  (`.github/workflows/mutants.yml:237`) expands before `sudo`, and `$EVENT_NAME-shard$i` (`:287`)
  finds the shard reports that are present.
- **Not shown here:** the steps running on GitHub. The brief already assigns those log checks to the
  human, and `continue-on-error` means a green check there proves nothing.

<!-- pdca:leaf-complete -->
