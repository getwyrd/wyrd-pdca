# Build notes — issue 1147 / mutants-pr-skip-move-only (iteration 2)

Target: getwyrd/wyrd @ main, base `c4644a2` (worktree detached at
`c4644a2d92a3a4058684ecf9b65172e86ca5b54b`). Base line numbers are `origin/main` (`c4644a2`).
Patched line numbers are the post-patch `.github/workflows/mutants.yml`. The diff touches
that one file (+26 / −3) and nothing else.

## What changed, and where

| # | Base (c4644a2) | Patched | Change |
|---|---|---|---|
| 1 | `mutants.yml:20-33` (header "Two jobs, by trigger") | `mutants.yml:35-39` | One paragraph: what `move-only` means (the PR only relocates code, which a reviewer checks with `git diff --color-moved`), why `--in-diff` blows up on it, and why skipping is safe (the nightly sweep still covers the code). |
| 2 | `mutants.yml:45` `types: [opened, reopened, synchronize]` | `mutants.yml:51-52` | Adds `labeled, unlabeled`, so adding or removing the label re-evaluates the job. Includes a one-line comment. |
| 3 | `mutants.yml:53-55` `group: mutants-${{ github.ref }}` | `mutants.yml:60-71` | The group is still `mutants-<ref>` except for a pull-request label event whose label is not `move-only`. That event gets `mutants-<ref>-<run_id>`, a group of its own. `cancel-in-progress: true` is unchanged (`:71`). |
| 4 | `mutants.yml:62` `if: github.event_name == 'pull_request'` | `mutants.yml:78-85` | Starts with the brief's expression verbatim (`github.event_name == 'pull_request' && !contains(github.event.pull_request.labels.*.name, 'move-only')`). It adds one conjunct: on a label event the job is eligible only if the label is `move-only` and `github.event.pull_request.state == 'open'`. |

`mutants-full` (base `:121-186`), every step, `timeout-minutes: 30` (base `:66`, patched `:89`),
`permissions`, and the `schedule` / `workflow_dispatch` triggers are unchanged. I checked this
mechanically: I parsed base and patched with PyYAML and compared them. `mutants-pr` minus `if` is
equal, `mutants-full` is equal, `cancel-in-progress` is equal, `permissions` is equal, and the
non-PR triggers are equal.

### How the expressions read once parsed

Both multi-line values are YAML folded scalars (`>-`) with every continuation line at the same
indent. They fold to one line with no embedded newlines. PyYAML output:

- `concurrency.group` = `${{ format('mutants-{0}{1}', github.ref, github.event_name == 'pull_request' && (github.event.action == 'labeled' || github.event.action == 'unlabeled') && github.event.label.name != 'move-only' && format('-{0}', github.run_id) || '') }}`
- `jobs.mutants-pr.if` = `github.event_name == 'pull_request' && !contains(github.event.pull_request.labels.*.name, 'move-only') && ((github.event.action != 'labeled' && github.event.action != 'unlabeled') || (github.event.label.name == 'move-only' && github.event.pull_request.state == 'open'))`

The group uses GitHub's documented "ternary" idiom, `cond && X || Y`. `&&` binds tighter than
`||`, and `&&`/`||` return an operand, not a boolean. When the condition holds, the value is the
non-empty, truthy string `-<run_id>`. Otherwise `false || ''` gives `''`. So for every event
except a non-`move-only` label event, the group is `format('mutants-{0}{1}', github.ref, '')`, which
is byte-for-byte today's `mutants-${{ github.ref }}`. Contexts used at the workflow-level
`concurrency` key (`github.*`, including `github.event` and `github.run_id`) are all available
there.

## Iteration-1 carry-forward: how each finding is addressed

1. **"Any label event re-triggers the workflow, and the workflow-level concurrency cancels a
   running mutants-pr."** A label event whose label is not `move-only` now gets
   `mutants-<ref>-<run_id>` (patched `:65-70`). That group is unique per run, so with
   `cancel-in-progress: true` it can cancel nothing. Its `mutants-pr` is skipped by the third
   conjunct of the `if:` (`:84-85`). The run in `mutants-<ref>` keeps running.
2. **"Labelling a closed or merged PR starts mutants-pr."** On a label event, the `if:` requires
   `github.event.pull_request.state == 'open'` (`:85`). A merged PR has `state == 'closed'`.

I did not resubmit the iteration-1 shape (shared group for all events, `if:` without the label-name
and state checks).

## Truth table (walked by hand against the parsed expressions above)

`ref` for a `pull_request` event is `refs/pull/<N>/merge`. "Shared" means the group
`mutants-<ref>`, exactly as on base. "Own" means `mutants-<ref>-<run_id>`.

| Event | `mutants-pr` | Group | Notes |
|---|---|---|---|
| `opened`, no `move-only` | **runs** | shared | Same as today. |
| `opened` with `move-only` already in the payload | skipped | shared | Labels clause. |
| `synchronize`, no `move-only` | **runs** | shared | Same as today: cancels the previous push's run. |
| `synchronize` on a `move-only` PR | skipped | shared | The intended change. |
| `reopened`, no `move-only` / with `move-only` | **runs** / skipped | shared | Same as `synchronize`. |
| `labeled` `move-only` (open PR) | skipped | shared | The `labeled` payload's `pull_request.labels` already lists the new label, so `!contains` is false. Being in the shared group, it **cancels** an in-flight `mutants-pr` for that PR. That run is testing a relocation and would otherwise burn the 30 min and fail by cancellation. |
| `labeled` other label (open PR) | skipped | **own** | Third conjunct is false (action is `labeled`, label ≠ `move-only`). The own group cancels nothing. A running `mutants-pr` continues. **(iter-1 finding 1)** |
| `unlabeled` `move-only` (open PR) | **runs** | shared | The `unlabeled` payload no longer lists the label, and the third conjunct holds (`move-only`, `open`). The run starts fresh for the current head. The only thing it can cancel in the shared group is a run whose `mutants-pr` was skipped, because while the label was on, every shared-group run skipped it. |
| `unlabeled` other label (open PR) | skipped | **own** | Same as `labeled` other. |
| `labeled` / `unlabeled` `move-only` on a closed or merged PR | skipped | shared | `state != 'open'` makes the third conjunct false (and `labeled` also fails the labels clause). **(iter-1 finding 2)** |
| `labeled` / `unlabeled` other label on a closed or merged PR | skipped | own | Third conjunct is false. |
| `schedule` (nightly) | skipped (`mutants-full` runs) | `mutants-refs/heads/main`, unchanged | The `github.event_name == 'pull_request'` conjunct in the group is false, giving `''`. |
| `workflow_dispatch` | skipped (`mutants-full` runs) | `mutants-<dispatched ref>`, unchanged | As for `schedule`. |

Closed-PR `move-only` events stay in the shared group by design. The amended Scope lets the group
change only "so that a non-`move-only` label event gets a group of its own". The worst such an
event can do is the same as `labeled move-only` on an open PR: cancel a still-running relocation
run on that ref. A substantive run cannot be in flight when `unlabeled move-only` fires, because
the label was on.

## What I ruled out

- **Filtering label events at the trigger.** `on.pull_request` has no filter on label name.
  `types` is the only knob, so every label event necessarily creates a workflow run, and the
  skip has to live in `if:` + `concurrency`. That is why the group expression is needed at all.
- **A per-job `concurrency` on `mutants-pr` instead of changing the workflow-level group.** That
  is outside the amended Scope (which names the workflow-level group). On its own it is also not
  enough: the workflow-level group with `cancel-in-progress` would still cancel the whole run,
  including the job, before any job-level setting applies.
- **Giving every label event, including `move-only`, its own group.** Labelling `move-only` would
  then not cancel the in-flight relocation run, which would run to the 30-minute cancel and fail.
  That is the exact defect this issue exists to remove. It would also contradict the Scope
  wording.
- **Also isolating closed-PR label events.** The Scope only permits the non-`move-only` carve-out.
  See the paragraph under the truth table for why the shared group is harmless there.
- **`contains(fromJSON('["labeled","unlabeled"]'), github.event.action)`** instead of two `==`
  comparisons. It behaves the same, but the explicit comparisons read more plainly at review.
- **Editing `AGENTS.md:72-74`.** It mentions `mutants-pr` only to say it is non-gating, which
  stays true. Scope is `mutants.yml` only. The rubric's docs-currency rule (port / API op / RPC /
  CLI flag / persisted field) does not apply to a CI label.

## Self-refutation (forced)

There is **no test file**, per the brief (`Test file: none`; Verification posture (b)). No local
harness runs GitHub Actions, and Wyrd has no workflow linter (`grep -rniE
'actionlint|zizmor|yamllint' .github xtask/src` is empty). Neither `act` nor `actionlint` is
installed, and neither is a declared dependency. I deliberately did **not** write a Python
re-implementation of GitHub's expression evaluator to "test" the truth table. It would drive a
copy, not the production evaluator, so it is a vacuous stand-in.

- **(a) Genuine red?** It cannot be produced at Check. It is observable only on GitHub, on the
  fix's own PR, because a `pull_request` run uses the PR's own workflow file. Static evidence of
  red on base: base `:45` has no `labeled`/`unlabeled` type, so adding the label never
  re-evaluates anything. Base `:62` is `github.event_name == 'pull_request'` with no label clause,
  so every `synchronize` on a `move-only` PR runs `mutants-pr`. This matches #1144 (612 mutants,
  cancelled) and #1145.
- **(b) Production path?** Yes, in the only sense available. The change *is* the production
  workflow, and the human's check below runs it on GitHub's real evaluator. Nothing here is a
  stand-in.
- **(c) Fixture includes the fault?** The real fault is a `move-only`-labelled PR. The fix's own PR
  is a real PR carrying the real label, which exists in getwyrd/wyrd per the brief. It also covers
  the two iteration-1 faults (another label while `mutants-pr` runs; a label event on a closed PR),
  provided the human runs steps 4–6 below.

What I *did* check locally:
- `python3 -c "import yaml,sys; yaml.safe_load(open(sys.argv[1]))" .github/workflows/mutants.yml`
  passes.
- The folded scalars resolve to the single-line expressions quoted above.
- The structural-equality checks listed above pass.
- `git diff --check` is clean.
- `typos --config typos.toml .github/workflows/mutants.yml` is clean (CI's spell-check config).
- `gitleaks stdin --redact --ignore-gitleaks-allow` reports no leaks. That is the target's
  pre-commit secret guard (`.pre-commit-config.yaml`). The target has no YAML formatter hook.

## Manual validation on GitHub (for the human at sign-off; on the fix's own PR)

1. Open the PR unlabelled. `mutants / mutants-pr` **runs** exactly as today: same steps, same
   `cargo mutants --in-diff …` command, 30-min timeout.
2. While it is still running, add an **unrelated** label (e.g. `documentation`). A new `mutants`
   run appears with both jobs skipped. The step-1 run is **not cancelled** (iter-1 finding 1). In
   the Actions run page, the label run's concurrency group is `mutants-refs/pull/<N>/merge-<run_id>`.
3. Add `move-only`. A new run appears with `mutants-pr` **skipped**. A `mutants-pr` still in flight
   on that PR is cancelled. That is intended: it is a relocation run.
4. Push a commit while labelled. `mutants-pr` is **skipped**.
5. Remove `move-only`. `mutants-pr` **runs** for the current head.
6. (Optional, iter-1 finding 2.) On any closed or merged PR, remove and re-add `move-only` (or
   remove it from a closed PR that carries it). The `mutants` run shows `mutants-pr` **skipped**.
7. The next nightly (`schedule`) run is still in group `mutants-refs/heads/main`, and
   `mutants-full` runs its 8 shards.

## Residuals worth knowing (not defects in scope)

- Every label event, including an unrelated label, now creates a short `mutants` run in which both
  jobs are skipped. That is unavoidable given the trigger (see "Ruled out"). The PR checks list
  may then show `mutants-pr` as "skipped" from that newest run for the same head SHA, next to or
  in place of the still-running or finished result of the real run. It is cosmetic: the job is
  non-gating, skipped is not failure, and the real run's result and `mutants-pr` artifact remain
  on its Actions page. I could not confirm GitHub's exact dedup rule for the checks list offline.
  Watch it in step 2.
- `==` and `contains()` in GitHub expressions are case-insensitive, so `Move-Only` would also
  match. That is harmless, and consistent between `if:` and `group`.
- One scratch file was written at
  `$PDCA_SCRATCH/pdca-builder-1147-base-mutants.yml`: a copy of base `mutants.yml` used for the
  structural compare. It is left for the harness to reclaim, per the filesystem rules (no `rm`).
