<!-- pdca:split-proposal v1 -->
# Split proposal — issue 625

> **Intake-cap override (wyrd-pdca-P1), 2026-10-30.** Eduard Ralph overrode the cap
> explicitly in this session, on 2026-10-30, for **#508, #625, #633, #658 and #659**. This
> proposal uses that override for #625 only. The splitter ran the script before drafting:
>
> ```
> $ scripts/plan-cap --track alpha --need 3
> planned 7/6 (cap, track alpha) — room for 0, need 3: Plan intake closed
>   PLANNED            6  508 625 633 658 659 927
>   BUILT              1  654
>   other tracks (their own room): blackbox 4
>   rule wyrd-pdca-P1 (docs/INTEGRATION.md §11): no new brief in track alpha, no `pdca split --accept`, no split or reslicing proposal until its sign-offs make room.
> ```
>
> Accepting this proposal closes #625 as a split parent and adds three alpha bundles, so
> alpha goes from 7/6 to **9/6**, before counting whatever the parallel splits of #508, #633,
> #658 and #659 add. The override is the only reason this proposal exists. **Fewer
> children:** the two-child alternative is set out under *Wave sketch* for the human to pick.

## Why this slice is oversized

#625 has not been built yet. The sizer flagged it at Plan, so this is the first split in this
project made before Do rather than after a patch crossed the 100 KB backstop. The brief is a
70 KB design proposal. It has eight binding legs (A–H, with G2a/G2c), two ci-evidence cases
appended to existing test files (G2b, GC's post-grace reclaim), nine or more seeded DST rows,
an off-Check calibration experiment on two networked backends, a `G_orphan` boundary
regression, and two architecture docs. The past splits of #926, #664 and #637 all had less
than this, and each one first reached Check at 200–280 KB. Children that shipped cleanly were
40–110 KB with one outcome each.

**The first-read seam does not hold.** That seam put the reaping decisions (legs B–E and H) in
one child and teardown plus tombstone expiry (F, G) in the other. The leg-A worry is real but
does not decide it. What decides it is that **the teardown is not #625's code any more.** After
#625 was written, #659 took ownership (its brief, `Scope`, settling the overlap #625's
`Ordering note` flagged) of the retirement drain, the three-arm mark guard, the owned-`sidx:`
walk, the terminal session delete with its exactly-once `mpuctl` decrement, and the drain's
dispatch from `reconcile_step`. #659 leaves #625 exactly two things: the reaper's **fences**
(idle `Open`, `W_session`, `W_completing`), and the **`W_tombstone` judgment** that its drain
reads as an explicit "tombstone input", which its deployed caller sets to "retain" until #625
supplies it (`results/issue_659/brief.md` `Scope`, Design `:303-311`). So:

- Leg A does not need a teardown child next to it. On a base with #659, an idle `Open`
  session that the reaper fences to `Aborting` is drained by #659's code, and A's "every byte
  evidenced" convergence can be asserted wherever the idle arm lands.
- A "teardown child" would be leg F plus leg G. F checks #659's mark writer through the reaper
  path, and it is green on a correct #659 base, so it has no red of its own. G is a clock
  judgment. That child would be one vacuous leg and one decision, and it cannot ship alone.
- "Teardown first, then the arms" fails for the same reason: the teardown is already on the
  base.

**The seams that do hold follow the session states, then the deployment.** #625 has three
outcomes, and each one ships alone with its own red:

1. **An abandoned `Open` upload is reaped (child-1).** This covers the liveness observable,
   read source-first; the idle arm with the fence's slot preconditions pinned; the `W_session`
   ceiling; the clock guard for `Open` sessions, with the clock-free `Aborting` work left
   running; the profile check that stops the reaper before it acts (H); and the operator
   one-shot that runs a pass through `reconcile_step`. Its red: on the base the one-shot flag
   does not parse and leg A's records survive. It is the core of the slice and it carries the
   interleaving DST rows that are the only evidence for negations (2) and (3).
2. **The reaper runs on every deployed startup shape (child-2).** This is the single interval
   driver that the no-endpoints role and the fleet role both run, outside GC's whole-fleet
   gate, plus the one pass on the empty-fleet startup path before the existing panic (G2a,
   G2b, G2c). Its red: on child-1's base the no-endpoints role still exits and the empty-fleet
   role still panics before any pass, so the seeded store is unchanged. This outcome took two
   whole plan-review rounds (2026-10-20 and 2026-10-22). It is one question for a reviewer:
   *does production reach the pass on every startup path?*
3. **Every non-`Open` state has an exit (child-3).** This covers the `Completing` rollback and
   the over-age `Completing → Aborting` edge (D); the `W_tombstone` judgment that replaces
   #659's "retain" (G); the clock guard on `Completing` and `Completed` (E, second half);
   idempotence and the obligation wait over the composed reaper path (F, reduced: the mark
   guard itself, arm (0) included, is #659 child-1's); `G_orphan` and its boundary tick; and
   the `B_ops` calibration. Its red: on child-1's base a stale `Completing`
   session is never rolled back and an expired tombstone is never deleted.

**What stays whole, and why.** H goes with child-1, because the profile check has to guard the
first fence that ever ships. The DST rows go with the arm whose interleaving they test: X19,
X60, X62 and the pre-first-chunk window in child-1; the Complete/reap race in child-3. The
mark-guard DST rows (drain vs GC's swap to `reclaiming`, crash at each drain step) are #659
child-1's, and X56 is #660's (decided 2026-10-30). Leg A's post-grace GC case
(`crates/custodian/tests/gc.rs`) stays with child-1, since it is the tracker's own acceptance
text. Leg A's *second* fixture (the reaper's teardown waits on a `reclaiming` mark) moves to
child-3 as a test of the composed path through the reaper. It implements nothing: the rule it
exercises is #659 child-1's arm (0).

**Expected sizes (estimates; nothing has been built).** child-1 about 95–120 KB: about 30 KB
of reaper module, 8 KB of one-shot and `reconcile_step` plumbing, 45 KB of subprocess test
file, 10 KB of appends to `gc.rs`, 25 KB of DST rows, 5 KB of docs. child-2 about 35–50 KB.
child-3 about 60–80 KB, after ⚑2 moved F's mark arms, arm (0) and the drain DST rows to #659's
child-1. child-1 may reach the backstop. Most of it will be test
code, as with #926's 657.1a, and its legs cannot be divided further without separating the
idle arm from the only DST rows that make its negations visible.

## Wave sketch

```
wave 1: child-1  — abandoned Open sessions reaped; one-shot; profile check
wave 2: child-2  — reaper on every deployed startup shape        (parallel)
        child-3  — Completing / Completed exits; F; G_orphan; B_ops calibration
```

- **child-2 depends on child-1.** Its interval driver calls the reaper pass and the
  `ReaperContext` that child-1 lands. Its legs seed leg A's fixture, which only child-1's idle
  arm reaps.
- **child-3 depends on child-1.** Its arms are added to child-1's pass, behind child-1's clock
  guard and profile check. Its test runs child-1's one-shot flag.
- **child-2 and child-3 do not conflict, by a file partition each brief enforces:**
  - child-2 owns `crates/server/src/cli.rs`, `crates/server/src/custodian.rs`,
    `crates/server/tests/custodian_gc.rs`, its new test file, and
    `docs/design/architecture/06-runtime-view.md`.
  - child-3 owns the reaper module and `gc.rs` in `crates/custodian`, `crates/core`'s budget
    constants, the conformance crates, `crates/dst/tests/custodian.rs`, its new test file, and
    `docs/design/architecture/08-crosscutting-concepts.md`.
  - child-1 makes this possible: the server builds the reaper policy from
    `ReaperPolicy::default()`, and #659's tombstone input is routed through that policy (it
    still says "retain"). child-3's new windows and its tombstone judgment therefore never
    touch a server file.
  - If Do in either child finds it must edit a file the other owns, that is a Check §6 item,
    not a silent edit. The scheduler would fold the two children with no ordering between
    them.
- **The two-child alternative (fewer children, human's choice).** Fold child-2 into child-1.
  That leaves two strictly stacked waves and one fewer cycle, but child-1 becomes about
  130–165 KB and will hit the backstop. Under that option child-1 keeps the G2 legs and G2c
  goes into its test file. The proposal is three children because child-1 is already the
  largest, and G2 is the part that is easiest to give its own red.

**Outside this proposal: re-point edges after acceptance.** The ordering fields can only name
siblings. `pdca split --accept` refuses a tracker id there (`_validate_ordering`).

- **child-1's external prerequisites.** Write the parent's list into child-1's materialised
  `Depends on`: `813, 814, 808, 810, 693, 894, 895, 932, 933, 927, 658, 659`. It is recorded
  in child-1's `Ordering note`. Without it, child-1 is schedulable at once on bare `main`.
  child-2 and child-3 reach those prerequisites through child-1.
- **#633** `Depends on: 625` → the child-2 and child-3 ids. The split parent ends COMPLETE, so
  a `625` edge would be met at once. #633's alarm comes from the foreign-clock skip paths
  (child-1 and child-3), and its terminal-expiry verb acts on the `Completed` session that
  child-3 leaves unjudged.
- **#508**'s release-order note (#625 lands with or before #508) → all three children.
- **`658` and `659` in child-1's `Depends on`** must be re-pointed to whichever children of
  those parallel splits land the `Completing`/`Completed`/`seg:` records (658) and the drain
  plus terminal delete plus tombstone input (659), once those splits are accepted. Until then a
  split parent counts as met at once, and child-1 would schedule on a base without the drain
  that leg A needs.

## For the human (decisions marked ⚑)

1. ⚑ **Three children or two.** See the alternative under *Wave sketch*.
2. **Resolved 2026-10-30 (the human's decision): leg F's arm (0) and the drain DST rows are
   #659's, in #659's split child-1 (`multipart-retirement-drain-step`).** That child's mark
   guard never replaces a `reclaiming` mark, keeps it byte-identical with the obligation and
   cursor held, and writes the position under `require_absent` once GC deletes the key. It
   also carries the seeded drain-vs-GC race row. The reason: the drain is the mark writer, and
   `crates/core/src/metadata.rs:109-140` already gives the rule to "the three-arm drain
   (#659)". X56 stays #660's. child-3 implements none of it. It keeps only leg A's second
   fixture and run-twice idempotence, as tests of the composed path through the reaper.
   child-3 now needs #659 child-1 on its base (see its Ordering note).
3. ⚑ **child-1 could drop `658` from `Depends on`.** None of child-1's legs reads a
   `Completing`/`Completed` session or a `seg:` record. The proposal keeps the brief's full
   list, as instructed. Dropping 658 would let child-1 build before #658's split lands, but its
   base would lack the `Completed` state the reaper's dispatch must at least skip safely.
4. Carried over unchanged from the parent: the `W_open ≤ 7 days` / `W_session ≥ 21 days`
   bounds (Open question 1, a Plan choice to confirm at sign-off); the empty-fleet
   keep-alive-and-redial alternative (child-2); #806 in the same release gate as #625/#633;
   the `B_ops` over-bound outcome (child-3, the human re-values).

<!-- pdca:child child-1 -->
# custodian: reap abandoned Open multipart sessions — idle arm, residency ceiling, profile check, operator one-shot (625.1)

> First of three slices #625 (multipart reaper) was split into on 2026-10-30, before any build.
> Do reads ONLY this file. **The design is normative and settled:** proposal 0016,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md` as it stands on `origin/main`
> (content tip `c35d39d`). Read it in the checkout, never at a commit. **Decision 6
> (`0016:1794-2277`) is this slice's design, so read it in full before writing code**, including
> its failure-mode table (`0016:2252-2276`) and its pass pseudocode (`0016:2163-2228`).
> Implement the parts of that pass this slice owns, in that order, with those preconditions.
> Citations were verified against `4bac538` / `12dd082` during #625's Plan (2026-10-15 to
> 2026-10-22). Re-verify line numbers on your base.
>
> **The teardown is #659's, not this slice's.** #659 lands the retirement drain, the three-arm
> `orphan:` mark guard, the owned-`sidx:` walk, the terminal session delete with its
> exactly-once `mpuctl` decrement, and the drain's dispatch from `reconcile_step`. This slice
> **fences**, and #659's drain tears down what was fenced. Do MUST NOT re-implement or copy any
> of that. A defect found in it is a Check §6 item against #659's layer.
> **Siblings:** 625.2 (child-2) wires the pass into every deployed startup shape. 625.3
> (child-3) adds the `Completing`/`Completed` exits, the tombstone window, `G_orphan` and the
> `B_ops` calibration. Leave the hooks this brief names for them, and do not implement them.

- **Slug:** multipart-reaper-open-sessions
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement (design proposal)
- **Defect:** An `Open` multipart session whose client went silent (never aborted, never
  completed) is never fenced. Its staged parts stay protected on purpose (#637, 0016 decision
  2), its admission slot is never released, and `MAX_SESSIONS` such sessions make a permanent
  `503 SlowDown`. 0016 makes the reaper a hard ordering requirement (`0016:234-268`). Nothing in
  the custodian evaluates an `Open` session today, and no operator command runs such a pass.
- **Success criterion:** a NEW test file `crates/server/tests/multipart_reaper.rs` drives the
  reaper through the **operator one-shot** (see `Design § the C4 shape`) as a subprocess,
  against a redb store seeded with raw records. Every leg asserts on durable store state.
  **(A) Idle abandonment is reclaimed, with every byte evidenced.** An `Open` session whose
  latest progress instant is older than `W_open`, holding one committed `part:`/`psum:` pair
  and crashed in-flight `sidx:` residue with a lapsed lease, is fenced to `Aborting` and
  drained. **Only the idle arm may be able to reap the fixture:** `W_open < now -
  created_at_millis < W_session`; every progress stamp (`psum:` `committed_at_millis`, `slot:`
  `reserved_at_millis`) is older than `W_open`; every `sidx:` and `slot:` lease has already
  lapsed. Concretely, against the wall clock the test reads at seeding: `created_at_millis =
  now − 14 days`, progress stamps at `now − 10 days`, lease expiries at `now − 9 days`. The
  defaults are bounded (`Scope`) to leave at least three days of margin on each side. 0016 makes
  idle abandonment and the residency ceiling independent predicates (`0016:1910-1915`), and a
  fixture past `W_session` cannot tell a reaper that has no idle arm from a correct one. After
  repeated one-shots converge (bounded, at most N runs, where N is stated in the test):
  `mpu:<id>`, `part:<id>:`, `psum:<id>:`, `sidx:<id>:` and `slot:<id>:` are **all empty**;
  `mpuctl.count` is back to its pre-session value; and an `orphan:` mark exists for **every
  fragment position of both byte sets**, meaning the `sidx:` residue's recorded `staged`
  placement **and** every placement position of the committed `part:` record's chunks (the
  `retire:bytes:{session}` obligation the reap fence installs, `0016:664`). Assert the committed
  part's positions explicitly. Both session-scoped `retire:` ranges are empty
  (`retire_session_range(RetireMode::Bytes, id)` and `(RetireMode::Records, id)`,
  `crates/core/src/multipart.rs:1490`). GC's licence condition holds for every marked
  position: the mark decodes (`decode_orphan_mark`, `crates/core/src/metadata.rs:277`) as
  stamped, not `reclaiming`; its `retire_token()` (`:212`) names no `retire:bytes:` key that is
  present; and no `part:` or `sidx:` record names the position.
  **GC really reclaims them** (`cargo xtask ci` evidence, not C4): append a case to the existing
  `crates/custodian/tests/gc.rs` (in-memory metadata and chunk stores, `reconcile_step`
  in-process). Converge the reaper over leg A's fixture and put the fragments of both byte sets
  in the chunk store. Run one GC pass at `now = mark + grace − 1` and assert nothing is deleted,
  then run one at `now = mark + grace` and assert every fragment is deleted. That is the
  tracker's own acceptance. **This is the binding red→green leg.**
  **(B) The IDLE arm never reaps a progressing upload, for as long as the ceiling allows.**
  Three shapes, each of which MUST survive: (i) old parts but an **unexpired owned `sidx:`
  lease** (one `UploadPart` streaming for longer than `W_open`); (ii) a **reserved `slot:` with
  no chunk written yet** and a renewed slot lease (the pre-first-chunk window,
  `0016:1822-1835`); (iii) the newest `psum:` `committed_at_millis` inside `W_open`. Assert the
  records are untouched **and** the admission count is unchanged. Every fixture's
  `created_at_millis` MUST be **strictly inside `W_session`** (0016 bounds even a live session
  by the ceiling, `0016:1886-1888`, `:1908-1913`, `:2256`).
  **(C) The residency ceiling still bites.** A session with *fresh* progress but
  `created_at_millis` older than `W_session` is fenced to `Aborting` and drained (arm (ii),
  `0016:1908-1913`). The ceiling carries no slot preconditions.
  **(E-open) The clock guard suppresses judgments, not the pass.** A session whose
  `clock_source` the reaper does not own is never judged by `W_open` or by `W_session`: an
  over-age foreign-clocked `Open` session survives intact (one fixture per window). **The
  clock-free work still runs:** a foreign-clocked **`Aborting`** session has its `sidx:` range
  walked, its `retire:` obligation drained, and its terminal delete fired, all by #659's drain,
  which the reaper's guard MUST NOT suppress (`0016:1889-1907`, X71). The `Completing` and
  `Completed` halves of this leg are child-3's.
  **(H) A profile mismatch stops the reaper before it acts.** Seed `mpuctl` with a stored
  profile (`AdmissionRecord::profile`, `crates/core/src/multipart.rs:1858`) that differs from
  the custodian's local `Budget` (`:1567`). Assert that the pass **emits the operator signal and
  mutates nothing**: no fence, no mark, no deletion, no counter change. Meanwhile leg A's
  matching-profile fixture still reaps. The reason: the reap fence is an unsplittable batch
  sized by the admitting profile (`MAX_INFLIGHT_PARTS` slot preconditions,
  `MAX_PART_CHUNKS` chunk refs per part). **What profile equality does NOT prove: equal
  operation budgets.** The stored profile has five fields (`multipart.rs:1580-1586`).
  `B_ops` is `KnobSet::batch_ops` (`:5307-5308`), and `KnobSet::profile` leaves it out
  (`:5346-5355`). This slice MUST NOT add it (no format change). Do cites in `build-notes.md`
  the three things operation capacity rests on instead: (1) every reaper batch is sized from
  `MAX_BATCH_OPS` / `MAX_BATCH_BYTES` (`:5106`, `:5067`), and no other budget is defined here
  (`:5103-5105`); (2) `knob_clamps_hold` (`:5454-5457`) and
  `crates/core/tests/multipart_knobs.rs:167` stay green and unmodified; (3) the calibration,
  which is child-3's. **This leg does not cover 0016's staged-set memory guard**
  (`0016:2062-2070`). That is **#806**'s, at `gc.rs:1541-1546`. One comparison, not two: if
  #806 has landed, the reaper calls its comparison. If it has not, write the comparison as one
  `wyrd-custodian` function the reaper calls, with a doc comment naming #806 as the caller to
  add at `gc.rs:1541`.
- **Falsifiability:** RED is an in-process assertion failure with no deploy stack, fleet or
  container, **but only on a base that carries every prerequisite** (see `Depends on`). On that
  base the one-shot flag is unknown: `ParsedArgs` demands a value for any flag not in
  `VALUELESS_FLAGS` (`crates/server/src/cli.rs:2244`, parser `:2253-2275`), so the command
  errors at parse and reaps nothing. Legs A, C and E-open (Aborting half) then fail on their
  durable-state assertions. H fails on its signal assertion. B is **vacuously green** on the
  base (nothing reaps), so say so and evidence it through the negations under `Verification
  posture`. Do MUST record in `build-notes.md` the base commit it built on, confirm the base
  contains each prerequisite's code (in particular #659's drain is dispatched from
  `reconcile_step`), and record **how many tests ran and failed** on the RED leg. A test that
  does not compile on the base runs zero tests and is reported UNVERIFIABLE (exit 77,
  `engine/scripts/run-verify.sh:40-56`, `:207-229`, `:521-541`). **The added test file may
  reference only symbols that exist on the resolved base.** That is why it drives a
  stringly-typed operator command.
- **Invariant to restore:** no state of an upload session is absorbing, and a session's
  residency is bounded (0016 invariants (2) and (3), `0016:236-262`; the custodian's reclaim
  mandate, `crates/custodian/src/gc.rs:14-25`). This slice restores it for `Open`. Catalogue
  invariant **C-1** applies (a permanent or data-losing failure mode is never an acceptable
  cost; `docs/principles.md` §6 storage-lifecycle; 0016 `:2802-2813`). It is a structural change
  under §1.2: the smallest change that restores the invariant, not the smallest diff.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:**
- **Conflicts with:**
- **Ordering note:** wave 1 of #625's split. **External prerequisites, to be written into this
  field after `pdca split --accept`:** `813, 814, 808, 810, 693, 894, 895, 932, 933, 927, 658,
  659` — the parent's list, unchanged. They are not in `Depends on` above only because the split
  parser accepts sibling labels alone there (`_validate_ordering`, `src/pdca_harness/split.py`).
  Until they are written in, this bundle has no prerequisite and would schedule on bare `main`,
  where nothing it reads exists. `658` and `659` are being split in parallel
  (2026-10-30). After those splits are accepted, re-point these two edges to the children that
  land the `Completing`/`Completed`/`seg:` records and the drain plus terminal delete. A split
  parent counts as met at once. #625's history of re-points (657 → 926/927 → 932/933, 664 →
  808/810, 656 → 894/895, 663 → 813/814) is in the archived parent brief's `Ordering note`. The
  release order is normative (`0016:234-268`): every #625 child, and #633, merges with or before
  #508.
- **Surfaces:** data
- **Difficulty:** high
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/multipart_reaper.rs`, a **NEW** file (C4-verify
  discriminates on an added `crates/<c>/tests/<t>.rs`, `engine/scripts/run-verify.sh:144`,
  `:392`). It MUST NOT be `#![cfg(...)]`-gated (`:155-182`, `:463`). The DST rows go into the
  EXISTING `crates/dst/tests/custodian.rs`. Do MUST NOT add a file under `crates/dst/tests/`.
- **Verification posture:** red→green at Check for A, C, E-open (Aborting half) and H. B is
  vacuous on the base. Do runs these **negations** and records each one in `build-notes.md`,
  naming the broken variant and the leg that catches it: (1) derive progress from `created_at` +
  `psum:` only, ignoring `slot:` ⇒ B(ii); (6) skip a foreign-clocked session wholesale ⇒
  E-open's `Aborting` half; (10) disable the idle arm and keep only the ceiling ⇒ A; (14)
  compare no profile ⇒ H. A negation that does NOT fail its leg means the leg is inert, so say
  so. **Interleaving negations (2) and (3) cannot be built at record level.** They belong to the
  DST rows, and Do must not claim the integration test catches them: (2) read `psum:` before
  `slot:` ⇒ X60, the commit landing between the reaper's two progress reads (`0016:1808-1821`);
  (3) omit the fence's slot preconditions ⇒ X62, the renewal committing after the expired read
  (`0016:1841-1884`). **Seeded Tier-0 DST, appended to the existing
  `crates/dst/tests/custodian.rs`** (`AGENTS.md`: a new destructive or concurrent path lands
  with seeded DST; `0016:2878-2905`): X60; X62; the **stale-snapshot mid-pass creation (X19)**;
  and the **pre-first-chunk liveness window**, both halves (live and renewing MUST survive,
  crashed MUST become reapable). These are `cargo xtask ci` evidence, not C4.
- **Production reach:** the one-shot and the deployed loop dispatch the **same** pass through
  the **same** fenced control point, `reconcile_step`
  (`crates/custodian/src/reconciliation.rs:65-115`; the anti-#141 rule at `gc.rs:124-128`).
  In this slice the deployed fleet loop's existing `reconcile_step` call passes the reaper
  context, as the signature widening forces it to. A healthy fleet therefore reaps every
  interval. Do records that call path in `build-notes.md`. **Not in this slice: the
  no-endpoints role, a degraded fleet behind GC's whole-fleet gate, and the empty-fleet
  startup.** Those are child-2's. Do MUST NOT add a test-only reaper entry point.
- **Scope:** decision 6's `Open`-session half as a custodian loop dispatched from
  `reconcile_step`:
  - the liveness observable `max(created_at, max psum committed_at, max slot reserved_at)`,
    plus "live while any owned `sidx:` **or** `slot:` lease is unexpired", read
    **source-first** (`slot:` then `psum:`, normative);
  - the idle arm at `W_open`, fencing `Open@E → Aborting@E+1` with the fence's slot
    preconditions pinned, **reusing #895's one fence batch builder** and not copying it;
  - the administrative `W_session` ceiling, without slot preconditions;
  - the `clock_source` guard, which suppresses judgments only and never #659's clock-free
    drain;
  - the profile check, which fails closed with an operator signal before any mutation (H);
  - the pass's byte and operation budget (`MAX_BATCH_OPS` / `MAX_BATCH_BYTES`, never
    re-derived), with the batch splitter unit-tested;
  - the pass's outcome counts on the existing `DurabilityTelemetry` seam (no alerting surface:
    that is #630).

  `reconcile_step` gains the reaper (a `reaper: Option<&ReaperContext<'_>>` parameter, or a
  field on an existing context). Keep the ripple through every caller mechanical, including
  `crates/custodian/tests/gc.rs`'s calls. **Give `ReaperContext` and a public `ReaperPolicy` a
  stable shape** (#633 calls them, and so do child-2 and child-3).

  - The server builds the policy from `ReaperPolicy::default()`, with **no** window flags on
    the CLI. Child-3 then adds its windows inside `crates/custodian` without touching a server
    file.
  - **Route #659's tombstone input through `ReaperPolicy`.** It still says "retain" in this
    slice, and child-3 flips it there.

  Knob values owned here: `W_open` and `W_session`, as days-scale defaults **bounded `W_open ≤
  7 days` and `W_session ≥ 21 days`**, each cited at its definition; and the pass cadence.

  **The operator one-shot:** a valueless flag on `wyrd custodian` that joins `VALUELESS_FLAGS`.
  - It runs **exactly one** `reconcile_step` pass covering the reaper and #659's record-only
    drain (not GC, scrub or reconstruction, which need a fleet), then exits.
  - It does **not** require `--endpoints`.
  - It follows `--reconcile-after-restore`'s shape (`crates/server/src/cli.rs:1166-1230`)
    without the whole-fleet requirement.
  - Use one spelling in the test, the runbook and the docs (Open question 2).

  **Docs** (a merge requirement, `AGENTS.md` "Docs currency"): add the reaper loop and the new
  flag to `docs/design/architecture/06-runtime-view.md` and `08-crosscutting-concepts.md`.
  Child-2 later edits only `06`, and child-3 only `08`, so write each paragraph so that a later
  sentence can be appended.

  **Out of scope:**
  - `Completing` rollback and the over-age edge, tombstone expiry, the foreign-clock
    `Completing`/`Completed` cases, `G_orphan` and the calibration (all child-3);
  - the no-endpoints role, the degraded-fleet driver and the empty-fleet pass (child-2);
  - the drain, the mark guard, the owned walk and the terminal delete (#659);
  - the staged-set preflight (#806);
  - the operator verbs and the foreign-clock alarm (#633);
  - telemetry alerting (#630);
  - FU-2 and FU-4;
  - any file under `docs/design/adr/` or `docs/design/specs/`, and any edit to 0016;
  - any change to the records or state machine of #693, #894, #895, #932, #933, #927, #658 or
    #659 (raise it as a §6 item).
- **Design § the C4 shape (normative).**
  - The production change widens `reconcile_step`, so a test calling it directly compiles
    against only one of the two trees. The binding test therefore runs the **real binary**
    (`Command::new(env!("CARGO_BIN_EXE_wyrd"))`) with the flag **last** in argv, as a
    **subprocess**. It is stringly typed, so it compiles identically on both trees, and the
    difference shows up in the store.
  - Use a plain `#[test]` that seeds and asserts inside its own short-lived runtimes, never
    `#[tokio::test]`: the role `block_on`s its own runtime (`cli.rs:981-982`).
  - **Drop the store before spawning** (redb's exclusive lock), and reopen it to assert.
  - Wait for the subprocess with a **bound**. The one-shot MUST return after exactly one pass.
  - Annotate every wall-clock read as `clippy.toml` demands (wyrd#619), stating which clock
    owns the read.
  - Assert on store state, not on the exit status alone.
- **Repro instruction:** on the resolved base:
  1. Create a temp dir and open `RedbMetadataStore::open(dir.join("meta.redb"))`.
  2. Seed leg A's session as canonical raw JSON, or through the public helpers on the base
     (`mpu_key`, `retire_session_range`, `decode_*` in `crates/core/src/multipart.rs`, and the
     prerequisites' `pub` writers), using leg A's idle-only timestamps, plus `mpuctl` at
     `{count: 1, …}`.
  3. Drop the store and run the one-shot as a subprocess.
  4. Reopen the store and scan the prefixes. On the base, the records are exactly as seeded.
- **Citations expected:** `path:line` on the target branch for every change. Peer callsites
  to mirror:
  - `reconcile_step` (`crates/custodian/src/reconciliation.rs:65-115`) and its
    fenced-control-point rule (`gc.rs:124-128`);
  - `MARK_BATCH` and its FDB rationale (`crates/custodian/src/restore.rs:92-100`, `:278-286`),
    which 0016 tightens to bytes **and** ops (`0016:621-652`);
  - the cross-clock hazard (`ExpiredPendingPolicy`, `gc.rs:77-104`; #557; `NOW_MILLIS` in
    `cli.rs`);
  - the renewal loop whose liveness the reaper reads (`crates/core/src/write.rs:460-520`, and
    the same-batch `slot:` renewal from #933);
  - `cmd_custodian` (`cli.rs:913-1010`);
  - telemetry (`crates/telemetry/src/lib.rs:79-84`, `:170-180`) and the audit pattern
    (`restore.rs:433-470`).
- **Prior-art check (triage cycles):** #625's Plan searched on 2026-07-25 at `22d71b4` and
  found no reaper, no multipart-aware pass, no `crates/custodian/src/reaper.rs` and no
  multipart flag in `cli.rs`. Net-new. #659 (planned) adds the drain this slice consumes.
  Re-run the search on your base.
- **Disposition hint:** likely-fix
<!-- pdca:end child-1 -->

<!-- pdca:child child-2 -->
# server: the multipart reaper runs on every deployed custodian startup shape (625.2)

> Second of three slices #625 (multipart reaper) was split into on 2026-10-30. It builds on
> 625.1 (child-1), which lands the reaper pass, `ReaperContext` / `ReaperPolicy`, the operator
> one-shot, and the reaper's dispatch from `reconcile_step` on the fleet loop's existing
> call. Do reads ONLY this file. Design: 0016 decision 6 (`0016:1794-2277`), above all the
> requirement that the reaper be running wherever the verbs are exposed (`0016:234-268`). This
> slice adds no reaper logic. It decides **where the pass runs**.

- **Slug:** multipart-reaper-deployed-shapes
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement
- **Defect:** After 625.1, the reaper runs from the one-shot and from the fleet loop's
  `reconcile_step` call. That call sits behind GC's whole-fleet gate (`if fleet.len() ==
  operator_fleet_size`, `crates/server/src/custodian.rs:680-713`), so the reaper runs only on
  a healthy fleet. Two other startup shapes reach no pass at all.
  - **Without `--endpoints`** the role prints "nothing to reconstruct" and **exits**
    (`crates/server/src/cli.rs:1083-1100`). The reaper is record-only, so a role with no fleet
    still has work to do.
  - **With `--endpoints` given and none reachable**, the role panics
    (`cli.rs:1161-1174`) before it reaches the loop (`:1243`).

  So production reaps nothing on a no-endpoints or a fully degraded deployment, and on a
  partially degraded fleet it reaps nothing while GC is deferred.
- **Success criterion:** a NEW test file `crates/server/tests/multipart_reaper_deployed.rs`,
  using the same subprocess mechanics as 625.1 and a store seeded **exactly as 625.1's leg A**
  (an idle `Open` session: `created_at_millis = now − 14 days`, progress stamps at `now − 10
  days`, leases lapsed at `now − 9 days`, one committed `part:`/`psum:` pair, crashed `sidx:`
  residue, `mpuctl.count = 1`). The leg-A transition means: `mpu:`, `part:`, `psum:`, `sidx:`
  and `slot:` empty for the session; the count back to its pre-session value; an `orphan:`
  mark for every position of both byte sets; and both session `retire:` ranges empty. The
  seeding helpers are **copied** into this file and not shared: an added
  `crates/server/tests/support/mod.rs` would be classified as a test target by
  `run-verify.sh:141-144`.
  **(G2a) The no-endpoints shape (binding).** Start the **ordinary** `wyrd custodian` role as a
  subprocess with no `--endpoints`, a short `--interval-secs` and **no one-shot flag anywhere
  in argv**. Let it run one bounded interval, terminate it, and assert the leg-A transition.
  **(G2c) The empty-fleet shape (binding).** Start the ordinary role with `--endpoints` naming
  one address nothing listens on (e.g. `http://127.0.0.1:1`, refused at once), with matching
  `--ids` / `--failure-domains`, a short connect timeout if the role takes one, and no one-shot
  flag. Wait for exit, with a bound. Assert all three:
  - a **non-zero** exit status;
  - stderr contains the existing diagnostic ("NO configured D server was reachable at
    startup", `cli.rs:1170`);
  - the leg-A transition happened.

  **(G2b) The fleet shape, degraded (`cargo xtask ci` evidence, not C4).** Append a case to the
  existing `crates/server/tests/custodian_gc.rs`. It already drives the real run loop with an
  operator fleet larger than the reachable one (`drive_deployed_loop_operator`, `:447-480`; the
  startup-partial case, `:886`). Seed leg A's fixture, drive the loop with
  `operator_fleet_size` greater than the servers it is given (so GC is deferred), and assert
  the leg-A transition. It goes in a modified file because it calls
  `run_reconstruction_until`, whose signature this slice may change.
- **Falsifiability:** on 625.1's folded base, G2a reds on the store assertion because the role
  exits at once. G2c reds on the store assertion because the role panics before any pass; its
  exit status is non-zero on both trees, so the store assertion is what discriminates. G2b
  reds because the reaper sits behind the whole-fleet gate. All three reds are in-process
  assertions with no fleet and no container. Do records the base commit, confirms 625.1 is on
  it, and records the RED leg's executed and failed test counts.
- **Invariant to restore:** the actor that drives an abandoned session out exists on every
  deployment that runs the custodian role (0016 `:234-268`). Without it, 625.1's invariant
  holds only on a healthy fleet. C-1 applies.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** child-1
- **Conflicts with:**
- **Ordering note:** wave 2 of #625's split, in parallel with child-3 by file partition. This
  slice owns `crates/server/src/cli.rs`, `crates/server/src/custodian.rs`,
  `crates/server/tests/custodian_gc.rs`, its new test file and
  `docs/design/architecture/06-runtime-view.md`. It MUST NOT edit anything under
  `crates/custodian/`, `crates/core/`, `crates/dst/` or `08-crosscutting-concepts.md`, which
  child-3 owns. If it must, raise a §6 item. Construct the policy with `ReaperPolicy::default()`
  as 625.1 does, and never add window flags. #633 must be re-pointed to this slice and to
  child-3 after acceptance.
- **Surfaces:** data
- **Difficulty:** medium
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/multipart_reaper_deployed.rs`, a **NEW** file, not
  `#![cfg]`-gated. G2b is appended to the existing `crates/server/tests/custodian_gc.rs`.
- **Verification posture:** red→green at Check for G2a and G2c, and ci evidence for G2b.
  Negations recorded in `build-notes.md`:
  - (11) dispatch the reaper only inside GC's whole-fleet branch ⇒ G2b fails;
  - (12) leave the no-endpoints early exit in place ⇒ G2a fails;
  - (13) skip the reaper pass on the empty-fleet startup ⇒ G2c fails.

  Do records in `build-notes.md` the call path from `cmd_custodian` to the reaper for each of
  the three shapes.
- **Production reach:** this slice *is* the production reach. G2a and G2c run the ordinary role
  binary with no one-shot flag. G2b runs the fleet role's real interval driver. Do MUST NOT add
  a test-only entry.
- **Scope:**
  - **One reaper interval driver** that both deployed shapes run every interval. The
    no-endpoints role runs it instead of exiting, and the fleet role runs the same driver.
  - The reaper runs however much of the fleet is reachable, **outside** GC's whole-fleet gate.
    GC keeps its gate unchanged.
  - **The empty-fleet startup path (settled 2026-10-22):**
    - Run **exactly one** reaper pass through `reconcile_step`, under the leadership the role
      already holds (`Custodian::elect`, `cli.rs:1028`, runs before the endpoints check). The
      pass runs after the fleet comes back empty and before the existing panic. Then fail as
      today.
    - The panic stays. `connect_fleet` returns only the servers reachable at startup and never
      re-dials (`custodian.rs:247-263`), so a role left up on an empty fleet would vanish
      cleanly.
    - Do MUST NOT change the panic's message or its exit status, or the start-degraded
      behaviour for a partly reachable fleet.
    - The pass is bounded by 625.1's per-pass budgets.
  - Docs: the startup shapes in `06-runtime-view.md`, appended to 625.1's reaper paragraph.

  **Out of scope:**
  - any reaper decision or window (625.1 / child-3);
  - the keep-alive-and-redial alternative for the empty fleet (⚑ the human may file it; it
    changes the reconstruction plane's startup);
  - GC's own gating.
- **Repro instruction:** on 625.1's base, seed leg A's fixture into a temp redb store, drop
  it, and run `wyrd custodian --interval-secs 1` with no `--endpoints` as a bounded
  subprocess. It exits at once, and on reopening the store the records are exactly as
  seeded. Then run it with `--endpoints http://127.0.0.1:1` and matching ids: it panics with
  the diagnostic, and the store is unchanged.
- **Citations expected:**
  - `cmd_custodian` (`cli.rs:913-1010`), the no-endpoints exit (`:1083-1100`), the empty-fleet
    panic (`:1161-1174`) and the dispatch (`:1241-1259`);
  - `run_reconstruction_until` (`custodian.rs:521-545`), the whole-fleet gate (`:680-713`) and
    `connect_fleet` (`:247-263`);
  - `drive_deployed_loop_operator` (`custodian_gc.rs:447-480`).

  `path:line` for every change.
- **Prior-art check (triage cycles):** the plan reviews of 2026-10-20 and 2026-10-22 on #625
  (`results/issue_625/plan-advisory-plan-reviewer.md`, finding 2) found the empty-fleet path.
  No reaper wiring exists before 625.1. Re-run by path on your base.
- **Disposition hint:** likely-fix
<!-- pdca:end child-2 -->

<!-- pdca:child child-3 -->
# custodian: every non-Open multipart session has an exit — Completing rollback, tombstone expiry, G_orphan, B_ops calibration (625.3)

> Third of three slices #625 (multipart reaper) was split into on 2026-10-30. It builds on
> 625.1 (child-1), which lands the reaper pass, its clock guard, its profile check, the
> operator one-shot and `ReaperPolicy` (with #659's tombstone input routed through it, still
> "retain"). Do reads ONLY this file. Design: 0016 decision 6 (`0016:1794-2277`); the
> `Completing` exits (`0016:1918-1930`); the three-arm mark rule (`0016:1127-1224`); the
> clock-lifecycle table (`0016:2497-2509`); the per-backend budget (`0016:621-648`,
> `:2907-2910`). Teardown mechanics are **#659's** (the drain, the three-arm guard, the
> terminal delete). This slice supplies the judgments that feed them.

- **Slug:** multipart-reaper-terminal-exits
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement (design proposal)
- **Defect:** After 625.1, two states still have no exit when no client verb arrives.
  - **`Completing`:** a gateway that died holding the fence leaves the session `Completing`
    forever. It is never rolled back at `W_completing`, and when over-age it is never moved to
    `Aborting`.
  - **`Completed`:** #659's drain retains the tombstone, because its deployed tombstone input
    says "retain" until #625 supplies the window. The record and its `mpuctl` slot are
    therefore held forever.

  Two more gaps fall to this slice:
  - The grace window `G_orphan` is not yet bound to the strict inequality 0016 assigns to #625.
  - `B_ops` rests on a per-operation latency "assumed, not measured" (`SLOWEST_OP_MILLIS`,
    `crates/core/src/multipart.rs:5082-5105`), whose replacement the source assigns to #625.
- **Success criterion:** a NEW test file `crates/server/tests/multipart_reaper_exits.rs`
  drives the reaper through 625.1's one-shot as a subprocess (the same mechanics; the seeding
  helpers are **copied** into this file, not shared, per `run-verify.sh:141-144`). Every leg
  asserts on durable store state.
  **(D) `Completing` is exited, both ways.**
  - A `Completing` session whose `fenced_at_millis` is older than `W_completing`, and which is
    **not** over-age, rolls back to `Open@E+1` and installs `retire:records:{seg:<g>:<E>}` for
    that attempt's segments.
  - A `Completing` session that **is** over-age (`now - created_at > W_session`) goes
    **straight** to `Aborting@E+1`, in one batch that also installs that obligation. It is
    never rolled back first (`0016:1918-1930`).
  - Assert that the named epoch's `seg:` range drains empty and that a **later** epoch's
    segments are untouched.

  **(E-terminal) The clock guard on the terminal states.**
  - A foreign-clocked `Completing` session whose `fenced_at_millis` is far past `W_completing`
    is **not** rolled back: its state, epoch, `seg:` range and `retire:` records are all
    unchanged.
  - A foreign-clocked `Completed` session keeps its record, because its tombstone window
    cannot be judged. Assert that the record **survives**. Its only exit is #633's
    terminal-expiry verb.

  **(G) Tombstone expiry.** A local-clock `Completed` session whose `completed_at_millis` is
  older than `W_tombstone`, with no session `retire:` obligation left and an empty `sidx:`
  range, has its record deleted and `mpuctl.count` decremented by exactly one. A `Completed`
  session inside `W_tombstone` keeps its record, and an identical Complete retry still answers
  `AlreadyCompleted` (`multipart.rs:4789-4795`).

  **(H-terminal)** With a mismatched `mpuctl.profile`, a stale `Completing` session is not
  rolled back either (625.1's check guards every arm).

  **(F) Teardown over the composed reaper path is idempotent and waits for GC's decision.**
  The `orphan:` mark guard (arms (0), (a), (b), (c), and fail-closed on undecodable values) is
  **#659 child-1's** code and tested there. This slice does not implement, copy or re-test it
  arm by arm. It asserts only what the reaper's path adds on top:
  - Run the one-shot twice over a partially drained obligation of a session the reaper
    fenced. It converges to the same terminal state with **no double-decrement**.
  - **The reaper's teardown waits for the obligation.** In an `Aborting` session's obligation,
    one position carries a `reclaiming` mark. After the one-shot, the `mpu:` record is
    present, the count is unchanged, the mark is byte-identical, and the obligation is still
    there. The test then deletes that key, as GC's blind delete would (`gc.rs:804-824`), and
    runs the one-shot again. The position gets a fresh mark under `require_absent`, the
    obligation and the session are gone, and the count drops by exactly one.

  **`G_orphan` boundary** (`cargo xtask ci` evidence, appended to the existing
  `crates/custodian/tests/gc.rs`): pin the tick at which a mark written by a fence becomes
  reclaimable, and show that `G_orphan > W_write + δ_clock` holds **strictly**. GC's grace check
  is inclusive (`gc.rs:172-176`).
- **Falsifiability:** on 625.1's folded base, the `Completing` session is untouched, so D fails.
  The `Completed` record survives past `W_tombstone`, so G fails. H-terminal is vacuous. The
  E-terminal fixtures survive on the base too, so they are vacuous; evidence them through the
  negations below. **F is green on the base if #659's drain is correct.** It is regression
  coverage of #659's mechanism through the reaper path: say so, and evidence it through
  negations (8) and (9). If the obligation-wait fixture reds on the base, #659 child-1's arm (0)
  is missing or broken. That is a §6 item against #659, never a fix here. Do records the base commit, confirms 625.1 and #659's drain are on it, and
  records the RED leg's executed and failed test counts.
- **Invariant to restore:** for every state in 0016's exit table (`0016:569-579`) there is an
  actor that drives it out, and no durable byte is left with nothing that will reclaim it.
  After this slice that holds for `Completing` and `Completed` as well as `Open`. C-1 applies.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** child-1
- **Conflicts with:**
- **Ordering note:** wave 2 of #625's split, in parallel with child-2 by file partition. This
  slice owns:
  - the reaper module and `gc.rs` under `crates/custodian`;
  - `crates/core/src/multipart.rs`, for the `pub` budget constants and `SLOWEST_OP_MILLIS`'s
    doc comment only;
  - `crates/metadata-conformance`, `crates/metadata-fdb/tests/conformance.rs` and
    `crates/metadata-tikv/tests/conformance.rs`, the dev-dependencies, and the mechanical
    `Cargo.lock` change;
  - `crates/dst/tests/custodian.rs`, `crates/custodian/tests/gc.rs` and its new test file;
  - `docs/design/architecture/08-crosscutting-concepts.md`.

  It MUST NOT edit `crates/server/src/*`, `crates/server/tests/custodian_gc.rs` or
  `06-runtime-view.md`, which child-2 owns. Add the windows to `ReaperPolicy::default()` and
  flip the tombstone input inside `crates/custodian`. If a server file must change, raise a §6
  item. #633 must be re-pointed to this slice and to child-2.
  **Needs #659 child-1 (`multipart-retirement-drain-step`) on its base**, for arm (0) of the
  mark guard that F's obligation-wait fixture exercises. Usually child-1's re-pointed `659`
  edge carries it transitively, because #659's child-2 depends on #659's child-1. If it does
  not, add #659 child-1's id to this slice's `Depends on` after acceptance; the ordering fields
  here can name siblings only.
- **Surfaces:** data
- **Difficulty:** high
- **External dependencies:** `typos`, `docs-renderer`, `docker`, `libfdb_c loadable`, `fdb headers (bindgen)`, `fdb cluster healthy`, `openssl dev (pkg-config + libssl)`, `cmake (tikv-client build dep)`
  The binding criterion needs only the base toolchain: every leg runs in-process over redb.
  The six backend tokens are for the **off-Check calibration leg** only. The first four are the
  full FoundationDB conformance set, and the last two, with `docker`, build the `tikv`
  feature.
- **Test file:** `crates/server/tests/multipart_reaper_exits.rs`, a **NEW** file, not
  `#![cfg]`-gated. DST rows go into the EXISTING `crates/dst/tests/custodian.rs` (no new file
  under `crates/dst/tests/`). The calibration is appended to the existing backend
  `conformance.rs` files, not added as a new file, because an added `tests/*.rs` would join
  C4-verify's invocation.
- **Verification posture:** red→green at Check for D and G. **Negations** recorded in
  `build-notes.md`:
  - (4) walk `sidx:` for `Aborting` only, not `Completed` ⇒ G's residue fixture is stranded;
  - (5) fire the terminal delete before `sidx:` is observed empty ⇒ G;
  - (6′) skip the clock guard for `Completing` ⇒ E-terminal;
  - (8) against #659's code, on a scratch tree only: treat `reclaiming` as a different-event
    mark ⇒ F's obligation-wait fixture;
  - (9) delete and decrement while a `retire:` obligation is present ⇒ F;
  - (15) roll back an over-age `Completing` session before aborting it ⇒ D.

  **Seeded DST, appended to `crates/dst/tests/custodian.rs`:**
  - the **Complete/reap race in both interleavings**;
  - a **crash at each step of the reaper's own transitions** (the `Completing` rollback and the
    over-age edge, each with its `retire:records:` install), converging with the count at its
    true value. This row is kept only if #659 child-1's crash row does not already cover these
    transitions; if it does, cite it.

  **Not here (decided 2026-10-30):**
  - the drain-vs-GC `reclaiming` race and the crash at each drain step are #659 child-1's;
  - X56 (two concurrent drainers) is #660's;
  - the reaper writes no `orphan:` mark itself, since its fences only install obligations that
    #659's drain pays out, so it owes no reaper-vs-GC race row.

  If Do finds the reaper does write a mark, that write gets the race row here.

  **Off-Check: the `B_ops` calibration.**
  - **Fixture.** Append one `#[test]` per networked backend to the existing
    `crates/metadata-fdb/tests/conformance.rs` and `crates/metadata-tikv/tests/conformance.rs`,
    gated exactly as the trait-contract test beside it. The batch builder and the timing loop
    are one `pub` function in `crates/metadata-conformance/src/lib.rs`, outside `run_all`.
    The budget values come from `wyrd-core` (`MAX_BATCH_OPS`, `MAX_BATCH_BYTES` and
    `SLOWEST_OP_MILLIS` made `pub`, with values unchanged), added as a dev-dependency of both
    crates and never copied as literals.
  - **Two worst-case batches.**
    - (i) Operation-bound: `MAX_BATCH_OPS` `require_absent` puts on distinct keys, with small
      values.
    - (ii) Byte-bound: the same count with `MAX_BATCH_BYTES` of puts in total, with the
      preconditions split between `require_absent` and exact-value guards on pre-seeded keys.
  - **Assertion.** Each batch commits, and its slowest wall time over at least five runs is
    at most `MAX_BATCH_OPS × SLOWEST_OP_MILLIS` (2,500 ms at `4bac538`). Every measurement is
    printed.
  - **Running it.** The wiring already exists (`conformance` is in both xtask leg lists,
    `xtask/src/main.rs:574`, `:297`). Record the **first** attempt's figures, because TiKV's
    runner retries (`:304-344`).
  - **If the slowest batch is within the bound,** replace only the "assumed, not measured"
    wording with the measured figures (backend, version, host, date).
  - **If it is over the bound,** change no constant and raise a §6 item. The re-valuing is
    #655's value set and the human's call.
  - **Who runs it.** Do runs `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance`
    where the host allows. Otherwise Eduard Ralph runs them before merge and records the
    figures in SUMMARY §9. Check only compiles the TiKV test (`host-tikv`).
- **Production reach:** the new arms live inside 625.1's pass, which child-2 runs on every
  deployed shape, and inside the same `reconcile_step` dispatch as the one-shot that the test
  drives. No new entry point. Do records the call path.
- **Scope:**
  - the `Completing` rollback at `W_completing` and the over-age `Completing → Aborting` edge,
    both installing `retire:records:{seg:<g>:<E>}`, through the existing fenced transitions;
  - the clock guard applied to `W_completing` and `W_tombstone`;
  - the `W_tombstone` judgment, which replaces "retain" as #659's tombstone input via
    `ReaperPolicy`;
  - the knob values `W_completing`, `W_tombstone` and **`G_orphan`**: each inside 0016's range
    and cited at its definition, with `G_orphan > W_write + δ_clock` and, where a repoint can
    intervene, `G_orphan > W_repoint + W_write + δ_clock` (`0016:1478-1479`, `:2497-2509`);
  - the calibration experiment;
  - docs in `08-crosscutting-concepts.md`.

  **Not this slice's to choose:** `W_ref`, `B_bytes`, `B_ops`, the profile tuple and
  `MAX_SESSIONS` are #655's single value set, consumed unchanged.

  **Out of scope:**
  - the `Open` arms (625.1) and the deployed wiring (625.2);
  - the operator abort and terminal-expiry verbs and the foreign-clock alarm (#633);
  - the `orphan:` mark guard, including arm (0) (`reclaiming`), and its DST rows (#659
    child-1), and X56 (#660);
  - #806, #630, FU-2 and FU-4;
  - ADRs, specs, and any edit to 0016;
  - any change to the records or state machine of the slices below.
- **Repro instruction:** on 625.1's base:
  1. Seed a local-clock `Completing@E` session with `fenced_at_millis` past `W_completing`
     and `created_at` inside `W_session`, its `seg:<g>:<E>:` records, and `mpuctl`.
  2. Seed a `Completed` session with `completed_at_millis` past `W_tombstone`, no obligation
     and empty `sidx:`.
  3. Drop the store, run 625.1's one-shot as a bounded subprocess, and reopen the store.

  Both sessions are exactly as seeded.
- **Citations expected:** `path:line` for every change. Mirror:
  - the fenced transitions on the base (#693's state machine, #895's fence batch builder);
  - #659's drain context and tombstone input;
  - GC's grace check (`gc.rs:172-176`) and blind delete (`:804-824`);
  - the `reclaiming` rule (`metadata.rs:109-140`);
  - the restore pass's same-event skip (`restore.rs:278-286`, for arm (a) only;
    `mark_orphaned`, `gc.rs:110-122`, is a precedent for neither arm);
  - the budget constants (`multipart.rs:5053`, `:5067`, `:5082-5106`).
- **Prior-art check (triage cycles):** no reaper exists before 625.1, and #659 lands the drain
  and the tombstone input this slice drives. Re-run by path (`crates/custodian/src/`,
  `crates/metadata-conformance/src/lib.rs`) on your base.
- **Disposition hint:** likely-fix
<!-- pdca:end child-3 -->
