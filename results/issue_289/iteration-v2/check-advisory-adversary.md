# Adversarial review: issue 289

One refutation landed, on the new guard. The workflow edit and the red→green evidence held up.

## Findings

- NEEDS-HUMAN [impl] — **A key written as an expression gets past the guard silently.** `xtask/tests/workflow_run_expressions.rs:427` compares the raw key text with `"run"`, and `:408` does the same for `"steps"`. GitHub first turns a key such as `${{ 'run' }}` into the plain string `run`.
  - **Failing case:** I added the step `- ${{ 'run' }}: echo "${{ github.head_ref }}"` to a copy of the fixed `mutants.yml`. All 11 tests still pass. Renaming a job's `steps:` to `${{ 'steps' }}:` also gives `Ok([])`, and that hides every script in the job.
  - **Why GitHub would run it:** in the public `actions/languageservices` source, `template-reader.ts` passes mapping keys through `parseScalar`, which returns a plain string for a single string literal. `TemplateReader.cs` in `actions/runner` has the same literal conversion. I read this in the source and did not run it on GitHub.
  - **Claim it breaks:** the module doc at `:9` says anything the reader does not cover is "an error, never a silent pass".
  - **Fix:** return an error when a mapping key at job or step level contains `${{`, and add both cases to `yaml_that_the_scanner_cannot_read_is_an_error` (`:625`). No current workflow has such a key there.
  - **Severity:** low. Nobody writes this by accident, and anyone who can edit a workflow can already run code in it. This is the same defect as the one blocking T4 finding; the `steps` form is new here.

## Attempted, could not refute

- **Red→green evidence.** I reproduced it outside the gate. Against the pre-fix workflows the test fails and names `mutants.yml:138`, `:139`, `:231` and `:280`; with the fix, 11 of 11 pass. Putting back any one of the four expressions alone also turns it red, on the right line. The test reads the committed workflow files, not a copy.
- **Scanner accuracy on ordinary YAML.** I compared it with libyaml and PyYAML on 280,000 mutated step lists. About 97,700 were valid YAML, and about 83,000 of those had an expression in a script. There were no missed expressions and no false reports. It refused 448 cases that at least one of the two libraries accepts; the ones I looked at were tabs, anchors, tags and similar odd forms.
- **Scanner accuracy on the real workflows.** I inserted an expression at every line of all 21 files, three ways each (8,412 variants). Each one inside a script was reported at the right line, and none outside a script was reported.
- **Byte order mark in mid-file.** libyaml skips a U+FEFF at the start of a line, so a `run:` after one is missed. I found no such rule in the current source of YamlDotNet or the `yaml` npm package, which GitHub's own tools use, so I do not count this as a defect.
- **Workflow behaviour** (`.github/workflows/mutants.yml:137-140`, `:229`, `:237`, `:280`, `:287`). Comparing the parsed file before and after shows only the three new `env:` entries and the four replaced lines. All three edited scripts pass `bash -n`. With a stub `sudo`, `SHARD=7` arrives as `--shard 7/32`. With 31 of 32 fake shard reports present, the survivors loop names only the missing one.
- **Side effects.** Nothing else in the repository reads `BASE_REF`, `EVENT_NAME` or `SHARD`. The `ci` workflow always starts and skips its Rust job only for docs-only changes, so a workflow-only PR still runs this test.

## Not verified

- The edited jobs were not run on GitHub. The brief already assigns that to the human reading the `mutants-pr` and nightly logs, so I raise no new item for it.

<!-- pdca:leaf-complete -->
