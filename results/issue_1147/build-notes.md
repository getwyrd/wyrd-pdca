# Build notes: issue 1147 / mutants-pr-skip-move-only (Do, iteration 3)

Target: getwyrd/wyrd @ main, base **c4644a2** (`git rev-parse HEAD` in the worktree =
`c4644a2d92a3a4058684ecf9b65172e86ca5b54b`). Diff: `.github/workflows/mutants.yml` only,
+34/−3. Built to the brief's Event table and to the decided Open decision (option A).

## What changed (base line → patched line)

| Brief item | Base (c4644a2) | Patched | Change |
|---|---|---|---|
| (5) header paragraph | after `mutants.yml:33-34` | `mutants.yml:35-41` | New paragraph covering what `move-only` means (relocation only, checked with `git diff --color-moved`), why skipping is safe (the nightly sweep still covers the moved code), and that the label is the author's unverified claim, to be removed if a later push changes behaviour. |
| (1) trigger types | `mutants.yml:45` | `mutants.yml:52-54` | `[opened, reopened, synchronize]` → `[opened, reopened, synchronize, labeled, unlabeled]`, plus a 2-line comment. |
| (3) concurrency group | `mutants.yml:53-55` | `mutants.yml:62-77` | `group: mutants-${{ github.ref }}` → a folded expression: `<exempt> && format('mutants-label-{0}', github.run_id) \|\| format('mutants-{0}', github.ref)`, where `<exempt>` = event is `pull_request` AND action is `labeled`/`unlabeled` AND NOT (`label.name == 'move-only'` AND `pull_request.state == 'open'`). `cancel-in-progress: true` is unchanged (`:77`). An 8-line comment explains the exception: the group cancels on entry, before any job `if:` is evaluated, and a merged PR's events carry the base branch as `github.ref`. It also says why U cannot collide. |
| (2) `mutants-pr` `if:` | `mutants.yml:62` | `mutants.yml:84-93` | `github.event_name == 'pull_request'` → `pull_request` AND `!contains(labels.*.name, 'move-only')` AND (not a label event OR (`unlabeled` AND `label.name == 'move-only'` AND `state == 'open'`)). |
| (4) unchanged | `mutants.yml:63-187` | `mutants.yml:94-217` | Byte-identical. Checked with `diff <(git show c4644a2:.github/workflows/mutants.yml \| tail -n +63) <(tail -n +94 .github/workflows/mutants.yml)`, which gives no output. Lines 1-34 are also identical. |

The concurrency expression follows the brief's peer pattern (round 2's
`format(…)`/`&&`/`||` mechanics, `iteration-v2/patch.diff:38-43`) but uses the separate
namespace U = `mutants-label-<run_id>`, as the brief requires. `||` falls through only on a
falsy left operand. `format('mutants-label-{0}', …)` always returns at least
`mutants-label-`, never `''`, so an exempt run always gets U. For a non-exempt run the left
side is `false`, and the result is `format('mutants-{0}', github.ref)`. That is the same
string as the old `mutants-${{ github.ref }}`, so criterion (3) "stays
`mutants-${{ github.ref }}`" holds as a value.

## Row-by-row evaluation (the brief's required Check evidence)

Method: `eval_table.py` (Appendix A). It loads the **patched workflow file itself** with
PyYAML, so the folded `>-` scalars are evaluated exactly as YAML delivers them, and
evaluates the real `on.pull_request.types`, `concurrency.group`, `mutants-pr.if` and
`mutants-full.if` strings. It uses GitHub's expression rules:

- `&&`/`||` return an operand.
- `==`/`!=` compare strings case-insensitively; mismatched types are coerced to number.
- A missing property is null.
- `.*` is the object filter.
- `contains` checks for an array element, case-insensitively.
- `format` substitutes `{N}`.
- Precedence: `!` > `==` > `&&` > `||`.

I sanity-checked the evaluator itself against known semantics: `false || 'x'`→`'x'`,
`'' || 'y'`→`'y'`, `'a' && 'b'`→`'b'`, `null == 0`→true, `'ABC' == 'abc'`→true, a missing
deep property→null, `contains(labels.*.name,'move-only')` with `Move-Only`→true, and
substring `'move'` on an array→false. All 12 passed.

Fixture: PR #1150, run_id 555 unless stated. G_pr = `mutants-refs/pull/1150/merge`. A merged
PR's ref is `refs/heads/main`.

| Row | Variant | Triggered | `mutants-pr` if | `mutants-full` if | Group string | Table says | Result |
|---|---|---|---|---|---|---|---|
| 1 | opened, PR carries `move-only` | yes | **false** (skip) | false | `mutants-refs/pull/1150/merge` | skip, G_pr | PASS |
| 1 | opened, PR carries `Move-Only` (case) | yes | false | false | `mutants-refs/pull/1150/merge` | skip, G_pr | PASS |
| 2 | opened, no labels | yes | **true** (run) | false | `mutants-refs/pull/1150/merge` | run, G_pr | PASS |
| 2 | opened, other label | yes | true | false | `mutants-refs/pull/1150/merge` | run, G_pr | PASS |
| 3 | opened, closed/merged | n/a: GitHub never sends it | | | | n/a | — |
| 4 | synchronize, PR carries `move-only` | yes | false | false | `mutants-refs/pull/1150/merge` | skip, G_pr | PASS |
| 5 | synchronize, no labels / other label | yes | true | false | `mutants-refs/pull/1150/merge` | run, G_pr | PASS (both) |
| 6 | synchronize, closed/merged | n/a | | | | n/a | — |
| 7 | reopened, PR carries `move-only` | yes | false | false | `mutants-refs/pull/1150/merge` | skip, G_pr | PASS |
| 8 | reopened, no labels | yes | true | false | `mutants-refs/pull/1150/merge` | run, G_pr | PASS |
| 9 | reopened, closed/merged | n/a | | | | n/a | — |
| 10 | labeled `move-only`, open (payload labels include it) | yes | false | false | `mutants-refs/pull/1150/merge` | skip, G_pr (cancels in-progress, intended) | PASS |
| 10 | labeled `move-only`, open, *if* the payload's labels were pre-event (robustness variant) | yes | false | false | `mutants-refs/pull/1150/merge` | skip, G_pr | PASS |
| 10 | labeled `MOVE-ONLY` (case) | yes | false | false | `mutants-refs/pull/1150/merge` | skip, G_pr | PASS |
| 11 | labeled `move-only`, closed unmerged (ref = merge ref) | yes | false | false | `mutants-label-555` | skip, U | PASS |
| 11 | same, ref = base branch | yes | false | false | `mutants-label-555` | skip, U | PASS |
| 12 | labeled `move-only`, merged (ref `refs/heads/main`) | yes | false | false | `mutants-label-555` | skip, U (hole 1) | PASS |
| 12 | same, run_id 123 | yes | false | false | `mutants-label-123` | skip, U | PASS |
| 13 | labeled other, PR carries `move-only`, open | yes | false | false | `mutants-label-555` | skip, U | PASS |
| 14 | labeled other, PR lacks `move-only`, open | yes | false | false | `mutants-label-555` | skip, U | PASS |
| 15 | labeled other, closed unmerged / merged | yes | false | false | `mutants-label-555` | skip, U | PASS (both) |
| 16 | unlabeled `move-only`, open, no labels left | yes | **true** (run) | false | `mutants-refs/pull/1150/merge` | run, G_pr | PASS |
| 16 | same, another label left | yes | true | false | `mutants-refs/pull/1150/merge` | run, G_pr | PASS |
| 17 | unlabeled `move-only`, closed unmerged / merged | yes | false | false | `mutants-label-555` | skip, U | PASS (both) |
| 18 | unlabeled other, open, PR with / without `move-only` | yes | false | false | `mutants-label-555` | skip, U | PASS (both) |
| 19 | unlabeled other, closed unmerged / merged | yes | false | false | `mutants-label-555` | skip, U | PASS (both) |
| 20 | schedule on main | yes | false | **true** | `mutants-refs/heads/main` | `mutants-full` runs, G_ref | PASS |
| 21 | workflow_dispatch on main | yes | false | true | `mutants-refs/heads/main` | `mutants-full` runs, G_ref | PASS |
| 21 | workflow_dispatch on branch `main-123` | yes | false | true | `mutants-refs/heads/main-123` | `mutants-full` runs, G_ref | PASS |

Collision check (in the script): the set of U groups {`mutants-label-123`,
`mutants-label-555`} and the set of G_pr/G_ref groups do not intersect, even
case-insensitively. In particular, the brief's named case, row 12 with run_id 123 against
row 21 on branch `main-123`, gives `mutants-label-123` vs `mutants-refs/heads/main-123`.
These are distinct, while round 2 gave the colliding `mutants-refs/heads/main-123`. Result:
**31/31 row variants PASS**, exit 0.

Why U is globally safe and not just in this fixture: `github.ref` is always a fully-formed
`refs/…` ref, so every non-U group from this file starts `mutants-refs/`. U starts
`mutants-label-`. Two U groups differ by `run_id`. No other workflow's group begins
`mutants-`. I checked this with a grep of `group:` in `.github/workflows/*.yml` at c4644a2.
The groups found are `ci-`, `elle-register-verdict-`, `fdb-conformance-`, `fdb-image-`,
`integration-nightly-`, `report-nightly-failure-`, `tier1-disk-faults-`, `tier1-jepsen-`,
`tier2-kill-reconstruct-`, `issue-triage-` and `issue-priority-`, plus `mutants.yml:54`
itself.

## Red evidence (the same evaluator, unpatched and round-2 files)

- **origin/main c4644a2** (`git show c4644a2:.github/workflows/mutants.yml`): **FAIL, 23 of
  31 variants.**
  - Rows 1, 4 and 7 run `mutants-pr` when they should skip, because `move-only` is ignored.
  - Rows 10–19 are not triggered at all, because `types` lacks `labeled`/`unlabeled`.
  - So `move-only` can skip nothing, and removing it cannot re-run anything.
- **Round 2** (`iteration-v2/patch.diff` applied to c4644a2): **FAIL, 15 variants.**
  - Rows 12 and 17 put a merged PR's `move-only` event into `mutants-refs/heads/main`. That
    is the sweep's group, so the event cancels the sweep (hole 1). These are the rows the
    brief names.
  - Under the brief's stricter U definition it also fails rows 11 and 13–15/17–19. Those
    exempt runs got `mutants-refs/pull/1150/merge-555` or `mutants-refs/heads/main-555`, the
    forbidden suffix shape (the `main-123` collision class), and a closed-unmerged
    `move-only` event stayed in G_pr.
  - It also fails the row-10 pre-state robustness variant: its label branch would *run*
    `mutants-pr` on a `labeled move-only` event if the payload's labels lacked it.
- **This patch**: PASS, 31/31.

## Design choices and what I ruled out

- **Label branch of `if:` requires `action == 'unlabeled'`** (`mutants.yml:91`). Round 2 had
  `label.name == 'move-only' && state == 'open'` for both label actions. Its row 10 relied
  only on `pull_request.labels` already containing the new label. Requiring `unlabeled`
  matches criterion (2) literally ("on a label event only when … an `unlabeled move-only`
  on an open PR"). It makes row 10 skip whether the payload is pre- or post-event. Cost: one
  extra line.
- **The global `!contains(…, 'move-only')` conjunct is kept** (`mutants.yml:89`). It reads as
  criterion (2)'s first clause ("runs only on a `pull_request` event whose PR does not carry
  `move-only`"). Row 16 depends on the `unlabeled` payload's `pull_request.labels` no longer
  listing the removed label. That is GitHub's post-event snapshot, the same property the
  common `types: [labeled]` + `contains(labels.*.name, …)` pattern relies on. It is assumed
  here, and V3 tests it live.
  - Rejected alternative: drop `!contains` from the label branch to make row 16 independent
    of the payload. Sketch: move `!contains` inside the first alternative,
    `((not-label-event && !contains(…)) || (unlabeled && move-only && open))`. That is the
    same line count. I rejected it because it makes the `if:` read less directly as
    criterion (2), and it relies on "label names are unique case-insensitively" to argue the
    PR cannot still carry `move-only`. If V3 shows row 16 skipping, this is the one-line
    follow-up.
- **`!(A && B)` rather than De Morgan `(A' || B')`** (`mutants.yml:74`). The brief states the
  exemption as NOT(`move-only` AND `open`), so the reviewer can match it token for token.
  Both forms give the same result, including on null.
- **Group shape `cond && format('mutants-label-{0}', run_id) || format('mutants-{0}', ref)`.**
  This is the brief's own example. An equivalent alternative,
  `mutants-${{ cond && format('label-{0}', run_id) || github.ref }}`, keeps the old literal
  prefix and yields identical strings. I rejected it because splitting the namespace across
  a literal and an expression makes the "never begins `mutants-refs/`" argument harder to
  read.
- **The concurrency group's condition does not check `merged`.** "Not open" already covers
  closed and merged alike. A merged PR has `state == 'closed'`.

## Interactions checked (not edited)

- `report-nightly-failure.yml:26-35,52-54` listens to `mutants` `workflow_run: completed`
  but only acts on `event == 'schedule'` with conclusion `failure`. The new label-event runs
  are `pull_request` events, so its job skips. This adds one skipped
  `report-nightly-failure` run per new `mutants` label-event run. That is the same
  accepted-consequence class as the brief's rows 13–19 note.
- `.github/required-checks.txt` lists `docs-check`, `require-issue`, `docs-immutability`,
  `gate` and `dco`, not `mutants-pr`. So a skipped or cancelled `mutants-pr` cannot block a
  merge (the brief's accepted consequence).
- Labels applied with the workflow `GITHUB_TOKEN` (e.g. by triage workflows) do not create
  workflow runs, by GitHub's rule. Labels added by a human or a PAT produce row 13/14/18 runs
  in U, which do not cancel a running `mutants-pr`. That is the point of U.
- `AGENTS.md:72` mentions `mutants-pr`/`mutants-full`. I did not read that file beyond
  the grep hit and its Review rubric section (builder scope), and the brief's scope is
  `mutants.yml` only. Rubric "Docs currency" covers ports, API operations, RPCs, CLI flags
  and persisted fields, not workflow triggers, so I made no doc edit. The human may want a
  one-line mention of the `move-only` label there as a follow-up.
- Rubric "Workflow edits" check: `on.pull_request` has no `paths` filter, so there is
  nothing to re-check there. The `mutants-full` matrix is byte-unchanged, and there are no
  diff-filter letters.

## Forced refutation (no test file, per brief: "Test file: none")

- **(a) Genuine red? Yes.** With the fix reverted (the c4644a2 file), the Event-table
  evaluation fails 23/31. With round 2's patch it fails 15/31, including the brief's rows 12
  and 17. With this patch it passes 31/31. The exact runs are under *Red evidence* above.
- **(b) Production path? Partly, and stated honestly.** The evaluation reads the patched
  production file and evaluates its real expression strings, not copies. But the expression
  engine is my re-implementation of GitHub's documented rules, not GitHub's runner. That is
  exactly why the brief's Verification posture is (b), live green observable only on
  GitHub. Live confirmation is V1–V5 below, deferred to the human on the fix's own PR per
  the brief. No shipped test pretends otherwise, and I shipped none.
- **(c) Fixture includes the fault? Yes.** The fixture includes:
  - the merged PR whose `github.ref` is `refs/heads/main` (hole 1, rows 12/17), with both
    ref shapes for a closed-unmerged PR;
  - the brief's `main-123` collision pairing (row 12 run_id 123 vs row 21 on branch
    `main-123`);
  - case variants (`Move-Only`, `MOVE-ONLY`);
  - a PR carrying `move-only` alongside an unrelated label event (row 13);
  - a pre-event payload variant for row 10.

## Commit-readiness (the target's own hooks)

The target's `.pre-commit-config.yaml` runs `forbid-machine-local-files`, which matches on
filename only and does not match this path, and gitleaks (twice). There is no formatter for
YAML, and CI's prose gate is `typos`. Results on the patched file:

- `gitleaks stdin --no-banner --redact --ignore-gitleaks-allow < .github/workflows/mutants.yml`: "no leaks found", exit 0.
- `typos .github/workflows/mutants.yml`: exit 0.
- `git diff --check`: clean.
- YAML parse: `python3 -c "import yaml,sys; yaml.safe_load(open(sys.argv[1]))" .github/workflows/mutants.yml`: ok. The two `>-` scalars fold to single-line expressions, because all continuation lines share one indent. The `if:` does not start with `!`, so omitting `${{ }}` is valid.
- `git apply --check -R patch.diff` in the worktree: applies.

## Deferred live verification (human, on the fix's own PR, per brief Verification posture)

These are the brief's V1–V5, unchanged:

- **V1.** `gh pr create --draft --label move-only`. Confirm the rollup shows `mutants-pr`
  *skipped*, and that the row-2 `opened` run was cancelled by the row-10 `labeled` run (hole
  2, option A). If the rollup shows red or cancelled instead, the fallback is the brief's
  option A fallback or E, not widening this bundle.
- **V2.** With the label on, push a commit. `mutants-pr` should be skipped (row 4).
- **V3.** Remove the label. `mutants-pr` should run (row 16; no `.rs` diff, so no mutants).
  This also confirms the post-event `labels` payload assumption above.
- **V4.** While V3's `mutants-pr` is `in_progress`, add an unrelated label. The new run
  should have every job skipped, and V3's run should end `success`/`failure`, not
  `cancelled`. Check the timestamp bracketing as the brief describes (row 14).
- **V5.** After merge, dispatch a sweep on main, then label the merged PR `move-only`. The
  sweep should not be cancelled (row 12).

## Scratch

The evaluator and the c4644a2/round-2 copies were written under
`$PDCA_SCRATCH/pdca-builder-1147-eval/` (harness-owned scratch) and removed at the end; the
evaluator is preserved verbatim in Appendix A. Nothing was written to `/tmp` or the host
checkout. The worktree change is left uncommitted. I pushed nothing and
opened no PR.

## Appendix A: `eval_table.py` (re-run: `python3 -I eval_table.py <workflow.yml>`; exit 0 = every row matches)

```python
"""Evaluate mutants.yml's trigger, concurrency.group and job `if:`s for every Event-table row.

Usage: python3 -I eval_table.py <workflow.yml> [--quiet]

Implements GitHub Actions expression semantics (docs: "Evaluate expressions in workflows
and actions"): `&&`/`||` return an operand; `==`/`!=` loosely equal, strings compared
case-insensitively, mismatched types coerced to number; falsy = null/false/0/''/NaN; a
missing property is null; `.*` object filter; `contains` (array element or substring,
case-insensitive); `format` with `{N}` and `{{`/`}}` escapes. Precedence: `!` > relational
> equality > `&&` > `||`.
"""
import math
import re
import sys

import yaml


# ----------------------------------------------------------------- tokenizer
TOK = re.compile(
    r"\s*(?:(?P<str>'(?:[^']|'')*')|(?P<num>-?\d+(?:\.\d+)?)|(?P<op>==|!=|<=|>=|&&|\|\||[!<>()\[\].,*])"
    r"|(?P<id>[A-Za-z_][A-Za-z0-9_-]*))"
)


def tokenize(s):
    pos, out = 0, []
    s = s.rstrip()
    while pos < len(s):
        m = TOK.match(s, pos)
        if not m or m.end() == pos:
            raise SyntaxError(f"bad token at {pos}: {s[pos:pos+20]!r}")
        pos = m.end()
        if m.group("str") is not None:
            out.append(("str", m.group("str")[1:-1].replace("''", "'")))
        elif m.group("num") is not None:
            out.append(("num", float(m.group("num"))))
        elif m.group("op") is not None:
            out.append(("op", m.group("op")))
        else:
            out.append(("id", m.group("id")))
    out.append(("eof", None))
    return out


class Filtered(list):
    """Result of a `.*` filter: property access maps over the elements."""


# -------------------------------------------------------------- value helpers
def to_num(v):
    if v is None:
        return 0.0
    if isinstance(v, bool):
        return 1.0 if v else 0.0
    if isinstance(v, (int, float)):
        return float(v)
    if isinstance(v, str):
        t = v.strip()
        if t == "":
            return 0.0
        try:
            return float(t)
        except ValueError:
            return math.nan
    return math.nan


def truthy(v):
    if v is None or v is False:
        return False
    if isinstance(v, bool):
        return True
    if isinstance(v, (int, float)):
        return not (v == 0 or math.isnan(v))
    if isinstance(v, str):
        return v != ""
    return True


def loose_eq(a, b):
    if isinstance(a, str) and isinstance(b, str):
        return a.lower() == b.lower()
    if type(a) is type(b) and isinstance(a, (list, dict)):
        return a is b
    if a is None and b is None:
        return True
    if isinstance(a, bool) and isinstance(b, bool):
        return a == b
    if isinstance(a, (list, dict)) or isinstance(b, (list, dict)):
        return False
    x, y = to_num(a), to_num(b)
    return (not math.isnan(x)) and x == y


def to_str(v):
    if v is None:
        return ""
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, float):
        return str(int(v)) if v.is_integer() else repr(v)
    if isinstance(v, (list, dict)):
        return "Array" if isinstance(v, list) else "Object"
    return str(v)


def fn_contains(search, item):
    if isinstance(search, list):
        return any(loose_eq(e, item) for e in search)
    return to_str(item).lower() in to_str(search).lower()


def fn_format(fmt, *args):
    out, i, fmt = [], 0, to_str(fmt)
    while i < len(fmt):
        c = fmt[i]
        if c == "{" and fmt[i : i + 2] == "{{":
            out.append("{"); i += 2; continue
        if c == "}" and fmt[i : i + 2] == "}}":
            out.append("}"); i += 2; continue
        if c == "{":
            j = fmt.index("}", i)
            out.append(to_str(args[int(fmt[i + 1 : j])])); i = j + 1; continue
        out.append(c); i += 1
    return "".join(out)


FUNCS = {"contains": fn_contains, "format": fn_format,
         "success": lambda: True, "always": lambda: True}


# -------------------------------------------------------------------- parser
class Parser:
    def __init__(self, src, ctx):
        self.t, self.i, self.ctx = tokenize(src), 0, ctx

    def peek(self):
        return self.t[self.i]

    def eat(self, kind=None, val=None):
        k, v = self.t[self.i]
        if (kind and k != kind) or (val is not None and v != val):
            raise SyntaxError(f"expected {kind} {val!r}, got {k} {v!r}")
        self.i += 1
        return v

    def parse(self):
        v = self.or_()
        self.eat("eof")
        return v

    def or_(self):
        v = self.and_()
        while self.peek() == ("op", "||"):
            self.eat()
            r = self.and_()
            v = v if truthy(v) else r
        return v

    def and_(self):
        v = self.eq()
        while self.peek() == ("op", "&&"):
            self.eat()
            r = self.eq()
            v = r if truthy(v) else v
        return v

    def eq(self):
        v = self.rel()
        while self.peek() in (("op", "=="), ("op", "!=")):
            op = self.eat()
            r = self.rel()
            v = loose_eq(v, r) if op == "==" else not loose_eq(v, r)
        return v

    def rel(self):
        v = self.unary()
        while self.peek() in (("op", "<"), ("op", ">"), ("op", "<="), ("op", ">=")):
            raise NotImplementedError("relational ops not used by mutants.yml")
        return v

    def unary(self):
        if self.peek() == ("op", "!"):
            self.eat()
            return not truthy(self.unary())
        return self.postfix()

    def postfix(self):
        v = self.primary()
        while True:
            if self.peek() == ("op", "."):
                self.eat()
                if self.peek() == ("op", "*"):
                    self.eat()
                    if isinstance(v, dict):
                        v = Filtered(v.values())
                    elif isinstance(v, list):
                        v = Filtered(v)
                    else:
                        v = Filtered()
                else:
                    name = self.eat("id")
                    v = deref(v, name)
            elif self.peek() == ("op", "["):
                self.eat()
                idx = self.or_()
                self.eat("op", "]")
                v = deref(v, idx)
            else:
                return v

    def primary(self):
        k, v = self.peek()
        if k == "str" or k == "num":
            self.eat()
            return v
        if k == "op" and v == "(":
            self.eat()
            r = self.or_()
            self.eat("op", ")")
            return r
        if k == "id":
            self.eat()
            if v in ("true", "false"):
                return v == "true"
            if v == "null":
                return None
            if self.peek() == ("op", "("):
                self.eat()
                args = []
                if self.peek() != ("op", ")"):
                    args.append(self.or_())
                    while self.peek() == ("op", ","):
                        self.eat()
                        args.append(self.or_())
                self.eat("op", ")")
                return FUNCS[v.lower()](*args)
            return self.ctx.get(v)
        raise SyntaxError(f"unexpected {k} {v!r}")


def deref(v, key):
    if isinstance(v, Filtered):
        out = Filtered()
        for e in v:
            if isinstance(e, dict) and str(key) in e:
                out.append(e[str(key)])
        return out
    if isinstance(v, dict):
        for k in v:
            if k.lower() == str(key).lower():
                return v[k]
        return None
    if isinstance(v, list) and isinstance(key, float):
        i = int(key)
        return v[i] if 0 <= i < len(v) else None
    return None


def evaluate(expr, ctx):
    return Parser(expr, ctx).parse()


def template(s, ctx):
    """A YAML value with ${{ }} interpolation -> string (the group key)."""
    def sub(m):
        return to_str(evaluate(m.group(1), ctx))
    return re.sub(r"\$\{\{(.*?)\}\}", sub, s, flags=re.S)


def job_if(cond, ctx):
    cond = cond.strip()
    if cond.startswith("${{") and cond.endswith("}}"):
        cond = cond[3:-2]
    return truthy(evaluate(cond, ctx))


# -------------------------------------------------------------------- rows
N = 1150
G_PR = f"mutants-refs/pull/{N}/merge"


def pr_ctx(action, labels, state, merged=False, label=None, ref=None, run_id="555"):
    if ref is None:
        ref = f"refs/heads/main" if merged else f"refs/pull/{N}/merge"
    event = {
        "action": action,
        "number": N,
        "pull_request": {"number": N, "state": state, "merged": merged,
                         "draft": False, "labels": [{"name": n} for n in labels]},
    }
    if label is not None:
        event["label"] = {"name": label}
    return {"github": {"event_name": "pull_request", "event": event, "ref": ref,
                       "run_id": run_id}}


def plain_ctx(event_name, ref, run_id="555"):
    return {"github": {"event_name": event_name, "event": {}, "ref": ref, "run_id": run_id}}


def U(run_id="555"):
    return f"mutants-label-{run_id}"


# (row, variant description, ctx, expected mutants-pr run?, expected group, expected mutants-full run?)
ROWS = [
    ("1", "opened, PR carries move-only", pr_ctx("opened", ["move-only"], "open"), False, G_PR, False),
    ("1", "opened, PR carries Move-Only (case)", pr_ctx("opened", ["Move-Only"], "open"), False, G_PR, False),
    ("2", "opened, no labels", pr_ctx("opened", [], "open"), True, G_PR, False),
    ("2", "opened, other label", pr_ctx("opened", ["bug"], "open"), True, G_PR, False),
    ("4", "synchronize, PR carries move-only", pr_ctx("synchronize", ["bug", "move-only"], "open"), False, G_PR, False),
    ("5", "synchronize, no labels", pr_ctx("synchronize", [], "open"), True, G_PR, False),
    ("5", "synchronize, other label", pr_ctx("synchronize", ["bug"], "open"), True, G_PR, False),
    ("7", "reopened, PR carries move-only", pr_ctx("reopened", ["move-only"], "open"), False, G_PR, False),
    ("8", "reopened, no labels", pr_ctx("reopened", [], "open"), True, G_PR, False),
    ("10", "labeled move-only, open (payload post-state)", pr_ctx("labeled", ["move-only"], "open", label="move-only"), False, G_PR, False),
    ("10", "labeled move-only, open (if payload were pre-state)", pr_ctx("labeled", [], "open", label="move-only"), False, G_PR, False),
    ("10", "labeled MOVE-ONLY, open (case)", pr_ctx("labeled", ["MOVE-ONLY"], "open", label="MOVE-ONLY"), False, G_PR, False),
    ("11", "labeled move-only, closed unmerged (ref=merge ref)", pr_ctx("labeled", ["move-only"], "closed", label="move-only"), False, U(), False),
    ("11", "labeled move-only, closed unmerged (ref=base)", pr_ctx("labeled", ["move-only"], "closed", label="move-only", ref="refs/heads/main"), False, U(), False),
    ("12", "labeled move-only, merged (ref=refs/heads/main)", pr_ctx("labeled", ["move-only"], "closed", merged=True, label="move-only"), False, U(), False),
    ("12", "labeled move-only, merged, run_id 123", pr_ctx("labeled", ["move-only"], "closed", merged=True, label="move-only", run_id="123"), False, U("123"), False),
    ("13", "labeled other, PR carries move-only, open", pr_ctx("labeled", ["move-only", "bug"], "open", label="bug"), False, U(), False),
    ("14", "labeled other, PR lacks move-only, open", pr_ctx("labeled", ["bug"], "open", label="bug"), False, U(), False),
    ("15", "labeled other, closed unmerged", pr_ctx("labeled", ["bug"], "closed", label="bug"), False, U(), False),
    ("15", "labeled other, merged", pr_ctx("labeled", ["bug"], "closed", merged=True, label="bug"), False, U(), False),
    ("16", "unlabeled move-only, open, no labels left", pr_ctx("unlabeled", [], "open", label="move-only"), True, G_PR, False),
    ("16", "unlabeled move-only, open, other label left", pr_ctx("unlabeled", ["bug"], "open", label="move-only"), True, G_PR, False),
    ("17", "unlabeled move-only, closed unmerged", pr_ctx("unlabeled", [], "closed", label="move-only"), False, U(), False),
    ("17", "unlabeled move-only, merged", pr_ctx("unlabeled", [], "closed", merged=True, label="move-only"), False, U(), False),
    ("18", "unlabeled other, open, PR carries move-only", pr_ctx("unlabeled", ["move-only"], "open", label="bug"), False, U(), False),
    ("18", "unlabeled other, open, PR lacks move-only", pr_ctx("unlabeled", [], "open", label="bug"), False, U(), False),
    ("19", "unlabeled other, closed unmerged", pr_ctx("unlabeled", [], "closed", label="bug"), False, U(), False),
    ("19", "unlabeled other, merged", pr_ctx("unlabeled", [], "closed", merged=True, label="bug"), False, U(), False),
    ("20", "schedule on main", plain_ctx("schedule", "refs/heads/main"), False, "mutants-refs/heads/main", True),
    ("21", "workflow_dispatch on main", plain_ctx("workflow_dispatch", "refs/heads/main"), False, "mutants-refs/heads/main", True),
    ("21", "workflow_dispatch on branch main-123", plain_ctx("workflow_dispatch", "refs/heads/main-123", run_id="900"), False, "mutants-refs/heads/main-123", True),
]


def main():
    path = sys.argv[1]
    quiet = "--quiet" in sys.argv
    wf = yaml.safe_load(open(path))
    on = wf.get("on", wf.get(True))
    types = on["pull_request"].get("types", ["opened", "reopened", "synchronize"])
    group_src = wf["concurrency"]["group"]
    cip = wf["concurrency"]["cancel-in-progress"]
    pr_if = wf["jobs"]["mutants-pr"]["if"]
    full_if = wf["jobs"]["mutants-full"]["if"]
    print(f"# {path}\n# types={types} cancel-in-progress={cip}")
    fails, groups = 0, {}
    for row, desc, ctx, want_pr, want_group, want_full in ROWS:
        g = ctx["github"]
        triggered = g["event_name"] in on and (
            g["event_name"] != "pull_request" or g["event"]["action"] in types)
        if not triggered:
            got_pr, got_group, got_full = None, None, None
        else:
            got_pr = job_if(pr_if, ctx)
            got_group = template(group_src, ctx)
            got_full = job_if(full_if, ctx)
            groups[(row, desc)] = got_group
        ok = triggered and got_pr == want_pr and got_group == want_group and got_full == want_full
        fails += not ok
        if not quiet or not ok:
            trig = "triggered" if triggered else "NOT TRIGGERED"
            print(f"row {row:>2} | {desc:<52} | {trig:<13} | mutants-pr if={got_pr!s:<5} "
                  f"| mutants-full if={got_full!s:<5} | group={got_group!s:<32} "
                  f"| want pr={want_pr!s:<5} group={want_group:<32} | {'PASS' if ok else 'FAIL'}")
    # Collision check: no U group equals any G_pr/G_ref group (case-insensitive).
    u = {v.lower() for v in groups.values() if v.lower().startswith("mutants-label-")}
    other = {v.lower() for v in groups.values() if not v.lower().startswith("mutants-label-")}
    coll = u & other
    print(f"# U groups={sorted(u)}  collisions with G_pr/G_ref={sorted(coll)}")
    fails += bool(coll)
    print(f"# RESULT: {'PASS' if fails == 0 else f'FAIL ({fails} row variants)'}")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
```
