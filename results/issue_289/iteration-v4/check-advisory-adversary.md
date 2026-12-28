# Adversarial review — issue 289

**Result: I tried to refute the evidence, the fix and the verdict, and could not.** There are no
findings to route to the builder or the human. The bullets below say what I attacked, what
happened, and what stays unproven.

## Attempts that failed to refute

- **The red→green proof is genuine** (`xtask/tests/workflow_run_expressions.rs:470`). I re-ran it.
  With the fix, 9 of 9 pass. In a scratch clone of the unfixed base with only the test file added,
  exactly one test fails, and it names `mutants.yml:138`, `:139`, `:231` and `:280`. The test reads
  the committed workflow files, not a copy. PyYAML independently confirms that none of the 73 `run:`
  scripts in the 21 workflows holds an expression after the fix.
- **I found no input that slips past the reader** (`xtask/tests/workflow_run_expressions.rs:428`). I
  compared it with PyYAML on about 127,000 generated documents that PyYAML accepts, some of them
  mutated copies of the real workflows. About 26,000 had an expression in a script. The reader never
  returned "clean" for one of those: it reported the right lines or refused the file. The single
  false report was on a block script whose leading blank line is longer than its first text line,
  which YAML 1.2 forbids.
- **The fixtures pin the reader's logic** (`xtask/tests/workflow_run_expressions.rs:517-813`). I
  mutated the reader by hand: 126 mutants compiled, 124 were caught. The two survivors, both at
  `:350`, only affect an empty flow key such as `[a:,b]`, which cannot hold a script.
- **The workflow edit keeps its behaviour** (`.github/workflows/mutants.yml:137-140`, `:229-237`,
  `:280-287`). A structural diff shows only the three new `env:` entries and the four replaced
  expressions, with no duplicate `env:` key. Run locally against stubs, the full sweep passes
  `--shard 31/32` as one argument through `sudo`, the fetch and diff finish without a git error, and
  the survivors loop lists only the shards whose report is missing.

## Limits of the evidence

- **The edited jobs have not run on GitHub** (`.github/workflows/mutants.yml:120`, `:213`). My runs
  used stubs for `sudo` and `cargo`. Both mutation steps continue on error, so a green check proves
  nothing. The brief already assigns the log reading to the human, so I do not raise it again.
- **PyYAML is not GitHub's parser.** I could not install the YAML 1.2 `yaml` package from npm because
  the sandbox proxy refused it, so agreement with GitHub itself is not tested.
- **Two gate rows say nothing about this patch.** `C4-diff-cov` passed with no lines to measure.
  `C5-mutants` is pending and will also be empty: `cargo mutants --list` finds no mutants, because the
  patch's only Rust is under `xtask/tests/`. The hand mutation above is the only such evidence.
- **The guard is stricter than the rule in `AGENTS.md:96-97`.** It also rejects valid YAML it does not
  read, such as an anchor (`xtask/tests/workflow_run_expressions.rs:289`) or a leading `---`,
  anywhere in any workflow. It fails with a line number and a reason, the file's header documents it
  (`:9-11`), and no current workflow is affected, so I count this as a design choice, not a defect.

<!-- pdca:leaf-complete -->
