# Result — issue 625 / multipart-reaper

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: reclaim the staged parts of a multipart upload the client **silently discontinued** —
  never aborted, never completed — and give every non-`Open` session state an actor that drives
  it to zero. Without it, an abandoned upload pins its staged fragments indefinitely (they are
  *deliberately* protected while their session lives, #637 / 0016 decision 2), the admission
  counter never falls, and `MAX_SESSIONS` of them is a permanent `503 SlowDown`. 0016 makes the
  ordering normative: **#625 MUST land with or before #508** (`0016:234-268`).
- Success criterion: one new test file, `crates/server/tests/multipart_reaper.rs`, driving
  the reaper through the **operator one-shot** (see `Design § the C4 shape`) against a redb
  store seeded with raw records. Legs, each asserted on durable store state:
  **(A) Idle abandonment is reclaimed — every byte evidenced, not just the residue.** An `Open`
  session whose last progress instant is older than `W_open`, holding a committed `part:`/`psum:`
  pair and crashed in-flight `sidx:` residue with a lapsed lease, is torn down. **The fixture
  must be reapable by the idle arm ONLY** (2026-10-20): `W_open < now - created_at_millis <
  W_session`, every progress stamp (`psum:` `committed_at_millis`, `slot:` `reserved_at_millis`)
  older than `W_open`, and every `sidx:` and `slot:` lease already lapsed. 0016 makes idle
  abandonment and the residency ceiling independent predicates (`0016:1910-1915`), and a fixture
  past `W_session` is reaped by the ceiling arm alone, so it cannot tell a reaper with no idle
  arm from a correct one. Concretely, against the wall clock the test reads at seeding:
  `created_at_millis = now − 14 days`, the progress stamps `now − 10 days`, the lease expiries
  `now − 9 days`; this needs the default windows bounded as `Scope` states (`W_open ≤ 7 days`,
  `W_session ≥ 21 days`), which leaves at least three days of margin on each side for the
  subprocess's run time. A one-shot that reaps this fixture with the idle arm disabled is a
  defect (negation (10) in `Verification posture`). After the pass(es)
  converge, `mpu:<id>`, `part:<id>:`, `psum:<id>:`, `sidx:<id>:` and `slot:<id>:` are **all
  empty**, `mpuctl.count` is back to its pre-session value, and an `orphan:` mark exists for
  **every fragment position of BOTH byte sets** — the `sidx:` residue's recorded `staged`
  placement **and every placement position of the committed `part:` record's chunks** (the
  `retire:bytes:{session}` obligation the reap fence installs, `0016:664`). Assert the committed
  part's positions explicitly: a design that marks only the residue, deletes the `part:`/`psum:`
  records and decrements the counter satisfies every *other* assertion in this leg while leaving
  the committed part's fragments unreferenced **and** unevidenced — which on this base means
  retained forever with nothing naming them (`crates/custodian/src/gc.rs:180-190`). Marks always
  precede the deletion of the records that name the bytes (`0016:1121-1125`).
  **The retirement obligations are gone too, or the marks never pay out.** After convergence both
  session-scoped `retire:` ranges are empty — `retire_session_range(RetireMode::Bytes, id)` and
  `retire_session_range(RetireMode::Records, id)` (`crates/core/src/multipart.rs:1490`). GC holds
  any expired mark whose event names a `retire:bytes:` obligation that still exists
  (`crates/custodian/src/gc.rs:690-692`, `:743-761`). So a design that marks every position and
  deletes the naming records but leaves the obligation passes every other assertion here while no
  fragment is ever reclaimed. Assert GC's own licence condition on durable state for every marked
  position: the mark decodes (`decode_orphan_mark`, `crates/core/src/metadata.rs:277`) as stamped,
  not `reclaiming`; its `retire_token()` (`:212`) names no `retire:bytes:` key that is present; and
  no `part:` or `sidx:` record names the position.
  **The terminal delete waits for the obligation.** A second fixture's obligation cannot finish in
  one pass: one position it names carries a `reclaiming` mark (leg F, arm 0). After the one-shot,
  its `mpu:` record is still present, `mpuctl.count` is unchanged, the `reclaiming` mark is
  byte-identical, and the obligation is still there. The test then deletes that key, as GC's blind
  delete would (`gc.rs:804-824`), and runs the one-shot again: the position gets a fresh mark under
  `require_absent`, the obligation and the session are gone, and the count drops by exactly one.
  **And GC really reclaims them** (`cargo xtask ci` evidence, not C4: it needs `reconcile_step`
  in-process, whose signature this slice may change): append a case to the existing
  `crates/custodian/tests/gc.rs`, which has in-memory metadata and chunk stores. Converge the
  reaper over leg A's fixture, put the fragments of both byte sets in the chunk store, run one GC
  pass at `now = mark + grace − 1` and assert nothing is deleted, then at `now = mark + grace` and
  assert every one is deleted. This is the tracker's own acceptance ("its fragments reclaimed
  after the reader-safe grace window", `results/issue_625/notes.json`).
  This is the binding red→green leg.
  **(B) A progressing upload is never reaped by the IDLE arm — for as long as the residency
  ceiling allows.** Three shapes, all of which MUST survive: (i) a session whose parts are old but
  which owns an **unexpired `sidx:` lease** (the single `UploadPart` streaming for longer than
  `W_open`); (ii) a session that has **reserved a `slot:` and not yet written a chunk**, whose
  slot lease is being renewed — the pre-first-chunk window (`0016:1822-1835`); (iii) a session
  whose newest `psum:` `committed_at_millis` is inside `W_open`. Assert the records are untouched
  **and** the admission count unchanged. **Each fixture MUST carry a `created_at_millis` strictly
  inside `W_session`**, or this leg and leg C demand opposite outcomes for the same session: 0016
  bounds even a demonstrably live session by the administrative ceiling (`0016:1886-1888`,
  `:1908-1913`, and the long-stream row at `:2256` — "it is still bounded by `W_session`, arm ii").
  "However long it runs" is true of the idle arm only.
  **(C) The administrative residency ceiling still bites.** A session with *fresh* progress but
  `created_at_millis` older than `W_session` is fenced to `Aborting` and torn down (arm (ii),
  `0016:1908-1913`) — the ceiling is not a race and carries no slot preconditions.
  **(D) `Completing` is exited, both ways.** A `Completing` session whose `fenced_at_millis` is
  older than `W_completing` but which is **not** over-age rolls back to `Open@E+1` and installs
  `retire:records:{seg:<g>:<E>}` for that attempt's segments; a `Completing` session that **is**
  over-age (`now - created_at > W_session`) goes **straight** to `Aborting@E+1` in one batch that
  also installs `retire:records:{seg:<g>:<E>}` — never a rollback first (`0016:1918-1930`).
  Assert the `seg:` range of the named epoch drains empty and a **later** epoch's segments are
  untouched.
  **(E) The clock guard suppresses judgments, not the pass.** A session whose `clock_source` the
  reaper does not own is **never** evaluated by any timestamp arm — assert this for **all four**
  windows, with a fixture each: an over-age foreign-clocked `Open` session survives intact
  (`W_open` and `W_session`), **and a foreign-clocked `Completing` session whose `fenced_at_millis`
  is far past `W_completing` is NOT rolled back** — its state, epoch, `seg:` range and `retire:`
  records all unchanged (`W_completing`; without this fixture an implementation that guards the
  open-session and tombstone judgments while still rolling back a stale foreign `Completing`
  passes every other assertion) — **while its clock-free work still runs**: a foreign-clocked **`Aborting`** session has
  its `sidx:` range walked, its `retire:` obligation drained and its terminal delete fire
  (`0016:1889-1907`, X71). A foreign-clocked **`Completed`** session keeps its records (its
  tombstone window is unjudgeable) — that one exit is #633's terminal-expiry verb, and this leg
  asserts the record **survives** here.
  **(F) Teardown is crash-safe, idempotent, and obeys the THREE-ARM mark rule — after the
  `reclaiming` check.** Running the pass
  twice over a partially drained obligation converges to the same terminal state with **no
  double-decrement** of `mpuctl.count`. For pre-existing `orphan:` marks, first: **(0) a mark
  that decodes as `reclaiming` is never replaced, whatever event it carries.** That shape is GC's
  recorded decision to reclaim (`crates/core/src/metadata.rs:109-140`: "No writer overwrites a
  `reclaiming` mark … Every mark writer that reads before it writes — the three-arm drain (#659)
  … inherits this rule"). GC deletes the key blind after destroying the fragment
  (`crates/custodian/src/gc.rs:804-824`), so a value written over it vanishes with it and leaves
  the new event with no evidence. The pass leaves it byte-identical, keeps the obligation (and
  its cursor at or before that position) so the work resumes, and on a later pass, once the key
  is gone, writes the position under `require_absent` (arm c). Leg A's second fixture exercises
  this. Its race with GC is an interleaving the record-level test cannot build: the reaper's
  exact-value replacement (arm b) and GC's swap to `reclaiming` both read the same stamped
  bytes. A seeded DST row (see `Verification posture`) asserts exactly one commit wins and that,
  when GC wins, the reaper's re-read finds `reclaiming` and preserves it rather than retrying
  arm (b) against it. Then assert 0016's three-arm
  rule (`0016:1127-1160`, iteration-7 finding 3 as corrected by iteration-9 finding 3 and
  iteration-13 finding 1) — **not** a blanket "never re-stamp", which 0016 explicitly rejects as
  "the concurrency half alone": (a) a mark carrying the **same** unreference-event identity as this
  walk is **skipped, byte-for-byte unchanged** (assert the stored value before and after — a
  re-stamp there restarts the grace window and can postpone reclamation indefinitely); (b) a mark carrying a **different unreference-event identity — including the legacy
  *parseable* bare-decimal value, which carries no identity** (`0016:1190-1224`) — is **replaced
  with a fresh stamp** under the exact-value guard (assert the value *does* change: leaving an
  already-expired mark from an earlier event in place would let GC reclaim with no grace at all
  once the last reference goes); (c) an absent position is written under `require_absent`. Seed
  one fixture per arm, arm (0) included. **A fourth case is NOT a re-stamp arm: a value that does not decode at all
  fails closed** — the pass leaves it untouched, classifies and surfaces it, and does not act on
  it (ADR-0045's metadata-validation boundary, `docs/design/adr/0045-metadata-validation-boundaries.md:42-65`;
  rewriting corrupt metadata is the one thing a maintenance loop may never do). Note the base
  helper is a precedent for neither arm: `mark_orphaned` is an unconditional plain put
  (`crates/custodian/src/gc.rs:110-122`).
  **(G2) The DEPLOYED loop reaps — not only the one-shot — on BOTH deployed shapes.** Every other
  leg drives the operator one-shot, and an implementation that wires the reaper **only** into
  that flag — leaving the ordinary interval path untouched — passes all of them while reaping
  nothing in production. The role has two deployed shapes at `12dd082`, and they run different
  code: **without `--endpoints`** it prints "nothing to reconstruct" and **exits**
  (`crates/server/src/cli.rs:1083-1100`); **with** them it runs `run_reconstruction_over_backend`
  (`:1241-1259`), whose interval driver is `CustodianService::run_reconstruction_until`
  (`crates/server/src/custodian.rs:521-545`). Required: **one** reaper interval driver that both
  shapes run, every interval — the no-endpoints role runs it instead of exiting (the reaper is
  record-only, so a fleet-less role has work to do), and the fleet role runs the same one. And
  the reaper pass runs however much of the fleet is reachable: it MUST NOT sit behind GC's
  whole-fleet gate (`if fleet.len() == operator_fleet_size`, `custodian.rs:680-713`), which
  defers GC on a degraded fleet; a metadata-only pass has no reason to inherit it. Do records in
  `build-notes.md` the call path from `cmd_custodian` to the reaper for each shape, the
  empty-fleet startup below included.
  **The third startup path: `--endpoints` given, none reachable (settled 2026-10-22).** The role
  panics on an empty fleet (`crates/server/src/cli.rs:1161-1174`) before it reaches the loop
  (`:1243`). That refusal stays: `connect_fleet` returns only the servers reachable at startup
  and the loop never re-dials one it skipped (`crates/server/src/custodian.rs:247-263`), so a
  role that stayed up on an empty fleet would run no reconstruction until someone restarted it
  by hand — the "clean vanish" the panic exists to prevent (its comment, `cli.rs:1162-1168`).
  The policy for the reaper on this path: **run exactly one reaper pass — the same pass, through
  `reconcile_step`, under the leadership the role already holds by then (`Custodian::elect`,
  `crates/server/src/cli.rs:1028`, runs before the endpoints check) — after the fleet comes back
  empty and before the existing panic, then fail as today.** Each supervisor restart therefore
  reaps once while the fleet is down, and the role still exits non-zero with the same
  diagnostic. The pass is bounded (decision 6's per-pass budgets), so it cannot delay the loud
  exit without limit. Do MUST NOT change the panic's message, its exit status, or the
  start-degraded behaviour for a partly reachable fleet. ⚑ **Human:** the alternative — keep the
  role up, reap every interval, and re-dial the fleet until a server answers — changes the
  reconstruction plane's startup and is outside this slice; say so at sign-off if you want it
  filed.
  **G2a, the no-endpoints shape (in `multipart_reaper.rs`, binding):** start the **ordinary
  custodian role** as a subprocess with no `--endpoints` and a short `--interval-secs`, against a
  store seeded exactly as leg A (the same idle-only timestamps), let it run one bounded interval,
  terminate it, and assert the **same** store transition — with **no one-shot flag** anywhere in
  its argv. On the base the role exits at once and the store is unchanged, so it reds on the
  store assertion.
  **G2c, the empty-fleet shape (in `multipart_reaper.rs`, binding; added 2026-10-22):** start the
  ordinary custodian role as a subprocess with `--endpoints` naming one address nothing listens
  on (e.g. `http://127.0.0.1:1`, refused at once), matching `--ids` / `--failure-domains`, a short
  connect timeout if the role takes one, no one-shot flag, against a store seeded exactly as leg
  A. Wait for it to exit, with a bounded wait. Assert: a non-zero exit status; stderr contains
  the existing fleet-outage diagnostic ("NO configured D server was reachable at startup",
  `cli.rs:1170`); and leg A's store transition happened. On the base the role panics before any
  pass and the store is unchanged, so it reds on the store assertion, not on the exit status
  (which is non-zero on both trees).
  **G2b, the fleet shape, degraded (`cargo xtask ci` evidence, not C4):** append a case to the
  existing `crates/server/tests/custodian_gc.rs`, which already drives the real run loop with an
  operator fleet larger than the reachable one (`drive_deployed_loop_operator`, `:447-480`;
  the startup-partial case, `:886`). Seed leg A's fixture into its store, drive the loop with
  `operator_fleet_size` greater than the servers it is given (GC deferred), and assert the same
  reaper transition. It lives in a modified file because it calls `run_reconstruction_until`,
  whose signature this slice may change, so it cannot share the added file (a compile failure
  there would cost every leg its red). Without G2a and G2b the `Production reach` field below is
  false.
  **(G) Tombstone expiry.** A `Completed` session (local clock) whose `completed_at_millis` is
  older than `W_tombstone`, with no session-scoped `retire:` obligation left and an empty
  `sidx:` range, has its record deleted and `mpuctl.count` decremented — the observable #636
  cannot produce on its own (its Complete leaves a live tombstone).
  **(H) A profile mismatch stops the reaper before it acts.** Seed `mpuctl` whose stored profile
  (`AdmissionRecord::profile`, `crates/core/src/multipart.rs:1858`) differs from the custodian's
  local `Budget` (`:1567`) and assert the pass **emits the operator signal and mutates nothing** —
  no fence, no mark, no deletion, no counter change — while the matching-profile fixture in leg A
  still reaps. The reaper's own reason: its reap fences and terminal deletes are unsplittable
  batches whose size is fixed by the profile the session was admitted under —
  `MAX_INFLIGHT_PARTS` slot preconditions in the fence, `MAX_PART_CHUNKS` chunk refs per part —
  so a reaper whose profile differs may meet a batch its own clamps never sized. Without this
  leg the comparison can simply be absent and every other leg still passes.
  **What profile equality does NOT prove (revised 2026-10-22): equal operation budgets.** The
  stored profile is five fields — `W_ref`, `MAX_PART_CHUNKS`, `MAX_PARTS_PER_SESSION`,
  `MAX_INFLIGHT_PARTS`, `MAX_STAGED_CHUNKS` (`crates/core/src/multipart.rs:1580-1586`). `B_ops`
  is `KnobSet::batch_ops` (`:5307-5308`), which `KnobSet::profile` leaves out (`:5346-5355`).
  Two processes with different `B_ops` therefore pass leg H's comparison, and leg H cannot catch
  that. This slice MUST NOT add `B_ops` to the stored profile (no format change, `Impact`).
  Operation capacity rests on three other things instead, and Do cites each in `build-notes.md`:
  (1) **one `B_ops`**: every reaper batch is sized from `MAX_BATCH_OPS` / `MAX_BATCH_BYTES`
  (`:5106`, `:5067`) and no other operation or byte budget is defined anywhere in this slice
  (the source forbids re-deriving it, `:5103-5105`); (2) **the clamps**: `knob_clamps_hold`
  refuses any set whose part commit or fence does not fit its own `B_ops` (`PartCommitOverOps`,
  `SlotRangeOverOps`, `:5454-5457`), and `crates/core/tests/multipart_knobs.rs:167` asserts the
  shipped set passes — it must stay green and unmodified. So any build that passes its own clamp
  test and admits under a given profile has a `B_ops` that fits that profile's unsplittable
  batches; equal profile plus a passing clamp test, not equal profile alone, is what makes the
  reaper's fences fit; (3) **calibration**: whether `B_ops` operations finish inside the
  transaction deadline on a real backend is a measurement, the off-Check calibration leg in
  `Verification posture`. No store-state leg can observe point (1) — a different local budget
  only changes how work is split — so it is evidenced by those citations and checked in review.
  **What this leg does not cover, and must not claim.** 0016's memory guard — the custodian
  compares the profile *before it builds the staged reference set* (`0016:2062-2070`) — protects
  every pass that builds that set, and the reaper is not where the set is built. On `7bf7eb9`
  GC is dispatched first (`crates/custodian/src/reconciliation.rs:138-145`) and reads the staged
  set at once (`crates/custodian/src/gc.rs:421-430`); restore (`restore.rs:626`), drain status
  (`desired_state.rs:256`), scrub (`scrub.rs:142`) and staged reconstruction
  (`reconstruction/staged.rs:217`) build it too. A check inside the reaper passes this leg and
  protects none of them. That preflight is **#806** ("custodian: compare the budget profile
  against mpuctl before building the staged reference set", open, 0.1 Alpha, no bundle yet), and
  its site is already marked in code (`gc.rs:1541-1546`, `deferred: #806`); its read-order
  evidence is #806's to produce. **One comparison, not two:** if #806 has landed when Do builds,
  the reaper calls its comparison; if not, Do writes the comparison as one `wyrd-custodian`
  function the reaper calls, with a doc comment naming #806 as the caller to add at
  `gc.rs:1541`.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: decision 6 implemented as a custodian loop, dispatched from `reconcile_step` like
  every other pass — concretely: the liveness observable (`max(created_at, max psum
  committed_at, max slot reserved_at)`, plus "live while any owned `sidx:` **or** `slot:` lease
  is unexpired"), read **source-first** (`slot:` then `psum:`, normative); both abandonment arms
  (idle `W_open` with the fence's slot preconditions pinned, and the administrative `W_session`
  ceiling without them); the `Completing` rollback at `W_completing` and the over-age
  `Completing → Aborting` edge, both installing `retire:records:{seg:<g>:<E>}`; the
  `clock_source` guard that suppresses **judgments only** and still performs the clock-free
  teardown; fence-then-walk per-session `sidx:` reclamation for **both** `Aborting` and
  `Completed`, orphan-marking each entry's full recorded `staged` placement; the cursor-keyed,
  byte- **and** operation-budgeted `retire:` drain over `scan_page`; the tombstone expiry at
  `W_tombstone`; the terminal session delete preconditioned on the session record's exact bytes,
  gated on an observed-empty `sidx:` range, discarding surviving `slot:` records and the
  never-adopted `seggrp:` marker, with the exactly-once `mpuctl.count` decrement; the
  reaper's own **profile validation** — it compares its local `Budget` against `mpuctl.profile`
  and **fails closed with an operator signal before it fences, marks, deletes or decrements
  anything** (leg H) — **reading the budget profile #655 landed (`Budget`,
  `crates/core/src/multipart.rs:1567`; the shipped profile, `:4913-4923`), unchanged**; the
  `reclaiming` check ahead of the three mark arms (leg F, arm 0); the knob values this slice owns: the **reaper's own windows** `W_open`,
  `W_completing`, `W_session`, `W_tombstone`, the pass cadence, and **`G_orphan`** — which 0016 assigns here explicitly
  ("#625 (`G_orphan`, today's grace window)") together with the **strict** inequality
  `G_orphan > W_write + δ_clock`, and, where a repoint can intervene,
  `G_orphan > W_repoint + W_write + δ_clock` (`0016:1478-1479`, restated in the clock-lifecycle
  table `:2497-2509`). The inequality is strict because GC's grace check is inclusive
  (`crates/custodian/src/gc.rs:172-176`): at `G_orphan == W_write` a fragment authorized before a
  fence can land in the very tick its evidence becomes reclaimable. Ship a regression that pins
  that boundary tick. **`W_ref`, `B_bytes`, `B_ops`, the profile tuple and `MAX_SESSIONS` are NOT
  this slice's to choose — they are ONE value set, landed on `main` by **#655** (`4533549`; the
  #636 role this paragraph was written for), and consumed here unchanged.** The ledger's `mpuctl.profile` is written by Create in #636;
  `MAX_PART_CHUNKS` / `MAX_INFLIGHT_PARTS` are clamped by `B_ops`; a reaper that derived its own
  **profile** values would fail its own profile check against every session #636 admitted. A
  reaper that derived its own **`B_ops`** would NOT fail that check — `B_ops` is not in the stored
  profile (leg H, *What profile equality does NOT prove*) — and a lower one could make this loop's
  **unsplittable** reap fence and terminal delete time out forever on sessions #636 legally
  admitted. That is why the reaper reads `MAX_BATCH_OPS` and nothing else, and why the clamp test
  stays the evidence that the profile's batches fit it. 0016's *Open questions* nominally assigns `W_ref`/`B` here, but a slice cannot consume a
  later wave's choice, and split budget authority admits a permanent failure class
  (a legally-admitted session whose unsplittable reap fence no longer fits is never reaped and
  never reclaimed) — which Wyrd does not accept as a cost. **SETTLED by Eduard Ralph,
  2026-07-25**; the knob-value authority now sits in **#636**'s brief (§ *The knob values*), which
  records the resolution and the reasoning. Consume
  the seam; if its values are wrong, that is a Check §6 item against the stack, never a local
  override. Each value inside the
  range 0016 settles and citing that range at its definition, with generous (days-scale)
  `W_open`/`W_session` defaults, **bounded `W_open ≤ 7 days` and `W_session ≥ 21 days`** (0016
  sets no range for either; the bound is what lets leg A's fixture sit between them without the
  test importing a symbol this slice adds); wiring into the deployed `wyrd custodian` role so
  the pass runs every interval, **through one interval driver on both deployed shapes and
  outside GC's whole-fleet gate** (leg G2); **an operator one-shot** on that same role that runs exactly one
  reaper pass against the metadata store and exits, **without requiring `--endpoints`** (the
  reaper reads no fleet) — this is both the runbook tool and the test seam; and the **living
  architecture docs** (`docs/design/architecture/06-runtime-view.md`,
  `08-crosscutting-concepts.md`) updated for the reaper loop and the new CLI flag — a **merge
  requirement** in this repo (`AGENTS.md` "Docs currency"), not a follow-up.
  / out of scope: the **record classes, the state machine and the retirement-ledger installation**
  (**#636**, this bundle's prerequisite), the **`scan_page` seam** (#634), **segmentation** (#635),
  the **staged-byte protection class** (#637) and the **S3 verbs** (#508) — this slice must consume
  them rather than re-shape them; the **staged-reference-set profile preflight** in GC, restore,
  drain status, scrub and staged reconstruction (**#806**, see leg H; ⚑ for the human: 0016 makes
  that guard part of the protocol, so #806 belongs in the same release gate as #625 and #633,
  before #668 exposes the verbs); the **operator session-abort verb,
  the terminal-expiry verb and the foreign-clock alarm surface** — **#633**, wave 2, which ships
  with this one (the split is deliberate and the pair is what satisfies 0016: this slice lands the
  **skip behaviour**, #633 lands the **alarm that must never let that skip be silent**,
  `0016:1989-1991`, and the two verbs that are the skipped session's only exit — neither half is
  releasable alone, which is why they are one stack); **FU-3** retirement-drain and admission telemetry/alerting (#630, filed
  separately, "with the reaper" but its own bundle); **FU-2** urgent operator-forced staged
  evacuation; **FU-4** surfacing the abandonment reason in the S3 error text; any file under
  `docs/design/adr/` or `docs/design/specs/`, and any edit to 0016 itself; and **any change to
  the records and state machine of the slices below (#693, #894, #895, #657–#659), or #508's
  verbs and wire behaviour** — if this slice finds it
  needs one, that is a Check §6 item to raise, not a silent edit to the layer below.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — N/A — close disposition (no patch to verify)
- C3 Change: none — patch.diff
- C4 Verification (red→green): none — N/A — close disposition (no patch to verify)
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — N/A — close disposition (no patch to verify)
- T2 Shape: none — N/A — close disposition (no patch to verify)
- T3 Runtime: none — N/A — close disposition (no patch to verify)
- T4 Contribution: none — N/A — close disposition (no patch to verify)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — SKIPPED (close disposition)

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (split), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [x] **Leg H cannot detect the operation-budget mismatch it claims to prevent.** `brief.md:190-196` justifies comparing `mpuctl.profile` with local `Budget` by the risk of a different `B_ops`; `brief.md:424-426` likewise claims independently derived values would fail that comparison. But the stored `Budget` has only five memory/cardinality fields (`crates/core/src/multipart.rs:1560-1585`); `batch_ops` lives separately in `KnobSet` (`:5305-5308`) and is omitted from its profile projection (`:5344-5353`). Equal profiles can therefore coexist with different operation budgets, and H passes without exposing that incompatibility. Revise H's safety claim to distinguish profile equality from operation-capacity validation; identify the clamp/calibration evidence that establishes the latter (`knob_clamps_hold`, `:5449-5457`). Do not silently expand the persisted profile, which would violate this brief's no-format-change scope.
- [x] **G2 leaves a production startup path that can bypass the reaper while every specified test passes.** `brief.md:167-168` requires the pass to run “whatever the fleet's visibility,” but G2a covers absent `--endpoints` and G2b calls the interval driver directly (`brief.md:171-184`). With endpoints supplied and all servers unreachable, the actual CLI panics at `crates/server/src/cli.rs:1161-1174`, before dispatch at `:1243`; the prescribed helper enters `run_reconstruction_until` directly (`crates/server/tests/custodian_gc.rs:455-478`) and never exercises that refusal. Moving the reaper outside GC's whole-fleet branch does not fix this earlier exit. Explicitly resolve the existing startup-refusal policy for the metadata-only reaper, and add a bounded ordinary-CLI case with configured but unreachable endpoints that asserts the leg-A store transition and a visible fleet-outage diagnostic.
- [x] **The off-Check timing obligation names commands that do not supply its measurement.** `brief.md:379-386` promises per-batch timing through existing `fdb-conformance` / `tikv-conformance`, while `brief.md:421-434` freezes the supplied budget values. The current FDB command runs only its enumerated unit/conformance/contention/scan/timeout legs (`xtask/src/main.rs:553-576`); the shared conformance runner tests metadata semantics and pagination, not a reaper-sized transaction's five-second budget (`crates/metadata-conformance/src/lib.rs:1531-1545`). Meanwhile the source explicitly calls the latency “assumed, not measured” and assigns #625 replacement with a measured figure (`crates/core/src/multipart.rs:5082-5105`). A green existing command cannot substantiate the promised calibration. Specify the added calibration fixture, its worst-case operation/byte mix, timing assertion and command wiring, and reconcile ownership of any resulting shared-constant update with the unchanged-budget restriction. Naming a human to run the leg later does not define the missing experiment.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating): split parent: children 1015/1016/1017 landed; #625 closed completed 2026-12-13
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
