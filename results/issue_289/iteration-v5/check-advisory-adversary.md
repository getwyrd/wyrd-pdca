# Adversarial review: issue 289

**The workflow edit stands; the guard is refuted.** I could not break the four changes in `mutants.yml`. The new test misses a documented GitHub step type, so the success criterion "no `run:` script in any file … and a test checks that" is not met.

## Findings

- NEEDS-HUMAN [impl] — **A `run:` inside a `parallel:` step passes the guard silently.** `xtask/tests/workflow_run_expressions.rs:477` looks for `run` only directly in each entry of `jobs.<id>.steps`. GitHub also accepts `- parallel:`, whose value is a list of steps with their own `run:`. It is documented as `jobs.<job_id>.steps[*].parallel` in GitHub's workflow syntax reference, and `workflow-v1.0.json` in `actions/languageservices` defines `parallel-steps` as a sequence of `steps-item`.
  - Failing case: I planted this at the top of a job's `steps:` in `dco.yml`, in a scratch clone with the fix applied. All 4 tests stayed green.
    ```yaml
    - parallel:
        - name: n
          run: echo "${{ github.head_ref }}"
    ```
  - `github.head_ref` is chosen by the PR author, so this is the dangerous form of the defect, not the harmless one fixed here. The flow form `- parallel: [{run: '…'}]` is missed too.
  - No committed workflow uses `parallel:` today, so nothing is exposed now. The gap is in the "keep them out" half of the scope.
  - Fix: check the steps under `parallel` the same way as those under `steps`, and add block and flow fixtures. Rejecting step keys the check does not know would also cover the next step type GitHub adds.

- NEEDS-HUMAN [impl] — **`{?run: …}` is read as a key named `?run` and reported clean.** `xtask/tests/workflow_run_expressions.rs:252` treats `?` as a key marker only in front of a blank. Inside `{…}`, YAML 1.1 parsers need no blank.
  - Failing case: `- {?run: 'echo ${{ github.head_ref }}'}` gives no finding and no error. PyYAML (both loaders) reads the key as `run`. `?steps` inside a flow-form job is missed the same way.
  - YamlDotNet 5.3.0, the version `actions/runner` pins, has the same rule (`Scanner.cs:381`, `flowLevel > 0 || IsWhiteBreakOrZero(1)`). I read that source but did not run it, and I could not confirm which parser GitHub's server uses for workflow files.
  - Minor and contrived, but it breaks the file's own rule at `:11` ("what it cannot read, it must not report as clean"). The spaced form `{? run : …}` is already rejected at `:655`. Fix: make any leading `?` inside `{…}` / `[…]` an error, and add the fixture.

## Claims that are not warranted

- `AGENTS.md:97` says the test "enforces" the rule, and `xtask/tests/workflow_run_expressions.rs:7-12` says that what it cannot read is never reported as clean. Both are false until the `parallel:` case is fixed.
- The `T4-batch-review` pass ("0 blocking", three clean passes) does not show the guard is complete: all three passes missed `parallel:`.
- `C5-mutants` is pending and will say nothing about this patch. `cargo mutants --list --in-diff` on this diff answers "No mutants to filter", because the scanner lives in a test file. Do not read a later green C5 as evidence for the scanner.

## Attempted and not refuted

- **Red→green proof.** Reproduced independently. With `mutants.yml` reverted, `no_workflow_script_contains_an_expression` fails and names `mutants.yml:138`, `:139`, `:231` and `:280`. With the fix, all 4 tests pass. The test reads the committed workflow files, not copies.
- **The guard runs where it matters.** `ci.yml` skips the `rust` job only for `docs/*`, `*.md`, `LICENSE` and `NOTICE`, so a workflow-only PR still runs it. `gate-logs/C4-ci.log:5686-5692` shows it ran under `cargo xtask ci`.
- **The rest of the YAML reader.** I compared it with PyYAML on about 570,000 mutated workflows. Every silent miss I inspected was the `?` case above. The one false report was a malformed-looking block script and fails safe.
- **The edited steps.** `.github/workflows/mutants.yml:139-140`, `:235` and `:285` expand to the same text as before. `$SHARD` is expanded by the calling shell, before `sudo`. No step has a second `env:` key, and no `.rs`, `.sh`, `.toml` or `.yml` file elsewhere in the repository uses `BASE_REF`, `SHARD` or `EVENT_NAME`.
- **Not exercised:** the jobs on GitHub Actions. The brief already assigns that to the human reading the logs, so I raise no separate item.

<!-- pdca:leaf-complete -->
