# Brief — issue <id> / <slug>

> The Plan artifact (docs 02 §PLAN). Human-authored. Do reads ONLY this file.
> The field labels below are parsed by the driver — keep the `- **Label:** value`
> shape. The success criterion is the load-bearing field: it is the sentence
> Check tests "did this work" against.

- **Slug:** <short-kebab-slug>
- **Track:** <required — one OPEN track from `[intake].tracks` in pdca.toml (today `alpha`,
  `blackbox`, `m5`, `m6`; opening another is an Act decision). `/handoff` refuses a missing
  or unopened one. The intake cap is per track: `scripts/plan-cap --track <this>`
  (wyrd-pdca-P1, INTEGRATION §11)>
- **Defect:** <what is wrong — the observable problem>
- **Success criterion:** <the observable condition that means it is fixed — must be
  demonstrable by C4-verify (the patch applied in isolation at Check). Do NOT scope this
  to a T3 whole-suite pass or a fork-CI green: those only clear after the fix is merged,
  not at Check. Use them as supplementary evidence only.>
- **Falsifiability:** <WHERE the binding success criterion can be made to go RED, and on
  WHICH harness/topology Do is pointed at. Name the environment that can actually exhibit
  the forbidden failure. This is orthogonal to `Verification posture` (green may be deferred
  off-Check) and to `Production reach` — here the question is whether RED is even *possible*
  on the environment Do gets. If no available environment can currently produce the red — a
  topology that cannot exhibit the forbidden failure (e.g. "exactly-one-winner under real
  partition" on a single-TiKV-replica stack, which can only go unavailable, never
  split-brain — the #257/#365 case), or code no gate compiles so RED is only ever asserted
  by code-reading — that is a **Plan-blocking gap**: provision the environment or narrow the
  criterion *before* Do runs; don't burn Do cycles on a criterion that cannot fail.>
- **Invariant to restore:** <the property the fix must make true, stated over the
  defect CATEGORY, not the repro file. NOT a mechanism. Cite its source (language spec /
  framework docs / internal rule) per `docs/principles.md` §3–§6. SELF-TEST: could Do
  satisfy this by guarding a single module? If yes, it's the narrow symptom-sentence —
  widen it. Omit only for non-structural behavioural bug fixes (principles.md §1.1).>
- **Protocol layer:** <only when the slice adds a rule, check, wire answer or term that exists for
  one wire protocol (wyrd-pdca#295): the adapter that owns it, with the citation. Core and the
  seam gain nothing protocol-specific without an explicit human decision, recorded here.
  Delete the line otherwise>
- **Repo + branch target:** <owner/repo> @ <branch>   (resolve here at Plan — do not leave to Do)
- **Onto branch:** <remote>/<existing-pr-branch>   (optional — stack the fix as a commit onto an existing open PR's branch instead of opening a new PR; the fix is tested, committed, and pushed against THIS branch; docs 03)
- **Depends on:** <id>[, <id>…]   (optional — ids only on the value line, any trailing note is ignored; the PRIMARY ordering field. A batch runs as dependency WAVES: this bundle lands in a later wave than its prereqs and builds on their accepted result — the wave driver folds each wave's accepted work onto the base the next builds on, so no human merge is needed between them; docs 09. Under `[driver] wave_mode = "none"` nothing is folded: this bundle is held until each prereq's PR has merged into this bundle's own target base — merge it, then re-run; docs 07)
- **Depends on (merged):** <id>[, <id>…]   (optional, DEPRECATED — in the wave model this is just `Depends on`: the wave fold already gives the dependent the prereq's accepted diff without waiting for a merge. Still parsed for back-compat; prefer `Depends on`; docs 09. Under `wave_mode = "none"` it means `Depends on` too: held until that PR has merged into this bundle's own target base, and refused when the prereq names no usable target)
- **Conflicts with:** <id>[, <id>…]   (optional — ids only on the value line, any trailing note is ignored; these edit a shared resource, so they are scheduled into DIFFERENT waves — never built blind on the same base; docs 09)
- **Merges with:** <id>[, <id>…]   (optional — ids only on the value line, any trailing note is ignored; an atomic merge group: these must not land on the base separately, so declare it on every member. No effect on wave order. Under `[driver] wave_mode = "merge"`, which merges each PR on its own, a member is not built: `flow <ids>` refuses the run and the `--from-csv` sweep holds the group)
- **Stacks on:** <id>[, <id>…]   (optional, DEPRECATED — in the wave model this is just `Depends on`: whole-wave stacking generalises the single-chain Stacks on (and fixes multi-parent). Still parsed for back-compat; prefer `Depends on`; docs 09. Under `wave_mode = "none"` it means `Depends on` too: no PR is chained onto the parent's branch, and this bundle is held until the parent's PR has merged into its own target base)
- **Ordering note:** <optional free text — WHY the scheduling fields above are set as they are (e.g. "depends-on-merged 12 because both edit cache.py"). Not machine-parsed; it documents the human's sequencing decision next to the bare-id fields.>
- **Surfaces:** <where the change is observable — `gui` (touches the frontend / an E2E
  through the app is needed), `data` (backend/logic only), or `both`. Drives which
  runtime gates apply (e.g. an E2E gate runs only when this is `gui`). Optional.>
- **Difficulty:** <`low` | `medium` | `high` — the fix's **blast-radius / cross-file
  reach**: how many files/call-sites it touches and how far its effects propagate (what a
  diff-reviewer must hold in view), NOT edge-case density (the deterministic gates own
  that). low = a localized one-site change; high = a wide, cross-cutting change. Feeds the
  size estimate only (since 2026-09-20): the builder tier is the attempt ladder and the
  adversary and code-review lenses run on every bundle, so a `high` rating buys no stronger
  first build by itself — pin `Do model:` below for that. Optional; absent skips nothing.>
- **Size budget:** <optional — only for a slice the sizer estimates OVER the per-item
  budget (`[driver.size_signal]` logic_kb / logic_files), which holds the bundle before Do
  under `size_budget_guard = "hold"`. Split it (`pdca split`), or keep it whole on purpose by
  writing `accepted — <why it must ship as one>` here; a bare `accepted` does not clear the
  hold. getwyrd/wyrd-pdca#310.>
- **Do model:** <optional — the builder for the FIRST attempt, by `[[leaves.builder_variant]]`
  `model` name: `opus` (opus/xhigh, tier 2 from the start — the pin for a brief rated `high`),
  `fable` (start on the other lineage), `opus-max` (max effort), `codex` (cross-vendor,
  best-effort), `sonnet` (the pre-2026-09-28 tier, sonnet/xhigh — only for a slice judged
  genuinely small). Absent ⇒ the default first tier, opus/medium (2026-09-28); do not write
  `sonnet` to mean the default. The escalation ladder overrides from attempt 2 regardless. A
  name matching no variant falls back to the default tier silently — spell it exactly;
  issue #167.>
- **Scope:** <the defect to remove — one logical fix. MUST NOT name a probe/guard/helper
  (a capability check, `hasattr`, `try/except import`): naming a mechanism seats the fix
  shape for Do. Leave mechanism to Do; Do prefers removing the cause over guarding it
  (principles.md §3.1, §3.3).> / out of scope: <what is explicitly excluded>
- **Repro instruction:** <fixture + exact steps on the target branch>
- **External dependencies:** <the build tools (e.g. `protoc`), runtime services (Docker, a
  live etcd/TiKV), and required topology/environment shape (a ≥3-replica cluster) the slice
  needs both to BUILD and to make the success criterion go red→green — enumerated at Plan so
  they preflight rather than surface mid-cycle. **Registration is mandatory, not
  best-effort:** every dependency a human must install or provide MUST have a matching
  `[[doctor.checks]]` row in the render (a `cmd` that detects it + an install `hint`) and be
  named here as a **backticked token equal to that row's `id`** (`protoc` ↔ `id = "protoc"`).
  A declared, human-installable dependency with no matching row is a Plan-exit gap: the
  driver reconciles this field against the registered rows at PLAN EXIT — before Do
  dispatches — and again at Check as a backstop, routing any
  unregistered token into SUMMARY §6, where it blocks accept until it is registered. A
  dependency that legitimately has NO detecting command — a topology / environment shape (a
  ≥3-replica cluster, a partition-capable stack) — goes in plain prose (not backticked), or
  as a backticked token annotated `(no-check: <why>)`; either is exempt. Keep every token on
  this line — a wrapped continuation line is not parsed. `none` if nothing beyond the base
  toolchain is needed (do not list the base toolchain here). Do MUST declare any it
  discovers that is not listed here (see builder) rather than silently work around it with a
  code-read, an alias, or a curated fixture — an unmet/worked-around dependency is a Check
  §6 item, not a substitution.>
- **Test file:** <path where the regression test ships — must fail pre-fix, pass post-fix.
  Match the file to the C4 gate you actually have (engine/README.md). The shipped contract
  reverts the *production* change and keeps the briefed test, so a test appended to an
  existing suite — or co-located with the code — earns its red fine. But a gate that instead
  classifies on an **added test file** can only earn a red from a NEW file; under that
  variant an appended or inline test silently degrades to a green-only check that proves
  nothing. Check which yours does before naming the path.>
- **Verification posture:** <how Check can actually demonstrate this. DEFAULT (omit the
  field): a flippable regression test — red pre-fix, green post-fix at Check (the `Test
  file` above). Declare a posture HERE when that default does NOT hold, so C2/C4 land as a
  pre-declared sign-off item rather than a surprise NEEDS-HUMAN: (a) NET-NEW coverage /
  infrastructure where "red" is criterion-ABSENCE (a new file / born-at-tier — no prior
  failing assertion to flip); or (b) a test INERT at Check because its green is observable
  only off-Check (a Docker host, an env var like `WYRD_DSERVER_ENDPOINTS`, a live CI / fork
  PR run, real hardware). When you declare a deferred posture: NAME where/who confirms the
  deferred green, and ask Do to capture a *demonstrated* red where feasible (a temporary
  negation/stub proving the new seam is load-bearing) rather than resting red on
  non-existence. FORCING FUNCTION (deferred ≠ unbuilt — the #146 Tier-1/2 gap): a
  deferred/off-Check posture is ONLY for code that EXISTS but cannot be verified HERE; it
  MUST NOT wave through a deliverable that is not built. When you declare it, state (i) what
  IS built AND exercised at Check (the seam/harness code, unit-tested in this slice) vs.
  what is deferred, and (ii) that the deferred deliverable is itself BUILT and exercised by
  SOMETHING at Check (e.g. unit tests over the harness code) — never merely inert dispatch
  scaffolding. If a tier/job is not yet functionally implemented, it is a SEPARATE work item,
  not a deferred-verification line.>
- **Production reach:** <OPTIONAL — declare HERE when this slice builds a SEAM ahead of its
  production consumer, so the BINDING criterion is honoured only by a test double, a
  hand-authored fixture, or an in-process (Option-A) stand-in while the LIVE path still
  collapses to the old behaviour (e.g. routing through `index % n`, an identity/default
  record, a static-endpoints bypass). State: (a) WHAT honours the seam now (the double /
  fixture / in-process loop) vs. what production still does; (b) WHERE the production wiring
  lands — which later slice, and what must exist first (e.g. "a discovery-driven gateway write
  must exist first"); (c) that the double exercises the seam LOAD-BEARINGLY (not dead
  scaffolding). This converts the recurring "is a test-double-only seam causally sufficient?"
  C5/T5 question into a PRE-DECLARED sign-off item rather than a surprise NEEDS-HUMAN. Distinct
  from `Verification posture` (that is red/green observability at Check; this is whether the
  LIVE path reaches the seam at all). Omit when production traverses the seam at Check.>
- **Citations expected:** Do must cite path:line on the target branch for every change.
  For a **composition slice** — the fix wires into an existing pattern the codebase already
  applies — MAY name the **peer callsite** Do should mirror, e.g. "resolve the backend as
  `cmd_put` does, `cli.rs:865`". Do MAY open that one cited callsite (a narrow, deliberate
  exception to reading `brief.md` only) to copy the composition, so a locally-reasonable but
  globally-wrong call — an empty local redb where the peer resolves TiKV, a positional id
  where the peer uses the registered domain — is avoided. Cite it precisely; anything not
  cited stays out of Do's input.
- **Prior-art check:** <INSTANCE DELTA (eduralph/pdca-harness#1286, ships in 0.61.0; wyrd-pdca#399):
  for EVERY file in scope — the base commit searched at, what was searched (merged history /
  open PRs / closed and rejected PRs) and what each returned ("nothing" included)>
- **Disposition hint:** <one triage flag — drives the driver's Do path. FIX (full
  Do+Check band): `likely-fix`, `POSSIBLY-FIXED → verify first` (needs verification, so
  NOT close). CLOSE / no-fix (FAST-PATHED — builder + reviewer leaves skipped, routed
  straight to sign-off; docs 04 §close-disposition fast path): `likely-close`, `wontfix`,
  `by-design`, `duplicate`, `not-reproducible`, `manual-verification`, `upstream` (not this
  repo's defect), `external` (not a defect in scope). `NO-NOTES` is a low-triage-signal
  flag, not an outcome. The close set is configurable per instance in `pdca.toml`
  `[driver].close_dispositions` — keep this list in step with it.>
- **Duplicate of:** <optional, duplicate closes only: `#N`, the issue this one duplicates —
  `pdca cleanup` then closes it as `duplicate` with a comment naming `#N`, not as `not planned`.
  Delete the line otherwise.>
- **Close when:** <optional, with `Duplicate of`: when `pdca cleanup --apply` may close it —
  `now`, `PR #M merged`, or `#M closed` (closed as completed). With no condition, or one that
  can no longer be met, cleanup only reports. Delete the line otherwise.>

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.
