# Act log — Wyrd PDCA

> Append-only, cross-cycle (docs 02 §ACT). Each entry records which frozen
> bundles an Act review considered, what their records exposed, the concrete
> process deltas applied (each located by a path / rule ID / template field), and
> how the next review will judge whether the delta worked. Act never re-decides a
> contribution's disposition. New entries are appended at the end of this file —
> never prepended, never inserted between existing entries.

<!-- Template for a new entry:

# Act review — <date> — cycles considered: <issue_ids>

## What the cycles' records exposed
- <pattern across one or more cycles, citing SUMMARY §6/§7/§10>

## Process deltas
- Spec template: <field added/clarified/removed>            (path)
- Ruleset: <rule added/retired/relaxed/tightened>           (path:line)
- Gates: <check added/promoted/moved>                       (path:line)
- Agent role prompts: <agents/*.md / skill adjustment>      (path:line)

## Follow-ups routed (not process deltas — work handed to an owner)
- Another bug (project/component): filed <tracker> #NNNN    (link)
- Design issue: <name> → dedicated design phase, owner <who>
- Harness/driver issue: this repo's tracker | template feedback upstream  (link)
- Other open Act item: <item> → owner <who>, next step <…>

## How effectiveness will be judged
- The next Do phases should not recreate <specific issue>. Watch the next K cycles.
-->

# Act review — 2026-09-20 — review coverage after wyrd PR #821 (no new frozen cycles; decided by Eduard Ralph in session)

> Out-of-band Act, triggered by three post-merge P1 findings on wyrd PR #821 (bundle #800) that
> the cycle had not surfaced. Decided with the human; applied here as configuration.

## What the records exposed

- **The refutation pass never ran on #800.** `[[leaves.advisory]] adversary` was gated on
  `difficulty` containing "high"/"hard"; #800 and its parent #661 were rated `medium`, so the
  driver skipped it silently — no artifact, no note in §5. Every bundle that got an adversary
  pass (#771, #772, #803, #804, #635, #636, #681, #697) was rated `high`; #661, #693, #800
  (`medium`) and #655 (`low`) got none. The reviewer had raised the deadline-straddling hazard
  as a C5 NEEDS-HUMAN; sign-off accepted it on 2026-09-15 with no rationale in §9, and the
  post-merge review turned it into a P1. `difficulty` is a size label the planner writes, not
  a statement about which invariants a slice touches.
- **Two findings were in nobody's pass.** The batched pre-PR review (3 codex passes) returned
  0 findings on a 119 KB patch the size backstop had flagged. Its rubric has no row for a
  transaction's sequential operation count (only bytes), and its `CommitUnknownResult` row is
  about rollback, not about losing the accounting of a delete that landed. Both are the
  correctness lens `agents/code-review.md` describes, which no leaf ran.
- **The ladder topped out on one lineage.** Escalation went sonnet/high → opus/max and stayed
  on opus; #637 hit an Opus-specific refusal twice in a row with no other family to fall to.

## Process deltas

- Gates / leaves: **three-tier builder ladder by attempt** — tier 1 sonnet/xhigh (every first
  attempt), tier 2 opus/xhigh (attempts 2 to 4), tier 3 fable/xhigh (attempt 5 on). Effort
  stays xhigh on every tier; the ladder climbs by model, then by family. The difficulty
  auto-route to opus is retired; `Do model:` pins remain (`sonnet`, `fable`, `opus`,
  `opus-max`) and set the first attempt only.   (`pdca.toml` `[leaves.builder]`, `[[leaves.builder_escalation]]`,
  `[[leaves.builder_variant]]`)
- Gates / leaves: **adversary always on** — the `when` gate on `difficulty` is removed.
  (`pdca.toml` `[[leaves.advisory]] id = "adversary"`)
- Gates / leaves: **third-party code-review lens always on** — new `[[leaves.advisory]]
  id = "code-review"`, codex family, `agents/code-review.md`, advisory.
- Spec template + agent prompt: **`Difficulty` no longer routes anything at Do or Check.**
  The planner prompt and the three brief templates now say so, name what the field still
  feeds (the size estimate), and tell the planner to pin `Do model:` — with the valid
  instance names — for a brief it rates `high`, since the rating alone no longer buys a
  stronger first build.   (`agents/planner.md` + `.claude/agents/planner.md`,
  `templates/{brief,plan-pointer,design-proposal}.md.tpl`)
- Gates / leaves: **codex leaves move to `gpt-6-astra`** (reviewer, plan-reviewer, code-review,
  the codex builder pin) — OpenAI's current top Codex model, in Codex since 2026-09-09 and
  probed on this host; `gpt-5.6-sol` remains the fallback pin.

## Follow-ups routed

- Rubric rows for the batched pre-PR review: sequential operation count vs the five-second
  envelope; settle an unknown commit result that follows a delete. Owner: Eduard; next step:
  edit `AGENTS.md` § Review rubric in the target repo when the freeze allows.
- Sign-off: a NEEDS-HUMAN accepted as "a future writer's obligation" should carry a written
  rationale in §9 and, where possible, a mechanical guard — the signoff prompt should ask for
  it. Owner: Eduard.

## How effectiveness will be judged

- Every Check from here on shows three advisory artifacts (`check-review.md`,
  `check-advisory-adversary.md`, `check-advisory-code-review.md`); a missing one is a fault,
  not a gate.
- `loop-telemetry.json` for the next five bundles that iterate records, for every attempt
  `n`, exactly the tier the ladder assigns to `n`: attempt 1 sonnet/xhigh (or the brief's
  `Do model:` pin), attempts 2 to 4 opus/xhigh, attempt 5 on fable/xhigh — and never a tier
  the ladder does not assign to that attempt.
- The next post-merge review on a merged PR finds nothing the cycle did not already have in
  §6. Two in a row that do trigger a rubric revision, not another leaf.

# Act review — 2026-09-11 — backlog flow (no new frozen cycles; decided via getwyrd/wyrd-pdca#238)

> Out-of-band Act: a tracker-flow review rather than a frozen-bundle sweep. Input:
> `docs/2026-09-11-backlog-reversal-proposal.md`. Applies delta 1 of that proposal; deltas
> 2–8 are filed as getwyrd/wyrd-pdca#239–#244 and wait for their own Act lines.

## What the records showed

- **Plan intake outran Do with nothing to stop it.** `pdca status` on 2026-09-11 read 18
  PLANNED, 4 BUILT unsigned, 1 AWAITING_SIGNOFF, 1 ITERATE_DO — 24 bundles past Plan for a
  consumer that runs one `flow` at a time on two lanes. Host tracker, August 2026: 78 issues
  opened, 20 closed; 63 of the 64 still-open August issues were the cycle's own output
  (split children, findings filed as issues, routed follow-ups). No earlier Act entry
  measured opened-vs-closed, so the gap never registered as a process failure.
- **A dependency on a DISCONTINUED bundle is a permanent block, not a wait.** #508, #625,
  #633 and #637 declared `Depends on: 636` after #636 was discontinued and re-sliced;
  `check_dep_graph` needs COMPLETE, so the 0.1 Alpha critical path could never schedule.
  Repointed 2026-09-11 to #636's actual children (each brief's ordering note says how).

## Process deltas

- Ruleset: **`wyrd-pdca-P1` — Plan intake cap.** Bundles past Plan and unsigned never
  exceed 6; the room `6 − count` is a budget every brief and split child spends. Short
  room: no new brief, no `pdca split --accept`, no split/reslicing proposal;
  close-disposition briefs and in-batch repairs exempt; per-id human override recorded in
  the brief.   (`docs/INTEGRATION.md` §11)
- Gates: **`scripts/plan-cap --need N`** — prints count and room, exits 1 when N does not
  fit, 2 when status cannot be read; `--status-file` for tests; cap from `--cap` /
  `$PDCA_PLANNED_CAP` / 6.   (`scripts/plan-cap`, `tests/test_plan_cap.py`)
- Agent role prompts: planner runs the cap before a batch (`--need` = batch size) and
  after each brief, authors nothing new when the room is short, names `--accept` and
  proposals as intake. Splitter runs it before drafting and writes no proposal when the
  room is short, override excepted.   (`agents/{planner,splitter}.md` and the
  `.claude/agents/` copies)

## Follow-ups routed

- Harness: a `planned_cap` knob so the driver enforces what the prompts now ask for →
  eduralph/pdca-harness#544. Companion harness items from the same review: #545 (split
  closes its parent, bounded depth), #546 (`flow --only`).
- Instance deltas 2–8 of the proposal → getwyrd/wyrd-pdca#239 (splits close parent, once
  only), #240 (findings stay in the bundle), #241 (sizer recalibration), #242 (critical-path
  run plan), #243 (harness freeze), #244 (Act judges by flow). Owner: Eduard.

## How effectiveness will be judged

- `scripts/plan-cap` reads at or under 6 by the Act review after wyrd #637 merges, and no
  `split --accept` or new brief lands while it reads over.
- September and October each show host-tracker issues closed ≥ opened (the #244 header,
  once adopted, makes this one line per entry).

# Act review — 2026-08-02 — cycles considered: issue_115, issue_503, issue_504, issue_505, issue_507, issue_509, issue_510, issue_575, issue_576, issue_577, issue_634, issue_635, issue_638, issue_648, issue_649, issue_650, issue_651, issue_652

> Eighteen bundles frozen since the last frozen-bundle review (2026-07-16); the 07-18
> addendum took one publish-time signal out of issue_505 and the 07-21 entry was an
> external-review churn analysis, not a bundle sweep. This review also **discharges the
> 2026-07-25 Act queue**, which recorded its delta as PROPOSED and explicitly deferred
> application to "the next Act review". **issue_115** (ACCEPTED, §6 both cleared, §10 empty)
> is read here for the first time and exposes nothing — the long-carried "two bundles have
> never had an Act review" note retires with it; issue_153 was discontinued and never froze a
> bundle, so it stays outside the index. No contribution disposition is re-decided.

## What the cycles' records exposed

- **The queued gate defect was still live, and it is an instance of a class we already
  named.** `engine/scripts/run-verify.sh` decided the RED leg from cargo's exit status alone.
  The zero-test guard (#114) sat only on the branch where cargo exits **0**, so a non-zero
  exit — *the shape a compile error takes* — skipped it and fell through to an unconditional
  `PASS — red without the fix`. A bundle whose discriminator never built was recorded as proof
  that its test catches the bug. It is reachable rather than theoretical: the leg reverts every
  patch-touched production file, so a test calling production API the patch *adds* cannot
  compile, and the `GREEN_ONLY` escape covers only a net-new **crate**, not a net-new symbol.
  This is exactly the `enforcement-reach` class the 2026-07-21 churn analysis discovered and
  left delta-owed (§"New class discovered post-rubric", 2026-07-22): *a guard whose actual
  coverage is narrower than its claimed scope, so a violation passes it silently.* We logged
  the class from wyrd's guards and then carried the same shape in our own.
- **The advisory reviewer escalates a T4 row it can never discharge — 8 of 8 bundles.** 634,
  635, 638, 648, 649, 650, 651, 652 each carry a T4 NEEDS-HUMAN saying `scripts/review-branch
  --bundle` / `scripts/pdca contribcheck` and their artifacts "are absent from the permitted
  inputs". Both commands live at the **instance root**; the reviewer works from `$PDCA_TARGET`.
  `agents/reviewer.md:37-44` tells it to treat any gate it cannot reproduce as provisional —
  a rule written for *target-toolchain* gaps (harness#236 ask 4) that misfires on rows whose
  command is ours. Nothing is lost if such rows stop escalating: a **failing** gating row
  already reaches §6 on its own line (issue_651 carries both the gate's `FAILED (gating) — 1
  blocking` and the reviewer's provisional note), and the half the reviewer *can* do — the
  affected-path prior-art check — it performed every cycle.
- **A stale host CLI was charged to two patches, and then to a slice's size.** `cargo-deny`
  0.20.0 moved `--config` into the root; this host still had 0.19.9, and `xtask`'s dependency
  wall uses the root form. Gating C4-ci went red on **issue_651 and issue_652** with
  "unexpected argument '--config' found" — a message naming a flag, not a stale tool. 651 lost
  a Do round to it; 652 carried it into §6 as an undischarged external dependency.
- **The size backstop then inherited that contamination.** issue_652 is **66 KB / 4 files** —
  inside both the calibrated thresholds and this instance's own ≤1,500-line budget
  (`docs/2026-07-31-alpha-reslicing-proposal.md:18`) — and fired on the *rounds* rule alone
  (`size-signal.json`: `rounds: 3`), recommending `iterate-plan`. At least one of those rounds
  was the cargo-deny fault. Two firings (651, 652), two human overrides, both correct. The rule
  is right; its input counts rounds nobody spent on the slice.
- **A recurring C4 class resolved itself, and the resolution is only visible by reading the
  findings.** 409, 503, 505, 507, 509, 510, 575, 577 all escalated "aggregate `cargo xtask ci`
  not independently reproduced — `cargo deny check` could not acquire the read-only
  `~/.cargo/advisory-dbs/db.lock`". By issue_652 the reviewer had solved it itself: *"full
  `cargo xtask ci` also passed with the real `cargo-deny` database made writable in reviewer
  scratch"*. Reviewer practice, not machinery — and per eduralph/pdca-harness#429 the absence
  of the signal since is **not** what establishes that; the 652 basis line is.
- **Advisory-leaf infrastructure failed twice more, in two different ways.** 634's adversary
  leaf exited non-zero and produced no artifact; 652 reached §6 with *no advisory review at
  all* — the reviewer leaf was OOM-killed with both lanes after 3d 19h. Both were dispositioned
  as infra, correctly, but an empty verdict is still indistinguishable from "found nothing"
  (harness#278, open since 07-10).

## Process deltas

- **Gates — the RED leg's non-zero path is guarded (the 07-25 queued delta, now applied).**
  A pure `_red_verdict()` decides all four cells from cargo's status **and** what ran
  (`engine/scripts/run-verify.sh:181`), the RED leg routes through it (`:478-507`), and the
  `≠0 status / 0 tests` cell now reports **UNVERIFIABLE (exit 77 → §6 NEEDS-HUMAN)** with a
  message naming the usual cause, instead of PASS. A `--red-verdict` test hook (`:284`) makes
  the matrix unit-pinnable with no worktree and no cargo; six cases pin it, including that any
  non-zero status behaves identically (`engine/tests/test_run_verify.sh:261-282`). The PASS
  line now also states the count that made it a red (`:509`). Header verdict list updated
  (`:36-41`). Suite green.
  *Known cost, accepted:* a slice whose RED leg genuinely cannot compile now raises a §6 item
  instead of passing silently — visible rather than free.
  *Known drift:* this script is template-rendered, so the local edit must be reconciled by
  `copier update` until the upstream fix lands (filed below) — the same drift shape
  harness#422 records for this instance's `[driver].scratch_dir` patch.
- **Doctor — the dependency wall's own tooling is preflighted, by CLI *shape*.**
  `pdca.toml:730-741` adds `cargo-deny` and `cargo-machete` rows; the cargo-deny row probes
  `cargo deny --config /nonexistent/deny.toml check --help`, which parses iff the tool is new
  enough for the gate's invocation and short-circuits before the config path is read (O(1),
  offline). A `--version` presence probe — what harness#236 was closed on — passes on 0.19.9.
- **Recorded, applied outside this review since 2026-07-21** (this entry is where their
  effectiveness gets read): the reviewer leaf's memory scope after the OOM
  (`pdca.toml:392-427`, #199), `default_timeout_secs = 7200` after 635's 19h mutants hang
  (`:806`, #187), `confirm_gating_fail = true` after 648's transient C4-ci red (`:798`, #191),
  and per-bundle leaf scratch reclaimed at publish (commit `9eeff48`, #200/#134).

### Considered and deliberately not applied

- **The reviewer-prompt clause** that would stop the 8-of-8 T4 escalation. `agents/*.md` is
  template machinery under the boundary in `CLAUDE.md`; a local edit would be overwritten and
  would fix one instance of a defect two other instances already report. Routed instead.
- **Enabling the Plan-time sizer** (`pdca.toml:368`, `mode = "stub"`). Tempting against a
  5-bundle stack that ran 5–13 rounds, but `size_signal.py:9-12` records that the a-priori
  gate was *declined* at 62% precision, and the manual Plan-time budget from the 07-31
  re-slicing already occupies that slot. The evidence this review found points at the
  backstop's **input**, not at moving the question earlier.
- **Retiring the per-brief defensive prose** to a single brief-template line (the 07-25
  proposal's second half). It is premature: it should follow evidence that the gate now
  distinguishes the cases, and today's delta has produced none yet. Re-read at the next review.

## Follow-ups routed (not process deltas — work handed to an owner)

- Harness/driver (template): **eduralph/pdca-harness#434** — run-verify's RED leg scores a
  compile failure as PASS; the same false-PASS exists in every rendered instance. Carries the
  four-cell matrix and the applied `_red_verdict` shape.
  <https://github.com/eduralph/pdca-harness/issues/434>
- Harness/driver (template): **eduralph/pdca-harness#435** — doctor rows probe presence, not
  invocation compatibility; sharpens closed #236 with the `--help`-with-a-throwaway-config
  idiom. <https://github.com/eduralph/pdca-harness/issues/435>
- Harness/driver (template): **eduralph/pdca-harness#436** — size-signal counts rounds lost to
  environment faults as churn; asks for attribution using #371's `flaky` marker, in both the
  live backstop and `size-calibrate`'s corpus. <https://github.com/eduralph/pdca-harness/issues/436>
- Harness/driver (corroboration, **no new issue**): **#403** gains this instance's 8-of-8
  deterministic case and the argument that bundle-scoped rows whose command is an instance-root
  tool need machinery, not guidance —
  <https://github.com/eduralph/pdca-harness/issues/403#issuecomment-5194469559>; **#401** gains
  the note that here the default-open contribcheck and the unreachable batch-review row fuse
  into one T4 verdict, so fixing either alone narrows the §6 item without removing it —
  <https://github.com/eduralph/pdca-harness/issues/401#issuecomment-5194472938>.
- This repo: **getwyrd/wyrd-pdca#209** — `review-branch` reports a model input-ceiling breach as
  a failed review rather than a review that never ran (issue_635: 1,077,300 chars vs 1,048,576,
  all passes + retries). <https://github.com/getwyrd/wyrd-pdca/issues/209> — and the constraint
  is noted on the native replacement, harness#315
  <https://github.com/eduralph/pdca-harness/issues/315#issuecomment-5194473108>.
- Target tracker: **getwyrd/wyrd#690** (0.1 Alpha) — custodian restore silently skips a
  malformed committed placement: no report field, and `is_clean()` still passes. Pre-existing
  base behaviour, recorded-rejected in issue_651 as out of scope.
  <https://github.com/getwyrd/wyrd/issues/690>
- Target tracker (comment): **getwyrd/wyrd#687** — issue_652's DST note; the seeded Tier-0
  coverage is owed there if #687 moves the allocator protocol.
  <https://github.com/getwyrd/wyrd/issues/687#issuecomment-5194474817>

## Still open (carried)

- `enforcement-reach` and `false-red` (2026-07-22 churn classes, delta-owed on the **wyrd**
  side). `enforcement-reach` earned its first applied delta today — in our own gate, not
  wyrd's — which is evidence the class generalises beyond the PR guards it was mined from.
- harness#278 (an infra-empty advisory verdict is indistinguishable from "no findings"), open
  since 2026-07-10 and hit twice more this period (634, 652).
- The ledger's `[open]` rows remain dominated by `Validation — fitness-to-purpose` entries.
  Those are **always-human by design**, emitted every cycle; they are not process signals and
  will never be "applied". Worth remembering when reading the recurring-signals block, whose
  top five classes this period are all of that shape.

## How effectiveness will be judged

Per eduralph/pdca-harness#429 — *absence of a recurrence is not evidence a delta worked* —
each of these names **what to read**, not a counter to watch:

- **The RED-leg guard.** For the next ~5 bundles, open the C4-verify output in `gate-logs/`
  and read the PASS line: it must now end with `(N test(s) ran red)` and `N` must be non-zero.
  A PASS lacking that clause means the leg did not route through `_red_verdict` — the delta
  regressed, most likely at a `copier update`.
- **The first UNVERIFIABLE from the new cell.** When one appears, read the bundle at sign-off
  and classify it: a net-new-symbol test that cannot compile against the reverted base (the
  expected, honest cost) or a bundle that would otherwise have banked a green on a test that
  never built (the reason this exists). Record which in the next entry — one instance of the
  latter settles whether the §6 cost is worth paying.
- **The doctor rows.** The next time C4-ci is red, read the failure text before anything else:
  it must not name a `cargo-deny` flag. And confirm both rows appear in `pdca doctor` output —
  a row that silently stopped running looks exactly like a row that keeps passing.
- **The routed issues.** At the next review, read the state of #434/#435/#436, #209 and #690,
  not just their existence. #434 in particular: until it lands, `engine/scripts/run-verify.sh`
  carries a local patch that every template upgrade can quietly revert.

# Act queue — 2026-07-25 — raised at Plan (issue_508 / issue_625 / issue_633), not an Act review

> **Queued, not applied.** Raised by the planner while briefing the multipart stack; recorded
> here so the next Act pass picks it up on cadence. No contribution disposition is re-decided,
> and no delta below is in force yet. Evidence is one planning session plus two rounds of
> cross-vendor plan review — `results/plan-review-codex-508-r{1,2}.md` and
> `results/plan-review-codex-{625,633}[-r2].md`, recorded with their bundles in a separate
> commit, not in this one.

## What the cycles' records exposed

- **The per-fix gate scores a compile failure as a passing RED.** `engine/scripts/run-verify.sh`
  guards the zero-test case only on the branch where cargo exits **0** (`:420-426`, the #114
  guard). When `run_test` returns **non-zero** — the shape a compile error takes — that block is
  skipped and control reaches the unconditional `PASS — red without the fix` at `:433`. A bundle
  whose test never built is therefore scored as proof that its test catches the bug, silently,
  in the accepting direction.
- **The cost is already being paid in prose.** All three briefs in this batch carry a paragraph
  telling Do to out-think the defect (only base-visible symbols; no patch-added crate in a test;
  record the executed-test count from the RED leg; do not add a dev-dependency the RED leg
  reverts). Two of the three had a concrete instance found only by cross-vendor review — the
  #633 alarm test would have needed a `wyrd-custodian` dev-dependency on redb, and the #625
  reaper test cannot call `reconcile_step` because its signature moves. Mitigating a gate defect
  per-brief scales with the number of briefs and depends on a model getting it right each time.
- **It is the class the maintainer's standing rule excludes** (2026-07-25): *a failure scenario
  that is permanent or leads to loss of data is never an option in Wyrd.* An evidence gate that
  fails toward "accept" is that class, one layer up — it does not lose data, it loses the proof
  that data is not being lost.

## Process deltas — PROPOSED (apply at the next Act review)

- Gates: **guard the RED leg's non-zero path**. If cargo exits non-zero **and** `TESTS_RAN == 0`,
  report `UNVERIFIABLE` (exit 77 → §6 NEEDS-HUMAN), never PASS — mirroring the guard that already
  exists on the cargo-succeeded branch.   (`engine/scripts/run-verify.sh:415-434`; unit-pin it in
  `engine/tests/test_run_verify.sh`, which already exercises this script's pure helpers)
- Ruleset: once the gate distinguishes them, **retire the per-brief defensive prose** to a single
  line in the brief template rather than a paragraph each planner rewrites.
  (`templates/brief.md.tpl` — `Test file` / `Falsifiability`)
- Consider upstreaming: the defect is in the harness-rendered script, not Wyrd-specific — the
  same false-PASS exists in every instance that renders it. → template feedback, eduralph/pdca-harness.

## Follow-ups routed (not process deltas — work handed to an owner)

- Planning-principles catalogue: the maintainer's standing rule was added to
  `docs/principles.md` §5 (Tier C) and promoted to the §6 active map in this session — see the
  entry below. Act should confirm the promotion on cadence (§8 asks for recurrence evidence;
  this session provides one instance, so the row is provisional).
- Proposal correction (target repo, architecture-board authority): 0016 contradicts itself on
  segment-group keying (§1's independent nonce vs decision 7's `group = (upload-id, epoch)`), and
  its *Open questions* owner row for `W_ref`/`B_ops` is unbuildable in the confirmed wave order.
  → owner: Eduard; next step: editorial pass on 0016 alongside the FU-1 ADR work.

## How effectiveness will be judged

- After the gate delta, a bundle whose added test fails to compile must land in §6 as
  UNVERIFIABLE rather than passing C4-verify. Watch the next ~5 cycles for any C4-verify PASS
  whose RED leg reports zero executed tests — there should be none.

# Act review — 2026-07-21 — external-review churn analysis (out-of-band; all 158 GitHub Codex findings across ~79 published PRs, not a frozen-bundle sweep)

> Out-of-band Act pass over the *published-PR* half of the loop the harness never
> sees: every `chatgpt-codex-connector[bot]` finding on getwyrd/wyrd PRs was
> mined, classified (BUG/CONVENTION/TEST-GAP/NOISE), and resolution-tracked. No
> contribution disposition re-decided.

## Outcome (all three PRs merged 2026-07-22)

The initiative's three artifacts all landed on `getwyrd/wyrd` main: #617 (the
standing review rubric in AGENTS.md), #621 (the clippy wall-clock ban, incl. the
DST + feature-gated legs), #618 (the two `cargo xtask ci` hygiene guards). The
review loop that produced them is itself the strongest data point of this entry:
#618 took **~13 external review rounds and 23 findings** on what began as two
small guards. Retrospective, recorded so the next gate-building cycle is cheaper:

- **Two finding-classes behaved oppositely, and the difference is predictive.**
  *false-red* (guard rejects valid code: comments, strings, shebangs, lint-lists,
  BOM) converged — each was a latent edge case, and after ~4 they stopped. *"accepts
  what rustc wouldn't"* (effective-level override, then the `cfg_attr` conditional
  on the FFI root) kept surfacing REAL holes on the security-relevant path, the last
  one on the single crate allowed to contain unsafe. Lesson: a text-matcher
  standing in for a compiler's semantics is a recurring-finding generator; reach for
  the authoritative source early (this is the same arc as target-discovery, which
  only settled when it stopped guessing layouts and asked `cargo metadata`).
- **The bottleneck was my verification discipline, not the reviewer.** Two
  self-inflicted failures: a commit pushed with a real hole after a `git checkout --`
  revert restored the pre-change file (caught only by the guard failing on its own
  branch during rebase), and a false "CI green" reported from a wait-loop that read
  the PREVIOUS commit's completed runs. Both now have standing fixes: re-run the full
  gate after any probe that ends in `git checkout --`; pin CI waits to the pushed SHA
  (`gh run list --commit <sha>`), never PR-level check state.
- **The candidate rubric line the whole loop argues for** (owner: human, next Act):
  *a new gate must state its coverage boundary and be demonstrated red on a planted
  violation before review has to find the holes* — and, folded in from the
  test-roots finding, *an exclusion must name what enforces the excluded region, and
  that claim must be verified, not asserted*. The repo already has the "demonstrated
  red, not resting red on non-existence" pattern in `deploy_guard`; it is simply not
  generalized into the rubric.

Ledger state at close: 15 codex-pr classes `applied` (rubric- or gate-addressed;
`clock-lifecycle` and `worktree-gitlink` flipped to applied when #621/#618 merged),
3 still `open` and delta-owed — `enforcement-reach`, `false-red` (both discovered
this loop, no rubric line yet), and `unclassified` (the keyword classifier's
residue, itself flagged for the model-pass upgrade).

## What the review data exposed

- **The reviewer is high-signal (~94%)** — 5 of 158 findings hard-rejected as wrong.
  The multi-round churn is NOT reviewer taste: the dominant mechanism is *serialized
  depth* — ~1 new, real, pre-existing finding per `@codex review` retrigger (extreme:
  PR 587, 13 rounds / 13 retriggers / 15 real findings on one feature; only 1 of 15
  caused by a fix). "Iterate to reviewer silence" therefore converges slowly by
  construction.
- **Noise is one class**: DCO trailer false positives from GitHub's synthesized
  merge-preview / stale SHAs (PRs 542, 549, 568, 594, 600, 608, 611) — every hard
  rejection in the recent era but one.
- **Recurring mechanically-checkable classes**: committed `.claude/worktrees` gitlinks
  (PRs 594/595/597/600); docs/living-architecture drift (552, 587, 594, 608, 612);
  vacuous/count-tolerant test assertions (8 findings ≤550); missing
  `#![forbid(unsafe_code)]` in the two newest crates.
- **Deferred hazards get re-raised every round** until a real gate lands (PR 559),
  while a reply citing the tracking issue settles them (PR 612) — the deferral
  protocol was undocumented.
- **Stacked-PR stale content** re-surfaces already-fixed findings in dependent PRs
  (609→610).

## Process deltas

- Ruleset: **standing review rubric written into the target repo** — hard conventions,
  13 recurring defect classes, reviewer noise rules (DCO authority, deferral
  protocol), and done = gates green + ONE triaged batched pass
  (wyrd `AGENTS.md` § "Review rubric & protocol", PR getwyrd/wyrd#617, issue #615).
- Gates: **`T4-batch-review` row added** — 3 parallel rubric-armed codex passes over
  the bundle diff, unioned, noise-dropped, publish-blocking while BUG findings remain
  (`pdca.toml` [[gates.checks]]; `scripts/review-branch`, also the canonical manual
  pre-commit review). **Target-side gates**: worktree-gitlink guard +
  `forbid(unsafe_code)` crate-root guard in `cargo xtask ci`
  (getwyrd/wyrd#616 → PR in flight).
- Agent role prompts: **builder reads the target rubric** (second narrow exception,
  `agents/builder.md`); **reviewer/adversary apply it and honor its rejected classes**
  (`agents/reviewer.md`, `agents/adversary.md`).
- Ruleset: INTEGRATION.md §8 — PR definition of done rewritten (no retrigger-chasing;
  triage external findings via `scripts/triage-pr-findings`); removed a stale
  model-attribution trailer instruction that contradicted the maintainer's standing
  no-attribution rule.

## Follow-ups routed (not process deltas — work handed to an owner)

- Engine-native homes proposed upstream: rubric key (eduralph/pdca-harness#314),
  pre-publish batched review stage with bounded fix loop (#315), `pdca triage`
  ingestion (#316). Instance stopgaps live until they land (scripts/flow precedent).
- Target-side slow lane: clippy correctness ratchet crate-by-crate
  (chunk-format → traits → core), wall-clock `disallowed-methods` ban,
  mutants-pr gating promotion after a baseline check → owner: Eduard, tracked in
  the wyrd tracker as the Wave-2/3 items land.

## How effectiveness will be judged

- Rounds/PR on the next ~5 published PRs should trend to 1 (baseline: up to 13);
  DCO-FP findings → 0; deferred-hazard re-raises → 0. Measure with
  `scripts/triage-pr-findings --stats` once built; recurrence of any of the 13
  rubric classes AFTER the rubric ships is the signal a class needs a mechanical
  gate, not a rubric line.
- **New class discovered post-rubric — `enforcement-reach` (2026-07-22, delta owed).**
  The reviews of the gate-building PRs themselves (#618 ×2, #621 ×2) kept landing on
  one shape the 13 seeded classes do not name: **a gate/lint/scan whose actual
  coverage is narrower than its claimed scope**, so a violation passes it silently —
  the workspace clippy step excluding `wyrd-dst` (the clock ban never evaluated
  there); `git ls-files` reading the index while `git config -f` read the working
  tree; a scan returning "clean" for an unreadable tree; `benches/<name>/main.rs`
  never inspected. Each was a real hole in a brand-new guard, none was caught by any
  rubric line. Candidate delta (for the human at the next Act pass): a rubric line
  requiring that **a new gate be demonstrated red on a planted violation and state
  its coverage boundary** — the repo already has the pattern (`deploy_guard`'s
  "demonstrated red, not resting red on non-existence"), it is simply not
  generalized. Registered `open` in the ledger; occurrences accumulate until a
  delta lands.
- **Second new class — `false-red` (2026-07-22, delta owed).** Distinct from
  `enforcement-reach` and arguably more costly: a guard that **rejects valid code**.
  Three in one day, all in the new hygiene guard — a `//` inside
  `#![doc(html_root_url = "https://…")]` read as a comment; an unmatched `[` inside a
  doc string unbalancing the attribute walk; a first-line shebang read as the first
  item. Under-strict gates cost a later bug report; over-strict gates block a
  compliant contributor at the gate, so they deserve their own signal. Registered
  `open`.
- **Rationales, not code, were the recurring defect.** Two findings this day landed on
  *stated reasons* rather than logic: "test roots stay covered by the workspace lint
  wall" (false — `warnings`/`clippy.all`/`rustdoc` deny nothing about `unsafe`, so
  nothing was covering them) and "returns the read error for the ROOT only" (a
  silently-shrinking scan documented as if it were a design choice). Both had been
  written down confidently and neither had been checked. Candidate delta, to fold into
  the `enforcement-reach` rubric line: **a scope boundary must name what enforces the
  excluded region, and that claim must be verified, not asserted** — an exclusion whose
  justification is wrong is worse than no exclusion, because it looks considered.
- **The keyword classifier is the weak link — three patch rounds in one day.**
  `scripts/triage-pr-findings` mis-filed a finding on every round until patched:
  `\bdst\b` swallowed a lint-coverage finding into the *test*-coverage class; bare
  `\blimit\b` pulled "limit exemptions to individual reads" into `encoded-caps`; bare
  `workflow` claimed anything mentioning a CI job; and `silent-skip` out-competed
  `enforcement-reach` on "silently omits". Each fix was correct, but the pattern is
  now clear: keyword matching cannot separate classes that share vocabulary, and every
  misfile lands as a FALSE recurrence — the one signal this beat is supposed to trust.
  Candidate delta: make the optional model pass the DEFAULT classifier (the script
  already supports one) and keep keywords only as a cheap pre-filter, so a class
  boundary is decided by meaning rather than by which regex is listed first.
- **Ledger-hygiene correction the same day.** The first recurrence signals the triage
  script emitted were FALSE, in two ways worth recording because both would have
  misdirected this beat: (a) a keyword collision — `\bdst\b` classified "run the
  clock lint over the DST crate" as the *seeded* `dst-coverage` TEST-GAP class
  (missing Tier-0 tests), which is a different thing; (b) a modeling error — every
  class was seeded `applied` at the rubric date, but several classes' real delta is
  a mechanical gate **still in flight** (`worktree-gitlink` → #618,
  `clock-lifecycle` → #619/#621), so findings *about building those gates* were
  scored as the delta having failed. Fixed: classifier tightened, and
  `NO_APPLIED_DELTA` now seeds such classes `open` until their gate MERGES. Lesson
  for the outer loop: a recurrence detector is only as honest as its claim about
  when a delta actually took effect — "written in the rubric" and "enforced by a
  merged gate" are different dates.
- **Recall baseline measured (2026-07-22)**: `scripts/review-branch` (N=3) replayed
  against PR 587's round-1 diff recovered ~8 of the 15 defect classes that took 13
  serial retriggers (join-blocks-shutdown, detached-task leak, bind-failure phantom
  registration, zero-interval panic, unbounded health() await, missing probe
  concurrency cap, SERVING-during-drain, docs-currency) plus one TEST-GAP the
  GitHub rounds never raised; several unrecovered ones only became visible after
  earlier fixes (R13 was caused by R1's fix). One batched pass ≈ 8 serial rounds.
  Known refinement: dedup keys on (loc, class), so same-defect findings at
  adjacent lines survive as near-duplicates — cluster by proximity if triage
  noise grows.


# Act addendum — 2026-07-18 — cycles considered: issue_505, issue_430, issue_407 (out-of-band, recurring publish-time signal; no disposition re-decided)

## What the cycles' records exposed
- Three published PRs opened **red on the host's always-on `typos` CI status** —
  wyrd#595 (issue_505: the RFC 4648 `"fo"` base64 vector), wyrd#564 (issue_430:
  `misencoded` split as a `mis` prefix), wyrd#569 (issue_407: backtick-split
  prose like `` `plan`ned ``) — plus one pre-window occurrence (wyrd#394, `RTO`,
  origin of the `typos.toml` `rto` allowlist entry). Each needed a human
  follow-up commit after the PR opened. It is the **only** gate class the
  pipeline has ever missed.
- Root cause is structural, not a leaf-prompt lapse: the one gating CI-parity
  check (`C4-ci`) delegates wholesale to the host's single-sourced runner
  (`cargo xtask ci`), but the host ran `typos` and `docs-check` as **separate
  always-on CI jobs outside that runner**, and the INTEGRATION §4/§10 mapping
  was silent on both — so no leaf, gate, or re-gate could ever see them. The
  `T4` publish slot cannot serve either: it runs pre-apply at `cfg.root`, and
  the failing prose arrives in `patch.diff`.

## Process deltas
- Gates: prose gates moved INTO the delegated runner — `typos` + docs
  lint/render now run as the first steps of `cargo xtask ci`
  (`../wyrd/xtask/src/main.rs`, wyrd#598 / PR wyrd#599; machete-style
  required-in-CI / warn-skip-locally), so `C4-ci` inherits them with no gate
  row added here (ADR-0016 single-sourcing preserved).
- Ruleset: INTEGRATION §4 C4 row + §10 composition table now name the prose
  gates and record that `docs-immutability` stays host-only by decision
  (docs/INTEGRATION.md §4, §10).

## Follow-ups routed (not process deltas — work handed to an owner)
- Harness/driver issue: host CI jobs outside the delegated runner are
  structurally invisible to the pipeline (no "declared host-only CI commands"
  pre-publish gate against the patched tree; no composition audit) — filed
  upstream eduralph/pdca-harness#311.
- Host repo change: wyrd#598 (PR wyrd#599) — **merged 2026-07-18**. The prose gates
  are now live as the first steps of `cargo xtask ci`, so the delta above is applied
  as of that merge; the effectiveness window below is anchored to it (a PR opened
  before the merge could not have inherited the gates and must not count).

## How effectiveness will be judged
- The next 5 published PRs opened AFTER the wyrd#599 merge (2026-07-18) — one act
  cadence, `act_cadence = 5` — must open with
  the `typos` and `docs-check` statuses green on the first push — zero
  post-open remediation commits of this class; judge at the next scheduled Act
  review. A recurrence means the host runner and its CI jobs drifted
  again; re-check the §10 composition table against
  `../wyrd/.github/workflows/` before the next review.


# Act addendum — 2026-07-17 — cycles considered: issue_366 (out-of-band, post-freeze record correction; no disposition re-decided)

> Not a scheduled review — a single-cycle addendum recording a defect in the frozen
> issue_366 record found 2026-07-17, the corrections applied to the external tracker, and
> one process-delta candidate for the next full review to weigh.

## What the cycle's record exposed

- **A milestone-scoped bundle shipped a whole-issue closing keyword, and nothing in the
  process could have caught it.** issue_366's brief is explicitly milestone-scoped ("does
  not fit one `patch.diff`"; keystone = floor items 1–2, "remaining items as follow-on
  slices"), yet its pr-description.md and commit-msg.txt both end in a bare `Fixes #366` —
  because the pr-description template **mandates** exactly that
  (`templates/pr-description.md.tpl:43-50`), the publisher role prompt repeats it
  (`.claude/agents/publisher.md:41,72-76`), and the contribution gate **lints for** the
  strictly-bare closing line. There is no scope-conditional branch (`Part of #<id>`), so
  the template forced an overclaim: GitHub recorded PR getwyrd/wyrd#450 as *the closing PR*
  of the six-item floor issue #366. Only a GitHub technicality (the PR merged into
  `feat/m4-production-metadata-backend`, not the default branch) kept #366 open.
- **The local COMPLETE silently retired the milestone id.** `pdca status` shows issue_366
  COMPLETE (merged-wider, 2026-07-04) while GitHub #366's checklist stood at 0/6 and floor
  items 4–6 (request-plane RED + capacity emission, tonic-health probes, typed errors) had
  **no bundle, no issue, nothing** — the brief's "follow-on slices" were never instantiated.
  Item 1 was even re-discovered later as a fresh defect (#527, closed via PR #531) rather
  than ticked off the milestone. Deferred-≠-unbuilt held *inside* the bundle (§6/§10 were
  honest) but there was no cross-bundle owner for the remainder.
- **Corrections applied 2026-07-17 (record hygiene, not process deltas):** PR #450 body
  edited `Fixes #366` → `Part of #366`; #366's checklist reconciled — items 1–3 ticked with
  pointers (#450 seam + custodian; #527/PR #531 subscriber + operational logging;
  #528–#530 error-detail), items 4–6 pointed at newly filed issues (below).
- **Two residual hazards, neither fixable by edit:** (a) the *manual* Development-section
  link (added 2026-07-06) still registers PR #450 as closing #366 — GitHub exposes no API
  to remove it; the human must unlink it in the Development sidebar. (b) the **merged
  commit** `9cf4e8e` carries `Fixes #366` in its message — un-editable history; when the M4
  integration branch merges to the default branch, GitHub will auto-close #366 off that
  commit. Mitigation is procedural: squash-merge the integration branch, or re-open #366
  (items 4–6 still open) immediately after the merge — noted on the #367 convergence watch.

## Process deltas

- **None applied in-band; one candidate RECORDED for the next full Act review:** a
  scope-conditional closing line — a milestone-scoped brief (multi-slice, keystone-only
  delivery) must emit `Part of #<id>`, never `Fixes #<id>`, in BOTH pr-description.md and
  commit-msg.txt. Spans template-provided artifacts: `templates/pr-description.md.tpl:43-50`,
  `templates/commit-msg.txt.tpl` (same trailer), `.claude/agents/publisher.md:41,72-76`, and
  the contribution-gate lint that today *requires* the bare `Fixes`. Needs a machine-readable
  scope signal in brief.md (the Difficulty/"does not fit one patch.diff" declaration is prose
  today) so the gate can check it rather than trust the leaf. Template machinery → likely
  routes upstream (eduralph/pdca-harness) with an instance-side interim rule; the next full
  review decides the split.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Tracker (Wyrd) — the un-bundled remainder of the #366 milestone, filed 2026-07-17:**
  **getwyrd/wyrd#575** (floor item 4, request-plane RED + capacity-plane emission),
  **getwyrd/wyrd#576** (item 5, tonic-health liveness/readiness reflecting `health()`),
  **getwyrd/wyrd#577** (item 6, typed transient/terminal errors extending `IntegrityFault`;
  the #255 sequencing ratified at the issue_366 sign-off — after M4, adapt TiKV — is
  restated in its body). → owner: Eduard; plan as PDCA bundles when scheduled.
- **Human (one click, no API):** remove the manual PR #450 ↔ #366 Development link.
- **#367 convergence watch (carried, sharpened):** before/at the M4→default merge, guard
  against `9cf4e8e`'s `Fixes #366` auto-closing the milestone with items 4–6 open.

## How effectiveness will be judged

- The next milestone-scoped bundle's publish artifacts should carry `Part of #<id>`;
  another whole-milestone `Fixes` on a slice PR means the candidate delta is overdue and
  must be applied, not re-recorded.
- #575/#576/#577 should appear scheduled (or explicitly deferred) at the next review — the
  test of whether milestone remainders now get owners instead of vanishing under a
  COMPLETE bundle id.
- #366 should still be OPEN (or knowingly closed with items 4–6 re-homed) after the M4
  integration branch lands on the default branch.

# Act review — 2026-07-16 — cycles considered: issue_407, issue_408 (new since 07-10) + issue_399, issue_406, issue_469, issue_470 (froze around the 07-10 review without a narrative entry; issue_438's signals were part of the 07-10 FDB-batch ledger sweep)

## What the cycles' records exposed

- **RECURRING & ACTIONABLE — unregistered host prerequisites discovered at sign-off, third
  occurrence of the class; the strongest evidence yet that the upstream forcing function
  (eduralph/pdca-harness#263, filed 07-07, unimplemented) is overdue.** #407 §10: the witnessed
  `WYRD_TIER1=1 cargo xtask metadata-nemesis` run was **blocked at sign-off** on two missing host
  packages — `foundationdb-clients` (libfdb_c / fdb_c.h / fdb.options / fdbcli; a *provisioning*
  miss — the doctor rows for it already exist, added with #438/#492) and `libfaketime` (the skew
  leg's `WYRD_TIER1_SKEW_SO` bind-mount, `deploy/fdb-multi-replica/docker-compose.faketime.yml:44`
  — never registered). #408 §6/§10: `unzip` is a hard preflight failure for the consistency
  runner (`unzip -p` reads the elle-cli version from the jar; elle-cli 0.1.9 has no `--version`),
  was asked for as a doctor row in **that same issue's v4 carry-forward, and still never landed**
  — a within-cycle registration ask slipping through is exactly the failure mode #263's forcing
  function exists to prevent. Prior occurrences: docker/openssl #252-254 (registered reactively,
  getwyrd/wyrd-pdca#96); protoc #365 (registered at the 07-04 review). The instance-owned half is
  a delta this review APPLIES (below); the forcing function stays upstream at #263.
- **The already-routed leaf-sandbox capability classes recurred as predicted — watch items now
  confirmed overdue, no new delta.** Loopback-bind denial (harness#261) again forced C4 to
  provisional in #407 (`list_delete.rs:55`) and #408 (`consistency_observable.rs:62`); Docker-API
  denial (harness#276) is the T3 story of #438/#469/#470 (and #399's NET_ADMIN Jepsen leg);
  the no-network prior-art tax (harness#277) forced T4/T5 NEEDS-HUMAN in every one of the seven.
  Each was read correctly by the reviewer as provisional-not-defect; the fixes are upstream.
- **Working well — record as evidence, no delta.** (a) #406's §6 shows the intended lifecycle of
  sandbox-artifact NEEDS-HUMAN rows: the human re-ran the full Check on a capable box and marked
  each row **CLEARED** inline with the re-run evidence — the class retired properly instead of
  accumulating. (b) #408's adversary ran fully **execution-backed** ("none provisional": re-ran
  the pinned elle-cli jar, reproduced both live verdicts, mutated the history to prove verdict
  sensitivity, byte-diffed the committed report against the runner artifact) — the strongest
  Check in the record, showing the toolchain-provisioning chain (ensure-cargo.sh, #236, doctor
  rows) paying off where the leaf sandbox permits execution. (c) #407's iteration-2/3
  carry-forward defects were each verified fixed on the target by the adversary — the
  iteration loop converging as designed.
- **Fitness-to-purpose (V) NEEDS-HUMAN in all seven — always-human by design** (INTEGRATION.md
  §4); #408's absorbed-fault question ("the materialized fault never touched a single op — is
  this the checked-run-under-failure #329 intends?") is the model of the class: disclosed by the
  artifact itself, decided by the human, follow-up routed to the tracker (below). Structural — no
  delta, consistent with every prior review.

## Process deltas

- **Instance config (this repo): two new `pdca doctor` prerequisite rows** — `unzip (elle-cli
  jar preflight)` (`unzip -v`; the #408 consistency-run preflight hard-fails without it; the
  twice-asked v4 carry-forward, now landed) and `libfaketime (Tier-1 skew leg)`
  (`test -f "${WYRD_TIER1_SKEW_SO:-/usr/lib/x86_64-linux-gnu/faketime/libfaketime.so.1}"`; the
  #407 skew-leg bind-mount, discovered missing at sign-off). Both WARN, group `engine`, same
  posture as the docker/openssl/protoc/fdb rows: only the opt-in off-Check legs need them.
  (`pdca.toml` — after the elle-cli row, ~`pdca.toml:722-751`.) The uncommitted `java` +
  `elle-cli` rows added at the #408 sign-off are recorded here as part of the same registration
  wave and land in the same commit.
- **No spec-template / ruleset / gate / agent-skill delta warranted.** The recurring signals are
  either upstream capability gaps already filed (#261/#276/#277/#278), the unimplemented upstream
  forcing function (#263 — reinforced by the #408 unzip evidence, not re-filed), or always-human
  classes working as designed. A forced change would be worse than none.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Tracker (Wyrd, #408 §10 + adversary finding) — witnessed consistency-run under a
  client-visible / quorum-costing fault.** The #408 report's fault was fully absorbed by FDB's
  quorum (720/720 ops ok, `info: 0`), so the checked histories are observationally identical to
  healthy-cluster ones; the follow-up run must let the fault escape the tolerance envelope so the
  history itself carries it (`info > 0`). Post-0.1-alpha, alongside the real-hardware /
  long-duration campaign. → **FILED getwyrd/wyrd#573** (2026-07-16).
- **Upstream reinforcement (no new issue) — harness#263.** The #408 unzip case (a doctor-row ask
  carried forward *within* the same issue's iterations and still unlanded at sign-off) is direct
  evidence the registration must be a forcing function, not a convention. Recorded here; fold the
  case into #263 when it is implemented.
- **No routing needed for #399/#406/#438/#469/#470** — every §6/§10 signal maps onto an
  already-filed item (#261 loopback, #276 Docker API, #277 gh network, #278 infra-empty leaf,
  getwyrd/wyrd#442 FDB go/no-go).

## Still open (carried)

- Upstream harness: **#261** (loopback bind), **#276** (Docker API), **#277** (gh network),
  **#278** (infra-empty advisory), **#262** (base parser), **#263** (doctor forcing function —
  reinforced this review) — all recurred or stayed load-bearing this batch; confirm progress
  next review.
- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued, 2026-06-21) remain absent
  from the frozen index → carried.
- Prior reviews' carried items unchanged: getwyrd/wyrd#426 (shared-conformance-pin governance),
  #442 (FDB go/no-go — #407/#408 build directly on its battery; watch it record before the FDB
  default flips), #367 (first-deployment gate convergence), the #455/#256/#364/#365 tracker
  follow-ups.

## How effectiveness will be judged

- The next off-Check witnessed run (nemesis, consistency-run, or the #442 battery) should find
  its host prerequisites **preflighted by `pdca doctor`**, not discovered at sign-off — a fourth
  occurrence of the class after these rows land means the instance-side registration is not
  enough and #263 must be prioritized.
- **getwyrd/wyrd#573** should appear scheduled (post-0.1-alpha) at the next review; the #408
  report's absorbed-fault caveat stays auditable through it.
- The upstream capability items (#261/#276/#277) recurring for a third consecutive review would
  make them the dominant standing tax on Check — escalate priority upstream if so.

# Act review — 2026-07-15 — cycles considered: issue_398, issue_399, issue_406, issue_430, issue_431, issue_469, issue_470, issue_490, issue_554

> The nine frozen cycles the ledger had not yet counted (58 → 67): #469/#470 froze 2026-07-10
> alongside the FDB batch but were not in that review's scope; #399/#406 froze 07-08; #398/#430/
> #431/#490/#554 froze 07-15 and are the first batch run on **harness v0.54.0** (bumped `3f1e643`,
> 07-14; release cut 07-12 *after* upstream #277/#278/#291/#293 closed). No contribution
> disposition is re-decided.

## What the cycles' records exposed

- **DOMINANT & ACTIONABLE — the codex-reviewer sandbox denials persist *after* their upstream
  fixes closed, because this instance never adopted the new opt-in knob (4×: #430, #431, #490,
  #554 — all on v0.54.0).** In all four, the reviewer's independent `cargo xtask ci` rerun stops
  at a loopback-bind `PermissionDenied` (e.g. `list_delete_over_grpc`; #431 self-nominates it in
  §10), and `api.github.com` is unreachable, forcing the T4 closed/rejected-PR prior-art check to
  NEEDS-HUMAN — the exact symptoms of harness#261 (closed 07-09) and harness#277 (closed 07-12).
  Root cause traced this review: the harness#291 fix ships the grant as an **opt-in config key**
  — `[leaves.sandbox] network_access = true` (codex's denial is its seccomp/network layer; no
  path grant fixes it) — and this repo's `pdca.toml` carried it **commented out**. So this is an
  **instance-config adoption gap**, not an upstream regression: the one finding that meets the
  process-delta bar this review (delta applied below). Corroborating evidence: #406's original
  loopback NEEDS-HUMAN rows were all **CLEARED** by a full re-Check on the human's box (loopback
  works outside the sandbox), and #399/#469/#470's Docker/gh denials all *pre-date* the fixes
  (froze 07-08/07-10) — the earlier routes were right, the fixes just hadn't been switched on here.
- **NEW harness bug (evidence-integrity class) — lane worktree not reset between iterations, so a
  *gating* C4-ci green attested the PREVIOUS iteration's code (#554 §10).** `wyrd.pdca-wt-l1` kept
  iteration-4 state into iteration 5 (likely trigger: host standby mid-process); the reviewer
  caught it independently ("`$PDCA_TARGET` contains the preceding iteration … `patch.diff` applies
  cleanly to its `HEAD`", `check-review.md`). The strongest failure class a deterministic gate can
  have — a green certifying a tree that doesn't match `patch.diff`. Harness machinery → routed
  upstream (below).
- **RECURRING harness bug — the harness's own disk footprint false-reds gating gates (2×: #430,
  #554).** #430's gating C4-ci red was `cli_roundtrip.rs:43` panicking on `Disk quota exceeded
  (os error 122)`; #554's C4 gate failed at `dst_commit.rs` for quota headroom. The #554 sign-off
  diagnosed the cause: accumulated `../wyrd-*/target` dirs + stale lane/verify worktrees **>200 G**
  exhaust the user quota. Echoes #252 §10's "lazy worktree cleanup" (2026-07-04), whose footprint
  axis was never addressed. Quota exhaustion mid-`cargo test` yields an arbitrary failing test
  name, so the red is misattributed to the patch until a human traces it — twice in one batch.
  Harness machinery → routed upstream (below).
- **Working as designed — no delta.** #398 is the first **likely-close** (no-patch) cycle and the
  shape worked: a single §6 row asking the human to confirm the close disposition, cleanly
  confirmable at sign-off. #406 demonstrates the full-re-Check-at-sign-off path clearing every
  provisional row. #469/#470 carried their Docker/gh gaps as pre-declared T3/T5 items with the
  #442 go/no-go owner already recorded (2026-07-10 review) — nothing new owed.
- **C5 / T5 / V remain NEEDS-HUMAN by design in every cycle** (fitness-to-purpose in all nine;
  the always-human classes, INTEGRATION.md §4). The structural constant — no delta, consistent
  with every prior review.
- **Wyrd code follow-ups from §10, none a process delta (4 items: #490 ×2, #554 ×2)** — routed to
  the tracker below: buffered-PUT lease renewal; `write_new_object` commit-instant contract;
  custodian peer re-dial after degraded boot; identity-keyed fleet uniqueness.

## Process deltas

- **Gates/leaf config (this repo, applied by the human this session): `[leaves.sandbox]
  network_access = true`** (`pdca.toml:582-584`, previously commented out; verified parsing with
  an unquoted boolean and a single table declaration). Opens the codex reviewer leaf's
  socket/network layer per harness#291: loopback binds (the 4× C4-rerun blocker), `api.github.com`
  (the standing T4 prior-art tax, harness#277), and the Docker socket (harness#276/#291).
  Trade-off accepted knowingly: the grant applies to every command in that leaf (no per-domain
  scoping); filesystem confinement is retained; rootless docker remains the preferred hardening.
  The claude-side `unsandboxed_commands` key stays commented — no claude-family leaf currently
  needs a Docker-backed conformance leg.
- **No spec-template / ruleset / agent-skill delta warranted.** The two new harness findings
  (worktree reset, disk footprint) are `src/pdca_harness/**` machinery → upstream; the rest is
  working-as-designed or always-human.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Harness/driver (upstream) — lane worktree not reset between iterations; gating green can
  attest stale code (#554).** Ask: reset/re-populate `$PDCA_WORKTREE` before gates and verify the
  tree matches `patch.diff`, failing CLOSED on mismatch. → **FILED eduralph/pdca-harness#296**
  (2026-07-15, bug) — https://github.com/eduralph/pdca-harness/issues/296
- **Harness/driver (upstream) — prune/bound the harness's worktree/target footprint (#430, #554).**
  Ask: sweep lane/verify worktrees on publish/freeze, GC per-lane `target/` dirs, optional doctor
  row warning near-quota. → **FILED eduralph/pdca-harness#297** (2026-07-15, bug) —
  https://github.com/eduralph/pdca-harness/issues/297
- **Tracker (Wyrd, #490 §10) — buffered `put_object` lease renewal** (a PUT slower than the 30 s
  TTL deterministically Conflicts, cannot succeed on retry; renew on the buffered path or route
  through streaming). → **FILED getwyrd/wyrd#560** (milestone 0.1 Alpha) —
  https://github.com/getwyrd/wyrd/issues/560
- **Tracker (Wyrd, #490 §10) — `write_new_object`/`write_new_object_placed` commit-instant
  contract** (start-of-call `now` makes the present-but-expired guard arm vacuous on the helper
  paths; latent today). → **FILED getwyrd/wyrd#561** —
  https://github.com/getwyrd/wyrd/issues/561
- **Tracker (Wyrd, #554 §10) — custodian never re-dials a peer dropped at a degraded boot** (GC
  pause lasts the process lifetime; re-dial each pass so the run-loop doc's "recovered on the next
  whole-fleet pass" becomes true). → **FILED getwyrd/wyrd#562** (milestone M7) —
  https://github.com/getwyrd/wyrd/issues/562
- **Tracker (Wyrd, #554 §10) — key the fleet-uniqueness refusal on attested identity, not endpoint
  string equality** (endpoint aliasing accepted as a trust assumption at the #554 sign-off; close
  structurally at M5 step-ca). → **FILED getwyrd/wyrd#563** (milestone M5) —
  https://github.com/getwyrd/wyrd/issues/563

## Still open (carried)

- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued/handed off, 2026-06-21)
  remain absent from the frozen index → carried, out of scope.
- Result dirs **issue_250/262/263/264/265/291/367/407** exist under `results/` but are not in the
  frozen Act index → out of scope this review (same handling as prior reviews).
- Upstream closures observed this review: harness **#261, #262, #263, #276, #277, #278, #291,
  #293** all CLOSED — the adoption knob is now switched on here; effectiveness judged below.
- Prior carried items unchanged: getwyrd/wyrd#426 (shared-conformance-pin governance); #442 (FDB
  go/no-go, owns the #438–#441/#470 fitness deferral); #268 ADR-0010 `BlockReadFault` amendment;
  #356 fan-out id-map; the #367 first-deployment-gate convergence (M4 itself merged as
  getwyrd/wyrd#489 per INTEGRATION.md — confirm #367's runbook items landed with it next review).

## How effectiveness will be judged

- **The `network_access` knob is the testable delta:** the next codex-reviewed cycles should stop
  raising loopback-bind C4-rerun provisionals and gh-unreachable T4 prior-art NEEDS-HUMAN rows.
  If either recurs **with the knob active**, that is a genuine upstream defect (a #291-style
  family gap for loopback) — file it with the evidence; do not re-toggle config.
- **harness#296** should make a stale-worktree gating green impossible (fail-closed mismatch);
  watch for any reviewer grounding note of the "`$PDCA_TARGET` contains the preceding iteration"
  form — one more occurrence before the fix confirms severity, any occurrence after it means the
  fix regressed.
- **harness#297** should end quota-exhaustion gate false-reds; a third `os error 122`-class
  gating red (after #430/#554) before the fix lands makes it overdue.
- The four Wyrd follow-ups (#560–#563) should appear as scheduled/closed at their milestones —
  #560 before 0.1 Alpha ships the lease guard to users.

# Act review — 2026-07-10 — cycles considered: issue_439, issue_440, issue_441, issue_468 (FDB batch; issue_477 already recorded 07-07)

## What the cycles' records exposed

- **The dominant §6 recurrence is leaf-sandbox *capability*, not a spec/gate gap (4 of 4:
  #439, #440, #441, #468).** Each FoundationDB slice's live verification is a Docker-backed
  conformance run (`cargo xtask fdb-conformance` → single-node cluster via `docker compose`),
  and each surfaces `T3 Runtime` NEEDS-HUMAN for the *same* reason: the reviewer/adversary
  leaf sandbox denies **Docker API** access. The host is Docker-capable (`docker info` OK,
  CLI + compose present), but the socket is denied inside the sandbox, so the live leg skips
  — #440 "socket permission denied", #441 "Docker CLI/compose installed but Docker API
  permission was denied", #439/#468 same class. This is a direct sibling of the
  already-fixed **#261** (loopback-bind denial): a physical capability the leaf sandbox
  withholds, so the green cannot be earned at Check even when the operator wants it and the
  host can do it.
- **A standing per-bundle prior-art tax from the same sandbox posture (3 of 4: #439, #440,
  #441).** The codex reviewer runs `codex exec --sandbox workspace-write` with no network
  grant, so it cannot reach `api.github.com`; the closed/rejected-PR prior-art check
  (T4/T5) is forced to NEEDS-HUMAN every bundle — a mechanical check handed to the human on
  principle each time. #441 self-nominates this for Act.
- **The adversary leaf's empty artifact is ambiguous (#439).** When the codex adversary
  couldn't reach Docker it produced *no* verdict; an infra-abort reads identically to "ran,
  found nothing" (§10: "empty verdict was infra, not substance"). Cf. #330 where the same
  leaf failed with `'codex'` not found — also surfaced only as an opaque empty result.
- **What is working-as-designed and needs no delta.** The Docker-gated runtime leg is
  *pre-declared*: #440/#441/#468 each carry a `Verification posture` field with a named
  confirmer (#470), so the T3 NEEDS-HUMAN is a *declared* deferred sign-off item — exactly
  the conversion the 2026-06-21 (`Verification posture`) and 2026-07-04 (M4 endpoint-gated,
  working-as-designed) reviews intended. The deferral itself is correct; only the
  can't-run-even-when-capable capability gap is the bug.
- **Validation fitness-to-purpose is NEEDS-HUMAN in every bundle — always-human by design**
  (INTEGRATION.md §4). No delta warranted, consistent with prior reviews.

## Process deltas

- **None warranted.** Every recurring signal this review is a **leaf-sandbox harness
  capability gap**, which belongs upstream to the harness (template-vs-instance boundary),
  not to a Wyrd spec-template / ruleset / gate / agent-skill change. The deferred-runtime
  pattern is already covered by the `Verification posture` field; the prior-art gap is a
  sandbox capability, not a process rule. A forced template/gate change here would be worse
  than none.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Harness/driver (upstream) — Docker API denied in the leaf/reviewer sandbox.** Filed
  **eduralph/pdca-harness#276** (sibling of #261). Docker-gated conformance legs (FDB, TiKV,
  etcd) can't be exercised at Check even on a Docker-capable host — recurs #439/#440/#441/#468
  T3. → owner: Eduard; next step: grant scoped Docker-API access to the leaf/gate sandbox.
- **Harness/driver (upstream) — reviewer leaf has no network grant.** Filed
  **eduralph/pdca-harness#277**. `codex exec` can't reach `api.github.com`, forcing the
  closed/rejected-PR prior-art check to NEEDS-HUMAN on every bundle (#439/#440/#441 T4/T5).
  → owner: Eduard; next step: grant scoped github.com access or a read-only `gh` proxy.
- **Harness/driver (upstream) — adversary leaf empty-on-infra-failure.** Filed
  **eduralph/pdca-harness#278** (relates to #138). The advisory leaf should mark an
  infra-abort as `infra-empty` (distinct from "no findings") so §6 can label it "leaf did
  not run" and prompt a re-run (#439). → owner: Eduard; next step: leaf output-contract delta.
- **Already routed elsewhere (no action here).** The planner-vs-harness gaps this batch
  surfaced — a `Test file` that can't earn per-fix RED, a vacuous `#![cfg(madsim)]` test, a
  private-binary symbol — are covered by upstream **#275** + instance-side
  **getwyrd/wyrd-pdca#104**; wave-base / agent-drift by **#273 / #274**; the C4-verify
  structural-red wording is tracked (noted in #468). Recorded so they are not re-filed.
- **Already tracked (project tracker) — FDB operator-fitness / go-no-go.** #440/#441 leave
  "is compiled-and-selected FDB support without a locally reproduced live Docker round trip
  sufficient?" as an always-human sign-off call. This is **not** a loose Act item: the
  production-fitness decision is owned by **getwyrd/wyrd#442** (release-gating "FDB go/no-go:
  fault + contention battery against `metadata-fdb`, then flip the production default"), which
  depends on #438–#441, reuses #257's harness, and names #470 as the live-container confirmer.
  No PDCA delta; recorded here only so the deferral is cross-linked to its existing owner
  rather than carried untracked. → next step: nothing for Act; the go/no-go verdict lands under
  #442. Watch that it records before the FDB default is flipped.

## How effectiveness will be judged

- Once **#276/#277** land, the next Docker-gated / prior-art cycles should stop raising T3 and
  T4/T5 as *capability-forced* NEEDS-HUMAN — they should either earn their green at Check or
  reduce to a genuine judgment call. Watch the next ~5 backend-conformance cycles.
- **#278** should convert the next infra-aborted advisory leaf into an explicit "leaf did not
  run" row rather than a silent empty pass.
- The #470 live-FDB confirmer should appear as run-green (or an explicit "still deferred") at
  the next review, keeping the deferral auditable.

# Act review — 2026-07-07 — cycles considered: issue_257, issue_405, issue_454, issue_455, issue_458

> The five cycles that froze since the 2026-07-04 (cont.) review (which covered 255/256/258/364/365/366).
> Four (405/454/455/458) are the **M4 closed-write-path / S3-gateway / registration** batch just recorded
> (commit `655e8fa`, "record completed bundles 454, 455, 458 (M4 closed write path)"); #257 is the
> redb→TiKV "Option-B" swap slice that also froze 2026-07-06. issue_115 (ACCEPTED) and issue_153
> (discontinued) remain absent from the frozen index → carried, out of scope; the result dirs
> issue_262/263/264/265/291 exist under `results/` but are **not** yet in the frozen Act index → out of
> scope this review (same handling as #204/#207 on 2026-06-23). No contribution disposition is re-decided.

## What the cycles' records exposed

- **NEW & RECURRING (actionable) — the reviewer/gate leaf sandbox cannot bind a loopback socket, so a
  whole class of loopback-gRPC runtime tests cannot earn an independent red→green at Check and always
  defers to a socket-capable host (4× this batch: #405, #454, #455, #458).** In every one the named
  runtime test panics before its assertion because `TcpListener::bind("127.0.0.1:0")` returns
  `Operation not permitted` / `PermissionDenied`: #405 `consistency_observable.rs:49` (C4 provisional,
  T3 "run on a host that permits local listeners", `:38,:75`); #454 `s3_gateway_cluster.rs:54,:115` (C4
  gRPC S3 red→green + T3 provisional); #455 `closed_write_path.rs:83` (C2, C4, T3 all provisional — and
  its own §10 flags the recurrence "recurs in C2/C4/T3"); #458 `advertise_addr_registration.rs:30`
  (C2, C4, T3). Two things make this a **harness route, not a PDCA delta**: (a) the reviewer skill
  already classifies each as *provisional-not-defect* (the compile/unit/fmt legs pass; the gate fail is
  read as an environment caveat with runnable steps for a capable host, not a blocking C4 FAIL) — the
  same generalisation the cargo-not-found / stale-target caveats produced, so **no reviewer-skill delta**
  is owed; (b) unlike the M4 endpoint-gated TiKV legs (252/253/254) — which **skip cleanly** via
  `WYRD_TIKV_PD_ENDPOINTS`, so the `Verification posture` field pre-declares them — these **hard-fail on
  bind**, so a brief-template pre-declaration would *not* make them runnable at Check. The load-bearing
  gap is a leaf-sandbox **capability** (loopback networking), which is `src/pdca_harness/**` machinery →
  routes **upstream** (below), in the same class as the closed `ensure-cargo.sh` and the zig-cc gate-host
  items. **No spec/ruleset/gate/skill delta.**
- **RECURRING (harness bug, reinforces eduralph/pdca-harness#235) — the publish/C4-verify base parser
  mis-resolves the base again (#454; earlier #252; adjacent #257).** #454 §10 records the
  `_brief_base`/`_clean_ref` "backtick span wins over first token" rule taking the FIRST backtick span
  *anywhere* after `@`, so a backticked branch name in a **trailing prose aside** ("not on `main`")
  hijacked the base → resolved `origin/main` instead of `feat/m4-production-metadata-backend`,
  false-failing `C4-verify` ("patch does not apply — stale") and would misdirect publish's PR base. This
  is the same root bug already routed as **harness#235** (whose #252 case was the mirror direction —
  "main (feature branch `feat/…`)" resolving to the feature branch), now recurring in the opposite
  direction. #257's non-gating `C4-verify` "stale base — patch does not apply" caveat sits on the same
  base/ordering axis (adjacent, plausibly a genuine rebase-needed rather than the parser). The recurrence
  confirms harness#235 is **overdue** and adds a concrete test case (backtick in trailing prose beating
  the `@`-token; fix = anchor the parse to the token immediately after `@`). Reinforces the existing
  upstream route — **no new delta**.
- **#257 Option-B off-Check evidence + the DST/#264 simulator-fidelity axis — pre-declared
  Verification-posture working as designed, no delta.** #257's binding correctness evidence for the
  redb→TiKV swap deliberately lives **off-Check** on a privileged ≥3-replica TiKV cluster (four-leg
  real-cut/no-op/mutated-re-check/restored flips), while the at-Check gate certifies only
  routing/arithmetic/coverage and the DST seed is redb-only by design — all surfaced as *pre-declared*
  C2/C4/C5/T5/V sign-off items, none as a surprise. This is the same deferred-≠-unbuilt conversion the
  `Verification posture` field exists to produce, converging (like #256/#364/#365/#366) on the #367
  first-deployment gate and the always-human #264 fidelity ratification. **Working as designed — no delta.**
- **C5 / T5 / V remain NEEDS-HUMAN by design in every cycle.** Fitness-to-purpose in all five; T5 in
  257/405; C5 in 257. The always-human classes (INTEGRATION.md §4) — the structural constant, not a new
  pattern. The digest's "2× t3 runtime" / "2× validation — human sign-off must decide" are the
  loopback-bind batch (405/454/455/458) surfacing through the C2/C4/T3 rows, already accounted above.
  **No delta warranted** — consistent with every prior review.
- **Single-cycle §10 nit, not recurring — routed, not a delta.** #455: add a **killed/unreachable-D-server**
  fault scenario to `closed_write_path` (the slice proves reachable-fragment-loss only; the brief asked
  for killed-D-server backlog behaviour). This is tied to the human's own #455 sign-off scope call
  (whether reachable-fragment-loss closes #455 or a further iteration is owed) — routes as a Wyrd tracker
  follow-up. 1×; does not meet the spec/ruleset/gate/skill bar.

## Process deltas

- **No spec-template / ruleset / gate / agent-skill delta APPLIED in-band this review.** The one new
  recurring finding (loopback-bind unavailable in the leaf sandbox) is a harness **capability** gap upstream
  of this repo, and the reviewer skill already defers it correctly — a brief-template pre-declaration would
  not make the tests runnable, so it would be motion without effect. The base-parser recurrence reinforces an
  already-open upstream item. The always-human classes (V/C5/T5) and the Option-B/#367/#264 deferrals are
  structural / working-as-designed.
- **One process improvement identified but NOT implemented in-band (routed for later, per human direction):
  a doctor-registration forcing function for new dependencies.** The M4 backend chain kept introducing host
  prerequisites that were registered in `pdca doctor` only *reactively* — docker/openssl added after they
  false-failed gates #252-254 (getwyrd/wyrd-pdca#96), and `protoc` for the etcd leg (#365, `Cargo.toml:110`)
  never registered at all. The brief template only *softly* asks to "seed the render's `[[doctor.checks]]`
  where you can" (`templates/brief.md.tpl` `External dependencies`). Making that a forcing function (mandatory
  doctor row + builder proposes it + reviewer flags an unregistered dep + optional `doctor` reconcile
  mechanism) spans template-provided artifacts (brief template, `agents/*.md`, the doctor schema/mechanism)
  → it is a scheduled implementation task, **filed rather than applied here** (below). A candidate patch was
  drafted this session and reverted at the human's direction — implementation is done later.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Harness/driver issue (upstream template) — the reviewer/gate leaf sandbox must permit loopback
  (`127.0.0.1`) socket binds so gRPC/loopback runtime tests earn a real red→green at Check (#405, #454,
  #455, #458).** Today `TcpListener::bind("127.0.0.1:0")` returns `Operation not permitted` in the leaf
  sandbox, so C2/C4/T3 for the whole M4 loopback-gRPC test class (S3 gateway, closed write path,
  advertise/registration, consistency-observable) can only ever be *provisional* at Check and lean on a
  hand run on a socket-capable host. Ask: allow loopback binds in the leaf/gate/advisory sandbox profile
  (or provide a documented socket-capable gate lane). `src/pdca_harness/**` sandbox profile → routes
  **upstream to the template**. → **FILED eduralph/pdca-harness#261** (2026-07-07, label `bug`);
  confirm progress next review.
- **Harness/driver issue (upstream) — base-parser recurrence of a CLOSED issue.** #454's `_clean_ref`
  mis-resolution (a backtick span in trailing prose beating the `@`-token → wrong base, false `C4-verify`
  stale-fail, mis-directed publish PR base) is a second occurrence of harness#235 **in the opposite
  direction** — and #235 is **CLOSED COMPLETED** (2026-07-04), so its fix special-cased the *parenthetical*
  form and left this bare-backtick-span case open. Fix: anchor the parse to the token immediately after
  `@`, never let a backtick span elsewhere in the base string win (both directions), + add the #454 case.
  → **FILED eduralph/pdca-harness#262** (2026-07-07, label `bug`, references #235); confirm progress next
  review.
- **Harness/driver enhancement (upstream template) — doctor-registration forcing function for new
  dependencies.** When a change introduces a dependency a human must install/provide (build tool, system
  lib, runtime service, capability), the system must REGISTER it — list it in `pdca doctor` with an install
  hint and prompt the human — instead of letting it surface as a cryptic build failure (docker/openssl
  #252-254 registered reactively; `protoc` #365 never registered). Scope (implementation later): mandatory
  registration in the brief template `External dependencies` field; builder proposes the `[[doctor.checks]]`
  row for a discovered dep; reviewer flags an unregistered dep NEEDS-HUMAN; optional `pdca doctor` reconcile
  mechanism. Template/agents/doctor-schema = template-provided → routes **upstream**. → **FILED
  eduralph/pdca-harness#263** (2026-07-07, label `enhancement`; downstream instance follow-up noted there:
  register `protoc` in this repo's `pdca.toml` once the convention lands). Not implemented in-band.
- **Tracker (Wyrd, #455 §10) — add a killed/unreachable-D-server fault scenario to `closed_write_path`.**
  The slice proves reachable-fragment-loss only; the brief asked for killed-D-server backlog behaviour, so
  broader fault coverage is later hardening and is coupled to the human's #455 sign-off scope decision.
  → owner: Eduard; next step: file against getwyrd/wyrd (M4 closed write path) if the human's #455 sign-off
  keeps it as a follow-up rather than a re-iteration; record id next review.

## Still open (carried)

- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued/handed off, 2026-06-21) still
  have not had an Act review and remain absent from this index. → next Act review, if still in scope.
- From 2026-07-04: design issue **getwyrd/wyrd#426** (shared-conformance-pin governance, #419/#254/#261)
  and upstream harness items **eduralph/pdca-harness#235** (fail-closed worktree isolation + base parser,
  CLOSED — its base-parser residual now filed as **#262** from #454) / **#236** (zig-cc-shimmed gate host)
  should show progress next review; the new **#261** (leaf-sandbox loopback-bind) should too;
  **#367** (first-deployment gate) remains the convergence point for the deferred live greens of
  #256/#364/#365/#366 **and now #257** — confirm it lands or is explicitly still deferred.
- Prior reviews' carried items: `pdca doctor` docker+openssl rows (getwyrd/wyrd-pdca#96); the closed
  `ensure-cargo.sh` cargo-not-found fix; the upstream `run-verify.sh` bespoke-env/rename run-hook item
  (2026-07-04 cont.); harness#120/#121; getwyrd/wyrd#242/#243 + doc #244; #268 ADR-0010 `BlockReadFault`
  amendment; #356 fan-out id-map enhancement; the #256 gateway/custodian process-role tracking issue.

## How effectiveness will be judged

- WATCH the next ~5 cycles for **another loopback-bind-denied deferral**: once the upstream sandbox
  capability lands, the M4 loopback-gRPC tests (closed write path, S3 gateway, registration,
  consistency-observable) should earn a real automated red→green at Check instead of a provisional
  human-run caveat; if the denial recurs before the fix, the routed harness item is overdue. A fifth
  occurrence (after 405/454/455/458) confirms this is now the dominant Check-time verification gap for M4.
- WATCH for **another base-parser mis-resolution**: a third occurrence (after #252, #454) makes
  harness#235 overdue, and the fix must be confirmed to cover *both* directions (prose-aside backtick and
  parenthetical-branch).
- The deferred live greens (#256/#364/#365/#366/**#257**) should converge on a real **#367** run — the
  next review should see each off-Check observation either landed at #367 or explicitly still deferred, so
  the deferral chain stays auditable.

# Act review — 2026-07-04 (cont.) — cycles considered: issue_255, issue_256, issue_258, issue_364, issue_365, issue_366

> The six cycles that froze after the earlier 2026-07-04 entry (which covered 252/253/254/285/286/
> 290/347/348/349/350/419). These six are the **M4 "first-deployment" chain**: #255 server redb/TiKV
> config selection, #256 small-multi-node deploy topology, #258 the DST second-impl pin, #364 the S3
> gateway floor, #365 the etcd Coordination backend, #366 the custodian/reconstruction rebuild that
> consumes #365. This entry does not re-open the earlier same-day deltas/routes. issue_115 (ACCEPTED)
> and issue_153 (discontinued) remain absent from the frozen index → carried, out of scope. No
> contribution disposition is re-decided.

## What the cycles' records exposed

- **NEW & RECURRING (actionable) — `run-verify.sh` / the non-gating `C4-verify` gate cannot run a
  crate that needs a bespoke test environment, so it reports a *bogus* "RED with fix applied" FAIL
  (2× this batch: #258 madsim, #366 new-crate rename — and #366 records it "recurring since iter-3").**
  `run-verify.sh` runs a plain `cargo test`. When the bundle's test only exists under a special
  invocation, that runner sees zero tests / fails to build and emits a red the patch did not cause:
  #258's DST tests are `#![cfg(madsim)]` (`concurrency.rs:34`) and compile to nothing without
  `--cfg madsim` (which only `cargo xtask dst` sets), so `C4-verify` false-failed while the **gating**
  `C4-ci` ran the same suite green under `--cfg madsim`×50 seeds (`SUMMARY.md:47-65`; both advisories
  reproduced green by hand with `RUSTFLAGS='--cfg madsim'`); #366's `git mv` into a new crate broke
  `run-verify`'s pathspec so it "cannot handle new-crate renames … forced accepting a reasoned rather
  than observed red." In every case the gating `C4-ci` carried the real red→green and the reviewer
  skill correctly read the `C4-verify` fail as a **posture/tooling mismatch, not a patch defect** (the
  2026-06-22 stale-/unreadable-target caveat generalised to cover it) — so nothing wrong shipped. But
  this is now a recurring **harness** limitation that repeatedly denies madsim-gated / crate-renaming
  bundles an automated green-with-fix and leans the whole verdict on `C4-ci` + hand runs. `run-verify.sh`
  is harness machinery (`src/pdca_harness/**`) → routes **upstream**; the recurrence promotes it from
  a one-off §10 nit to a filed item (below). Not a PDCA spec/ruleset/gate/skill delta.
- **The DST / simulator "second-implementation" fidelity question is the always-human #264 axis — now
  recurring across #258 AND #365, working as a *pre-declared* sign-off item, no delta.** Both slices
  pin a trait by building a deterministic **model** as the second implementation — #258 a
  `SimTikvMetadataStore` (pessimistic-lock-at-prewrite, `support/mod.rs:404-462`), #365 a
  madsim-etcd-client simulator — and in both the C5/T5 crux is identical: is the deterministic
  simulator proof an accepted stand-in for real distributed correctness (2PC/TSO interleavings; real
  etcd), or must a real-backend green precede shipping? This is the explicitly-open #264 judgment the
  briefs *pre-declare* (0015:798-801), so it lands as a ratification item, not a surprise C5/T5 — the
  `Verification posture` + `Production reach` fields doing their job on the fidelity axis. Always-human
  (INTEGRATION.md §4) — **no delta**.
- **The off-Check live-deployment green converges on #367 (the first-deployment gate) across four of
  the six (#256, #364, #365, #366) — Verification posture working as designed; #367 is the tracked
  convergence dependency, not a delta.** Each slice builds a piece whose *live* proof (docker bring-up
  #256; public-TLS S3 listener #364; real-etcd conformance #365; live Prometheus/OTLP exporter #366) is
  deliberately deferred to the #367 day-one runbook gate. All surfaced as **pre-declared** V items, none
  as surprise C2/C4. Confirmed #367 is OPEN ("Define the first-deployment gate — the blueprint's day-one
  runbook, executable end to end"). This is exactly the deferred-≠-unbuilt conversion the fields exist to
  produce (each names what IS exercised at Check — redb CI path, in-process read-back, plaintext loopback,
  the docker-compose `config` parse). **No delta** — carried as the #367 convergence watch.
- **A new pre-1.0 production dependency needing the ADR-0003 audit recurs — #365's `etcd-client 0.14`
  echoes the `tikv-client 0.4` chain (252/253/255).** `store.rs:207` dials `Client::connect(endpoints,
  None)` (no TLS/auth) and `etcd-client` enters the production feature graph (`Cargo.toml:101`); like
  tikv-client it owes the ADR-0003 three-test audit + `deny.toml` allowlist + a TLS/auth posture before
  production exposure. This is the standing always-human governance item at each M4-backend sign-off, not
  a process pattern to fix — routes as a tracked follow-up (below), no delta.
- **C5 / T5 / V remain NEEDS-HUMAN by design in every cycle.** Fitness-to-purpose in all six; T5 in
  256/258/364/365/366; C5 in 258/365/366. The always-human classes (INTEGRATION.md §4) — the structural
  constant, not a new pattern. **No delta warranted** — consistent with every prior review.
- **Single-cycle §10 nits, none recurring — routed, not deltas.** #256 gateway/custodian process-role
  tracking issue (confirm/file) + `SMALL_MULTI_NODE_ENDPOINTS` D-server-port readiness gap (a
  crash-looping `dserver*` still prints success) + the `xtask` self-scan / D-server-count sizing calls;
  #364 no in-tree `wyrd s3` client / smoke harness (live sign-off fell back to the in-suite real-SDK
  test because `aws` CLI was absent). Each is 1×; none meets the spec/ruleset/gate/skill bar.

## Process deltas

- **No spec-template / ruleset / gate / agent-skill delta warranted this review.** The `Verification
  posture` + `Production reach` fields are converting the M4 chain's deferred greens and the DST/etcd
  simulator-fidelity questions into pre-declared sign-off items as designed; the always-human classes
  (V/C5/T5) are structural; the one new recurring finding (`run-verify.sh` bespoke-env / rename
  limitation) is **harness machinery** upstream of this repo, not a PDCA spec/ruleset/gate/skill change.
  A forced delta here would be worse than none.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Harness/driver issue (upstream template) — `run-verify.sh` (C4-verify) must handle bespoke-env
  crates and crate renames instead of emitting a bogus "RED with fix applied" (#258, #366; #366 says
  recurring since iter-3).** Give the per-fix runner a per-repo/per-crate **run hook** (a parameter or
  alternate validation script) so a `--cfg madsim` / `cargo xtask dst` bundle earns a real automated
  green-with-fix, and teach it the **`git mv`-into-new-crate** case so a renamed test path does not break
  its pathspec. Until then, madsim-gated and crate-renaming bundles rest entirely on the gating `C4-ci` +
  a hand run. `src/pdca_harness/**` → routes **upstream to the template**. → owner: Eduard; next step:
  file against eduralph/pdca-harness when bumping the harness; record the id next review.
- **Tracker (Wyrd, #256) — confirm-or-file the gateway/custodian process-role tracking issue.** The
  brief flags this role as likely UNTRACKED and asks Act to confirm it exists (believed to, unconfirmed);
  a tracker search here did not surface it. → owner: Eduard; next step: search getwyrd/wyrd and file
  (milestone M4) if absent; record id next review.
- **Tracker (Wyrd, #256 §10) — small-multi-node smoke check false-greens on a crashed D server.**
  `SMALL_MULTI_NODE_ENDPOINTS` (`xtask/src/main.rs`) waits only on etcd/PD/TiKV, not the D-server ports,
  so a crash-looping `dserver*` still prints success; add the D-server ports to the readiness wait. →
  owner: Eduard; next step: file against getwyrd/wyrd (M4 deploy); record id next review.
- **Tracker (Wyrd, #364 §10) — no in-tree S3 client / smoke-test harness.** Live sign-off had to fall
  back to the in-suite real-SDK test because the `aws` CLI was absent and no `wyrd s3` client subcommand
  exists, so a signed PUT/GET/DELETE over the wire could not be driven by hand — a gap #367's day-one
  runbook will need closed. → owner: Eduard; next step: file against getwyrd/wyrd (M4 S3); record id next
  review.
- **Tracker/governance (Wyrd, #365 §10) — `etcd-client 0.14` ADR-0003 audit + TLS/auth posture.**
  Accepted as this slice's posture but owed before production etcd exposure: the ADR-0003 three-test
  audit + `deny.toml` allowlist + real TLS/auth over `Client::connect(endpoints, None)` (`store.rs:207`).
  Companion to the standing `tikv-client 0.4` audit (INTEGRATION §4). → owner: Eduard; next step: file
  against getwyrd/wyrd (M4); record id next review.
- **#367 runbook qualifications carried from #366 §10 (into the #367 gate, not a delta):** the day-one
  runbook must state that `reconstruction_data_loss` does NOT fire on node death until #365 membership
  lands (watch `reconstruction_unreachable` as the dead-node proxy), and that which gauge signals a kill
  is capacity-conditional (spare capacity → `under_replicated` rise→zero; bare exactly-n → lands on
  `reconstruction_repair_blocked`). → owner: Eduard; fold into #367 when authored.

## Still open (carried)

- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued/handed off, 2026-06-21) still
  have not had an Act review and remain absent from this index. → next Act review, if still in scope.
- From the earlier 2026-07-04 entry: the design issue **getwyrd/wyrd#426** (may an executable
  conformance pin be frozen into the SHARED multi-backend suite before its decision is ratified — the
  #419/#254/#261 axis) and the two upstream harness items **eduralph/pdca-harness#235** (fail-closed
  worktree isolation) / **#236** (zig-cc-shimmed gate host) should show progress next review.
- **#367** (first-deployment gate, OPEN) is the convergence point for the deferred live greens of
  #256/#364/#365/#366 — confirm it lands (or is explicitly still deferred) at the next review.
- Prior reviews' carried items: `pdca doctor` docker+openssl rows (getwyrd/wyrd-pdca#96); the closed
  `ensure-cargo.sh` cargo-not-found fix; harness#120/#121; getwyrd/wyrd#242/#243 + doc #244; #268
  ADR-0010 `BlockReadFault` amendment; #356 fan-out id-map enhancement.

## How effectiveness will be judged

- WATCH the next ~5 cycles for **another `run-verify.sh` bogus-red** on a bespoke-env crate (madsim,
  `cargo xtask dst`, feature-gated) or a crate rename: if it recurs after the upstream run-hook lands,
  the route was right; if it recurs before, the routed harness item is overdue. A third occurrence
  (after #258/#366) confirms the promotion from watch to action was warranted.
- The four deferred live greens should converge on a real **#367** run — the next review should see
  #256/#364/#365/#366's off-Check observations either landed at #367 or explicitly still deferred, so the
  deferral chain stays auditable rather than silently dropping.
- The DST/etcd simulator-fidelity axis (#264) should keep landing as a *pre-declared* ratification item,
  not a surprise C5/T5; if a future second-impl slice raises it as a surprise, the `Production reach`
  field needs a fidelity sub-field.
- The routed follow-ups (upstream run-hook; the four Wyrd tracker items) should appear as tracker/issue
  ids (or an explicit "still deferred") at the next review.

# Act review — 2026-07-04 — cycles considered: issue_252, issue_253, issue_254, issue_285, issue_286, issue_290, issue_347, issue_348, issue_349, issue_350, issue_419

> Considers the eleven cycles that froze since the 2026-07-01 review. Six of them
> (285/286/290/347/349/350) were swept into the ledger on 2026-07-02 (`.act-reviewed` 30→36,
> commit `1cafaec` — "no act-log.md entry yet; pending an act-log delta"); the newest five
> (252/253/254/348/419) were swept into the working-tree ledger since. **This entry is that
> deferred narrative**, over all eleven. issue_115 (ACCEPTED) and issue_153 (discontinued)
> remain absent from the frozen index → still out of scope, carried. No disposition is re-decided.

## What the cycles' records exposed

- **The toolchain-absent gate failure recurred (4×: #330, #348, #350, #252) — AND its 2026-07-01
  upstream route has already been acted on. Record as evidence + one residual provisioning gap.**
  The dominant recurring signal (ledger + digest "3× C4 … FAILED — cargo: not found") is that the
  Do/gate subprocess inherited a bare `PATH` without `~/.cargo/bin`, so `C4-ci` false-failed as
  `exec: cargo: not found` (#348 `check-gates.json:37`; #330), the `cc`→`zig cc` shim rejected a
  bench-only native-C dep (#350), and cargo-deny/cargo-machete/pkg-config/libssl-dev were absent
  (#350, #252). Crucially the harness fix this chain **routed upstream on 2026-07-01 has landed** —
  `d3f0452 chore(engine): resolve cargo under a bare PATH for the gate subprocess` adds
  `engine/lib/ensure-cargo.sh` (sources rustup's env when cargo is off `PATH`), which `engine/xtask.sh`
  + `run-verify.sh` call before first cargo use. So the `cargo: not found` root cause is **closed**;
  the reviewer skill again correctly read every such fail as a "toolchain/target-state caveat, not a
  patch defect," not a blocking C4 FAIL (#348/#350 §6). The **residual** is host *provisioning* for the
  M4 TiKV leg (docker + pkg-config + libssl-dev), which the doctor never preflighted — the one item
  that meets the process-delta bar this review (below).
- **The `Verification posture` field is doing its job across the whole M4/TiKV chain (252/253/254) —
  record as evidence, no new delta.** Every M4 slice's red is **endpoint-gated** (skips without
  `WYRD_TIKV_PD_ENDPOINTS`/docker TiKV), so `C4-verify` "fails" as a *designed, non-gating* artifact —
  and in all three it surfaced as a **pre-declared** sign-off item, explicitly "NOT a real regression …
  do not read it as a blocking verification failure" (#254 §6 C4; #253 §6 C4; #252 §6 T3), tracked to
  the #146 deferred-posture sign-off convention and now to the #91 C4-verify base caveat. This is
  exactly the surprise-C2/C4 → declared-item conversion the 2026-06-21/06-22 deltas exist to produce.
  Working as designed — **no delta**.
- **C5 / T5 / V remain NEEDS-HUMAN by design in every cycle.** Fitness-to-purpose in all eleven; T5
  judgment in 252/253/254/348/349/350/419; C5 in 349/419. These are the always-human classes
  (INTEGRATION.md §4) — the digest (3× T5, 2× C5, 2× V, 2× "decision owed: confirm") is that
  structural constant, not a new pattern. **No delta warranted** — consistent with all prior reviews.
- **NEW (design/governance, #419+#254) — an executable conformance pin was frozen into the SHARED,
  multi-backend suite before the decision it encodes was ratified.** #419 lands
  `contract_read_after_commit` / `contract_scan_is_consistent_cut` into
  `crates/metadata-conformance/src/lib.rs`, encoding #261's read-consistency semantics — but #261 is
  **open/unratified** (proposal 0015 still lists it under §Open questions, no ADR; #419 §6 V), and #254
  *inherits the frozen suite unchanged* for TiKV. Whether a shared, governing, multi-backend pin may be
  frozen ahead of the governed decision is a genuine architecture/governance question, not a code fix —
  routes as a design issue (below), not a process delta.
- **Worktree isolation silently fell back to in-place, mutating the human's primary checkout (#252) —
  harness machinery, partially addressed upstream, residual routes.** `publish._clean_ref` preferred a
  backticked span over the first token, so a brief base of "main (feature branch `feat/…`)" resolved to
  the feature branch → nonexistent ref → silent in-place fallback (Do + C4 ran in `../wyrd`), with no
  per-gate record of which tree ran and no persisted test stdout to attribute the exit-101 red (#252
  §10 ×4). The recent **milestone integration-branch convention** work (`65be7a2`, `16804fd` #91,
  `9789ff8` #93 — run-verify base now follows the brief's integration branch) addresses the base-resolution
  axis; the residual (fail-CLOSED instead of silent in-place; the `_clean_ref` token-vs-parenthetical
  parser; persisting gate stdout) is `src/pdca_harness/**` machinery → routes upstream.
- **Single-cycle §10 nits, none recurring — noted, not deltas.** #285 rs(k,0) hard-read-error fitness
  (in ledger, one-off V); #253 stale "conformance suite" log line at `xtask/src/main.rs:183`; #254
  `SCAN_CAP` product-visibility + caller-side audit-signal calls; #350 unfenced `pub backfill::reconcile`
  entrypoint; #290 dropped read-path preallocation. Each is 1×; none meets the spec/ruleset/gate/skill bar.

## Process deltas

- **Instance config (this repo): two active `pdca doctor` prerequisite rows for the M4 TiKV leg** —
  `docker info` and `pkg-config --exists openssl` (both `level = "WARN"`, group `engine`). The M4 chain
  (252/253/254, with #256/#258 still to come) repeatedly needs Docker + pkg-config + libssl-dev for the
  on-demand `cargo xtask tikv-conformance` path (tikv-client 0.4 → native-tls → openssl-sys), and #252
  §10 explicitly asked to add both to `pdca doctor`; absent them, the runner even mis-retried a
  deterministic OpenSSL build failure 5× as "TiKV may still be bootstrapping." These are INSTANCE
  prerequisites (this repo's config values), not harness machinery, so they land here — as WARN, since
  the default feature-off `cargo xtask ci` needs neither.   (`pdca.toml` — new active `[[doctor.checks]]`
  rows after the commented examples, ~`pdca.toml:446-465`) — tracked as **getwyrd/wyrd-pdca#96**
  (also covers adding the same prerequisites to the CI workflow that runs the TiKV leg).
- **No spec-template / ruleset / gate / agent-skill delta warranted.** The `cargo: not found` root cause
  is closed upstream (`ensure-cargo.sh`); the `Verification posture` field converts the M4 endpoint-gated
  reds to declared items as designed; the always-human classes are structural. A forced change would be
  worse than none.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Design issue (governance, #419/#254/#261) — may an executable conformance pin be frozen into the
  SHARED multi-backend suite before its decision is ratified into a governed doc?** #419 froze #261's
  read-consistency semantics into `crates/metadata-conformance/src/lib.rs` (inherited unchanged by #254's
  TiKV backend) while #261 is still open and proposal 0015 lists it under §Open questions. This needs a
  governance/architecture decision (ratify #261 first? allow provisional pins with a marker? gate shared
  pins on ratification?), not a code change. → **FILED getwyrd/wyrd#426** (milestone M4 — Production
  metadata backend, 2026-07-04); do NOT author a brief here — governance decision first.
- **Harness/driver issue (upstream template) — worktree isolation must fail CLOSED, not silently fall
  back to in-place (#252).** Residual after the #90/#91/#93 integration-branch-convention work: (a)
  `publish._clean_ref` should take the token before a parenthetical, not a backticked span, so a base of
  "main (feature branch `feat/…`)" resolves to `main`; (b) a nonexistent/unresolvable base must abort the
  beat, never short-circuit to mutating the operator's primary checkout; (c) persist each gate's test
  stdout into the bundle and record which tree each gate ran in. `src/pdca_harness/**` + publish parser →
  routes **upstream to the template**. → **FILED eduralph/pdca-harness#235** (2026-07-04).
- **Harness/driver issue (upstream, #350) — the Wyrd gate host should not be a `zig cc`-shimmed /
  ephemeral toolchain.** `cc`→`zig cc` (`~/.local/bin/cc` → a `/tmp/pyzig` venv) made C4-ci false-fail on
  a bench-only native-C dep, and cargo-deny/cargo-machete were absent; with a real `cc` + the two CLIs the
  gate passes (regenerated via `pdca gates 350`). Companion to the closed `ensure-cargo.sh` fix: provision
  the gate host with a real `cc` and the deny/machete CLIs (or scope `--all-targets` off bench-only C
  deps). → **FILED eduralph/pdca-harness#236** (2026-07-04).
- **Tracker (Wyrd, one-off §10 nits) — file if/when the owning file is next touched:** #253 stale log
  line `xtask/src/main.rs:183` (says "conformance suite" though `contention` also runs now); #350 unfenced
  `pub backfill::reconcile`; #290 read-path preallocation follow-up. Minor; not standalone-issue-worthy
  unless they recur. → owner: Eduard; fold in on next touch.

## Still open (carried)

- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued/handed off, 2026-06-21) still have
  not had an Act review and remain absent from this index. → next Act review, if still in scope.
- Prior reviews' routed items to confirm at the next review: the Wyrd `cargo doc`/rustdoc-deny gate step
  and `tier1-disk-faults.yml` sudo fix (2026-06-25); the upstream leaf-env-loading item — **closed** by
  `d3f0452` (`ensure-cargo.sh`); harness#120 target-pin / #121 reviewer-Basis; getwyrd/wyrd#242/#243
  design issues + doc #244; #268 ADR-0010 `BlockReadFault` amendment; #356 fan-out id-map enhancement.

## How effectiveness will be judged

- WATCH the next ~5 cycles for **any recurrence of a toolchain-absent / provisioning gate failure** after
  `ensure-cargo.sh` + the two new doctor rows: if `cargo: not found` recurs, the upstream fix regressed;
  if a *TiKV-leg* provisioning miss recurs, the doctor rows should now have preflight-warned it (so the
  miss is operator error, not a silent trap). A silent in-place fallback recurring makes the fail-closed
  harness route overdue.
- The design issue (#419/#261 shared-conformance-pin governance) and the two upstream harness items should
  appear as a scheduled discussion / tracker ids (or explicit "still deferred") at the next review.
- The routed-work-becomes-merged-PDCA-cycle loop should continue.

# Act review — 2026-07-03 — cycles considered: issue_252, issue_253

> A targeted entry, not a periodic sweep: it records one cross-cycle insight surfaced by the
> post-merge Codex review of the M4.1/M4.2 slices (getwyrd/wyrd#421, #422). No contribution
> disposition is re-decided; #422's gap is fixed in getwyrd/wyrd#423.

## What the cycles' records exposed

- **A brief's embedded "Verified backend facts" can launder a wrong assumption into ground
  truth — worse than no fact at all.** #253's brief (`results/issue_253/brief.md`) carried a
  *Verified backend facts* block to spare Do re-deriving tikv-client behaviour. One fact —
  "a pessimistic `put`/`delete` buffers locally, no write-conflict" — was **wrong**
  (tikv-client 0.4.0's `put`/`delete` eagerly `pessimistic_lock(...)` before buffering). Do
  took it as settled, wrote `commit()`'s put/delete arms to return `Err` on that basis, **and
  the contention test it wrote inherited the same blind spot** — the race exercised only the
  `get_for_update`/`commit` path, never a put-only conflict. Every gate was green (the
  endpoint-gated TiKV tests skip under `C4-*`, and the live-TiKV run only covered the modelled
  path), so the defect surfaced only at the post-merge Codex review (P2 on #422 → fixed in
  #423, which adds `put_only_write_race` and proves red→green on live TiKV). The failure mode
  is specific to the *authority* of a "Verified" label: it **suppresses** Do's own source
  check and shapes the regression test to the wrong model, so the test cannot catch it. This
  differs from an ordinary spec error — the planner's confidence became Do's ground truth with
  no re-derivation step in between.

## Process deltas

- Spec template / planner: any **"verified fact" a brief embeds must carry its source** (the
  dependency `path:line`, or a reproducible one-line check) OR be marked *assumption — confirm
  at build*. An **uncited** "verified" fact is a claim Do must re-check, not ground truth — the
  label must never substitute for the citation.   (`templates/brief.md.tpl` — require a source
  on any facts/assumptions a brief asserts; `.claude/agents/planner.md`)
- Test-design (Do) + reviewer: a property/contention test must exercise **each code path that
  implements the property**, not one representative case — here a conflict via the *put* path,
  not only via the *precondition* path. Reviewer flags when a deferred-green test's covered
  paths are **narrower than** the code paths implementing the claimed property.
  (`.claude/agents/reviewer.md`; `AGENTS.md`)

## Follow-ups routed (not process deltas — work handed to an owner)

- The concrete code gap is already fixed: **getwyrd/wyrd#423** (draft, onto the M4 branch),
  addressing the P2 on #422. By decision, the #253 brief is **left as-authored** — the wrong
  fact stays in the frozen record, and this entry is the correction of record.   → owner: Eduard.

## How effectiveness will be judged

- The next M4 slices (#254–#258) all touch this backend: their briefs' embedded backend facts
  should carry citations, and their property tests should enumerate per-path cases. Watch the
  next ~5 cycles for a recurrence of "a confidently-stated brief fact shaped both the code and
  the very test meant to catch it."

# Act review — 2026-07-01 — cycles considered: issue_268, issue_287, issue_288, issue_330, issue_346, issue_356

> Considers the six cycles that froze since the 2026-06-25 review (the index's 30 minus the 24
> covered through 2026-06-25). issue_115 (ACCEPTED, 2026-06-20) and issue_153 (discontinued,
> 2026-06-21) remain absent from the frozen index → still out of scope, carried. No contribution
> disposition is re-decided.

## What the cycles' records exposed

- **C5 / T5 / V remain NEEDS-HUMAN by design in every cycle.** Fitness-to-purpose in all six;
  T5 judgment in #268/#346/#356; C5 causal adequacy where a root cause is contested. These are
  the always-human classes (INTEGRATION.md §4) — the recurring-signal digest (3× T5, 2× V, 2× C5)
  is that structural constant, not a new pattern. **No delta warranted** — consistent with all five
  prior reviews.
- **The `Verification posture` delta is taking effect — record as evidence, no new delta.** #268
  carries `Verification posture: Flippable regression at Check — the test drives a real tonic …`
  (`results/issue_268/brief.md`) and #288 carries `Verification posture: Flippable regression at
  Check …` (`results/issue_288/brief.md`). None of the six raised a *surprise* C2/C4 NEEDS-HUMAN;
  where a fidelity question existed (#356's `dserver % n` fan-out models the real fleet only for
  dense ids) it landed as a *pre-declared* V item, not a C2/C4 surprise. Working as designed.
- **NEW (one cycle, #330) — the Do/advisory sandbox did not load the toolchain env, so the gate
  and one advisory leaf failed as ENVIRONMENT artifacts, not patch defects.** `~/.cargo/bin` was
  off `PATH` in a fresh session (`results/issue_330/build-notes.md` "Toolchain setup"), so `C4-ci`
  failed as `./engine/xtask.sh: line 30: exec: cargo: not found` and the `codex` advisory leaf
  failed as `[Errno 2] No such file or directory: 'codex'` (`check-advisory-codex.error.log`). The
  other five cycles gated green — this is isolated to #330's session, not systemic. Two observations,
  both **evidence not delta**: (a) the **leaf-failure surfacing improved** — where #195 (2026-06-25)
  had a reviewer leaf fail *silently*, #330 now surfaces the failed advisory leaf as a §6 NEEDS-HUMAN
  row + a "NOT COMPLETED" artifact + an error log; the harness bump v0.43→v0.45 (PR #73) landed
  between batches, so the prior review's harness-robustness watch-item shows real progress. (b) The
  **reviewer skill already generalized correctly** — it treated the `cargo: not found` gate fail as a
  "toolchain/target-state caveat, not a patch defect" and wrote NEEDS-HUMAN, not a blocking C4 FAIL
  (`results/issue_330/check-review.md` grounding note) — the 2026-06-22 stale-/unreadable-target
  caveat covered this class without a new rule. The residual root cause (leaf env-loading; a gate
  that conflates "couldn't execute (env)" with "ran and failed") is **harness machinery**, routes
  upstream — not a PDCA spec/ruleset/gate/skill change.
- **Two single-cycle §10 items, neither recurring — each routes as a follow-up, not a process
  delta.** #268: author the ADR amendment/companion for the new `BlockReadFault` seam category
  (seam-doc shipped this cycle; the ADR is the human's to author separately). #356: an M3 enhancement
  — when dynamic discovery lands, route the fan-out by a real D-server-id→store map instead of
  `dserver % n` (opaque/sparse ids alias under modulo) + an in-range guard at the M2/M3 boundary.
  Both are one-offs; neither recurs across cycles, so neither meets the bar for a spec/ruleset/gate/
  skill change.

## Process deltas

- **None warranted this review.** The recurring NEEDS-HUMAN classes (V/C5/T5) are always-human by
  design; the `Verification posture` delta is carried in the briefs and taking effect; and the one
  new finding (#330's toolchain/env-loading gap) is **not** a PDCA spec/ruleset/gate/skill change —
  its fix is harness machinery (leaf env-loading + an EXEC-ERROR-vs-FAIL gate status) upstream of
  this repo, the leaf-failure surfacing it exposed is already improving via the v0.45 bump, and the
  reviewer skill already generalized the "target-state caveat, not a patch defect" rule to cover it.
  A forced PDCA delta here would be worse than none.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Harness/driver robustness (upstream template) — leaf sandboxes do not load the toolchain env, so
  gates and command-mode leaves fail as environment artifacts (#330).** `~/.cargo/bin` off `PATH`
  (and `codex` not on `PATH`) turned a real red→green into a `cargo: not found` C4-ci fail + a
  `codex not found` advisory-leaf fail. This is the recurrence that promotes the 2026-06-25
  harness-robustness item from "watch" toward action. Two upstream asks: (1) harden leaf env-loading
  so command-mode leaves + `engine/xtask.sh` inherit the operator's toolchain env (source the
  profile / pass through `PATH`); (2) let the gate distinguish "could not execute (env)" from "ran
  and failed" (an EXEC_ERROR status) so `check-gates.json overall` isn't a bare `fail` a reviewer must
  hand-classify. Harness machinery (`src/pdca_harness/**` / leaf orchestration + `pdca.toml` gate
  schema) → routes **upstream to the template**. → owner: Eduard; next step: open a harness/
  template-feedback issue when bumping the harness; record the id next review.
- **Tracker (Wyrd, #268 §10) — author the ADR amendment/companion for the new `BlockReadFault` seam
  category** (ADR-0010 / telemetry ADR-0011). The seam-doc shipped this cycle; the ADR is
  architecture-board authority, authored separately by the human (Do correctly did NOT author one).
  → owner: Eduard; next step: file against getwyrd/wyrd (milestone M3); record id next review.
- **Tracker (Wyrd, #356 §10) — M3 enhancement, fan-out routing by real id→store map.** When dynamic
  discovery lands, replace `route_dserver`'s `dserver % stores.len()` with a real D-server-id→store
  map and add an in-range guard at the M2/M3 boundary, so a discovery-fleet placement naming an
  opaque/sparse/gapped id (e.g. `10, 20, 30`, already selectable per
  `crates/server/tests/failure_domain_registration.rs`) is never silently mis-routed under modulo.
  Not a bug in this slice (the brief blesses `dserver % n` as illustrative for the contiguous M2
  fan-out). → owner: Eduard; next step: file against getwyrd/wyrd (M3 / discovery); record id next review.

## Still open (carried)

- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued/handed off, 2026-06-21) still
  have not had an Act review and remain absent from this index. → next Act review, if still in scope.
- Prior reviews' routed items to confirm at the next review: the Wyrd `cargo doc` / rustdoc-deny gate
  step and the `tier1-disk-faults.yml` sudo fix (2026-06-25); the upstream reviewer-leaf-robustness
  item (2026-06-25) — **partial progress observed** via the v0.45 bump's improved leaf-failure
  surfacing (#330), residual is the env-loading root cause routed above; harness#120 target-pin /
  #121 reviewer-Basis; getwyrd/wyrd#242/#243 design issues + doc #244.

## How effectiveness will be judged

- WATCH the next ~5 cycles for a **recurrence of a toolchain-absent / env-loading gate or leaf
  failure**: if it recurs after the upstream leaf-env-loading fix lands, the route was right; if it
  recurs before, the routed harness item is overdue. A second silent-vs-surfaced leaf failure would
  confirm the v0.45 surfacing improvement held.
- The two routed Wyrd items (#268 ADR amendment; #356 fan-out id-map) and the upstream harness
  env-loading item should appear as tracker/issue ids (or an explicit "still deferred") at the next
  review — follow-ups stay auditable.
- The routed-work-becomes-merged-PDCA-cycle loop should continue (as #195/#196/#197/#198 did).

# Act review — 2026-06-25 — cycles considered: issue_195, issue_196, issue_204, issue_207, issue_251

> Considers the five frozen cycles that had not yet had an Act review (the index's 24 minus
> the 19 covered through 2026-06-23). issue_115 (ACCEPTED, 2026-06-20) and issue_153
> (discontinued, 2026-06-21) remain absent from the frozen index → still out of scope, carried.
> No contribution disposition is re-decided.

## What the cycles' records exposed

- **Two of these cycles ARE the PDCA fixes for last chain's routed Wyrd work — the routing
  loop closed again.** issue_195 lands the **Tier-1 dm-flakey/dm-error** disk-fault campaign
  for **getwyrd/wyrd#195** and issue_196 lands the **Tier-2 kill-and-reconstruct** scenario for
  **getwyrd/wyrd#196** — the two M3.9/M3.10 tier-split items this review chain filed in the
  2026-06-23 follow-up (the #146 "Tier-1/Tier-2 not functionally implemented" gap). Bundle id =
  issue id by init-from-issue, so the correspondence is auditable. issue_251 *self-filed* its own
  §10 gap as **getwyrd/wyrd#268** (gRPC seam strips the `EIO` signal). Evidence the prior reviews'
  routed follow-ups progressed to merged PDCA cycles + a tracked issue, not silent drops — **no
  delta**, recorded as the close (cf. #197/#198 last review).
- **The `Verification posture` + `Production reach` deltas are carried in the briefs and taking
  effect — record as evidence, no new delta.** Both #195 and #196 carry an explicit
  `Verification posture: DEFERRED/off-Check, NET-NEW` line invoking the 2026-06-22 "deferred ≠
  unbuilt" forcing function (`results/issue_195/brief.md:129,147`; `issue_196/brief.md:112,128`)
  and a `Production reach: N/A as a production seam` line (`issue_195/brief.md:153`;
  `issue_196/brief.md:132`). The residual fidelity questions — #195's dm-flakey-vs-direct-`fs::write`
  scrub leg, #196's in-process `MemMeta`/`CrashMeta` metadata vs proposal 0005 §13.2's
  "real NVMe/fsync" mandate — correctly land as **pre-declared §6 ratification / sign-off items**,
  not surprise C2/C4 NEEDS-HUMAN. That is exactly the conversion those fields exist to produce;
  the human judgment they surface is *expected*, not eliminated. Working as designed — **no delta**.
- **C5 / T5 / V remain NEEDS-HUMAN by design in every cycle.** V fitness-to-purpose in all five
  (204, 207, 251, 195, 196); C5 + T5 in #251; T5 + V in #196. Always-human (INTEGRATION.md §4).
  **No delta warranted** — consistent with all four prior reviews.
- **NEW — a denied rustdoc lint is never exercised by the gate, so a broken-intra-doc-link defect
  class passes Check and surfaces only at sign-off (recurring: #196 iteration 1 AND iteration 2,
  plus the #195 sibling).** Root `Cargo.toml:170` sets `rustdoc::broken_intra_doc_links = "deny"`,
  but `cargo xtask ci` runs **no `cargo doc` step** (`results/issue_196/build-notes.md:11-13`;
  `check-review.md:43-44`), so the lint is never exercised by C4-ci. A green C4-ci therefore does
  **not** clear it. It bit #196 twice — iteration 1 (`faults.rs:149` dangling link,
  `iteration-v1/SUMMARY.md:62`) and iteration 2 (the re-homed `assert_*` helpers left three dangling
  references after the orphan was fixed) — each caught only by the codex advisory at sign-off, each
  forcing a reject. This is a **gate-coverage gap**, not a model error. Its fix lives in Wyrd's
  single-source gate (`cargo xtask ci`, ADR-0016) — adding it PDCA-side would *drift* from Wyrd's
  one gate definition (INTEGRATION.md §4/§9, "Wyrd owns the gate defs, no drift") — so it **routes to
  Wyrd**, not a `pdca.toml` delta.
- **NEW — a reviewer leaf failed to run yet the cycle still assembled SUMMARY and reached
  AWAITING_SIGNOFF with no advisory review (#195).** §6: *"re-run the Check reviewer; this bundle
  has no advisory review and must not be accepted until one exists"* — the Claude reviewer leaf
  silently failed to run; only the codex cross-vendor review existed. The C6 accept-guard + the §6
  row **held** (the iteration was rejected, `issue_195/brief.md:227`), so nothing wrong merged — but
  a leaf failing *without a hard error* while the Check beat still composes a sign-off-ready SUMMARY
  is a harness-robustness gap. Single occurrence → route + watch, not a forced delta.

## Process deltas

- **None warranted this review.** The recurring NEEDS-HUMAN classes (V/C5/T5) are always-human by
  design; the `Verification posture` / `Production reach` / "deferred ≠ unbuilt" deltas are carried
  in the briefs and taking effect; and the two new findings (the rustdoc gate gap, the reviewer-leaf
  robustness gap) are **not** PDCA spec/ruleset/gate/skill changes — the first belongs in Wyrd's
  single-source `cargo xtask ci` (adding it to `pdca.toml` would drift from Wyrd's one gate
  definition), the second is harness machinery upstream of this repo. Both route below. A forced
  PDCA delta here would be worse than none.

## Follow-ups routed (not process deltas — work handed to an owner)

- **Gate gap (Wyrd) — `cargo xtask ci` never exercises the denied `broken_intra_doc_links` lint.**
  `cargo doc` is run by no gate step, so a dangling intra-doc link passes C4-ci and is caught only by
  the advisory reviewer at sign-off — it bit #196 across both iterations (`faults.rs:149`, then the
  re-homed `assert_*` helpers). Fix lives in Wyrd's gate (ADR-0016 single source): add a `cargo doc`
  / rustdoc step to `cargo xtask ci`. → owner: Eduard; next step: file against getwyrd/wyrd
  (milestone M3); record id next review. Not a `pdca.toml` change (would drift from the single gate).
- **Workflow bug (Wyrd, #195 §10 codex advisory) — privileged Tier-1 harness runs without sudo.**
  `.github/workflows/tier1-disk-faults.yml:66` runs the harness as the default Actions user, but the
  test performs root-only ops (`losetup`/`dmsetup`/`mount`/`drop_caches`); on hosted Ubuntu the job
  will fail before exercising the harness unless the step runs under `sudo`
  (`results/issue_195/SUMMARY.md:43,68`). Non-blocking advisory, but a real off-Check CI defect that
  lands in Wyrd's tree. → owner: Eduard; next step: file against getwyrd/wyrd (milestone M3.9);
  record id next review.
- **Harness/driver robustness (upstream template) — a reviewer leaf can fail silently and the Check
  beat still assembles a sign-off-ready SUMMARY with no advisory-review artifact (#195).** The C6
  guard + §6 caught it this time, but a failed leaf should surface as a hard error / the Check beat
  should refuse to reach AWAITING_SIGNOFF with no advisory review present, rather than relying on the
  reviewer to write a "re-run me" §6 row. This is harness machinery (`src/pdca_harness/**` /
  leaf orchestration), so it routes **upstream to the template** the harness is rendered from.
  → owner: Eduard; next step: open a harness/template-feedback issue when bumping the harness;
  record id next review.
- **issue_251 §10 — already self-filed getwyrd/wyrd#268** (M3 epic #147): the gRPC seam strips the
  `EIO` signal, so the #251 read-around no-ops for remote D servers until the wire carries a distinct
  block-read-fault code. No Act action — recorded as auditable (the cycle filed its own follow-up).

## Still open (carried)

- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued/handed off, 2026-06-21) still
  have not had an Act review and remain absent from this index. → next Act review, if still in scope.
- Prior reviews' upstream harness follow-ups (eduralph/pdca-harness#120 target-pin, #121
  reviewer-Basis) and the design issues getwyrd/wyrd#242/#243 + doc #244 — confirm progressed at the
  next review.

## How effectiveness will be judged

- The two new routed items (Wyrd `cargo doc` gate step; the tier1-disk-faults.yml sudo fix) and the
  upstream reviewer-leaf-robustness item should appear as tracker/issue ids (or an explicit "still
  deferred") at the next review — follow-ups stay auditable.
- WATCH the next ~5 cycles for a **recurrence of a broken-intra-doc-link (or any rustdoc-deny)
  defect reaching sign-off**: if it recurs after the Wyrd `cargo doc` gate step lands, the gate fix
  was the right call; if it recurs *before* it lands, the routed item is overdue.
- WATCH whether another bundle reaches AWAITING_SIGNOFF with a silently-failed reviewer leaf; one
  more occurrence promotes the harness-robustness route from "watch" to "overdue."
- The #195/#196 close-the-loop should continue — routed M3 tier work becoming merged PDCA cycles.

# Act review — 2026-06-23 — cycles considered: issue_197, issue_198, issue_203, issue_205

> Considers the four cycles that froze on 2026-06-23 and had not yet had an Act
> review. The same-dated "follow-up filing" entry below it is a *separate* beat
> (it closed the three prior reviews' routed items and added no cycles); this
> entry does not re-open it. issue_204 / issue_207 have result dirs but are not in
> the frozen Act index → out of scope here. No contribution disposition is re-decided.

## What the cycles' records exposed

- **Two of these cycles ARE the PDCA fixes for last review's routed Wyrd bugs — the
  routing loop closed.** issue_197 lands the `reconstruction_aborted` accounting fix for
  **getwyrd/wyrd#197** (the #144 telemetry over-count this review chain filed 2026-06-23);
  issue_198 lands the misplaced-but-intact read-path fix for **getwyrd/wyrd#198** (the #143
  `header.chunk_id` recheck asymmetry). The PDCA bundle id matches the Wyrd issue id by
  init-from-issue, so the correspondence is auditable. Evidence the prior reviews' routed
  follow-ups progressed to merged fixes, not silent drops — **no delta**, recorded as the close.
- **C5 / T5 / V remain NEEDS-HUMAN by design in every cycle (all 4).** Always-human
  (INTEGRATION.md §4): V fitness-to-purpose in all four; C5 causal adequacy + T5 judgment in
  #203 and #205. **No delta warranted** — consistent with all three prior reviews.
- **The earlier `Verification posture` delta is taking effect — record as evidence, no new
  delta.** #203's timing-dependent behavioural red (64×16 concurrent writers) surfaced as a
  *pre-declared sign-off item* ("the brief explicitly defers [whether the red reliably fires on
  the CI host] to sign-off", §6 T5), not a surprise C2/C4 NEEDS-HUMAN. None of the four raised a
  surprise C2/C4. Keep watching.
- **Three single-cycle §10 items, none recurring — each routes as a follow-up, not a process
  delta.** All three were re-verified against `origin/main` before filing (verify-don't-recall),
  which materially re-framed two of them: **#197** — the §6 V item asks whether the new *public*
  metric warrants a contract-doc update. Verified against `origin/main`: the canonical docs name
  *five durability metrics* (proposal 0005 §319-340) and ADR-0011 enumerates **none** of the
  `reconstruction_*` accounting counters. (The in-code phrase "the **three** M3 repair metrics" at
  `reconstruction.rs:3,156` is *accurate* and refers to a different trio — under-replicated count,
  queue-depth, time-to-repair — not the accounting counters, so it is **not** stale.) The real gap
  is that the public OTel counters `reconstruction_repaired` / `reconstruction_conflict` /
  `reconstruction_aborted` (the last new in #238, `reconstruction.rs:441/455/471`) and their
  success-netting identity are undocumented in any canonical telemetry contract — a documentation
  addition, not a governance ADR/proposal *decision* change. **#203** — the §10
  read as "comments cite the non-existent ADR-0034"; in fact **ADR-0034 now exists on `origin/main`**
  (PR #237, merged 2026-06-23 21:46) and states exactly "Model A — one D server per disk," grounding
  the citation. The issue_203 review base predated #237's merge, so the reviewer correctly saw no
  ADR-0034 — a **stale/in-flight-target artifact** (same class as #145/#146, already routed as
  harness#120), **not** a builder recall-fabrication. The only residual is the genuine §10
  comment-precision nit: the comments tie the safety to "Model A" specifically, but the load-bearing
  invariant is *exclusive-open-per-root*, which holds under both Model A and the reserved Model B, so
  citing "Model A" over-narrows. **#205**: `install_metric_dispatch()` correctness rests on every
  `#[madsim::test]` calling it first — a convention, not an enforced barrier; a future test added
  without it silently reintroduces the tracing interest-cache flake. Each is a one-off (1×); none
  recurs across cycles, so none meets the bar for a spec/ruleset/gate/skill change.

## Process deltas

- **None warranted this review.** The recurring NEEDS-HUMAN classes (V/C5/T5) are always-human by
  design; the prior deltas (`Verification posture`, `Production reach`, `Success criterion`
  BINDING/ILLUSTRATIVE, reviewer-Basis skill) are taking effect; and the three §10 items are
  single-cycle follow-ups, not patterns. A forced change here would be worse than none. (The
  #203 "fabricated-ADR" worry this entry originally flagged was **withdrawn on verification** —
  ADR-0034 exists on `origin/main`; the reviewer saw it absent only because the review base
  predated PR #237's merge. That is the stale/in-flight-target axis already routed upstream as
  harness#120, *not* a builder recall-fabrication — so no new builder-skill delta is warranted;
  the existing target-pin follow-up covers it.)

## Follow-ups routed (not process deltas — work handed to an owner)

- **Documentation update (#197) — FILED getwyrd/wyrd#244:** the public OTel counters
  `reconstruction_repaired` / `reconstruction_conflict` / `reconstruction_aborted` (the last new in
  PR #238) and their `successes = repaired − conflict − aborted` identity are documented only in
  in-code module comments; no canonical telemetry contract (proposal 0005 §319-340's five durability
  metrics, ADR-0011) describes them, so an operator scraping `reconstruction_aborted` has no
  reference. Filed as a documentation issue (milestone M3 — Custodians), noting the maintainer must
  pick the home and that ADR-0011 is Accepted/immutable (a superseding ADR, not an in-place edit, if
  that is the chosen home). Not a code change; the metric itself is correct and shipped. Grounded
  against `origin/main` (`crates/custodian/src/reconstruction.rs:441/455/471`).
- **Comment-precision nit (#203) — NO ACTION (human decision):** the "non-existent ADR-0034"
  premise is **false** — ADR-0034 exists on `origin/main` (PR #237) and states exactly "Model A —
  one D server per disk," grounding the citation; the reviewer saw it absent only because the review
  base predated #237's merge (stale/in-flight target, harness#120). The sole residual is the genuine
  §10 nit: the comments tie safety to "Model A" specifically, but the load-bearing invariant is
  *exclusive-open-per-root*, which holds under both Model A and the reserved Model B — so citing
  "Model A" over-narrows (`results/issue_203/patch.diff:22-23,43-44,77`). Very minor; review caught
  nothing wrong with the *code*. **No action taken — human decision (2026-06-24): not worth a
  standalone issue;** fold the comment wording in if that file is next touched. Closed here.
- **Design issue (Wyrd, future footgun, #205) — needs planning + review, not a one-line fix:**
  the `install_metric_dispatch()` barrier is enforced only by convention — every
  `#[madsim::test]` must call it first, and `set_global_default`'s error is swallowed — so a
  future test added without the call silently reintroduces the tracing interest-cache flake.
  Making it *enforced* is an architecture choice with options to weigh (a compile-time/test-harness
  wrapper that installs the dispatch for every test, a custom test macro/attribute, a lint, or at
  minimum surfacing the swallowed `set_global_default` error) — it needs a dedicated
  planning/design phase outside this PDCA cycle and a review of the chosen mechanism, not a
  quick cleanup. **Filed getwyrd/wyrd#243** (milestone M3 — Custodians; grounded against
  `origin/main` custodian.rs:354-358 + the 7 per-test call sites). Do not author a brief for it
  here — design + review first.
- **Design issue (Wyrd, DST determinism, #205) — needs planning + review:** the root cause
  behind the footgun above is that `tracing`'s **global, process-wide** per-callsite interest
  cache is mutable state shared across madsim tests — once poisoned to `never` it persists and
  produces a non-deterministic DST flake, which undercuts the determinism premise DST rests on
  (ADR-0009). The #205 patch addresses the one observed callsite (scoped `with_subscriber` +
  `install_metric_dispatch()`), but the general invariant — *no shared mutable global may cross
  into the DST substrate and defeat seed-determinism* — is unaddressed and broader than tracing
  (any global static is suspect). Resolving it (forbid/isolate global state in DST: a harness that
  resets or sandboxes such statics per seed, a lint/audit, or an ADR-0009 amendment stating the
  rule) is an architecture decision needing a dedicated planning/design phase and review, outside
  this PDCA cycle. **Filed getwyrd/wyrd#242** (milestone M3 — Custodians; root-cause companion to
  #243; grounded against `origin/main` custodian.rs:354/952/975 + ADR-0009). Likely resolved via
  an ADR-0009 follow-on. Do not author a brief for it here — design + review first.

## Still open (carried)

- **issue_115** (ACCEPTED, 2026-06-20) and **issue_153** (discontinued/handed off, 2026-06-21)
  still have not had an Act review and remain absent from this index. → next Act review, if still
  in scope.
- Prior reviews' upstream harness follow-ups (eduralph/pdca-harness#120 target-pin,
  #121 reviewer-Basis) — confirm progressed at next review.

## How effectiveness will be judged

- All actionable §10 items are dispositioned: filed getwyrd/wyrd#242, #243 (the two #205 design
  items) and #244 (#197 documentation); #203 closed as no-action (human decision). The next review
  should see the #197/#198 close pattern continue — routed bugs becoming merged PDCA cycles.
- The #203 "non-existent ADR" turned out to be a **stale/in-flight-target** artifact, not a builder
  fabrication — the same axis already routed as harness#120 (pin the review target to the base the
  gates ran against). WATCH the next dependency-/concurrent-ADR-chained cycles: if a reviewer again
  flags a cited ADR/spec "absent" that is merely in-flight on the real `origin/main`, the harness
  target-pin is overdue. No builder-skill delta — the earlier framing was withdrawn on verification.

## Session note (2026-06-24 follow-up filing)

- Filed **getwyrd/wyrd#242** (DST: global mutable state can defeat seed-determinism) and
  **getwyrd/wyrd#243** (`install_metric_dispatch()` barrier relies on convention) — the two #205
  design items, milestone M3 — Custodians, grounded against `origin/main`.
- Grounding the remaining two against `origin/main` re-scoped both: **#197** filed as
  **getwyrd/wyrd#244** (documentation: the public `reconstruction_*` OTel counters + their netting
  identity are undocumented in any canonical telemetry contract — not the governance ADR change the
  §6 implied). **#203** closed **no-action** at the human's direction — its "non-existent ADR-0034"
  premise was false (ADR-0034 exists; in-flight-target artifact), leaving only a trivial comment nit
  not worth a standalone issue.
- Verify-don't-recall note: three of the §10/§6 framings (the #203 "fabrication", the #197
  "governance doc change", and this session's own first-pass "three→four" mis-derivation) were
  corrected only by reading `origin/main` directly. The local `../wyrd` checkout was **stale**
  (behind `origin/main`, missing #237/#241) — the same target-drift the harness#120 pin addresses.

# Act review — 2026-06-23 — follow-up filing (no new cycles)

> Not a cycle review — this entry closes the audit loop the three prior reviews
> (2026-06-21, 2026-06-22, 2026-06-22 cont.) left open: every routed follow-up was to
> "appear as a tracker id (or an explicit 'still deferred') at the next review." All seven
> were unfiled. Each was re-reviewed with the human and the code-bug claims re-verified
> against `getwyrd/wyrd` `origin/main` @ `82be6ae` before filing (verify-don't-recall).
> No contribution disposition is re-decided.

## Follow-ups resolved (now filed)

- **Stale/unreadable `$PDCA_TARGET` drifts reviewer grounding** (from 2026-06-22 cont.) —
  filed **eduralph/pdca-harness#120** (upstream; the deterministic pin/fetch-to-`origin/main`
  fix that the downstream agent-skill caveat only backstops).
- **Tier-1 / Tier-2 fault testing must be implemented** (from 2026-06-22 cont.) — re-verified:
  not built on `main` (no `WYRD_TIER1`/`WYRD_TIER2` runner; #146/M3.8 landed only Tier-0 DST),
  so this is net-new *implementation*, not "remove inert scaffolding." Filed as two issues,
  each with an off-Check harness-code leg + a privileged-CI leg: Tier-1 **getwyrd/wyrd#195**
  (M3.9, dm-flakey/dm-error + Jepsen), Tier-2 **getwyrd/wyrd#196** (M3.10, kill-and-reconstruct).
- **#144 reconstruction telemetry** (from 2026-06-22) — filed **getwyrd/wyrd#197**. Re-phrased
  from the log's wording after verification: `emit_repaired` fires upfront for every plan
  (`reconstruction.rs:163-172`), and the `Aborted` arm is offset by nothing, so the module's own
  `successes = repaired − conflict` identity (`:432-433`) over-counts by the Aborted count;
  `time_to_repair` is an absolute instant (`:436`), not elapsed.
- **#143 read-path `chunk_id` recheck asymmetry** (from 2026-06-22, scope was "contested") —
  filed **getwyrd/wyrd#198** as a bug. Verification removed the contest: `repair.rs:50-51`
  documents the verify as *shared with the read path*, but `read.rs:138`/`:176` check only the
  checksum — a misplaced-but-intact fragment is silently decoded. The module's own stated
  invariant is violated.
- **#144 crash-safety coverage gap** (from 2026-06-22, was an open Act item) — filed
  **getwyrd/wyrd#199** as a tracked M3.6 test-debt item (crash between fragment writes and the
  CAS commit; reader concurrent with the commit window).
- **Reviewer Basis must state context + impact, not re-derive the diff** (from 2026-06-21) —
  filed **eduralph/pdca-harness#121** (upstream; generic to every rendered reviewer instance).
- **#117 post-merge throughput/scaling measurement** (from 2026-06-21) — filed
  **getwyrd/wyrd#200** so the deferred real-hardware measurement stays auditable.

## Still open (not in this session's scope)

- Two frozen bundles have not yet had an Act review: **issue_115** (ACCEPTED, 2026-06-20) and
  **issue_153** (discontinued / handed off, 2026-06-21). → next Act review.

## How effectiveness will be judged

- The prior reviews' watch-items stand unchanged; the seven follow-ups are now auditable as
  tracker ids — the next review should see them progressed/closed, not silently dropped.

# Act review — 2026-06-22 (cont.) — cycles considered: issue_145, issue_146

> These two froze after the earlier 2026-06-22 review (which covered #139–#144). This
> entry considers only the newly-frozen pair; it does not re-open the earlier entry's
> deltas or follow-ups.

## What the cycles' records exposed

- **The review/verify TARGET drifts from the base the gates actually ran against — a stale
  or unreadable `$PDCA_TARGET` made the reviewer fabricate / lose grounding (2×: #145, #146).**
  In #145 the reviewer grounded citations on a **stale local `../wyrd`** checkout (`aaee133`,
  pre-#144) and produced a *false-blocking* C4 headline — "patch cannot apply/compile against
  the target" (`SUMMARY.md:40-66`) — yet the patch applies cleanly to `origin/main` (`41c8165`,
  which carries the declared `Depends on: 144`), and the gates (C4-ci, C4-verify) ran green off
  that base in `$PDCA_WORKTREE`. The reviewer's own §10 self-nominates the fix: *"Pin the review
  target to `origin/main` (or fetch first) so a stale checkout can't fabricate ordering-gate
  blockers."* In #146 the same surface failed the other way: `$PDCA_TARGET` "was not readable
  in this environment (`env`/`printenv` were denied)", so the reviewer correctly grounded on
  `patch.diff` alone (`SUMMARY.md:42-43`) — no fabrication, but no target grounding either.
  Root cause is deterministic-harness setup: `$PDCA_TARGET` is resolved to the human's sibling
  `../wyrd` checkout (INTEGRATION.md §2), which can lag `origin/main` (the base the worktree +
  `../wyrd-verify` actually use) or be sandbox-unreadable. Two failure modes, one cause.
- **A "deferred (off-Check) posture" label let an ABSENT deliverable pass (#146).** The prior
  review's `Verification posture` field (added 2026-06-21) converts a surprise C2/C4 into a
  pre-declared sign-off item — working as intended for #146's Tier-0 born-at-tier suite. But
  #146's §10 exposes the flip side: Tier-1 (dm-flakey/dm-error + Jepsen) and Tier-2 (single-node
  kill-reconstruct) landed as **inert dispatch scaffolding only** (`xtask/src/faults.rs` runners
  exit unless `WYRD_TIER1`/`WYRD_TIER2` is set, `patch.diff:1289-1292`, `:1429-1440`), yet the
  deferred-posture label carried them through Check as if merely unverifiable-here. As the
  bundle's own §10 puts it: *"no forcing function distinguishes 'can't be verified here' from
  'isn't built'."* That is a gap in the field the prior review added — `deferred` was readable as
  *unbuilt*, not only *built-but-off-Check*.
- **C5 / T5 / V remain NEEDS-HUMAN by design (both cycles).** Always-human (INTEGRATION.md §4);
  **no delta warranted** — consistent with both prior reviews.

## Process deltas

- Spec template: **`Verification posture` tightened with a deferred-≠-unbuilt forcing function**
  — a deferred/off-Check posture is ONLY for code that EXISTS but can't be verified here; it must
  not wave through an unbuilt deliverable. Plan must state what IS built and exercised at Check vs.
  what is deferred, and confirm the deferred deliverable is itself built and exercised by something
  at Check (e.g. unit tests over the harness code), never inert dispatch scaffolding; a
  not-yet-implemented tier/job is a SEPARATE work item, not a deferred-verification line. Directly
  actions #146's §10 "no forcing function" gap.   (`templates/brief.md.tpl` — `Verification posture`)
- Agent skills: **stale-/unreadable-target grounding caveat** — a SET-but-stale `$PDCA_TARGET`
  (its base lacks a declared `Depends on` the worktree/gates already ran against, off `origin/main`)
  is a target-state caveat, not a patch defect; the reviewer notes the staleness and grounds the
  affected citations on `patch.diff`, and must NOT present a stale-/unreadable-target "patch cannot
  apply/compile" as a blocking C4 FAIL. Backstops the harness fix below; actions #145's §10.
  (`AGENTS.md` "What you do"; `.claude/agents/reviewer.md` "What you do")

## Follow-ups routed (not process deltas — work handed to an owner)

- Harness/driver issue (root cause of #145/#146, upstream): the deterministic fix is to pin/fetch
  `$PDCA_TARGET` to the SAME base the gates run against (`origin/main`) before the reviewer leaf
  runs — so a stale or unreadable sibling checkout cannot drift the reviewer's grounding from the
  worktree. This is harness machinery (`src/pdca_harness/**` worktree/target resolution), so it
  routes **upstream to the template** the harness is rendered from (the agent-skill delta above is
  only the backstop). → owner: Eduard; next step: open a harness/template-feedback issue when
  bumping the harness; record the id next review.
- Work/design item (#146 Tier-1/Tier-2 split): the two higher tiers are not functionally
  implemented — only inert scaffolding landed. Each must be split into (a) an **off-Check
  harness-code** item (Tier-1 needs root + device-mapper / Jepsen harness; Tier-2 needs a real
  node — NVMe/fsync, docker — and ADR-0016 keeps `xtask ci` unprivileged) and (b) a **privileged
  CI job** that runs it green; do not fold them into a deterministic-worktree slice with a single
  C4 DoD. Not a process delta — scheduling/scoping work. → owner: Eduard; next step: file as new
  M3 implementation issues on getwyrd/wyrd; record ids next review.

## How effectiveness will be judged

- The next cross-cycle / dependency-ordered slices (a fix that `Depends on` an unmerged sibling)
  should NOT produce a "patch cannot apply/compile against target" C4 NEEDS-HUMAN that turns out
  to be a stale-checkout artifact. Watch the next ~5 dependency-chained cycles; if it recurs after
  the agent-skill delta, the harness pin (routed above) is overdue.
- The next deferred-posture brief should name what is built-and-exercised-here vs. deferred, so an
  unbuilt tier surfaces as its own work item — not a green-by-deferral §6 row. Watch the next
  off-Check / multi-tier cycles.
- The routed harness issue + the #146 tier-split issues should appear as tracker ids (or an
  explicit "still deferred") at the next review — follow-ups stay auditable.

# Act review — 2026-06-22 — cycles considered: issue_139, issue_140, issue_141, issue_142, issue_143, issue_144

## What the cycles' records exposed

- **Seam built ahead of its production consumer — the "production-wired" claim is honoured
  only by a test double / hand-authored fixture / in-process stand-in (3+ of 6: #139, #141,
  #142, #144).** These M3.x (proposal-0005) foundation slices build a seam, but the live
  path still collapses to the old behaviour while the BINDING criterion is met only off the
  production path: #139 — production record is inert (`WritePlan::chunk_refs` hardcodes the
  identity vector, read routes `index % n`, `get_fragment_at` defaults to ignore `dserver`);
  the *only* honouring consumer is the `Fleet` test double, and Property 2 reads a
  *hand-authored* record bypassing the write path (§6 C5/T5). #141 — its own §10 candidate:
  criterion (3) "production write wired" accepted at the **library/test level only**;
  live-CLI placement deferred because "a discovery-driven gateway write must exist first" —
  and it explicitly asks Act to *"re-scope future 'production wiring' criteria to a reachable
  write path."* #142/#144 — in-process Option-A green; #144's repair-vs-serve seat
  "referenced but not wired" (priority only orders the drain, `patch.diff:420`). Each recurs
  as a *surprise* C5/T5 NEEDS-HUMAN ("is a seam whose sole honouring consumer is a test
  double causally sufficient?"). This is a **different axis** from the existing `Verification
  posture` field: there the worry is red/green *observability* at Check; here the test is
  green — the open question is whether *production* reaches the seam at all. The brief had no
  slot for Plan to pre-declare consumer reach, so it kept surfacing as adjudication.
- **The prior review's `Verification posture` delta is taking effect — no new delta, record
  as evidence.** #142's brief pre-declared its net-new born-at-tier red + in-process green as
  "a pre-agreed sign-off item, not a NEEDS-HUMAN surprise" (`brief.md:143-145`) — exactly the
  intended conversion of a surprise C2 into a declared sign-off item. (#141, also 06-21, still
  raised C2 as a net-new surprise — its brief predates the field.) Keep watching.
- **Validation fitness-to-purpose is NEEDS-HUMAN in all 6 cycles — working as designed.**
  Always-human (INTEGRATION.md §4); **no delta warranted**, consistent with 2026-06-21.

## Process deltas

- Spec template: **new `Production reach` field** — Plan declares up-front when a slice builds
  a SEAM ahead of its production consumer, so the BINDING criterion is honoured only by a test
  double / hand-authored fixture / in-process (Option-A) stand-in while the live path still
  collapses to the old behaviour. It names (a) what honours the seam now vs. what production
  still does, (b) where the production wiring lands and what must exist first, and (c) that the
  double exercises the seam load-bearingly (not dead scaffolding) — converting the recurring
  "test-double-only seam causally sufficient?" C5/T5 question into a *pre-declared* sign-off
  item. Directly actions #141's §10 self-nomination.
  (`templates/brief.md.tpl` — new `Production reach`, after `Verification posture`)

## Follow-ups routed (not process deltas — work handed to an owner)

- Another bug (Wyrd): **#144 telemetry/accounting inaccuracies** — `time_to_repair` emits the
  absolute logical instant `now_millis`, not an elapsed window (self-declared placeholder,
  `patch.diff:704-706`); `reconstruction_repaired` over-counts the Aborted path (counted in
  repaired, subtracted by neither conflict nor anything). Real code defects, out of scope to
  fix here. → owner: Eduard; next step: file against getwyrd/wyrd Issues (`Fixes #` cross-link
  per INTEGRATION.md §1); record id next review.
- Another bug (Wyrd, contested in-scope): **#143 read-path header-recheck asymmetry** — scrub
  verifies checksum AND `header.chunk_id == chunk` (`patch.diff:203-205`) but the read path's
  inline decode re-checks only checksum, so a misplaced-but-intact fragment is silently fed to
  the decoder on read. Whether in-scope is contested (binding leg 4 names only checksum). →
  owner: Eduard; next step: confirm scope at the next M3 read/repair slice; file against
  getwyrd/wyrd if confirmed.
- Open Act item: **#144 crash-safety coverage gap** — code is structure-correct (rebuilt
  fragments written before the single CAS commit; displaced orphaned in the same commit) but no
  test exercises a crash between the fragment writes and the commit, nor a reader concurrent
  with the commit window. Test debt, not a system change. → owner: Eduard; next step: carry as
  a coverage item for the M3.6 follow-on; revisit next review.

## How effectiveness will be judged

- The remaining proposal-0005 slices that wire seams into the live path (relocatable fan-out,
  custodian-aware routing, the deferred discovery-driven gateway write) should carry a
  `Production reach` line, so the "sole honouring consumer is a test double" question lands as a
  *pre-declared* sign-off item — not a surprise §6 C5/T5. Watch the next ~5 seam/foundation
  cycles for recurrence.
- The routed #144/#143 items should appear as tracker ids (or an explicit "still deferred")
  at the next review — the follow-ups must stay auditable, not silently drop.

# Act review — 2026-06-21 — cycles considered: issue_116, issue_117, issue_150, issue_151, issue_152, issue_154, issue_155

## What the cycles' records exposed

- **C2/C4 cannot be demonstrated at Check for net-new / environment-gated work
  (4 of 7: #116, #117, #150, #151).** `C2 Reproduction (red pre-fix)` is
  `result:"none"`, oracle `"(no gate configured)"` in *every* bundle's
  `check-gates.json` — never machine-checked, always a human call (by design). But these
  four recur for one *structural* reason the human keeps re-adjudicating: the work is
  **net-new coverage/infrastructure**, not a defect-to-remove, so there is no failing test
  to flip. "Red" rests on file non-existence / criterion-absence (#116 new `network.rs`;
  #117 born-at-M2 tier `tier2_integration.rs:236-245`; #151 net-new gate), and the green is
  observable only off-Check — Docker host / `WYRD_DSERVER_ENDPOINTS` / a live GitHub
  Actions PR / real hardware (#117, #150, #151) — so the shipped test is *inert* at Check
  (and #116's fault injection was flagged "not proven load-bearing", `network.rs:689`). The
  brief template assumed a defect with a flippable repro and had **no slot** to declare an
  inherently-deferred verification posture, so each cycle re-raised C2 as a *surprise*
  NEEDS-HUMAN.
- **Brief prose read as binding mechanism; builder reasonably diverges (3 of 7: #116,
  #152, #155).** The template already forbids naming a mechanism in *Scope*/*Invariant*,
  but the divergences came through *Success criterion* prose and Scope wording: #152
  "README additions only" (builder added a Rust test `readme_dev_section.rs`), #155
  "composing `Gateway` over `FanoutChunkStore<GrpcChunkStore>`" (builder deliberately
  bypassed `Gateway`, `cli.rs:448-487`), #116 named a three-property suite (one re-run,
  `network.rs:861`). Each forced a human "is this divergence acceptable" call.
- **Reviews skew implementation-heavy.** Across cycles the reviewer's per-item Basis tends
  to re-derive the diff rather than state the *context and impact* the human's sign-off
  decision turns on — making §6 NEEDS-HUMAN rows describe code instead of naming the
  decision owed. (Human observation at this review.)
- **Validation fitness-to-purpose is NEEDS-HUMAN in all 7 cycles — working as designed.**
  It is an explicit always-human item (INTEGRATION.md §4); **no delta warranted** there.

## Process deltas

- Spec template: **new `Verification posture` field** — Plan declares up-front when C2's
  red is criterion-absence vs a flippable assertion, and when the green is observable only
  off-Check; names where/who confirms the deferred green and asks Do to capture a
  *demonstrated* red where feasible.   (`templates/brief.md.tpl` — `Verification posture`,
  after `Test file`)
- Spec template: **`Success criterion` clarified** — state the BINDING observable
  condition; any named mechanism/component/API/file is marked BINDING or merely
  ILLUSTRATIVE, so Do diverging on mechanism (binding condition still holding) is a Do call,
  not a scope NEEDS-HUMAN.   (`templates/brief.md.tpl` — `Success criterion`)
- Agent skills: **reviewer Basis must state context + impact, not re-derive the
  implementation** — for NEEDS-HUMAN rows especially, name the decision owed and why it
  matters.   (`AGENTS.md` "What you do" bullet; `.claude/agents/reviewer.md` verdict-table
  note, line 62)

## Follow-ups routed (not process deltas — work handed to an owner)

- Harness/template feedback (upstream): the reviewer-Basis agent-skill delta above is
  *generic* (every rendered instance benefits, not just Wyrd). Propagate it upstream to the
  template the reviewer contract is rendered from, so it does not drift instance-only.
  → owner: Eduard; next step: open template-feedback issue when bumping the harness.
- Open Act item: **#117 §10 Q6** — throughput/scaling numbers deliberately deferred to a
  post-merge measurement on real hardware off the nightly lane. Not a system change; a
  tracked work item. → owner: Eduard; next step: file against the Wyrd tracker (per
  INTEGRATION.md §1) or carry forward; revisit next review.

## How effectiveness will be judged

- The next net-new / environment-gated cycles (Tier-2 container, DST, CI-gate work) should
  carry a `Verification posture` line so C2/C4 land as a *pre-declared* sign-off item — not
  a surprise §6 NEEDS-HUMAN. Watch the next ~5 cycles for recurrence of "inert test / red
  rests on non-existence".
- Mechanism/scope-divergence NEEDS-HUMAN (the #152/#155 shape) should drop once briefs mark
  named mechanisms BINDING vs ILLUSTRATIVE.
- §6 rows should read as decisions-owed (context + impact), not diff restatements.

# PR-review triage — 2026-08-17 — getwyrd/wyrd-pdca#237 (open) — 9 finding(s)

PR: https://github.com/getwyrd/wyrd-pdca/pull/237

## Findings (class-keyed signals)
- [UNCLASSIFIED] codex-pr:unclassified — ### 💡 Codex Review Here are some automated review suggestions for this pull request. **Re… (chatgpt-codex-connector[bot], review)
- [CONVENTION] codex-pr:convention-style — **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Ha… (chatgpt-codex-connector[bot], review-comment)
- [BUG] codex-pr:bug-silently — **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Ke… (chatgpt-codex-connector[bot], review-comment)
- [CONVENTION] codex-pr:convention-style — **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Bo… (chatgpt-codex-connector[bot], review-comment)
- [BUG] codex-pr:bug-crashes — **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Ha… (chatgpt-codex-connector[bot], review-comment)
- [BUG] codex-pr:bug-regression — Fixed in a2baa3c — the cache key now hashes path AND bytes for the base leaf and every es… (eduralph, review-comment)
- [CONVENTION] codex-pr:convention-style — Fixed in da47bd6 — the style body now joins argv only AFTER `_mapped_argv`'s scan, so pro… (eduralph, review-comment)
- [UNCLASSIFIED] codex-pr:unclassified — Fixed in a2baa3c (bounded, fail-open with a stderr note) and tightened in da47bd6: the bo… (eduralph, review-comment)
- [BUG] codex-pr:bug-regression — Fixed in da47bd6 — `_resolve_style` catches RuntimeError alongside OSError/ValueError, wi… (eduralph, review-comment)

## Routed  (candidates only — the human applies each; this command never edits pdca.toml or the rubric)
- UNCLASSIFIED → needs a human (or set [triage].model_cmd): ### 💡 Codex Review Here are some automated review suggestions for this pull request. **Re…
- CONVENTION → candidate gate row / rubric line: enforce "style" ([[gates.checks]] row or a rubric convention line) — **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Ha…
- BUG → candidate tracker issue (NOT filed: PR not merged — the fix can still land on the open PR; candidate kept in the act log): **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Ke…
- CONVENTION → candidate gate row / rubric line: enforce "style" ([[gates.checks]] row or a rubric convention line) — **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Bo…
- BUG → candidate tracker issue (NOT filed: PR not merged — the fix can still land on the open PR; candidate kept in the act log): **<sub><sub>![P2 Badge](https://img.shields.io/badge/P2-yellow?style=flat)</sub></sub> Ha…
- BUG → candidate tracker issue (NOT filed: PR not merged — the fix can still land on the open PR; candidate kept in the act log): Fixed in a2baa3c — the cache key now hashes path AND bytes for the base leaf and every es…
- CONVENTION → candidate gate row / rubric line: enforce "style" ([[gates.checks]] row or a rubric convention line) — Fixed in da47bd6 — the style body now joins argv only AFTER `_mapped_argv`'s scan, so pro…
- UNCLASSIFIED → needs a human (or set [triage].model_cmd): Fixed in a2baa3c (bounded, fail-open with a stderr note) and tightened in da47bd6: the bo…
- BUG → candidate tracker issue (NOT filed: PR not merged — the fix can still land on the open PR; candidate kept in the act log): Fixed in da47bd6 — `_resolve_style` catches RuntimeError alongside OSError/ValueError, wi…

## Registered signals (act-ledger.json)
- codex-pr:convention-style
- codex-pr:bug-silently
- codex-pr:bug-crashes
- codex-pr:bug-regression

# Act review — 2026-09-20 (cont.) — cycles considered: issue_637, issue_655, issue_661, issue_662, issue_663, issue_664, issue_681, issue_685, issue_691, issue_692, issue_693, issue_695, issue_696, issue_697, issue_710, issue_715, issue_716, issue_717, issue_771, issue_772, issue_800, issue_803, issue_804, issue_808, issue_813, issue_814

> Frozen-bundle sweep of the 26 cycles frozen after the 2026-08-02 review (the 09-11 and
> 09-20 entries were out-of-band and did not sweep bundles). Decided with Eduard Ralph in
> session: one delta applied, two issues filed. No contribution disposition is re-decided.
>
> Flow (getwyrd/wyrd-pdca#244 header, not yet adopted — recorded early): getwyrd/wyrd
> 2026-09-11..09-24 — issues opened **12**, closed **11**, non-bot PRs merged **13**;
> bundles PLANNED — **not recorded** (Act does not run `pdca status`; the human did not
> supply it). Closed < opened by one: not yet passing #244's bar.

## What the cycles' records exposed

- **The size backstop fired on 16 of the 17 bundles that built a patch, and the human
  cleared it every time without a split.** (808 is the one it missed; 710 carried it in a
  T2 row.) Half of those firings (655, 691, 693, 695, 696, 697, 715, 716) came from the
  `rounds = 2` trigger alone, on patches of 40–84 KB. The other eight crossed 100 KB
  (661, 771, 772, 800, 803, 804, 813, 814), and several were already split children that
  wyrd-pdca#239's "one split, ever" rule keeps from splitting again. So the recommendation
  it prints (`iterate-plan`, split) matched none of the 16 decisions.
- **The `rounds` trigger also contradicts the 09-20 builder ladder.** A size item is
  HUMAN, and a HUMAN item disqualifies auto-iterate (`src/pdca_harness/size_signal.py:40-44`,
  `flow.py:353-362`). With the default `rounds = 2`, the unattended loop stops at round 2,
  before the opus attempts 2–4 and the fable attempts 5–6 that `max_auto_iters = 5`
  (`pdca.toml:79`) was set to budget on 09-20. The comment above the threshold still said
  "max_auto_iters defaults to 3" — stale since that change.
- **Settled review findings come back when the patch shifts lines.** `scripts/review-branch`
  binds a recorded rejection to its exact `file:line` (`scripts/review-branch:352-357`).
  issue_697 re-argued the same decided finding across rounds 6–11 (its own §10), and
  issue_716 hit the same stale-line shape (`multipart.rs:1578`, its §10).
- **The prior-art check cannot be done by the reviewer on any bundle with a patch.** Since
  harness#419 the reviewer's `$PDCA_TARGET` is a throwaway copy with one synthetic commit
  and no remote (`src/pdca_harness/leaves.py` `_reviewer_repo`), so merged and
  closed/rejected history for the affected paths is absent. T5 went to §6 on 693, 772
  (twice), 803 and 813, and was cleared by assertion ("no known conflicting prior work").
  This is a new shape: #277 (network grant) closed in July, and #403/#401 (the August
  "scripts absent" T4 variant, still seen on 695/697/710) closed in August.
- **The 08-02 RED-leg guard is working, and its §6 cost is the honest kind.** PASS lines now
  carry the count (808: 7, 800: 16, 814: 30 "test(s) ran red"). The new UNVERIFIABLE cell
  fired on net-new-API bundles (655, 716, 771, 772), all "the test calls code the patch
  adds, so it cannot compile on the base" — the expected cost. None was a green that would
  otherwise have been banked falsely. Keep the cell.
- **The 09-20 deltas are taking effect (early read, two bundles).** 813 and 814 carry all three
  advisory artifacts (`check-review.md`, `check-advisory-adversary.md`,
  `check-advisory-code-review.md`). Their `loop-telemetry.json` shows the ladder tiers per
  attempt (sonnet or the `opus-max` pin → opus/xhigh ×3 → fable/xhigh at attempt 5).
- **Split parents still cost a full Plan-advisory pass and a §6 item with no patch** (637,
  662, 663, 664, 681, 692, 717, 4–5 advisory findings each). Already owned by
  getwyrd/wyrd-pdca#239 and eduralph/pdca-harness#545, both open — no new delta.
- **Validation fitness-to-purpose and the sandbox-caused C4 failures/flakes** recur as before.
  The first is always a human call by design; the second is already routed. No delta.

## Process deltas

- Gates: **size backstop's round-count trigger switched off** — `[driver.size_signal]`
  is now a live table setting only `rounds = 0`; `patch_kb = 100` and `patch_files = 20`
  stay at their calibrated defaults (kept below it as the commented reference block that
  `tests/test_size_signal.py` checks), so a large patch is still flagged. The round budget
  is now owned only by `soft_auto_iters = 3` / `max_auto_iters = 5`. The stale comment is
  rewritten to say why. Verified: the effective thresholds (`size_signal._thresholds`)
  are `{'patch_kb': 100, 'patch_files': 20, 'rounds': 0}` and `oversize_reasons` skips a
  threshold at 0 (`size_signal.py:370`); unit suite 2073 OK, 1 skipped.
  (`pdca.toml:346-363` `[driver.size_signal]`)
  *Freeze (wyrd-pdca#243):* config-only; the bundles it stops unattended are the multipart
  critical-path chain.

## Follow-ups routed (not process deltas — work handed to an owner)

- This repo: **getwyrd/wyrd-pdca#248** — `review-branch` binds a recorded rejection to its
  exact line, so a line shift re-blocks a settled finding (697, 716).
  <https://github.com/getwyrd/wyrd-pdca/issues/248>
- Harness/driver (upstream): **eduralph/pdca-harness#575** — the reviewer's disposable target
  (#419) has one synthetic commit and no remote, so prior art is NEEDS-HUMAN on every bundle
  with a patch (693, 772, 803, 813). <https://github.com/eduralph/pdca-harness/issues/575>
- Still open, carried: wyrd-pdca#239 (split parents), #241 (sizer recalibration — this
  period's frozen data cuts against its premise for the *a-priori* sizer: "oversized"
  estimates built ≥100 KB in 8 of 10 cases, "watch"/"ok" in 0 of 8; read that before
  retuning), #244 (flow header), harness#435, #544, #545.

## How effectiveness will be judged

- **The round trigger is gone.** For the next five bundles that build, no §6 size item may
  read "round(s) already spent". A size item that does appear must name a patch size or a
  file count.
- **The ladder now climbs unattended.** For the next bundle that needs more than two rounds
  and has a patch under 100 KB, `loop-telemetry.json` must show attempts 3+ that ran without
  a sign-off between them. If the flow still stops at round 2, read its stderr "not
  auto-iterating" line to find which rule stopped it.
- **Big patches are still caught.** The next bundle over 100 KB must still carry a size item
  in §6 — if not, the table edit broke the size triggers too.
- **The routed issues.** At the next review, read the state of wyrd-pdca#248 and
  harness#575, not just that they exist. Until #575 lands, a prior-art T5 row on a patched
  bundle is expected.

# Act review — 2026-09-28 — builder baseline sonnet/xhigh → opus/medium (no new frozen cycles; decided by Eduard Ralph in session)

> Out-of-band Act: a configuration decision, applied in getwyrd/wyrd-pdca#254. No frozen
> bundle is re-read and no contribution disposition is re-decided.

## What the records exposed

- **The sonnet first tier bought a rebuild, not a result.** Of the 96 bundles in the record
  with a `loop-telemetry.json`, four record a sonnet first attempt (#655, #661, #693 on
  sonnet/high before 2026-09-20; #813 on sonnet/xhigh after). All four escalated, at 3, 4, 3
  and 5 attempts (mean 3.75). The opus/max first attempts (9 bundles, the old
  `opus-xhigh`/`opus-max` pin) escalated in 5 of 9; the two opus/xhigh first attempts (#771,
  #772) both escalated. The other 81 predate per-attempt model telemetry and say nothing
  either way. (An in-flight, unrecorded bundle, #740, is a fifth sonnet-first escalation;
  it is not in the record and is not counted here.)
- **The 09-20 ladder climbed by model first.** Tier 1 sonnet/xhigh, tier 2 opus/xhigh: the first
  step up was a bigger model at the same effort, so a sonnet miss cost one full build and Check
  before the model that ends up doing the work ran at all.
- **Sign-off and publish ran the mechanical prose steps on sonnet/medium.** Nothing in the
  record faults them; they move with the baseline so one model family's judgment reads the
  builder's output end to end.

## Process deltas

- Gates / leaves: **builder tier 1 is opus/medium** — the biggest current model at a moderate
  effort, instead of a smaller model at full effort. The ladder now climbs by effort first
  (tier 2 opus/xhigh, attempts 2 to 4) and by family second (tier 3 fable/xhigh, attempt 5 on).
  `Do model:` pins are unchanged (`sonnet` stays as an explicit pin for a knowingly small slice;
  `opus` pins tier 2 as the first attempt; `opus-max`, `fable` as before) and set the first
  attempt only.   (`pdca.toml` `[leaves.builder]`, `[[leaves.builder_escalation]]`,
  `[[leaves.builder_variant]]`)
- Gates / leaves: **sign-off and publisher on opus/medium** (were sonnet/medium).
  (`pdca.toml` `[leaves.signoff]`, `[leaves.publisher]`)
- Verified: `select_builder` resolves attempts 1..6 as opus/medium, opus/xhigh ×3, fable/xhigh
  ×2 for an unpinned bundle; a `sonnet`, `opus-max` or `fable` pin sets attempt 1 only.
  *Freeze (wyrd-pdca#243):* config-only.

## How effectiveness will be judged

- **Fewer escalations.** Of the next ten unpinned bundles that build, at most five reach
  attempt 2 (the sonnet baseline: four of four). If the rate is unchanged, the first tier's
  effort is the next knob (opus/high), not the model.
- **Fewer attempts per bundle.** The mean length of `attempts` in `loop-telemetry.json` over
  those ten bundles is at or below 3 (the four sonnet-first bundles: 3.75). Attempt count is
  the only cost the harness records per attempt — there are no duration or token fields —
  so cost is judged by it and by nothing finer.
- **Telemetry matches the ladder.** `loop-telemetry.json` for the next five bundles that
  iterate records attempt 1 as opus/medium (or the brief's pin), attempts 2 to 4 as
  opus/xhigh, attempt 5 on as fable/xhigh — never a tier the ladder does not assign.
- **No new fault class in sign-off or publish prose.** The harness records no first-attempt
  outcome for either leaf (`T4-contribution` is deferred at Check and only printed at
  publish; a sign-off re-prompt leaves no artifact), so the measure is what the record does
  keep: over the next five COMPLETE bundles, no `SUMMARY.malformed-*` quarantine file, and
  no §10 Act-candidate line naming a sign-off or publisher prose fault (a hand-edited
  `commit-msg.txt` / `pr-description.md`, a decision the human had to re-state). The
  sign-off human records such a fault in §10 when it happens; that is the observation.

# Act review — 2026-10-01 — wave sequencing back to stacked PRs (no new frozen cycles; decided by Eduard Ralph in session)

> Out-of-band Act: a configuration decision. No frozen bundle is re-read and no contribution
> disposition is re-decided.

## What the records exposed

- **Merge mode stops the whole batch on one wave's finding.** Under `wave_mode = "merge"` the
  driver merges each non-final wave's PRs only on a settled-green full rollup
  (`merge_requires = "all"`); a finding on those checks refuses the merge, and the run STOPs at
  that wave boundary with every later wave unbuilt. The current batches are deep chains —
  #809's split alone is four waves (839/840 → 841 → 842 → 843, with #810 behind 842) — so one
  red item on wave 0 strands the rest of the chain until a human re-runs it.
- **Stack mode as shipped could not carry a multi-wave batch here** (PR #262 review, both
  P1). `integrate.fold` rebuilt `pdca-integration/<base>` from the base and force-pushed it on
  every fold, so a middle wave's PR — opened against that branch — found its own change in its
  base after the next fold and went stale inside the same run (the wyrd #675/#676 shape).
  And `publish` opened wave 1+ PRs against that branch, which nothing merges into `main`, so
  merging them bottom-up never landed them. Fixed by two instance deltas, landing before this
  switch: one integration branch per batch (getwyrd/wyrd-pdca#265, eduralph/pdca-harness#591)
  and an append-only fold over the real PR branches with every wave PR targeting `main`
  (getwyrd/wyrd-pdca#266, eduralph/pdca-harness#593).
- **Stack mode's verification gap is closed.** C4-verify now tests a wave>0 bundle against the
  folded integration branch (`$PDCA_VERIFY_BASE`, eduralph/pdca-harness#273, closed
  2026-07-12; `engine/scripts/run-verify.sh` resolves it), so the base a stacked PR sits on is
  the base it was verified against.

## Process deltas

- Gates / driver: **`wave_mode = "stack"`** (was `"merge"` since 2026-08-02). The merge-mode
  keys (`merge_method`, `auto_merge`, `merge_wait_secs`, `merge_requires`, `merge_sync_base`)
  are inert under stack and kept as set, so switching back restores them exactly.
  (`pdca.toml` `[driver].wave_mode`)
- Docs: `docs/INTEGRATION.md` §2 "Wave sequencing" and §10 "Ready-mark gate" updated (the
  driver merges nothing again; every PR waits for the human), and the #273 note corrected
  (closed upstream, honoured by `run-verify.sh`).
- Operating rule, not config: **merge a run's PRs bottom-up, with merge commits** (not
  squash). A later PR shows its predecessors' changes until they merge, then only its own.
- Prerequisite: getwyrd/wyrd-pdca#265 and #266 merge BEFORE this switch.

## How effectiveness will be judged

- **A red finding no longer strands a batch.** The next multi-wave run in which a wave's PR
  checks raise a finding still builds every later wave and opens its PR (read the run's
  stderr: no "wave k did not merge; STOPPING").
- **No stacked PR goes stale.** Over the next three multi-wave runs, no wave PR turns `dco`
  red, CONFLICTING or empty after a later fold, and every PR's base is `main`. One occurrence
  means #266's append-only fold has a hole.
- **Everything lands.** After a run's PRs are merged bottom-up, every accepted bundle's change
  is on `main` (not stranded on an integration branch).
- **Verification follows the stack.** For the next wave>0 bundle, `gate-logs/C4-verify.log`
  names its batch's own `origin/pdca-integration/r-<key>/main` as the base it reset to.

# Act review — 2026-10-01 (cont.) — parallel milestone tracks (no new frozen cycles; decided by Eduard Ralph in session)

> Out-of-band Act: a planning decision on how work flows, from reading the open milestones'
> proposals. No frozen bundle is re-read and no contribution disposition is re-decided.

## What the records exposed

- **One milestone at a time, and the cap enforces it.** `scripts/plan-cap` read 23 bundles
  past Plan against the P1 cap of 6: 18 Alpha, 5 blackbox tester. With one global cap, Alpha's
  backlog closed intake for every other milestone, including ones that do not touch Alpha's
  code at all.
- **Several milestones can run beside Alpha without touching its code** (Alpha is
  custodian/core/dst staged-multipart work):
  - blackbox tester (proposal 0017): a new `crates/validate` plus `xtask`, out of process over
    S3, barred from depending on `wyrd-*` crates (0017:559-575); its chain #774 → #775 → #741
    → #742 is already briefed, and its endurance run is Alpha's release evidence;
  - M5 internal CA (0011, accepted): M5.1–M5.2 are `traits` plus a new `identity-dev` crate;
    `core`/`custodian` explicitly unchanged (0011:465-467);
  - M6 encryption at rest (0012, accepted): M6.1 is `traits` plus a new `keyservice-file`
    crate.
- **Others would collide or are not ready:** M6.3/6.4 edit `core/write.rs` and
  `core/metadata.rs` and change the on-disk format; M7.1 edits custodian `reconcile_step`;
  M8 needs M7 and board ratification; TiKV is stood down (#443).
- **Lanes are bounded by memory, not by tracks.** `pdca.toml`'s leaf memory budget is 32G per
  lane worst case (reviewer 16G + two always-on advisory leaves 8G each). Four lanes would be
  128G against 122 GiB — the page-cache pressure that let oomd kill the whole driver in
  August. Three lanes is 96G.

## Process deltas

- Ruleset: **wyrd-pdca-P1 is per track.** Each track (`alpha`, `blackbox`, `m5`, `m6`) has
  its own cap of 6; an untagged brief counts as `alpha`. (`docs/INTEGRATION.md` §11)
- Gates: **`scripts/plan-cap --track <t>`** counts only track `t`'s bundles (a brief's
  `- **Track:**` field) and prints the others for context. (`scripts/plan-cap`,
  `tests/test_plan_cap.py`)
- Spec template + agent prompts: **`- **Track:**` field** in the `brief`, `plan-pointer` and
  `design-proposal` templates; the planner and splitter always pass `--track`, and split
  children inherit the parent's track. (`templates/*.tpl`, `agents/{planner,splitter}.md` and
  the `.claude/agents/` copies)
- Gates: **the open tracks are one list, and a wrong track is refused, not charged to
  `alpha`** (PR #264 review; INSTANCE DELTA eduralph/pdca-harness#594). `[intake].tracks` in
  `pdca.toml`; `plan-cap --track m7` exits 2; `/handoff` requires an open Track on every
  brief leaving Plan; split children get the parent's track written in, and a child naming
  another is refused before any sub-issue is filed. The in-flight blackbox briefs (#738,
  #741, #742, #774, #775) were tagged `blackbox` by hand, since they predate the field.
  (`src/pdca_harness/{tracks,handoff,split}.py`, `templates/split-proposal.md.tpl`,
  `tests/test_tracks.py`)
- Driver: **`lanes = 3`** (was 2), with the budget comment updated to 3 × 32G = 96G.
  (`pdca.toml` `[driver].lanes`, `leaf_memory_max` comment)
- Tracks opened now: `blackbox` (#774 → #775 → #741 → #742), `m5` (M5.1 #302, M5.2 #303),
  `m6` (M6.1 #315). Not now: M6.2+ (needs M5.5), M6.3+ and M7.1+ (Alpha's code), M8 (needs M7).
  M5.1 and M6.1 both add a trait to `crates/traits` and a crate to the workspace; their
  briefs declare `Conflicts with` each other.

## Follow-ups routed

- **Concurrent stack-mode runs overwrote each other's fold** (`integrate.integration_branch`
  depended only on the base, and each fold force-pushed its own run's patches). Resolved by
  #265 (one integration branch per batch, eduralph/pdca-harness#591) and #266 (append-only
  fold over the real PR branches, eduralph/pdca-harness#593), both merged: tracks may run as
  separate `pdca flow` runs.

## How effectiveness will be judged

- **Tracks move together.** Within two weeks, bundles from at least two non-Alpha tracks reach
  COMPLETE while Alpha keeps completing its own.
- **Each track stays under its own cap.** `scripts/plan-cap --track <t>` for every track reads
  at or under 6 at the next Act review, Alpha excepted until its backlog drains.
- **No cross-track conflicts.** No fold `IntegrationError` and no conflicted PR between two
  tracks. One occurrence means a track boundary was drawn wrong; re-read which crates each
  touches.
- **Sign-off keeps up.** AWAITING_SIGNOFF never exceeds the lane count for more than a day; if
  it does, three lanes is more than one human can sign off, and lanes go back to 2.
- **Memory holds.** No leaf killed at its cap and no oomd kill in the next five multi-lane runs
  (each leaf's `*.memory.jsonl` shows the peak).


# Act review — 2026-09-30 — cycles considered: 115, 116, 117, 139, 140, 141, 142, 143, 144, 145, 146, 150, 151, 152, 154, 155, 195, 196, 197, 198, 203, 204, 205, 207, 251, 252, 253, 254, 255, 256, 257, 258, 268, 285, 286, 287, 288, 290, 330, 346, 347, 348, 349, 350, 356, 364, 365, 366, 398, 399, 405, 406, 407, 408, 409, 419, 430, 431, 438, 439, 440, 441, 454, 455, 458, 468, 469, 470, 477, 490, 503, 504, 505, 506, 507, 509, 510, 554, 575, 576, 577, 634, 635, 637, 638, 648, 649, 650, 655, 661, 662, 663, 664, 681, 685, 691, 692, 693, 695, 696, 697, 710, 715, 716, 717, 741, 742, 771, 772, 774, 775, 776, 800, 803, 804, 808, 809, 813, 814

## What the cycles' records exposed
- [act_candidates] 6× plan advisory: 5 finding(s); brief revised: yes (plan-advisory-*.md)
- [act_candidates] 4× plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- [needs_human_classes] 17× size backstop — this slice is behaving oversized:
- [needs_human_classes] 9× t4 batched multi-pass rubric review (3x codex, union,
- [needs_human_classes] 8× confirm the close disposition 'split' (no patch was
- [needs_human_classes] 8× c4 per-fix red->green: this patch's test red pre-fix,
- [needs_human_classes] 8× advisory code-review lens is a stub here; a
- [needs_human_classes] 6× c4 wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) failed
- [needs_human_classes] 6× validation — fitness-to-purpose — human must decide whether
- [needs_human_classes] 5× c4 verification (red→green) — decide whether to accept
- [needs_human_classes] 4× validation — fitness-to-purpose — human sign-off must decide
- [needs_human_classes] 4× validation — fitness-to-purpose — is this the right
- [needs_human_classes] 3× t5 — t5 judgment — oracle is reviewer
- [needs_human_classes] 3× validation — fitness-to-purpose — decide whether the in-process
- [needs_human_classes] 2× v — validation — fitness-to-purpose — always-human (gate
- [needs_human_classes] 2× c5 — c5 causal adequacy — oracle is
- [needs_human_classes] 2× v — validation — fitness-to-purpose — always-human. does
- [needs_human_classes] 2× t5 — t5 judgment — oracle is "reviewer
- [needs_human_classes] 2× t3 runtime
- [needs_human_classes] 2× validation — fitness-to-purpose — decision owed: confirm the
- [needs_human_classes] 2× confirm the close disposition 'likely-close' (no patch was
- [needs_human_classes] 2× c4 wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable
- [needs_human_classes] 2× c4 wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) flaked
- [needs_human_classes] 2× t5 judgment — confirm affected-path prior art across
- [needs_human_classes] 2× c1 spec — resolve the one-file scope against

## Process deltas  (TODO — the human decides these; each must be located)
- Spec template: <field added/clarified/removed>            (path)
- Ruleset: <rule added/retired/relaxed/tightened>           (path:line)
- Gates: <check added/promoted/moved>                       (path:line)
- Agent role prompts: <agents/*.md / skill adjustment>      (path:line)

## How effectiveness will be judged
- The next Do phases should not recreate <specific issue>. Watch the next K cycles.

# Act review — 2026-09-30 (decided) — cycles considered: 682, 711, 721, 736, 738, 741, 742, 774, 775, 776, 777, 809, 810, 839, 840, 841, 842, 843, 852, 854 (decided by Eduard Ralph in session)

> This entry completes the 2026-09-30 stub above, whose "Process deltas" and "How
> effectiveness will be judged" sections were left as TODO placeholders. The log is
> append-only, so the stub stays as written. The index held 133 frozen cycles; 113 were
> reviewed through 2026-09-20 (cont.), and the 20 above are the new ones. No contribution's
> disposition is re-decided here.

## What the records exposed

- **A brief's scope fence clashes with the rubric's same-PR obligations.** Docs currency
  (`AGENTS.md:154`), Tier-0 DST (`:190`) and "Deferrals are settled" (`:200`) require work
  the fence excluded, and the brief neither allowed it nor recorded a deferral.
  - #776: one-file scope vs. an architecture-doc update. Three §6 items for one question,
    and T4 re-fired across rounds.
  - #841: DST out of scope with no `// deferred: #N` marker, so T4 blocked three times.
  - #843: delivered the coverage that `restore.rs:785` marks `deferred: #843`, but couldn't
    remove the marker (two §6 items).
- **"Settled" decisions in briefs that the plan advisory can't verify.** They were made at
  earlier PDCA sign-offs (bundle §9), not in the tracker, and the advisory saw empty or
  missing `notes.json` / `sources/`. Seen in #721, #738, #741, #839 and #852.
- **C5 mutants scored real mutants "unviable".** Wyrd's `warnings = "deny"` makes a body-stub
  mutant fail to compile. In #842, 28 of 36 were unviable; with `--cap-lints=true` the result
  was 25 caught, 2 missed, 9 unviable, and the 2 missed were real test gaps. In #775, 16 were
  unviable for the same reason.
- **Sign-off items carried round to round unchanged.** Not re-checked, not de-duplicated, and
  sometimes parsed from prose.
  - #776 kept a passed C4 timeout and an item made from "No NEEDS-HUMAN …".
  - #776 listed the same scope question 3 times; #842 listed one prior-art question 5 times.
- **"Carry to #N" work has no path to #N's Plan.** #776 carried five items to #777 after
  #777's brief was written.
- **The plan advisory calls an unmerged `Depends on` prerequisite a false base.** Seen in #741,
  #738 and #852.
- **Already-filed upstream issues recurred:**
  - #575, prior-art questions to the human: #776, #810, #842, #854.
  - #556, the size backstop just over 100 KB: #810 at 111 KB, #852 at 101 KB, #854 at 104 KB.
- **Split closes and always-human items** (fitness-to-purpose, close-disposition 'split' on
  682/711/721/736/741/809) behaved as designed. No delta.

## Process deltas

- **Agent role prompts + spec template (D1), filed upstream as eduralph/pdca-harness#640.**
  The planner reconciles the scope fence with the target repo's same-PR review obligations:
  each is in scope, deferred (tracking issue plus a marker Do must add), or n/a. A slice that
  delivers an existing `deferred: #N` puts the marker's removal in scope. The brief gets a
  `Rubric obligations:` line under Scope. Locations: `agents/planner.md:271` ("Verify before
  you hand off"), the `.claude/agents/planner.md` copy, and `templates/brief.md.tpl:58`.
  Lands with the upstream change.
- **Spec template + agent role prompts (D2), filed upstream as eduralph/pdca-harness#641.**
  The brief gets a `Settled decisions:` field: each decision is quoted and cites its record
  (tracker comment URL or `results/issue_N/iteration-vK/SUMMARY.md` §9). The planner verifies
  prior decisions as claims, and the plan advisory accepts a quoted, cited entry. Locations:
  `templates/brief.md.tpl:58`, `agents/planner.md:276` (step 1), and `agents/plan-reviewer.md`.
  Lands with the upstream change.
- **Gates (D3), applied here:** C5-mutants runs with `--cap-lints=true`, so denied warnings no
  longer make mutants unviable. (`scripts/mutants-in-diff:41`, with a rationale comment above
  it; the `pdca.toml:1543` row is unchanged.)

## Follow-ups routed (not process deltas)

- **Upstream harness (eduralph/pdca-harness), new:**
  - #642: deferred NEEDS-HUMAN items are not re-checked against the current round, not
    de-duplicated, and are parsed from prose (#776, #842).
  - #643: "carry to #N" items never reach #N's Plan (#776 → #777).
  - #644: the plan advisory reports an unmerged `Depends on` prerequisite as a false base
    (#738, #741, #852).
- **Upstream harness, evidence added to existing issues:**
  - #575 (prior-art on a synthetic one-commit target): comment 5998683824.
  - #556 (size-backstop tolerance band): comment 5998684240.
  - #364 (sign-off interview; the §6 triage-table request from issue_776): comment 5998684601.
- **Wyrd tracker (getwyrd/wyrd), code follow-ups from §10:**
  - #866: roles accept unknown flags and `--flag=value` without complaint (#738).
  - #867: `AWS_SESSION_TOKEN` is ignored (#774).
  - #868: the blackbox guard allows build-deps and matches by name prefix (#775).
  - #869: CLI and runbook disagree on the not-complete rule; align to rule 1a (#810).
  - #870: a `restore_staged_report` leg passes for the wrong reason (#841).
  - #871: no test covers `part_chunks` skipping an unreadable `part:` record (#842).
  - #872: stale `deferred: #843` marker and pin list (#843).
  - #873: a bad `--endpoint` is reported as `NoResponse`, and GET has no whole-transfer
    deadline (#852).
  - Already filed: #855, the missing `retire:bytes` re-check (#842).
- **Open Act item.** `cargo xtask ci` hit its 7200 s limit in #776 and #842, inside
  `crates/server/tests/custodian_day_one.rs`, which passes in 0.19 s on its own. Two cases
  aren't enough to diagnose it. Owner: Eduard Ralph. Next step: at the next review, file a
  Wyrd bug if a third C4 timeout lands in the same test.

## How effectiveness will be judged

- **D3 (applied now).** Over the next five bundles with a C5-mutants row, unviable mutants are
  under a third of those tested. Each "unviable" left in `gate-logs/C5-mutants.log` fails for
  a reason other than a denied lint (unused variable, dead code).
- **D1 (once #640 lands).** Over the next ten briefs with a tight scope fence, no §6 item is a
  clash between the fence and docs currency, DST, or a deferral marker. Each such brief has a
  filled `Rubric obligations:` line.
- **D2 (once #641 lands).** Over the next ten briefs that cite an earlier decision, no
  plan-advisory finding is an "unsupported settled decision" complaint about a decision that
  was in fact made.
- **Routed items.** At the next review, re-check #642–#644 and the eight Wyrd issues for an
  owner and state. If #642 has landed, no §6 row repeats a question or keeps an item whose
  gate passed.

# Act review — 2026-09-30 (cont.) — the same 20 cycles, re-read beyond the index (decided by Eduard Ralph in session)

> Second pass over 682 … 854 (the set above). The Act index reads only each bundle's live
> `SUMMARY.md` §6/§7/§10, so this pass also read the archived `iteration-v*/SUMMARY.md` §10,
> `session-carry-forward`, and `pr-description.md` ("Known limits" / "Follow-ups" / "Out of
> scope"). It also re-checked live §10 lines the first pass had not routed. It found 17 items
> the first pass missed. No disposition is re-decided.

## What the records exposed

- **The index loses follow-ups, which confirms upstream #608 and #636 on this instance.** Of
  the 17, five were §10 lines that exist only in an archived iteration (#742 v7, #742 v8,
  #809 v1, #854 v6; #777 v4 was a note on open #698 and needs nothing). Seven were written only
  in PR descriptions. The `session-carry-forward` files held only auto-iterate rebuild orders
  that the next round acted on; nothing deferred was found there.
- **A new tool dependency reached a release workflow with no doctor check.** #742 made
  `release.yml:41-42` lint `install.sh` with `shellcheck`, and `pdca.toml` had no row for it.
  This is the same reactive-registration pattern as docker/openssl (#252-254) and protoc
  (#365); eduralph/pdca-harness#263 stays the forcing function.
- **A mutation-gate timeout went unused as a size signal.** #809's C5 timed out at 7200 s on
  64 mutants, and the human read that as "slice too big"; the size signal doesn't consider it.

## Process deltas

- **Gates / doctor, applied here:** `[[doctor.checks]]` row `shellcheck` (WARN, group
  `engine`). (`pdca.toml:1312-1317`, with its rationale comment at `:1308-1311`)
- **Size signal, filed upstream as eduralph/pdca-harness#645:** a C5-mutants timeout or a high
  mutant count counts as an oversize indicator. Lands with the upstream change.

## Follow-ups routed

- **getwyrd/wyrd:**
  - #874: the CI path filter treats every `*.md` as docs-only, so a README-only change that a
    test pins merges green (#742 v7).
  - #875: `xtask dist --host` ignores `CARGO_TARGET_DIR` (#742 PR).
  - #876 (`release-gating`): run `fdb-image.yml` on a PR and a manual `release.yml` before the
    first tag after #742.
  - #877: connection reuse, and ending the per-upload DNS lookup, before high-rate validator
    scenarios (#854 PR + v6).
  - #878: `https://` (TLS) support in the validator's S3 client (#852 PR).
  - #879: `wyrd put` still accepts `--chunk-size 0` (#738 PR).
  - #880: raising the 16 MiB chunk ceiling needs a transport change (gRPC size, D-server
    memory, timeouts) (#738 PR + §6).
  - #881: restore counter docs and CLI text are inexact for an INCOMPLETE run (#839).
  - #882: metric vs. report-field unit mismatch for untrusted staged records (#839).
  - #656, comment 5998992104: proposal 0016's reaper and operator-abort rows use the
    `{session, parts}` shape that crosses `MAX_VALUE_BYTES` (#842 PR). #659 already carries a
    matching note.
- **Open Act items** (owner Eduard Ralph; revisit at the next review):
  - #711 stays open as an umbrella until #721 and #722 land (both open). Close it by hand then.
  - #711 §10: the "Duplicate-ChunkId: one plan, not two" cleanup in `rebalance.rs` (flat +
    segmented) was dropped at Plan with no tracker item. You decide whether to file it; #700
    is related but not the same.
  - #721 §10: Plan re-ran on an already-split parent. Likely covered by eduralph/pdca-harness
    #481 and #597 (both closed). Watch only; file if it recurs on a split accepted after #481.
  - #841 §10: C4-diff-cov applied the patch to bare `origin/main`, so a stacked bundle got no
    figure. Seen in the merge-mode era. Under `wave_mode = "stack"` (since 2026-10-01) the gate
    takes its base from `run-verify.sh --print-base`. Check the next wave>0 bundle's
    `gate-logs/C4-diff-cov.log`; if its `base_ref` is still `origin/main`, file upstream.

## How effectiveness will be judged

- **shellcheck:** no bundle that touches `deploy/dist/install.sh` goes red on the release
  lint for want of the tool. `pdca doctor` warns on a host without it.
- **#645 (once it lands):** the next bundle whose C5 row times out shows a size-backstop item
  at sign-off.
- **Index coverage:** until #608 and #636 land, each Act review also sweeps archived
  `iteration-v*/SUMMARY.md` §10 and `pr-description.md` "Known limits" / "Follow-ups". At the
  next review, record how many items only that sweep found; zero means it can stop.

# Act review — 2026-10-14 — cycles considered: 656, 666, 671, 686, 722, 767, 778, 779, 894, 895 (decided by Eduard Ralph in session)

> These are the ten frozen cycles the 2026-09-30 reviews did not cover. The index holds 143;
> the other 133 were reviewed before. No disposition is re-decided.

## What the records exposed

- **The gating T4 batch review leaves no evidence that it reviewed the diff.** 779 (26.8 s,
  31 KB patch) and 895 (13.03 s, 134 KB patch) each passed with `0 blocking, 0
  recorded-rejected, 0 noise-dropped`. Two independent reviewers flagged that a cached or empty
  pass would leave the same one-line log. There are two causes in `scripts/review-branch`.
  `:283` runs `codex exec` with no model and no effort, while every other Codex leaf is pinned to
  `gpt-6-astra` (`pdca.toml:613`, `:729`, `:911`, `:976`), against the 2026-07-24 "pin every
  leaf" decision. And `:486-488` prints a pass's note only when the pass fails, so a clean run's
  `review-batch.md` is 563 bytes of boilerplate.
- **One base-wide advisory turned every bundle red, and each planner named it differently.**
  RUSTSEC-2026-0346/0349 (rustls 0.21.12 via tikv-client 0.4.0) failed the all-features
  `cargo deny` step on base `7bf7eb9` for 666, 671, 686 and 767. The planners declared it as
  `wyrd-base-advisories`, `deny-all-features-advisories` and `all-features-advisory-baseline`;
  686 recorded 3 automatic rebuilds per bundle. The fixes are on wyrd main: the waiver
  (`deny-all-features.toml:160,167`, getwyrd/wyrd#900) and `xtask ci` running every step instead
  of stopping at the first failure (getwyrd/wyrd#901, PR #904). This answers the 666 §10 "gate"
  item. What remained was a single standing id for this failure.
- **The 2026-09-30 open item on C4-diff-cov's base came back positive, and the cause is in this
  repo's config.** For 779 (`Depends on: 778`, `stack-base` = `pdca-integration/main-r6da1b5689252`),
  `coverage/diff-cov.json` records `"base_ref": "origin/main"`. The build therefore lacked 778's
  `version` module (`E0433`), and the row misreported "executed 0 tests". The cause is
  `verifies_base = false` on the C4-diff-cov row (`pdca.toml:1527`), added by `8ad0df6`
  (2026-09-28). Its message says run-verify.sh is "the only script that reads" the base, but
  `run-diff-cov.sh:685` reads it too, through `run-verify.sh --print-base`. So the driver gives
  the row no base, and the ladder falls through to `origin/main` without the fallback warning.
  This is an instance config value, not an upstream bug.
- **Planning patterns already owned upstream.** 778's absolute rule ("distinct inputs never
  become one identity") cost 4 rounds on a ~3-line feature (101 KB). That is
  eduralph/pdca-harness#705, which is open. The brief's scope fence clashed with the repo's
  docs-currency and deferral-marker rules in 767, 894 and 895 (and in 843 before them). That is
  eduralph/pdca-harness#640, also open. No new delta.
- **No delta warranted for the rest.** The new-API "no isolable red" items (894, 895) are the
  expected cost the 2026-09-20 review chose to keep. The size backstop (671, 722, 778, 894, 895)
  is owned by getwyrd/wyrd-pdca#275. Fitness-to-purpose is always the human's call. The split
  disposition (656) is already owned by #239 and harness#545.

## Process deltas

- **Gate, filed as getwyrd/wyrd-pdca#276** (https://github.com/getwyrd/wyrd-pdca/issues/276):
  `scripts/review-branch:283` pins the passes' model and effort, using the same pin as the other
  Codex leaves. `review-batch.md` and the gate log record, for every pass (clean ones included),
  its index, wall time, stdout bytes, note and model/effort, plus the sha256 of the reviewed
  `patch.diff`. It needs a code change and a stub-codex test, so it is filed rather than patched
  in this session.
- **Doctor row, applied by Eduard Ralph 2026-10-15 (issue_620 re-plan), recorded here:**
  `[[doctor.checks]] id = "cargo deny all-features advisories"` (`pdca.toml:1394-1407`). It checks
  the base's all-features advisory wall with `--frozen`. Kept at `level = "WARN"`.
- **Agent skills, applied here: one standing id for that failure.**
  - Planner (`.claude/agents/planner.md:143-147`): reuse an already-registered doctor row's id,
    and name the base-advisory failure `cargo deny all-features advisories`.
  - Builder (`.claude/agents/builder.md:155-159`): when the unpatched base fails the advisory
    wall, declare exactly that token and propose no new row.
  - Verified: `dependency_halt.declared_dependencies` parses the spaced token whole, both bare
    and backticked.

## Follow-ups routed

- **getwyrd/wyrd-pdca** (this repo's config, not upstream):
  - #277 (https://github.com/getwyrd/wyrd-pdca/issues/277): C4-diff-cov measures stacked
    bundles against `origin/main`, because `verifies_base = false` at `pdca.toml:1527` cuts it
    off from the base ladder. This closes the 2026-09-30 open item about #841. It was checked
    against wyrd main `71e9b9f` and the template (v0.59.0 ships no `run-diff-cov.sh`), so it is
    not an upstream bug. A second case went on as comment 6244100178: in issue_895 (stacked on
    894) the same cause filed a red `fail` row ("patch.diff does not apply on origin/main")
    against a sound patch, where 779 had only got a wrong reason.
  - #278 (https://github.com/getwyrd/wyrd-pdca/issues/278): `engine/scripts/run-verify.sh`'s
    exit-77 branches (`:487-491`, `:521-541`) print no `PDCA-UNVERIFIABLE:` line. The harness
    falls back to the last output line, so §6 shows only "…why this slice has no isolable red
    (the cargo output is above)." That affects 12 summaries (655, 691, 692, 693, 715, 716, 741,
    771, 772, 852, 894, 895), and it is the index's 12× "c4 per-fix red->green" signal. The
    template's `run-verify.sh` has no such branch, so this is an instance bug.
- **Watch, not filed:** 895, a split child of 656, has no `notes.json` while its sibling 894
  does, so its plan reviewer could not check the brief's tracker-sourced "settled" claims. The
  review gap is upstream #641 (open). The missing file is a single case; file it if it recurs.
- **getwyrd/wyrd**, the §10 follow-ups that were not in the tracker (checked against main
  `71e9b9f`, 2026-10-18):
  - #910: 778, Unicode `trim()` collapses a whitespace-suffixed tag into the clean tag's
    identity (`crates/server/src/version/derivation.rs:42`, `:205`).
  - #911: 722, `repoint_chunk` should weigh `seg:` records at V/2 (`metadata.rs:593-600`).
  - #912: 671 item 4, no test pins the streaming PUT's length guard
    (`crates/server/src/lib.rs:418`).
  - #913: 671 item 5, a short `Content-Length` body answers 500, and the `IncompleteBody` arm is
    unreachable.
  - #914: 671 item 6, proposal 0017 still says a 5 GiB single PUT must succeed (`:291-293`).
  - #915: 671 item 9, the duplicate base64 encoder (`s3_put_object_ceiling.rs:623`).
  - #916: 686, no test pins the streamed GET to `resolve_chunk_map_owned` (`lib.rs:479`).
  - #917: 895, pin Abort's `InDoubt` branch (`multipart/abort.rs:335`); depends on PR #909.
  - #435, comment 6244015561: 666, tikv-client is abandoned and keeps drawing rustls-0.21
    advisories; we may need our own TiKV client.
  - 767's proposal-0017 fix is already on main (`777eb07`), so nothing was filed for it.
- **Upstream (eduralph/pdca-harness):**
  - #741 (https://github.com/eduralph/pdca-harness/issues/741): a documentation fix. The
    template's `verifies_base` guidance (`template/pdca.toml.jinja:992-999`, the
    `template/src/pdca_harness/gates.py` docstring and `:557` comment) says "exactly one such
    row". It should say that every row which resets to the bundle's base needs the flag. That
    framing led to `8ad0df6` and to #277 here.
  - Already covered: 778's absolute-rule rounds are #705, and the scope fence vs. the docs and
    deferral-marker rules (767, 894, 895) is #640. Both are open.

## How effectiveness will be judged

- **#276:** once it lands, every `review-batch.md` lists 3 passes with times, byte counts, the
  pinned model and the patch sha256. At the next review, compare clean-pass times before and
  after the pin; if clean passes stay under ~30 s on 100 KB+ diffs, consider a floor.
- **Standing advisory id:** the next base-wide advisory is declared as
  `cargo deny all-features advisories` in every affected bundle, and no bundle proposes a new
  row for it.
- **C4-diff-cov:** once fixed, the next wave>0 bundle's `diff-cov.json` shows its stack base,
  not `origin/main`.

# Act review — 2026-10-19 — cycles considered: 620, 653, 657, 743, 744, 768, 853, 926, 932, 933, 938 (decided by Eduard Ralph in session)

> These are the eleven frozen cycles the 2026-10-14 review did not cover. The index holds 154;
> the other 143 were reviewed before. No disposition is re-decided.

## What the records exposed

**No new process delta is warranted.** Every recurring signal in this batch already has an open
owner. The work this review produced is evidence on those owners and 12 code follow-ups.

- **The gating T4 batch review still leaves no evidence** (getwyrd/wyrd-pdca#276, open). 744
  (20.63 s, 121,798 B patch), 932 (21.18 s, 284,643 B) and 933 (38.65 s, 212,520 B) each passed
  with "0/0/0" and a 563-byte boilerplate `review-batch.md`, and each became a §6 item. The
  sentinel check is not the cause: the prompt's "NO FINDINGS" is mid-line
  (`scripts/review-branch:158`) and `NO_FINDINGS_RE` (`:102`) needs it on its own line, so Codex
  really answered "NO FINDINGS". 932's sign-off asked that the gate fail on such a run.
- **C4-diff-cov still measures stacked bundles against `origin/main`** (#277, open). 853 and 933
  (both `stack-base` = `pdca-integration/main-r42c5348f203d`) got a red `fail` row; 933's
  adversary then advised a rebase, the wrong action. Four cases now (779, 895, 853, 933).
  `verifies_base = false` is now at `pdca.toml:1533`.
- **Plan findings the revision already settled come back in §6** (eduralph/pdca-harness#692,
  open). 620, 744 and 933: the revised brief narrows the promise (620 `brief.md:34-36`, 744
  `:31-36`, 933 `:56-61`), but §6 still quotes the old wording.
- **Prior art cannot be checked on the reviewer's one-commit target** (harness#575, open): 620,
  653, 932.
- **"No isolable red" reaches §6 as a fragment** (#278, open): 653, 744, 932.
- **Already owned, nothing new:** size backstop (653, 744, 768, 932 oversized) → #275; split
  closes (657, 743, 926, 938) → #239 / harness#545, both closed and working as designed; scope
  fence vs. repo rules → harness#640; fitness-to-purpose is always the human's call.
- **Last review's standing advisory id works.** 620 and 768 both declared
  `cargo deny all-features advisories` (620 `brief.md:138`, 768 `brief.md:295`) and proposed no
  new doctor row.
- **The archived-iteration sweep found nothing.** Across the iterated bundles (620, 653, 744,
  768, 853), `iteration-v*/SUMMARY.md` §10 held no item missing from the final §10, and the only
  PR "Known limits" section (853) repeats its §10. The 2026-09-30 rule was "zero means it can
  stop", so the sweep is retired. harness#608 and #636 stay open for the root cause.

## Process deltas

- **No delta warranted.** A one-line config fix for #277 (`pdca.toml:1533`,
  `verifies_base = true`) was offered and declined by Eduard Ralph: fixes stay with their issues,
  this review only files. The sweep retirement above is a change to how Act reads the records,
  not to the system.

## Follow-ups routed

- **getwyrd/wyrd** (§10 code follow-ups, none previously filed; checked against main `9b1a3e2`):
  - #966 (https://github.com/getwyrd/wyrd/issues/966): 653, the flat-or-segmented choice counts
    chunks, not bytes (`crates/core/src/staged_publication.rs:418`, `:534`).
  - #967: 653, missing refusal and byte-boundary tests (root ceiling, `ChunkTooLarge`,
    `VersionOverflow`, two-row budget, resume pin).
  - #968: 653, **design issue**: a central cluster settings record (`KnobSet` is never loaded).
    Needs a design phase outside the PDCA cycle; for Eduard Ralph to schedule. No brief authored.
  - #969: 768, a repair tool for a far-future stored `modified`.
  - #970: 853, mismatched `x-amz-checksum-*` on a 503 splits GET from PUT/DELETE.
  - #971: 853, the 64 KiB budget counts decoded bytes, not wire bytes.
  - #972: 853, a plain GET answered 203/204/206 is accepted as the whole object.
  - #973: 932, staging tests (held intent + Abort, the reserve's `doubt.settle()`, the intent's
    session fence).
  - #974: 932, the adopt path ignores the session; `max_part_chunks = 0` passes the check.
  - #975: 932, assign an owner for the post-deadline publication gap before the multipart verbs
    ship (relates #566, #508, #927).
  - #976: 933, three untested renewal-race branches and the half-TTL wording (cites PR #965's
    branch).
  - #977: 933, proposal 0016's knob table lacks the renewal clamp.
  - #927, comment 6401209849: 932's over-limit body returns `StageOutcome::Staged`; an API-shape
    call for the #927 owner.
  - 620's native key-length gap is already #893; nothing filed.
- **getwyrd/wyrd-pdca** (this repo), evidence on open issues:
  - #276, comment 6401216001: 744, 932, 933, plus 932's request that an evidence-free clean run
    count as UNVERIFIABLE.
  - #277, comment 6401216258: 853, 933.
  - #278, comment 6401216419: 653, 744, 932.
- **Upstream (eduralph/pdca-harness)**, evidence on open issues:
  - #575, comment 6401216675: 620, 653, 932.
  - #692, comment 6401216905: 620, 744, 933.

## How effectiveness will be judged

- **#276:** the open item is now the most costly one. Until it lands, every bundle over ~100 KB
  pays one §6 item for T4. At the next review, count those items; if #276 has landed, check that
  each `review-batch.md` lists 3 passes with times, bytes, model pin and patch sha256.
- **#277:** the next stacked bundle's `diff-cov.json` shows its stack base, not `origin/main`.
- **Standing advisory id:** still holding if the next base-wide advisory is declared under
  `cargo deny all-features advisories` in every affected bundle.
- **Sweep retired:** if a later review finds a §10 item that only lived in an archived
  iteration, restart the sweep and add the case to harness#608.

# Act review — 2026-11-10 — cycles considered: 658, 659, 667, 927, 937, 955, 956, 1005, 1006, 1007, 1008, 1009, 1010, 1011, 1012, 1013, 1014, 1015, 1016, 1017, 1018, 1027, 1028, 1029, 1030, 1061, 1062, 1084 (decided by Eduard Ralph in session)

> These are the 28 frozen cycles the 2026-10-19 review did not cover. The index holds 182;
> the other 154 were reviewed before. No disposition is re-decided.

## What the records exposed

**No system-process delta is warranted.** The finding that looked like one is a deliberate
choice. The rest is either already owned or was routed below as work items.

- **The process checkout is pinned, on purpose.** Local `main` split from `origin/main` at
  `4fe47c2` (2026-10-29): 21 local `chore(records)` commits ahead, 8 merged commits behind.
  Eduard Ralph keeps it that way so the mainline does not shift during a long development
  cycle. So these are merged but **not live**: getwyrd/wyrd-pdca#288 (T4 model/effort pin
  and per-pass evidence, which closed #276), #287 (security reviewer leaf, #274), and
  #291–#296 (secret guard). Consequences for reading the records:
  - **#276 is closed but not live.** `review-batch.md` is still the 563-byte header in 1006,
    1009, 1010, 1013, 1029, 1030 and 1062, all built after #276 closed. That is the pin's
    expected cost, not a regression. The 2026-10-19 effect check moves to "first bundle built
    after the next sync".
  - **§10 requests for merged work are noise.** 927, 956, 1027 and 1030 each asked again for
    what #288 does. Act reads these as "merged, waiting for sync" and does not file them again.
  - A doctor check for "checkout behind origin" was proposed and dropped, because it would
    fire on every run by design.
- **Already owned, nothing new:**
  - Prior art cannot be checked on the reviewer's one-commit target (1007, 1008, 1018, 1062)
    → eduralph/pdca-harness#575.
  - Stacked diff coverage is measured against `origin/main` (1013) → #277.
  - Size backstop on oversized slices (1007, 1008, 1013, 1061, 1062, 1084; 1084 at 451 KB)
    → #275 / harness#719.
  - Plan findings come back in §6 after the brief settled them (658, 659, 937, 956)
    → harness#692.
  - New-API "no isolable red" (955, 1007, 1013, 1027, 1061): a cost kept on purpose since
    2026-09-20.
  - Split closes (658, 659, 927, 937, 1012, 1014, 1017) work as designed. Fitness-to-purpose
    is always the human's call.
- **C4-verify's record overstates what it showed.** Both issues are in this repo's
  `engine/scripts/run-verify.sh`. A green-only run (`:494-503`, exit 0) is recorded as `pass`
  under the "red pre-fix, green post-fix" label (`pdca.toml:1501`), and it counts toward
  `promote_after = 3`. 11 of 68 bundles with a C4-verify log were green-only (774, 776, 843,
  933, 956, 1008, 1009, 1010, 1028, 1029, 1030). Separately, the PASS line prints tests
  *run* as tests *red* (`:194-197`, `:550`; 1006: "42 ran red" where 39 failed).
- **`plan-cap` counts a close bundle waiting for Check.** 1014: 508, 625 and 633 carry
  `close-disposition = split` with no `check-gates.json`, so they read BUILT
  (`src/pdca_harness/state.py:342-368`, correct) and `scripts/plan-cap:44` counts them. Their
  children spend budget slots too, so the same work is charged twice. This is this repo's rule
  P1, not a harness bug.
- **Carry-forward items were lost between slices.** #1007's four "must carry to #1008" items
  and #1027's two "add to #1028" tests appear in neither next brief. They were filed below.
  Watch for this (see "How effectiveness will be judged").

## Process deltas

- **No delta warranted.** The candidate delta (a doctor check that the checkout is current) was
  withdrawn once the pin turned out to be deliberate. The C4-verify and `plan-cap` items are
  filed as issues against this repo's code, to be fixed with their issues, as was decided on
  2026-10-19.

## Follow-ups routed

- **getwyrd/wyrd-pdca** (this repo):
  - #297 (https://github.com/getwyrd/wyrd-pdca/issues/297): run-verify.sh records a
    green-only pass as red→green, and it counts toward `promote_after`.
  - #298 (https://github.com/getwyrd/wyrd-pdca/issues/298): run-verify.sh's PASS line reports
    tests that ran as tests that ran red (1006).
  - #299 (https://github.com/getwyrd/wyrd-pdca/issues/299): plan-cap counts a close bundle
    waiting for Check (1014).
- **getwyrd/wyrd** (§10 code follow-ups, checked against main `e839e76`, none previously
  filed):
  - #1105 (https://github.com/getwyrd/wyrd/issues/1105): 955, a reply the HTTP parser refuses
    reads as `NoResponse`.
  - #1106: 955/956, S3 client test gaps (partial/conditional GET deadlines, bad `Expires`,
    empty list token, `~` in a bucket name).
  - #1107: 1007, four Complete-fence follow-ups #1008 did not carry.
  - #1108: 1009, the segmented "wrote nothing, not charged" leg.
  - #1109: 1010, `InDoubt` returned before `doubt.settle`, so `may_still_commit` over-reports.
  - #1110: 1011, **design issue**: the ~79 GiB per-object ceiling of the two-level chunk map
    (third level?). Needs a design phase outside the PDCA cycle; for Eduard Ralph to schedule.
    No brief authored.
  - #1111: 1011, `SessionTooLarge` wording, S3 terms and S3's 10,000-part cap in core.
  - #1112: 1015, the fdb-single-node cluster file lives under `target/` and is lost on a clean.
  - #1113: 1016, `RUST_LOG` leaks into the usage test; no test for a pass cut short by Ctrl-C.
  - #1114: 1018, operator-abort FDB label, empty env var, whole-fleet hint.
  - #1115: 1027/1028, four untested UploadPart commit branches.
  - #1116: 1061, a timing regression test for the O(N²) part-set lookup.
  - #1117: 1062, the drain waits forever, unaudited, on a departed D server.
  - #1118: 1062, two surviving `marks.rs:886` mutants.
  - #1119: 1084, the fallback picks a server absent from the fleet and reports `Satisfied`.
  - #1120: 1084, committed moves lack the drain fence and filter (predates #1084).
  - #1121: 1084, pin the vacated mark's stamp.
  - #1122: 927, proposal 0016's lease wording, and slots left held after a Complete rollback.
  - Comments: #511 (comment 7162734725, 1008's bucket pin), #670 (7162735298, three inputs
    for Complete), #625 (7162735918, fence stamp timing and held slots), #1026 (7162736512,
    the rise-then-fall epoch case).
  - Not filed: 927's brief notes for #1027 and #1030 (both since built).
- **Upstream (eduralph/pdca-harness):** nothing new. The 1014 item was first marked for
  upstream, then found to be this repo's rule (#299).

## How effectiveness will be judged

- **After the next sync:** the first bundle built after it has a `review-batch.md` with 3
  passes, times, bytes, the model pin and the patch sha256 (#276's original check), and a
  security-review advisory artifact (#287). Until then, T4 §6 items on bundles over ~100 KB
  are the pin's expected cost.
- **#297:** once fixed, green-only bundles show a distinct C4-verify result, and
  `pdca gates --promotions` no longer counts them.
- **Carry-forward:** at the next review, check each "#NNNN must carry" §10 item against the
  named next brief. A second lost carry is evidence for a Plan-side rule (the planner reads the
  predecessor's §10), which is not proposed yet.

# Act review — 2026-12-06 — cycles considered: 939, 1019, 1125, 1140, 1141, 1142, 1143, 1147 (decided by Eduard Ralph in session)

> These are the 8 frozen cycles the 2026-11-10 review did not cover. The index holds 190;
> the other 182 were reviewed before. No disposition is re-decided. Seven of the eight
> (all but 939) ran on a second host, from the checkout at `/home/eddie/development/wyrd`;
> 939 ran on saic.

## What the records exposed

**One process change was found, and Eduard Ralph is already changing the code it touches,
so no separate delta is recorded. Two bugs were routed: one harness bug (filed upstream and
here) and two wyrd follow-ups.**

- **The Check-side size check ignores a size the brief already accepted (1140, 1141, 1142,
  1143).** All four briefs (the move-only splits for getwyrd/wyrd#1139) carry
  `Size budget: accepted — move-only refactor`, which clears the Plan-exit guard
  (`src/pdca_harness/size_budget.py:107`, `accepted()`). The Check-side size check
  (`src/pdca_harness/assemble.py:468`) never reads that line, so each bundle got a "split
  this slice" NEEDS-HUMAN item that the human cleared again with the same reason. The size
  reasons alone should be dropped when the brief accepted them. The rounds and mutant-count
  reasons should stay, because 939 (6 rounds, 241 mutants) and 1019 were really oversized.
- **The reviewer's throwaway copy of wyrd drops the `.github/advisory-db` submodule (1125,
  1141, 1142, 1143, 1147).** `_reviewer_repo` exports the base with `git archive`
  (`src/pdca_harness/leaves.py:2991`), which leaves out gitlinks, and `git add -A -f`
  (`:3009`) can't put one back. Every independent `cargo xtask ci` re-run by the reviewer
  then fails wyrd's `xtask/tests/advisory_db.rs:65` and the `cargo deny` advisories step,
  so the C4 item goes to §6 for a reason unrelated to the patch. Harness code → upstream.
- **Diff coverage was not measured on the second host (1019, 1140, 1141, 1142, 1143).**
  `gate-logs/C4-diff-cov.log`: "cargo-llvm-cov not installed". saic has it (installed
  2026-08-16), and 939 measured fine there. The doctor row already exists
  (`pdca.toml:1437`, level WARN). This is a host setup gap, not a process gap.
- **Already owned or by design, nothing new:**
  - "`overall: pass` while the gating C4-ci row is unverifiable" (1125, 1141): by design.
    Unverifiable rows don't count toward `overall` (`src/pdca_harness/gates.py:49`); they go
    to §6 and the C6 guard, which is how both sign-offs handled them. At 1141 the timeout
    came from an earlier run; the frozen C4-ci passed in 297 s.
  - C4-ci 7200 s timeout (1125, and 1141's earlier run): the `request_capacity_planes` hang,
    getwyrd/wyrd#835.
  - C5-mutants cost (939: 6h08m over 7 rounds; 1019: 1h44m): getwyrd/wyrd-pdca#303.
  - Green-only C4-verify (1125): getwyrd/wyrd-pdca#297, still open.
  - Fitness-to-purpose is always the human's call (all eight).
- **Move-only side effects, watched but not acted on:** rustfmt-required reflows beyond
  "move-only" (1141, 1142, T5 each time), `tracing` events without an explicit `target:`
  changing their target when moved (1141, 1142), and comments in other crates pointing at
  the old file (1140). The #1139 series is finished (all four files done), so a planner rule
  now would serve no slice.
- **1019's ADR-0050 follow-up needs nothing now.** The new `operator_expiry_authorized`
  field would need a format epoch only if ADR-0050 were Accepted; it is still Proposed on
  wyrd main, and Eduard Ralph is content with that.

## Process deltas

- **No delta recorded.** The size-check finding above is real, but Eduard Ralph is changing
  the size budget himself, and this finding goes into that change instead of a separate
  delta or issue. Located: `src/pdca_harness/assemble.py:468` (Check-side size check) and
  `src/pdca_harness/size_budget.py:107` (the brief's accepted line it should read).

## Follow-ups routed

- **Upstream (eduralph/pdca-harness):**
  - #1057 (https://github.com/eduralph/pdca-harness/issues/1057): the reviewer copy (#419)
    drops git submodule entries, so the reviewer's full-gate re-run fails on any target with
    one. Related to #575 (same copy, different gap).
- **getwyrd/wyrd-pdca** (this repo):
  - #313 (https://github.com/getwyrd/wyrd-pdca/issues/313): tracks #1057 here, to be picked
    up with the template upgrade that carries the fix. Cross-linked from #1057.
- **getwyrd/wyrd** (939's two follow-ups accepted as open at sign-off; PR #1167 is still
  open, so line numbers cite its branch):
  - #1168 (https://github.com/getwyrd/wyrd/issues/1168): a wrong `--region` makes smoke exit
    4 (FAIL) instead of 2, because `AuthorizationHeaderMalformed` is not a
    `misconfiguration` cause.
  - #1169 (https://github.com/getwyrd/wyrd/issues/1169): a `--run-id` with an empty, `.` or
    `..` segment can write outside the guarded prefix behind a path-normalizing proxy.
- **Open Act item. Owner: Eduard Ralph. Next step:** on the second host (checkout at
  `/home/eddie/development/wyrd`; the records don't name the machine), run `pdca doctor` and
  install `cargo-llvm-cov` plus the `llvm-tools` component for toolchain 1.96.0, per the
  hint at `pdca.toml:1441`. Revisit at the next review.
- Not filed: a comment on getwyrd/wyrd#1134 for 1019's field (ADR-0050 still Proposed, by
  the human's decision).

## Effect checks from the 2026-11-10 review

- **#276 / #287 are live.** All eight bundles have a 3-pass `review-batch.md` with the model
  pin (`gpt-6.1-sol` / `high`), per-pass times and token counts, the patch sha256, and a
  `check-advisory-security-review.md`.
- **#297 not yet fixed.** 1125 is another green-only C4-verify recorded as a pass.
- **Carry-forward:** no "must carry to #NNNN" items in this batch. 939's two "file as an
  issue" items reached Act through §10 and were filed here, which is the designed path.

## How effectiveness will be judged

- **#1057 / #313:** after the upgrade that carries the fix, the reviewer's CI re-run on a
  bundle with a patch gets past the advisory-db test and `cargo deny`, and the C4 §6 item no
  longer cites a missing gitlink.
- **Second host:** the next bundle built there has a measured C4-diff-cov row, not
  "cargo-llvm-cov not installed".
- **Size budget:** after Eduard Ralph's change, a brief with `Size budget: accepted` and no
  extra rounds produces no size NEEDS-HUMAN item at Check.

# Act review — 2026-12-08 — cycles considered: 1083, 1085, 1099, 1163, 1164, 1175, 1176 (decided by Eduard Ralph in session)

> These are the 7 frozen cycles the 2026-12-06 review did not cover. The index holds 197;
> the other 190 were reviewed before. No disposition is re-decided. 1163 and 1164 ran on the
> second host (checkout at `/home/eddie/development/wyrd`); the other five ran on saic.

## What the records exposed

**Two real bugs in this repo's own code and config, each repeating across cycles, and five
wyrd follow-ups accepted at sign-off that nobody had filed. The settle bug went upstream and
the follow-ups to the wyrd tracker; the diff-coverage config was reviewed and left as is.**

- **Every settled round that finishes reports itself as interrupted (939, 1085, 1099, 1175,
  1176).** Each of these §6s carries "settled round INTERRUPTED before its re-review and
  SUMMARY finished", a no-verdict HUMAN item the human ticked off by hand every time.
  `src/pdca_harness/settle.py:197` assembles the summary while `settle-pending.json` still
  exists, and only `:198` deletes it; `src/pdca_harness/assemble.py:420-425` adds the item
  whenever the marker exists. Reproduced in session (marker present at assembly: `[True]`).
  `tests/test_settled_rounds.py` mocks `assemble_summary`, so no test saw it. The code is this
  repo's prototype of upstream eduralph/pdca-harness#1040 (getwyrd/wyrd-pdca#302, PR #308,
  "prototype here, upstream once proven").
- **Diff coverage never uses a stacked bundle's real base.** Commit 8ad0df6 (2026-09-28) set
  `verifies_base = false` on C4-diff-cov (`pdca.toml:1640`), on the belief that only
  `run-verify.sh` reads the base variables. `engine/scripts/run-diff-cov.sh:685` also reads them,
  through `run-verify.sh --print-base`; without them it falls back to `origin/main`. Across all
  bundles with a `stack-base` file, 23 record "patch.diff does not apply on origin/main" for
  C4-diff-cov (1085 in this batch), and 1176's "the shipped test did not pass under llvm-cov" fits
  the same cause (its tests need the stacked work). The row is advisory, so this never blocked
  anything; it just meant coverage was never measured on stacked work.
- **Already owned or by design, nothing new:**
  - Prior-art check on the reviewer's synthetic one-commit copy (1175, 1176):
    eduralph/pdca-harness#575 and #913.
  - C4-ci 7200 s timeout (1164) and 1085's 2h28m C4-ci: getwyrd/wyrd#835.
  - Reviewer copy without the advisory-db submodule: eduralph/pdca-harness#1057 /
    getwyrd/wyrd-pdca#313. This project is still on template v0.59.0.
  - Fitness-to-purpose is always the human's call (all seven).
- **Watched, not acted on:**
  - 1083 ran 10 rounds (C5-mutants 5h52m, leaves 11h47m) before it was split. The human declined
    a split at the iteration-2 and iteration-8 sign-offs, so this was a decision, not a process
    gap.
  - The sizer estimated low on 1099 (~55 KB vs 143 KB logic), 1163 (~4 KB vs 54 KB), 1175
    (~8 KB vs 22 KB) and 1176 (~130 KB vs 180 KB). This sits inside Eduard Ralph's ongoing
    size-budget work (#326); no separate delta.
  - 1099 edited a test outside the brief's allowed files, raised at Check as a C3 scope item.
    Tight one-file scopes have come up before (C1 items on 843-era briefs), but not often
    enough for a Plan rule.

## Process deltas

- **No delta recorded.** Setting `verifies_base = true` on the C4-diff-cov row
  (`pdca.toml:1640`) was proposed, so `run-diff-cov.sh` would measure a stacked bundle against
  the base it was built on. Eduard Ralph decided to leave the row as is. Stacked bundles will
  keep recording C4-diff-cov as "patch.diff does not apply on origin/main"; the row is advisory.
- The settle finding is a code bug, routed below, not a process change.

## Follow-ups routed

- **Upstream (eduralph/pdca-harness):**
  - #1120 (https://github.com/eduralph/pdca-harness/issues/1120): a settled round that finishes
    reports itself as INTERRUPTED in §6. Filed against #1040, milestone 0.63.0, so the upstream
    implementation does not copy the prototype's ordering.
- **getwyrd/wyrd** (sign-off follow-ups; line numbers cite the open PR branches):
  - From 1085 (PR #1179):
    - #1180 (https://github.com/getwyrd/wyrd/issues/1180): a sound flat map whose obligation is
      over `RETIRE_VALUE_CEILING` is refused as "needs repair" and can never be deleted.
    - #1181 (https://github.com/getwyrd/wyrd/issues/1181): one unreadable grace mark on an owed
      position holds a routed obligation forever and stalls expired-lease reclaim.
  - From 1176 (PR #1178):
    - #1182 (https://github.com/getwyrd/wyrd/issues/1182): a rollback or older leader after the
      orphan-identity cleanup certifies re-creates stale marks, and nothing re-walks (release
      ordering or runbook decision).
    - #1183 (https://github.com/getwyrd/wyrd/issues/1183): the K3 test does not hold its marks
      ahead of the lap.
    - #1184 (https://github.com/getwyrd/wyrd/issues/1184): orphan-identity writer list and GC
      outcome docs out of date.
- **Open Act item. Owner: Eduard Ralph. Next step:** the downstream prototype
  (`src/pdca_harness/settle.py:197-198`) still has the #1120 bug, so settled-round §6s will keep
  showing the false item until it is fixed here or replaced by the upstream #1040
  implementation. Until then, the item on a bundle whose Pass B finished is safe to tick off.
  Revisit at the next review.
- **Closed Act item (from 2026-12-06):** the second host now has `cargo-llvm-cov`. 1163 ran it
  there and produced an lcov report (`results/issue_1163/gate-logs/C4-diff-cov.log`).

## Effect checks from the 2026-12-06 review

- **Size budget:** 1176 had `Size budget: accepted` and got no size item for it; its size
  backstop item came from the logic and mutant-count rules (180 KB logic, 309 mutants), which
  stay on by design.
- **#1057 / #313:** not yet testable; the template upgrade that carries the fix has not landed
  (still v0.59.0).
- **#297:** still open.
- **Second host:** passed (see above).
- **Settled rounds (#302):** C5-mutants' December median fell to 5m23s from November's 11m14s.

## How effectiveness will be judged

- **#1120:** after the fix lands here (downstream or via the upgrade), a bundle whose settled
  round finishes has no INTERRUPTED item in §6.
- **#1180–#1184:** each is closed or scheduled before the 0.1 Alpha release gate.

# Act review — 2026-12-12 — model escalation moves from Do to Plan (no new frozen cycles; decided by Eduard Ralph in session)

> Out-of-band Act: a configuration decision, applied in getwyrd/wyrd-pdca#328. No frozen
> bundle is re-read for its disposition and no contribution is re-decided. The numbers below
> come from the 101 bundles whose `loop-telemetry.json` records the model per attempt, and from
> the archived briefs (`iteration-v*/brief.md`) across the 215 bundles in the record.

## What the records exposed

- **The fable builder tier did not close the bundles it took over.** The ladder moved the
  builder to fable/xhigh at attempt 5, decided by attempt number alone. 25 bundles reached it;
  6 closed on the first fable attempt, the rest took 2 to 7 (mean 6.6 attempts in all, against
  2.6 for the 76 bundles that stayed on opus). Reviewer FAIL counts did not fall after the
  switch, and in 742, 939, 776 and 768 a fable round brought findings back after clean opus
  rounds. Many late rounds had no reviewer FAIL at all and still rebuilt: they were driven by
  advisory lenses and NEEDS-HUMAN items, which a stronger builder cannot remove. Every bundle
  that reached attempt 5 switched, so the record holds no comparison.
- **The 2026-09-28 targets were missed.** 25 of 26 opus/medium-first bundles escalated
  (target: at most 5 of 10) and the mean was 4.7 attempts (target: 3 or fewer).
- **The trouble sat in the brief.** 11 of 215 bundles needed 3 or more plan rounds. 1083, 937
  and 927 among them were also three of the longest fable builder runs, and all three were split.

## Process deltas

- Gates / leaves: **builder ladder is two tiers** — opus/medium on attempt 1, opus/xhigh from
  attempt 2 on. The fable tier (attempt 5 on) is removed; the `fable` first-attempt pin stays.
  (`pdca.toml` `[[leaves.builder_escalation]]`)
- Gates / leaves: **planner starts at opus/high** (was opus/xhigh). Intended ladder by plan
  round: opus/high on round 1, opus/xhigh on rounds 2–3, fable/high from round 4. The harness
  cannot pick the planner by plan round yet (eduralph/pdca-harness#1150), so the planner prompt
  counts the round (1 + archived `iteration-v*/brief.md`) and, from round 2, asks the human to
  type the `/model` / `/effort` the ladder calls for.   (`pdca.toml` `[leaves.planner]`,
  `agents/planner.md`, `.claude/agents/planner.md`)
- Upstream: eduralph/pdca-harness#1150 — planner model and effort by plan round.
- Direction (decided in the same session, not yet applied): the attempt count stops deciding
  rebuilds and escalation. The next step comes from what the round's findings are — a model
  sorts them by kind and by whether they threaten the core, fixed code routes the round (defect
  → iterate-do, design error → iterate-plan, design question → the human then Plan, too big →
  split, minor only → accept with follow-up issues, red gate → never accept), and the human keeps
  the final decision. Prototype and evidence: getwyrd/wyrd-pdca#329
  (`scripts/disposition-backtest/`); driver support: eduralph/pdca-harness#1151. The classifier is
  not calibrated yet: four prompt versions on 40 rounds swung from mostly Plan to mostly accept,
  and the human's marking of finding kinds is the measure, not agreement with past decisions.

## How effectiveness will be judged

- **Opus holds past attempt 4.** Over the next ten bundles that reach attempt 5, the mean
  total attempt count is at or below 6.6 (the fable-era figure) and no more than 3 of the ten
  end split or discontinued (fable era: 3 of 25 split). If opus does clearly worse, the fable
  tier was earning its place and comes back.
- **The planner at high does not raise re-planning.** Over the next twenty bundles that reach
  sign-off, at most 29% go back through `iterate-plan` (the record: 62 of 215 had 2 or more
  plan rounds). If the rate rises, round 1 goes back to xhigh.
- **The planner names the tier.** On every re-plan session in that window, the planner's first
  message states the round and the tier. A session where it does not, or names the wrong tier,
  is recorded by the human as a §10 Act candidate; none is the target.
- **Known gap:** the record has no token or cost field per attempt and does not store the
  planner's model, so cost is judged by attempt and round counts only. Worth raising upstream if
  the comparison above turns out to need it.

# Act review — 2026-12-10 — cycles considered: 668, 669, 670, 1192, 1193, 1194 (decided by Eduard Ralph in session)

> These are the 6 frozen cycles signed off on 2026-12-10, all from the S3 multipart series
> (#508.4). 669 closed as a split into 1192, 1193 and 1194. The index holds 203; the other 197
> were reviewed before. No disposition is re-decided. None of these ran after the 2026-12-12
> escalation change, so its effect checks have no data yet.

## What the records exposed

**The gating review blocked on gaps the brief had already deferred, and diff coverage again
failed to measure stacked bundles, this time sending a reviewer the wrong advice. Both get a
change. Size estimates were about 2× low on every bundle; that goes to the existing size work.
Three sign-off follow-ups had not been filed.**

- **Deferred gaps block T4 when the code carries no marker (668, 1192).** 668's T4 batch
  review had 5 blocking findings in two classes, both out of scope by the brief: no body-read
  deadline (×3, later #1191) and no seeded Tier-0 DST coverage for `crates/server`, which is
  not built under madsim (×2). The patch had no `// deferred:` marker. 1192 round 1 went red
  on the same deadline, and the reviewer's fix was to add `// deferred: #1191`. The rubric
  already treats a marker as settled (wyrd `AGENTS.md:215`), but no brief asked for one. 8
  bundles in the record have a T4 finding citing Tier-0 DST.
- **Diff coverage still uses `origin/main` for stacked bundles (670, 1193, 1194).** These
  recorded "patch.diff does not apply on origin/main", including 1194, the biggest patch (180
  KB of logic). New cost since 2026-12-08: in 1192 round 1 a reviewer read that log line as
  "the bundle is stale, rebase", and it went into the auto-iterate rationale for the builder.
- **Size estimates about 2× low, 5 of 5.** 1192 ~13 KB → 53 KB, 1193 ~45 → 172 KB, 1194 ~115 →
  312 KB, 670 ~65 → 278 KB, 668 ~128 → 259 KB. The 669 split guided its children at 35–45 and
  90–110 KB of logic; they came out at 80 and 180 KB, so the child 1194 went over every size
  threshold again (logic, files, and the C5-mutants 7200 s timeout).
- **Already owned or by design, nothing new:**
  - False "settled round INTERRUPTED" in all 5 patch bundles: eduralph/pdca-harness#1120 (open,
    milestone 0.61.1); the local prototype still has the bug (open Act item below).
  - Prior-art check on the reviewer's one-commit copy (670, 1192, and every 1192 auto-iterate
    rationale leads with it): eduralph/pdca-harness#575 and #913.
  - C5-mutants over budget or timed out (668, 669, 1194): follows slice size; getwyrd/wyrd-pdca#303
    and #366.
  - Fitness-to-purpose is always the human's call (all five patch bundles).
- **Watched, not acted on:** one human decision needed 6 rows in 1193's `review-rejected.md`
  and several in 1194's, because a rejection must match a phrase in the finding and reviewer
  wording changes between passes (`scripts/review-branch:450`). This is by design, so that a
  new defect at the same line is not hidden.

## Process deltas

- Gates: **C4-diff-cov gets the driver's base** — `verifies_base = true`, so a stacked bundle
  is measured on the base it was built on, not `origin/main`. Reverses the 2026-12-08 "no
  delta" on the new evidence above. (`pdca.toml:1644`; `tests/test_verify_base.py` passes.)
- Agent skill: **planner asks for a deferral marker** — when Scope defers a gap the rubric
  would still flag in the touched code, the brief names the owning issue and tells Do to put
  `// deferred: #N` at each such site. Applied to this repo's copies, as on 2026-12-12.
  (`agents/planner.md:211`, `.claude/agents/planner.md:222`, "Deferred gaps carry a marker in
  the code")
- Size estimates: no new delta. Evidence added to getwyrd/wyrd-pdca#310
  (https://github.com/getwyrd/wyrd-pdca/issues/310#issuecomment-7667463024).

## Follow-ups routed

- **getwyrd/wyrd** (sign-off follow-ups; line numbers cite the open PR branches):
  - #1217 (https://github.com/getwyrd/wyrd/issues/1217), from 668 (PR #1187): leg C checks the
    one-commit rule only once, and the in-doubt log line is untested.
  - #1218 (https://github.com/getwyrd/wyrd/issues/1218), from 1192 (PR #1195): the decoder
    answers every source error as `IncompleteBody`, so a typed error loses its own code; torn
    `-TRAILER` bodies are untested.
  - #1219 (https://github.com/getwyrd/wyrd/issues/1219), from 1194 (PR #1197): ListParts'
    torn-summary and foreign-clock guards have no test.
  - Already filed before this review: #1191 (body deadline), #1209 (bytes after the final
    aws-chunked frame), #1211 (seeded DST for multipart cancellation), #1189 (drain record,
    from 669).
- **Design issue, for Eduard Ralph to schedule outside the cycle:** build `crates/server` and
  `crates/gateway-s3` under madsim. Until then the rubric's Tier-0 DST rule (wyrd
  `AGENTS.md:205`) cannot be met for new concurrent paths in these crates, and #1211 cannot be
  done. It needs a decision on how the adapter's tokio/axum pieces run in the simulator, not
  just code.
- **Open Act item. Owner: Eduard Ralph. Next step:** do not mark #1187, #1195, #1196, #1197
  or #1216 ready before #625 lands (668's §10 merge hold), and edit #668's tracker body to the
  post-split scope before its PR closes it. Revisit at the next review.
- **Open Act item (carried from 2026-12-08):** the local settle prototype
  (`src/pdca_harness/settle.py:197-198`) still has the #1120 bug. Unchanged.

## Effect checks from the 2026-12-08 review

- **#1120:** not fixed; the false item appeared in all 5 patch bundles.
- **#1180–#1184:** all open; the 0.1 Alpha release gate has not been reached.

## How effectiveness will be judged

- **Diff coverage:** the next stacked bundle records a measured C4-diff-cov row, not "does not
  apply on origin/main".
- **Deferral marker:** over the next ten briefs that defer a rubric-flagged gap, the T4 batch
  review does not block on that gap, and no `review-rejected.md` row is written for it.
- **#1217–#1219:** each is closed or scheduled before the 0.1 Alpha release gate.

# Act review — 2026-12-13 — cycles considered: 1221, 1222, 1223, 1224 (decided by Eduard Ralph in session)

> These are the 4 frozen cycles the 2026-12-10 review did not cover: the four children of
> the #511 split (S3 bucket operations), all signed off merged-wider on 2026-12-13. The
> index holds 207; the other 203 were reviewed before. No disposition is re-decided.

## What the records exposed

**One real gap: the finding triage has collected no shadow data since it was turned on,
and nothing warns about it. That goes to this repo's tracker, not to a config change made
here. Six sign-off follow-ups from 1222–1224 had not been filed. The 2026-12-10 changes
worked, and everything else is already owned or by design.**

- **Finding triage never ran (all four, plus 511 and 975).** Every `finding-triage.json` on
  record holds `ModuleNotFoundError: No module named 'anthropic'`. The SDK installer
  (`scripts/bootstrap-tools.sh:90-97`, landed 2026-12-12) only runs on `make install`, and
  `.venv/.installed` dates from 2026-12-06. Neither `make install-check` nor `pdca doctor`
  reports the SDK, so the only sign is a "triage unavailable" note in §5. The 2026-12-12
  decision needs this shadow data to calibrate the classifier before it routes anything.
- **Sign-off follow-ups not filed (1222, 1223, 1224).** 1221's three were filed
  (#1228–#1230) and 1224's re-plan filed #1234 and #1235, but 1222's two, 1223's one and
  1224's three §10 items had no issue. 1224's main one (cleanup reading a store `Conflict`
  as settled) is still in draft PR #1236.
- **Already owned or by design, nothing new:**
  - Plan-advisory findings stay in §6 after the brief was revised (all four): intended,
    `src/pdca_harness/assemble.py:455-465`, so a revision cannot hide a finding.
  - C5-mutants never ran on 1221, 1223 and 1224: the settled round runs only when no
    implementation-level finding is open (`src/pdca_harness/settle.py:9-13`); wyrd's
    `mutants-pr` CI covers the PRs.
  - C4-ci timeouts raised by reviewers on 1222 and 1223: getwyrd/wyrd#835.
  - Prior-art check on the reviewer's one-commit copy (1223): eduralph/pdca-harness#575, #913.
  - Size backstop on 1223 (48 test files) and 1224 (156 KB logic with `Size budget:
    accepted`): the file and logic rules stay on by design.
  - Fitness-to-purpose is always the human's call (all four).
- **Watched, not acted on:** three sibling briefs (1221, 1222, 1224) asked to move a smoke
  matrix row to "supported" while keeping a `d_*_unexpected_support` test green, which cannot
  work because smoke only sends the probe for `Unsupported` rows
  (`crates/validate/src/smoke.rs:969-976` in wyrd). The plan reviewer caught it every time and
  the brief was revised. One series, caught by the existing check: no Plan rule.

## Process deltas

- **No delta applied in this session.** A WARN-level `[[doctor.checks]]` row for the triage
  SDK (`pdca.toml`, beside the rows at ~line 1156) was proposed. Eduard Ralph chose to track
  the need as an issue instead (getwyrd/wyrd-pdca#380).

## Follow-ups routed

- **getwyrd/wyrd-pdca (this repo's code and setup):**
  - #380 (https://github.com/getwyrd/wyrd-pdca/issues/380): finding triage — a host without
    the SDK collects no shadow data and nothing warns.
- **getwyrd/wyrd** (sign-off follow-ups; line numbers cite the reviewed patches):
  - From 1224 (PR #1236):
    - #1237 (https://github.com/getwyrd/wyrd/issues/1237): DeleteBucket cleanup counts a store
      `Conflict` as proof the fence take cannot land; add a `Gated` fault that answers
      `Conflict` without applying.
    - #1238 (https://github.com/getwyrd/wyrd/issues/1238): no test that DeleteObject keeps its
      first attempt's bucket pin across retries (mutant M6 survives).
  - From 1222 (PR #1232):
    - #1239 (https://github.com/getwyrd/wyrd/issues/1239): an unpaginated ListBuckets returns
      up to `SCAN_CAP` buckets; S3 stops at 10,000.
    - #1240 (https://github.com/getwyrd/wyrd/issues/1240): cut bucket names to 64 characters in
      the unlistable-bucket and name/key mismatch errors.
  - From 1223 and 1224 (PRs #1233, #1236):
    - #1241 (https://github.com/getwyrd/wyrd/issues/1241): the CLI put and buffered
      `put_object` write without pinning the bucket record, so they skip the deletion fence
      and can leave objects that cannot be deleted over S3.
- **Open Act item. Owner: Eduard Ralph. Next step:** re-run `make install` on saic so the
  triage SDK is in the venv; until then every bundle adds to the shadow-data gap. Revisit at
  the next review.
- **Open Act item. Owner: Eduard Ralph. Next step:** decide whether #1236 waits for #1237 or
  carries a `// deferred: #1237` marker at the cleanup sites before it is marked ready. Revisit
  at the next review.
- **Closed Act items (from 2026-12-10):**
  - Settle prototype #1120 bug: fixed here in 0d40fc9 (2026-12-13); upstream #1120 is closed.
    None of 1221–1224 carries the false INTERRUPTED item.
  - #625 merge hold: #625 is closed and #1187, #1195, #1196, #1197 and #1216 are merged.
- **Carried:** the design issue from 2026-12-10 (build `crates/server` and
  `crates/gateway-s3` under madsim) is still for Eduard Ralph to schedule; #1226 (seeded
  Tier-0 DST for the bucket paths) depends on it where the code sits in those crates.

## Effect checks from earlier reviews

- **Diff coverage on stacked bundles (2026-12-10):** passed. All four have a `stack-base` and
  a measured C4-diff-cov row (84.3–98.0%), not "does not apply on origin/main".
- **Deferral marker (2026-12-10):** early signs good. 1223 and 1224 put
  `// deferred: #1226` (and #1234, #1235, #513, #1191) at the deferred sites, and no T4 batch
  review blocked on Tier-0 DST. But 1221's T4 blocked on ACL headers and 1224's on the CLI
  writer, both out of scope with no owning issue named in the brief. These briefs were written
  before the planner change was committed (8d78982, 2026-12-13 17:02), so they count only
  loosely. 4 of 10 in the window.
- **Builder ladder without fable (2026-12-12):** 4 of 10 bundles reached attempt 5 (1221: 6,
  1222: 5, 1223: 6, 1224: 6). Mean 5.75 against the 6.6 limit; none split or discontinued.
- **Planner at opus/high (2026-12-12):** 1 of 4 went back through `iterate-plan` (1224),
  25% against the 29% limit. Whether each re-plan session named its tier is not in the
  record; Eduard Ralph to note any miss as a §10 candidate.
- **#1180–#1184, #1217–#1219:** all still open; the 0.1 Alpha release gate has not been
  reached.

## How effectiveness will be judged

- **#380 / triage:** after `make install`, the next bundle's `finding-triage.json` holds a
  classification, not an error; once #380 lands, a host without the SDK shows a warning in
  `pdca doctor`.
- **#1237–#1241:** each is closed or scheduled before the 0.1 Alpha release gate.

# Act review — 2026-12-16 — cycles considered: 1245, 1246, 1247, 1248, 508, 625, 633, 687 (decided by Eduard Ralph in session)

> These are the 8 frozen cycles the 2026-12-13 review did not cover. 1245–1248 are the four
> children of the #687 split, signed off merged-wider on 2026-12-16. 508, 625, 633 and 687
> are split parents recorded again when their children landed (no patch of their own). The
> index holds 215; the other 207 were reviewed before. No disposition is re-decided.

## What the records exposed

**One gate change: C4-ci hangs cost 2 hours each because the gate had no bound of its own.
Four sign-off follow-ups from 1247 had not been filed. Everything else is already owned or
by design, and the changes from 2026-12-10 and 2026-12-13 worked except triage, which still
waits on #380.**

- **C4-ci hangs run to the 7200 s default (687, 1246 twice).** Across 451 completed C4-ci
  runs in the record, the slowest pass took 768 s (p99 742 s). 18 runs hung until the
  7200 s `[gates] default_timeout_secs` (`pdca.toml:1589`); in 1246 the two hangs were 4 of
  its 5 hours of gate time. The cause is now known and filed: a tracing-core deadlock between
  tests that build a per-test metrics dispatcher (getwyrd/wyrd#1264). Earlier reviews routed
  these timeouts to getwyrd/wyrd#835 four times with no delta.
- **Sign-off follow-ups not filed (1247).** Its four §10 items had no issue; 1246's three
  were filed at sign-off (#1260–#1262). Each 1247 claim was checked against PR #1265
  (`0027300`) and still holds. This is the fourth review in a row to find unfiled §10 items,
  but Act routing them is the designed path, so no delta.
- **Already owned or by design, nothing new:**
  - Finding triage still fails with `No module named 'anthropic'` in all five new bundles
    (1245–1248, 687): `make install` has not been run since 2026-12-06; getwyrd/wyrd-pdca#380.
  - Plan reviewer could not check claims from the parent brief, `notes.json` or `sources/`
    (1245, 1247): 26 of 30 split children have no `notes.json`; eduralph/pdca-harness#641.
  - Size estimates 2–3× low again (1246 ~55 → 172 KB, 1247 ~65 → 165 KB): evidence added to
    getwyrd/wyrd-pdca#310.
  - C5-mutants never ran on 1246 and 1247 (deferred to a settled round that did not run):
    by design, `src/pdca_harness/settle.py:9-13`; wyrd's `mutants-pr` CI covers the PRs.
    1247's adversary found a surviving mutant by hand; it is filed as #1267.
  - Split parents 508 and 625 carry their old plan-advisory findings in §6: intended,
    `src/pdca_harness/assemble.py:455-465`.
  - Fitness-to-purpose is always the human's call (1245, 1248).

## Process deltas

- Gates: **C4-ci gets its own 1800 s timeout** — `timeout_secs = 1800` on the C4-ci row
  (`pdca.toml:1598`, comment at `:1595-1597`). 2.3× the slowest pass on record. A hung run is
  UNVERIFIABLE either way; this reports it about 90 minutes sooner and frees the lane.
  Checked: `gates._gate_timeout` resolves the row to 1800.

## Follow-ups routed

- **getwyrd/wyrd** (sign-off follow-ups from 1247; line numbers cite PR #1265 at `0027300`):
  - #1267 (https://github.com/getwyrd/wyrd/issues/1267): the DST allocator leg should assert
    repeat hand-outs happen only after the damage (a surviving mutant at `inode_alloc.rs:218`).
  - #1268 (https://github.com/getwyrd/wyrd/issues/1268): GC comments say a retirement token is
    never reused (`gc.rs:908-910`, `:1014-1016`, `inode_alloc.rs:48-50`); add a GC test over
    a reused token.
  - #1269 (https://github.com/getwyrd/wyrd/issues/1269): reads slower than about 667 ms make
    every new-key write fail; revisit decision (4).
  - #1270 (https://github.com/getwyrd/wyrd/issues/1270): a stray `inode:<u64::MAX>` turns the
    startup seed off (`server/src/lib.rs:228`); #1248 does not change this.
  - Already filed before this review: #1260–#1262 (from 1246), #1264 (the C4-ci hang),
    #1249 (allocator retirement window, from 1247's plan review).
- **getwyrd/wyrd-pdca:** size evidence added to #310
  (https://github.com/getwyrd/wyrd-pdca/issues/310#issuecomment-7893125193).
- **Open Act item. Owner: Eduard Ralph. Next step:** run `make install` on the PDCA host so
  finding triage collects shadow data while #380 is open. Revisit at the next review.

## Effect checks from earlier reviews

- **Diff coverage on stacked bundles (2026-12-10):** works. 1245–1248 all have a measured
  C4-diff-cov row (83–99%).
- **Deferral marker (2026-12-10):** the final T4 batch review had 0 blocking findings on all
  four children.
- **eduralph/pdca-harness#1120:** closed; no false "settled round INTERRUPTED" item in
  1245–1248.
- **#380 / triage (2026-12-13):** not met. `make install` has not been run and #380 is open.
- **#1217–#1219, #1237–#1241:** all open; the 0.1 Alpha release gate has not been reached.

## How effectiveness will be judged

- **C4-ci timeout:** no C4-ci row records more than 1800 s, and no passing run is cut off
  (a run near the bound shows up first as an over-budget warning past 600 s).
- **#1264:** once it lands, C4-ci records no more UNVERIFIABLE timeouts.
- **#1267–#1270:** each is closed or scheduled before the 0.1 Alpha release gate.

# Act review — 2026-12-21 — cycles considered: 560, 1021, 1264, 511, 975, 1098 (decided by Eduard Ralph in session)

> 560, 1021 and 1264 were signed off merged-wider on 2026-12-21. 511, 975 and 1098 were signed
> off on 2026-12-13, but no earlier review lists them: the 2026-12-13 and 2026-12-16 entries
> counted them as already reviewed. The index holds 221; the other 215 were reviewed before. No
> disposition is re-decided.

## What the records exposed

**One gate change: C4-diff-cov hangs on the same deadlock as C4-ci and still had the 2-hour
default. Follow-ups from 560 and 975 had not been filed. Finding triage now works, and the
C4-ci timeout did its job.**

- **C4-diff-cov hangs run to the 7200 s default (661, 686, 803, 1083, 560).** All five stopped
  in the `wyrd-server` test run. Eduard Ralph confirmed the cause in session: the tracing-core
  deadlock, getwyrd/wyrd#1264. The slowest of 382 completed runs took 326 s.
- **Sign-off follow-ups not filed (560, 975).** 560's §10 has five pieces of work and 975's has
  three. 975's were missed because no review covered that bundle.
- **Reviewers read an older base than the brief (975).** Their copy was at `01d4403` while the
  brief and the PR were at `6a34d54`, so correct citations came back as "40 lines off" in four
  rounds. The cause was not found.
- **Already owned or by design, nothing new:**
  - Size estimates far too low again (560: 14 → 57 KB of logic; 1098: 41 → 135 KB):
    getwyrd/wyrd-pdca#310.
  - C5-mutants never ran on 560: no settled round ran, by design
    (`src/pdca_harness/settle.py:9-13`).
  - A gating timeout handed to the human or the builder as work (560): eduralph/pdca-harness#1240.
  - Plan-advisory findings stay in §6 after the brief was revised, and fitness-to-purpose is
    always the human's call.
- **Watched, not acted on:**
  - C4-verify scored a real red leg UNVERIFIABLE (1264 round 1): the test's watchdog ended the
    process before cargo printed a result line (`engine/scripts/run-verify.sh:533`). One case in
    90 unverifiable runs, and the rebuilt test scored correctly.
  - C5-mutants records "pass" when every mutant is unviable (1264, and 666 and 696 before it).
    That is no evidence either way. The log does warn about it.

## Process deltas

- Gates: **C4-diff-cov gets its own 1800 s timeout.** `timeout_secs = 1800` on the C4-diff-cov
  row (`pdca.toml:1697`, comment at `:1694-1696`), the same bound as C4-ci. Checked:
  `gates._gate_timeout` resolves the row to 1800.

## Follow-ups routed

- **getwyrd/wyrd**, from 560 (draft PR #1273, lines cite `9607256`), in the "0.1 Alpha" milestone
  as the sign-off asked:
  - #1274 (https://github.com/getwyrd/wyrd/issues/1274): a metadata error mid-write abandons
    in-flight fragment writes.
  - #1275 (https://github.com/getwyrd/wyrd/issues/1275): the steady DST leg depends on an arrival
    order it never checks. This kept T4 red on the last round.
  - #1276 (https://github.com/getwyrd/wyrd/issues/1276): a streaming PUT trusts a renewal that
    lands after the lease expired.
  - #1277 (https://github.com/getwyrd/wyrd/issues/1277): the threat model says a failed write's
    chunks are always collectable.
  - #1278 (https://github.com/getwyrd/wyrd/issues/1278): choose the eight-chunk window from
    measurements.
- **getwyrd/wyrd**, from 975:
  - #1279 (https://github.com/getwyrd/wyrd/issues/1279): code comments cite proposal 0016 by line
    number, and the numbers have drifted.
  - #1225 (https://github.com/getwyrd/wyrd/issues/1225): body updated. It now covers the in-place
    rebuild, the damaged placement and 560's late plain-PUT fragment, and no longer says "forever".
- **eduralph/pdca-harness**, from 975:
  - #1247 (https://github.com/eduralph/pdca-harness/issues/1247): reviewers read the target at an
    older base than the brief and the PR.
- **getwyrd/wyrd-pdca:** size evidence added to #310.
- **Open Act item. Owner: Eduard Ralph. Next step:** close getwyrd/wyrd#1021 with a comment naming
  PR #1233, as its sign-off decided. It is still open.
- **Open Act item. Owner: Eduard Ralph. Next step:** do not mark PR #1273 (560) ready until its
  GitHub CI is green, because local CI timed out and the mutants never ran.
- **Open Act item. Owner: Eduard Ralph. Next step:** decide whether getwyrd/wyrd#1237 needs
  scheduling. PR #1236 merged on 2026-12-15 without the `deferred: #1237` marker that the
  2026-12-13 review asked about, and the 2026-12-16 review did not carry the item.
- **Closed Act item (from 2026-12-13 and 2026-12-16):** the triage SDK is installed on the PDCA
  host.

## Effect checks from earlier reviews

- **C4-ci timeout (2026-12-16):** works. 560's hang stopped at 1800 s instead of 7200 s, and none
  of the 8 other C4-ci runs in 560 and 1264 took more than 482 s.
- **Triage (2026-12-13):** met. All 10 `finding-triage.json` files from 560, 1021 and 1264 hold a
  classification. In the final round of each, triage and today's rule both stop for the human.
  #380 stays open: a host without the SDK still shows no warning.
- **#1264 (2026-12-16):** the fix is in draft PR #1272, not merged, so hangs can still happen.
- **#384 (size guard and re-gate between waves):** both keys are on (`pdca.toml:294`, `:201`).
  No batch with two or more waves has run yet, so the re-gate has no result to note.
- **#1217–#1219, #1237–#1241, #1267–#1270:** all still open; the 0.1 Alpha release gate has not
  been reached.

## How effectiveness will be judged

- **C4-diff-cov timeout:** no C4-diff-cov row records more than 1800 s, and no completing run is
  cut off.
- **#1264:** once PR #1272 merges, C4-ci and C4-diff-cov record no more timeouts.
- **#1274–#1278:** each is closed or rescheduled before the 0.1 Alpha release gate.
- **pdca-harness#1247:** no later bundle has a reviewer reporting a different base than the brief.
- **Coverage of reviews:** the next review lists every frozen cycle that no earlier entry names.

# Act review — 2026-12-23 — cycles considered: 557, 690, 766, 1271, 1280 (decided by Eduard Ralph in session)

> 557, 690, 766 and 1271 were signed off merged-wider on 2026-12-22, and 1280 on 2026-12-23. The
> index holds 226; the other 221 were reviewed before. No disposition is re-decided.

## What the records exposed

**One process change: the adversary review ran out of memory on the last round of three of the five
cycles, so its cap goes from 8G to 16G and its own mutation sweeps get limits. The rest is
follow-up work, now filed.**

- **The adversary was killed at its 8G cap (557, 766, 1280).** Each time it was running its own
  `cargo mutants` sweep: 557 with 6 jobs, 766 over four crates with no job limit, 1280 two sweeps
  at once with 8 and 6 jobs. These are its first memory deaths on record. The reviewer has a 16G
  cap, and none of its 365 recorded runs was killed. The report told the human not to assume an
  infrastructure problem, although the error log beside it showed the memory kill.
- **Rebuild rounds spent on a failure only the human could clear (557).** The same existing test
  failed C4-ci in all six of the first rounds. The brief barred editing it, and the build notes
  said from round 1 that a human had to decide. In rounds 2, 4 and 5 it was the only finding sent
  back as build work. No other bundle shows this pattern.
- **Sign-off follow-ups not filed (557, 690, 766, 1271, 1280).** All were checked against wyrd
  `478d125`. Two parts of 766's list were already done before its PR merged: copy refuses
  destination conditions, and a seeded simulator test covers the copy path.
- **Already owned or by design, nothing new:**
  - Size estimates too low again (557: ~30 → 99 KB; 690: ~14 → 49 KB; 766: ~52 → 213 KB; 1280:
    ~95 → 223 KB): getwyrd/wyrd-pdca#310.
  - A count of red tests that is one too high (690): #298. A green-only pass recorded as a pass
    (1271): #297. A sentence fragment from C4-verify in §6 (1280): #278. No advisory database in
    the reviewer's copy (557, 690, 1271, 1280): #313.
  - Plan-advisory findings stay in §6, and fitness-to-purpose is always the human's call.
- **Watched, not acted on:**
  - C5-mutants tested no mutants on 690: the unmutated test run hit its time limit, and the log
    ends while `wyrd-server` is still compiling. Why the build was that slow is not known.
  - 766's follow-up on ETag lists: copy refuses them, and the code documents them as out of scope
    for GET and HEAD. No issue filed.

## Process deltas

- Config: **the adversary's memory cap goes from 8G to 16G.** `memory_max = "16G"` on the adversary
  leaf (`pdca.toml:1006`). The comments that add up the caps now say 88G against 122 GiB
  (`pdca.toml:56-62`, `:100-104`, `:231-236`, and at the code-review and security-review leaves).
  Checked: `doctor.check_leaf_budget` answers OK, 44G per lane x 2 lanes = 88G against 123G.
- Agents: **the adversary runs one narrow mutation sweep at a time, with 4 build jobs.** New section
  "Mutation sweeps" (`.claude/agents/adversary.md:89`, `agents/adversary.md:77`):
  `CARGO_BUILD_JOBS=4 cargo mutants --jobs 1`, the limits the C5-mutants gate uses. Eduard Ralph
  decided to stay at 4 jobs for now. This is an instruction, not an enforced limit. Checked: the
  two bodies are identical.

## Follow-ups routed

- **getwyrd/wyrd**, from 766:
  - #1294 (https://github.com/getwyrd/wyrd/issues/1294): a PUT ignores `If-Match` and
    `If-None-Match`, so a create-only PUT overwrites an existing object.
  - #1295 (https://github.com/getwyrd/wyrd/issues/1295): server-side encryption headers are
    silently ignored on writes.
  - #1284 (https://github.com/getwyrd/wyrd/issues/1284#issuecomment-8009664234): comment.
    aws-cli also needs `GetObjectTagging` for a copy of 8 MiB or more.
- **getwyrd/wyrd**, from 690:
  - #1296 (https://github.com/getwyrd/wyrd/issues/1296): the malformed-placement message can name
    a reference that does not exist, and its counter has no test.
  - #694 (https://github.com/getwyrd/wyrd/issues/694#issuecomment-8009664797): comment. Also cover
    repairing a malformed placement.
- **getwyrd/wyrd**, from 557:
  - #1297 (https://github.com/getwyrd/wyrd/issues/1297): comments still describe the fixed bug as
    live.
  - #1298 (https://github.com/getwyrd/wyrd/issues/1298): `sweep_expired_leases` deletes a revoked
    lease entry while its chunk still has fragments. Only tests call it.
- **getwyrd/wyrd**, from 1271: #1299 (https://github.com/getwyrd/wyrd/issues/1299): the
  `fence_reads` doc comment is wrong across a DeleteBucket.
- **getwyrd/wyrd**, from 1280: #1282
  (https://github.com/getwyrd/wyrd/issues/1282#issuecomment-8009663733): comment. Five readers
  answer differently for a refused value, and a second existing test will go red.
- **eduralph/pdca-harness:**
  - #1263 (https://github.com/eduralph/pdca-harness/issues/1263), from 557: a gate failure the
    builder has declared human-only is rebuilt until the round cap.
  - #510 (https://github.com/eduralph/pdca-harness/issues/510#issuecomment-8009665297): comment
    with the three memory kills.
- **Open Act item. Owner: Eduard Ralph. Next step:** decide on 1280's five readers before 1282 is
  built. `results/issue_1282/brief.md` dates from 2026-12-22 and does not mention them, and the
  builder reads the brief, not the issue.
- **Open Act item. Owner: Eduard Ralph. Next step:** decide whether to file three gate notes in
  getwyrd/wyrd-pdca: 766's case on #282 (`engine/scripts/run-verify.sh:144` takes an added
  `src/tests/*.rs` module for an integration test, so C4-verify and C4-diff-cov tested nothing), the
  C5-mutants baseline timeout on 690, and the new size figures on #310.
- **Open Act item. Owner: Eduard Ralph. Next step:** commit or drop the size-budget step in
  `.claude/agents/planner.md`. It was already uncommitted when this session started and is not a
  delta of this review.
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** close getwyrd/wyrd#1021 with a
  comment naming PR #1233, as its sign-off decided. It is still open.
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** decide whether getwyrd/wyrd#1237
  needs scheduling. It is open with no milestone.
- **Closed Act item (from 2026-12-21):** PR #1273 (560) merged on 2026-12-22, after its two failed
  CI checks passed on a re-run.

## Effect checks from earlier reviews

- **C4-diff-cov timeout (2026-12-21):** no timeout in these five cycles; the slowest run took 366 s.
- **C4-ci timeout (2026-12-16):** no timeout; the slowest run took 861 s.
- **#1264:** PR #1272 is merged and the issue is closed. No C4-ci or C4-diff-cov timeout in
  these five cycles.
- **Triage (2026-12-13):** all five cycles hold a classification. #380 is still open.
- **pdca-harness#1247:** open. No base mismatch reported in these five summaries.
- **#384 (re-gate between waves):** still open. The batch 1280, 1281, 1282 is the first with several
  waves, so the next review can judge it.
- **#1217–#1219, #1225, #1226, #1238–#1241, #1267–#1270, #1274–#1279:** all still open.

## How effectiveness will be judged

- **Adversary cap and sweep limits:** no adversary run is killed for memory in the next ten cycles
  run with the new settings, and none runs two sweeps at once. If one is killed at 16G while keeping
  to the limits, lower the job count before raising the cap again.
- **#1294, #1295:** each is closed or rescheduled before the 0.1 Alpha release gate.
- **pdca-harness#1263:** once it ships, no cycle spends a round on a failure its build notes already
  gave to the human.
- **Coverage of reviews:** the next review lists every frozen cycle that no earlier entry names.

# Act item — 2026-12-23 — FoundationDB doctor check (decided by Eduard Ralph in session)

> Not a cycle review: no cycle is considered or re-decided.

## What happened

A disk cleanup removed `wyrd/target`, and with it the FDB cluster file, and a Docker prune removed
the FDB image. `doctor` then warned on both FDB rows. The file problem was already known
(getwyrd/wyrd#1112, from 1015). The health row also warned whenever no cluster was running, which
is the normal state: `cargo xtask fdb-conformance` starts its own and removes it afterwards. With
`dependency_halt` on, such a warning lets a builder's "no FDB cluster" claim stop a bundle.

## Process deltas

- Config: **`fdb cluster healthy` now passes when a cluster answers or one can be started** (Docker
  up, compose present, image pulled). It reads the status text, not the exit status.
- Host: the cluster file moved to `~/.config/foundationdb/fdb.cluster`, and
  `WYRD_FDB_CLUSTER_FILE` in `~/.bashrc` points there. This fixes this host only; `xtask` still
  writes its own copy under `target/`, so #1112 stays open.

## How effectiveness will be judged

- No bundle is halted on `fdb cluster healthy` while Docker and the image are present.

# Act review — 2026-12-24 — cycles considered: 1281, 1294, 1298, 1303, 1312 (decided by Eduard Ralph in session)

> 1294 was signed off merged-wider on 2026-12-23, and 1281, 1298, 1303 and 1312 on 2026-12-24. The
> index holds 231; the other 226 were reviewed before. No disposition is re-decided. The follow-ups
> were filed on 2026-12-25.

## What the records exposed

**Two process changes: C4-verify now reports how many tests were really red, and sign-off checks the
size budget before it sends a cycle back to build. The larger recurring problem, rebuild rounds spent
on a prior-art question, is owned upstream. The mutation gate's timeout is now a wyrd issue.**

- **Rebuilt for a question no builder can answer (1298; also 650, 695, 696, 722, 1192, 1246, 1248).**
  The reviewer often raises "confirm prior art" as NEEDS-HUMAN on its T4 row, and the driver treats
  that row as build work. Of 187 automatic rebuild rounds, 9 had nothing else to fix. About 40 more
  carried it among other findings (approximate text match). In each of these five cycles, at least one
  round's reviewer settled the question by searching GitHub by file path.
- **C5-mutants tested no mutants (1312; also 690).** The unmutated test run timed out while
  `wyrd-server` was compiling. The gate's copy has no `.git`, so the server's build script asks for a
  re-run on every build, and the compile repeats inside the timed test step. Measured: the second
  build takes 14 s, and 0 s with `WYRD_VERSION` set. The full stall of over 300 s was not reproduced,
  so the recompile may not be the whole cause. wyrd's own `mutants-pr` job recompiles the same way.
- **The red-test count was wrong (1281, 1294, 1312; also 690, 1006).** C4-verify printed 123, 8 and
  22 tests as "ran red"; 63, 7 and 9 were. The verdicts were right.
- **C5-mutants false survivors (1294: 4; 1298: 2).** The gate runs only the changed crate's tests. All
  six survivors are caught by the patch's own test in another crate, as the reviewers showed.
- **Already owned or by design, nothing new:**
  - Size estimates too low again (1294: 8 → 18 KB; 1303: 10 → 21 KB; 1312: 30 → 63 KB):
    getwyrd/wyrd-pdca#310.
  - No advisory database in the reviewer's copy (all five): #313.
  - 1281's gap between a move and its second mark is wyrd#1311, and its four readers are wyrd#1312.
- **Watched, not acted on:**
  - 1281's T4 gate stayed red on one gap that an earlier sign-off had ruled out without an issue
    number, so the code could not carry a `deferred:` marker. Seen once.
  - 1298 took six rounds for 17 KB of production code. Of its five rebuilds, one was the prior-art
    question; the other four each had a real finding.

## Process deltas

- Gate: **C4-verify's PASS line gives both numbers**, for example "8 test(s) ran, 7 red without the
  fix" (`engine/scripts/run-verify.sh:203`, `:210`, `:574`). Verdicts do not change. Two new cases in
  `engine/tests/test_run_verify.sh`. Checked: that test script passes, and the new line gives 63 of
  123, 7 of 8 and 9 of 22 on the recorded logs of 1281, 1294 and 1312. Settles getwyrd/wyrd-pdca#298.
- Agents: **sign-off checks the size budget before it writes `iterate-do`**
  (`.claude/agents/signoff.md:51`, `agents/signoff.md:40`). If the brief is over the cap, it asks the
  human to split it or to record why it stays whole. This edit was already in the working tree when
  the session started; it is recorded here so that it is not an unlogged change.

**Considered and not made:**

- A local rule in `.claude/agents/reviewer.md` for the prior-art question. It is a template file and
  the problem is tracked upstream (eduralph/pdca-harness#575).
- Re-testing C5 survivors against the patch's tests in other crates. The six mutants are caught by the
  suite as a whole, and the extra runs would cost too much time.
- Setting `WYRD_VERSION` in `scripts/mutants-in-diff`. The cause and the place for the fix are to be
  settled in wyrd#1317 first.

## Follow-ups routed

- **getwyrd/wyrd**, from 690 and 1312: #1317 (https://github.com/getwyrd/wyrd/issues/1317): every
  mutation run recompiles `wyrd-server` inside its test step, and two runs timed out there.
- **getwyrd/wyrd**, from 1294:
  - #1318 (https://github.com/getwyrd/wyrd/issues/1318): an early refusal of a large PUT loses its S3
    error code and message.
  - #1319 (https://github.com/getwyrd/wyrd/issues/1319): tests for a conditional Complete ahead of the
    two gates, and stock-SDK cases.
- **getwyrd/wyrd**, from 1303:
  - #1320 (https://github.com/getwyrd/wyrd/issues/1320): the deployed custodian never runs rebalance.
  - #1321 (https://github.com/getwyrd/wyrd/issues/1321): test that unreadable drain records are named
    before a later store fault.
- **getwyrd/wyrd**, from 1312: #1322 (https://github.com/getwyrd/wyrd/issues/1322): staging drops the
  doubt on a damaged slot, though a repair can still let the commit land.
- **getwyrd/wyrd**, from 1281: #1323 (https://github.com/getwyrd/wyrd/issues/1323): test that an
  unrelated store fault still holds the session.
- **getwyrd/wyrd**, from 1298: #1324 (https://github.com/getwyrd/wyrd/issues/1324): assert the key text
  in the `MalformedKey` error.
- **eduralph/pdca-harness:** #575
  (https://github.com/eduralph/pdca-harness/issues/575#issuecomment-8068069623): comment with the
  rebuild counts and why a T4 row starts a rebuild.
- **Closed in session:** the second existing test that will fail once redb refuses large values
  (`crates/metadata-redb/tests/redb_v4_compat.rs:145`) is now in `results/issue_1282/brief.md` §4, at
  Eduard Ralph's request. Before, it was only in the issue's comment, which the builder does not read.
- **Open Act item. Owner: Eduard Ralph. Next step:** commit the two deltas above, then close
  getwyrd/wyrd-pdca#298.
- **Open Act item (carried, smaller). Owner: Eduard Ralph. Next step:** decide whether to add 766's case
  to #282 and the new size figures to #310. The third note, the C5 timeout, is now wyrd#1317.
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** decide whether getwyrd/wyrd#1237 needs
  scheduling. It is open with no milestone.
- **Closed Act items (from 2026-12-23):** wyrd#1021 is closed. The planner's size-budget step is
  committed (`3fcc1a4`). 1280's five readers were settled through 1281 and 1312.

## Effect checks from earlier reviews

- **Adversary cap and sweep limits (2026-12-23):** all 18 adversary runs in these cycles had the 16G
  cap, and each produced its report. Two reached the cap (1294 round 2, 1312 round 3). No sign of a
  memory kill was found; the kernel log was not checked. No sample showed two sweeps at once.
- **C4-ci and C4-diff-cov timeouts:** none seen in 1281, 1303 and 1312; the slowest runs took 533 s and
  233 s. 1294 and 1298 were not tabulated.
- **#1294, #1295:** #1294 is closed. #1295 is open with no milestone.
- **pdca-harness#1263:** still open.
- **#384 (re-gate between waves):** still open. No evidence of a re-gate was found in these bundles.
- **#1296, #1297, #1299:** still open.

## How effectiveness will be judged

- **Red count:** in the next ten cycles, no reviewer or adversary reports a wrong red count from
  C4-verify.
- **Size check at sign-off:** no rebuild is held on the size budget after an `iterate-do` whose sign-off
  did not ask about it.
- **wyrd#1317:** once it is closed, no C5-mutants run ends with "no mutants were tested" because of a
  timeout.
- **pdca-harness#575:** once it ships, no round is rebuilt for the prior-art question alone.
- **Coverage of reviews:** the next review lists every frozen cycle that no earlier entry names.

# Act review — 2026-12-27 — cycles considered: 281, 282, 284, 289, 561, 699, 702, 1191, 1209, 1276, 1282, 1311, 1326, 1327 (with Eduard Ralph in session)

> All 14 were signed off merged-wider between 2026-12-25 and 2026-12-27. 561, 702 and 1209 were
> closed without a patch. The index holds 245; the other 231 were reviewed before. No disposition is
> re-decided. The session ran on 2026-12-28.

## What the records exposed

**The mutation gate has two faults that can be fixed here, and 8 of 27 automatic rebuilds had nothing
a builder could fix. No process change was made in this session: Eduard Ralph decided that Act only
files issues. The three proposals and all follow-ups are filed.**

- **C5-mutants tests nothing when the changed crate's tests need git (281; also 736, 740, 742, 775,
  778: 25 rounds in six cycles).** The gate's copy has no `.git`, so the unmutated run fails. 281's
  builder ran the gate with `--copy-vcs=true` and it completed.
- **C5-mutants ignores its own job limit (690, 1085 and 1312 timed out).** `CARGO_BUILD_JOBS=4` has no
  effect, because cargo-mutants has its own limiter, one job per CPU. Measured on 2026-12-28 in a
  scratch clone: 33 compilers at once, memory held at the 8G soft limit, one build stalled for over 8
  minutes. With `--copy-vcs=true --jobserver-tasks 4`: at most 5 compilers, and no stall in about 20
  mutants. This is the likely cause of those timeouts (getwyrd/wyrd#1317), not a proven one.
- **Rebuilt for a question no builder can answer: 8 of 27 automatic rebuilds.** Prior art alone: 281
  rounds 2 to 5 and 1191 round 1. A T3 row that needs a live run: 1282 round 2, and 289 rounds 3
  (with prior art) and 4. The shadow triage would have stopped all eight.
- **What live triage would cost.** Over the 49 automatic rebuilds scored so far, it would have stopped
  14. In 5 of those, the next round listed P0 to P2 findings, one of them a real hole (289).
- **Already owned or by design, nothing new:**
  - Size estimates too low again (production logic: 1282 70 → 121 KB, 1326 8 → 54 KB, 1327
    45 → 90 KB): getwyrd/wyrd-pdca#310.
  - C5-mutants never ran on the final patch of 281, 289, 1282 and 1327: no settled round ran.
  - 1311 round 1 had no review, because the codex leaves failed, probably on a rate limit. The round
    was redone.

## Process deltas

**None applied.** Eduard Ralph decided in session that Act only files issues, so each proposal is one in
getwyrd/wyrd-pdca:

1. Gate: #397 (https://github.com/getwyrd/wyrd-pdca/issues/397): give the mutation gate `.git` and a job
   limit that works (`scripts/mutants-in-diff`).
2. Config: #398 (https://github.com/getwyrd/wyrd-pdca/issues/398): decide when `[finding_triage].route`
   goes from `"shadow"` to `"live"` (`pdca.toml:1901`). Twelve open issues about live mode, or what it
   relies on, have to be gone through first.
3. Agents: #399 (https://github.com/getwyrd/wyrd-pdca/issues/399): the planner records its prior-art
   search for every file in scope (`.claude/agents/planner.md:37`, `agents/planner.md:26`), unless
   harness 0.61.0 comes first (eduralph/pdca-harness#1286).

## Follow-ups routed

- **getwyrd/wyrd, new issues:**
  - From 1311: #1379 (https://github.com/getwyrd/wyrd/issues/1379), GC may never reclaim a moved
    fragment under steady removals; #1380 (https://github.com/getwyrd/wyrd/issues/1380), moves over the
    batch limit; #1381 (https://github.com/getwyrd/wyrd/issues/1381), three surviving mutants.
  - From 1326: #1382 (https://github.com/getwyrd/wyrd/issues/1382), a mark restored before a move.
  - From 1327: #1383 (https://github.com/getwyrd/wyrd/issues/1383), foreign cursor and FIFO root;
    #1384 (https://github.com/getwyrd/wyrd/issues/1384), listing memory; #1385
    (https://github.com/getwyrd/wyrd/issues/1385), time limit per pass; #1386
    (https://github.com/getwyrd/wyrd/issues/1386), a missing root reads as empty.
  - From 281: #1387 (https://github.com/getwyrd/wyrd/issues/1387), one unreadable fragment ends the
    rebalance pass, to fix before #1320; #1388 (https://github.com/getwyrd/wyrd/issues/1388), spec
    wording.
  - From 1282: #1389 (https://github.com/getwyrd/wyrd/issues/1389), 500 instead of 400; #1390
    (https://github.com/getwyrd/wyrd/issues/1390), a second oversized row in the shared tests.
  - From 702: #1391 (https://github.com/getwyrd/wyrd/issues/1391), guard against a not-committed record.
  - Test gaps: #1392 (https://github.com/getwyrd/wyrd/issues/1392) from 1191, #1393
    (https://github.com/getwyrd/wyrd/issues/1393) from 1209, #1394
    (https://github.com/getwyrd/wyrd/issues/1394) from 289.
  - Shared: #1395 (https://github.com/getwyrd/wyrd/issues/1395), threat-model rows from 282, 289, 1191
    and 1311; #1396 (https://github.com/getwyrd/wyrd/issues/1396), outdated `deferred:` comments from
    699, 702 and 1326.
- **getwyrd/wyrd, filed before this session:** #1370 from 1276; #1371 to #1375 from 284. 282's CI gap
  is covered by 284's patch and #1375.
- **getwyrd/wyrd, comments:** #1317
  (https://github.com/getwyrd/wyrd/issues/1317#issuecomment-8152776394, the cause above), #913 (1191),
  #674 and #1180 (1282), #1279 (699), #1297 (561).
- **eduralph/pdca-harness:** no new issue, because #1067 already asks for this. Comment with the three
  rebuilds for missing runtime evidence, which #1286 does not cover
  (https://github.com/eduralph/pdca-harness/issues/1067#issuecomment-8152780545).
- **Open Act item. Owner: Eduard Ralph. Next step:** schedule getwyrd/wyrd-pdca#397, #398 and #399.
- **Open Act item. Owner: Eduard Ralph. Next step:** put the re-gate result below on
  getwyrd/wyrd-pdca#384. The size notes it asks about have not been checked.
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** decide whether to add 766's case to #282
  and the new size figures to #310 (both getwyrd/wyrd-pdca).
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** decide whether getwyrd/wyrd#1237 needs
  scheduling. It is open with no milestone.
- **Closed Act item (from 2026-12-24):** the two deltas are committed (`2666c4f3`, `51a81ce8`) and
  getwyrd/wyrd-pdca#298 is closed.

## Effect checks from earlier reviews

- **Red count (2026-12-24):** the new line works, for example "4 test(s) ran, 3 red without the fix"
  (281). No wrong count was seen in the material read; the reviews were not searched for it.
- **wyrd#1317:** still open. No C5 timeout of the unmutated run in these cycles.
- **pdca-harness#575:** closed on 2026-12-25 by #1286, not released yet, so the rebuilds went on.
- **#384 (re-gate between waves):** ran three times, all green: 492 s, 543 s and 471 s.
- **Coverage of reviews:** met. All 14 cycles that no earlier entry covered are listed above.
- **Size check at sign-off:** not checked.

## How effectiveness will be judged

- **#397, once closed:** no C5-mutants run ends with "no mutants were tested" for want of `.git`,
  and none stalls at its memory limit.
- **#398, if live routing is turned on:** no round is rebuilt when every open finding needs the human. Revisit it if
  a defect that one more round would have found is accepted.
- **#399, once closed:** no reviewer says that the brief's prior-art search misses a changed path.

# Act review — 2026-12-28 — cycles considered: 562, 972, 974, 1105, 1173, 1180, 1181, 1182, 1183, 1274, 1288, 1328, 1329 (with Eduard Ralph in session)

> All 13 were signed off merged-wider on 2026-12-28 (date in §9). 1182 and 1329 were closed without a
> patch. The index holds 258; the other 245 were reviewed before. No disposition is re-decided. The
> session ran on 2026-12-31.

## What the records exposed

**The reviewer's prior-art question caused most of the waste: it started 5 of 35 automatic rebuilds alone,
and it kept the mutation gate from running on five final patches. The fix is merged upstream but not
released. One new gate issue came out of this review; nothing was changed here.**

- **Prior art, on the T4 row, counts as builder work (562, 974, 1180, 1288, 1328).** Five rebuilds had
  nothing else to fix: 1180 round 4, 1288 round 4, 562 round 3, 974 round 2, 1328 round 5. The rounds
  they started used about 444,000 output tokens. On T5 the same question waits for the human.
- **It also blocked C5-mutants on the final patch (562, 1180, 1181, 1274, 1328).** The row runs only when no
  builder item is open, and the prior-art question was the only one. Checked with the driver's own
  classifier on copies of the bundles. **Correction to the 2026-12-27 review:** it listed 281 as "by
  design"; 281 has this cause too. 289, 1282 and 1327 had other builder items open.
- **What `mutants-pr` on GitHub showed for those five:** no mutant missed on 562, 1180, 1181 and 1274.
  For 1328 the step was killed (exit 137) before it logged a result, and the job still shows as passed.
- **Live triage would have stopped 15 of the 35 rebuilds.** After 3 of them the next round listed P0 to P2
  findings. Over all 84 scored so far: 29 stopped, 8 followed by such findings.
- **C4-diff-cov gave two misleading results.** For 1173 it did not run a test file the patch changed; for
  1183, a patch of tests only, it reported a broken measurement.
- **The size count treats documents as production logic.** This inflates the outcome figures: 1180 has 52 KB
  of production Rust and 72 KB of documents, counted as 124 KB of logic. 1181's oversize warning for 15
  production files counted five documents.
- **C5-mutants timed out twice on 1288,** while compiling `wyrd-server` in the test step: wyrd#1317.
- **No action:** C4-ci took over its 10-minute advisory budget in 8 cycles, by at most 83 s. Its timeout is
  30 minutes.

## Process deltas

**None applied**, because Act only files issues (decided 2026-12-27).

1. Gate: getwyrd/wyrd-pdca#402 (https://github.com/getwyrd/wyrd-pdca/issues/402): C4-diff-cov runs changed
   test files too, and passes a test-only patch (`engine/scripts/run-diff-cov.sh`).

**Considered and not filed:** a local rule that the reviewer raises prior art only on T5
(`.claude/agents/reviewer.md:168`). Eduard Ralph asked for a check first, and the need is already covered:
eduralph/pdca-harness#575, fixed by #1286 (merged 2026-12-25, planned for 0.61.0), and
getwyrd/wyrd-pdca#399. The same local rule was turned down on 2026-12-24.

## Follow-ups routed

- **getwyrd/wyrd, new issues:**
  - From 1105: #1419 (https://github.com/getwyrd/wyrd/issues/1419), an S3 refusal during an upload loses its
    error code.
  - From 1180: #1420 (https://github.com/getwyrd/wyrd/issues/1420), records without placement cannot be
    overwritten; #1421 (https://github.com/getwyrd/wyrd/issues/1421), a part's retirement record is not
    measured.
  - From 1181: #1422 (https://github.com/getwyrd/wyrd/issues/1422), threat-model exception, comments, a test
    gap and a release note.
  - From 1274: #1423 (https://github.com/getwyrd/wyrd/issues/1423), `wyrd get` and the S3 role can hang;
    #1424 (https://github.com/getwyrd/wyrd/issues/1424), a doc and a missing test.
  - From 1288: #1425 (https://github.com/getwyrd/wyrd/issues/1425), the wait for the cleanup has no limit of
    its own.
  - From 1328: #1426 (https://github.com/getwyrd/wyrd/issues/1426), a shorter page instead of a 500.
  - From 562: #1427 (https://github.com/getwyrd/wyrd/issues/1427), slow name lookups stop the start; #1428
    (https://github.com/getwyrd/wyrd/issues/1428), health checks side by side.
  - Small leftovers: #1429 (https://github.com/getwyrd/wyrd/issues/1429) from 972 and 1105, #1430
    (https://github.com/getwyrd/wyrd/issues/1430) from 974, #1431
    (https://github.com/getwyrd/wyrd/issues/1431) from 1183.
  - From the CI of PR #1408: #1432 (https://github.com/getwyrd/wyrd/issues/1432), a flaky test.
- **Comments with this review's numbers:** getwyrd/wyrd-pdca#399
  (https://github.com/getwyrd/wyrd-pdca/issues/399#issuecomment-8251057301), #398
  (https://github.com/getwyrd/wyrd-pdca/issues/398#issuecomment-8251057813), #310
  (https://github.com/getwyrd/wyrd-pdca/issues/310#issuecomment-8251058157), and getwyrd/wyrd#1317
  (https://github.com/getwyrd/wyrd/issues/1317#issuecomment-8251058495).
- **Open Act item. Owner: Eduard Ralph. Next step:** install pdca-harness 0.61.0 once it is out, then close
  getwyrd/wyrd-pdca#399. Until then the prior-art rebuilds go on.
- **Open Act item. Owner: Eduard Ralph. Next step:** re-run the failed `rust` job on PR #1408 (wyrd#1432).
- **Open Act item. Owner: Eduard Ralph. Next step:** keep getwyrd/wyrd#1182 open until PR #1414 has merged;
  that PR carries its documentation fix.
- **Open Act item. Owner: Eduard Ralph. Next step:** before closing getwyrd/wyrd#1329, decide whether points
  5 and 6 of ADR-0051, which have no clause in the shared test suite, need an issue.
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** schedule getwyrd/wyrd-pdca#397, #398 and #399.
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** put the re-gate results on
  getwyrd/wyrd-pdca#384.
- **Open Act item (carried, smaller). Owner: Eduard Ralph. Next step:** decide whether to add 766's case to
  getwyrd/wyrd-pdca#282. The size figures are now on #310.
- **Open Act item (carried). Owner: Eduard Ralph. Next step:** decide whether getwyrd/wyrd#1237 needs
  scheduling. It is open with no milestone.

## Effect checks from earlier reviews

- **#397, #398, #399:** all open, so their checks do not apply yet.
- **pdca-harness#575:** closed, but its fix is not in a release, so the rebuilds went on.
- **wyrd#1317:** open, with two new timeouts (1288).
- **#384 (re-gate between waves):** ran four more times from 2026-12-29 to 2026-12-31, all green: 590 s, 551 s,
  534 s and 534 s.
- **Coverage of reviews:** met. All 13 cycles that no earlier entry covered are listed above.
- **Not checked:** the red count, and the size check at sign-off.

## How effectiveness will be judged

- **0.61.0, once installed:** no automatic rebuild has only the prior-art question to fix, and C5-mutants runs
  on every final patch that has no other builder item open.
- **#402, once closed:** no sign-off has to explain a C4-diff-cov result caused by a test file that was not run
  or by a patch without production changes.
- **#310:** once documents are counted apart, compare the sizer's first estimate at Plan with production code
  only.
