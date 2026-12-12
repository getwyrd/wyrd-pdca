# Build notes — #1083 orphan-identity cleanup and the GC gate (Do, iteration 4)

Target: `getwyrd/wyrd` @ `main`, base `be363db` (the worktree's base). That base already holds
#1019's fold (#1138 merged as `c4644a2`), so `Depends on: 1019` is met by `main` itself. Worktree
`/home/eddie/wyrd/wyrd.pdca-wt`. Line numbers are on the patched tree unless marked "base".

## What this iteration is

The carry-forward is implementation-level: the design was accepted, and the previous attempt
(`iteration-v3/`) failed T4 on two unbounded accumulators, and the adversary added two more
findings. So I did not rebuild from scratch. I applied `iteration-v3/patch.diff` to this base and
fixed each finding. The approach the carry-forward rejects (the unbounded indexes, a lap with no
record of its own, a marker trusted whatever its instant) is gone.

Applying v3 to `be363db`:

- Every hunk applied except one docs paragraph in `06-runtime-view.md`, where the base had
  rewritten the neighbouring terminal-delete paragraph (#1174). I kept the base's paragraph and
  put the cleanup's paragraph before it (`docs/design/architecture/06-runtime-view.md:92`).
- The base changed `complete_upload`: it now takes the session clock as a fifth argument, and
  `PublishRequest` lost `completed_at_millis` (#1174). The test file's Complete helper now calls
  it as its peers do (`move_destination_marks.rs:888`, `multipart_retirement_drain.rs:732`):
  `crates/custodian/tests/orphan_identity_cleanup.rs:285`.

## The four findings, and what fixed each

### F1 — every segment group kept for the whole pass

- **Was:** `Reading.groups` (v3 `orphan_identity.rs:1354`) kept the identity of every segmented
  obligation's group it read, so even an empty window held state proportional to the retirement
  backlog. The set existed only so a group named by two obligations was not read twice.
- **Fix:** the set is gone. Each obligation reads its own group's `seg:` range, and nothing of the
  group outlives that read (`crates/custodian/src/orphan_identity.rs:1503-1507`, the comment says
  why).
- **Why that is enough:** no writer installs two obligations over one group. On a store the
  writers made, each `seg:` record is still handed out once per pass, and P3 still asserts it.
  On a damaged store with N obligations over one group, the group is read N times. That is the
  retirement drain's own cost for the same store: it reads an obligation's group when it drains
  that obligation, with no set either (`crates/custodian/src/retirement/marks.rs:225`, `:1011`).
  The verdicts get more precise, not less: the second obligation now names the position as
  "another obligation" instead of being reported unreadable.
- **Rejected alternative — a bounded set** (keep only groups that named a window position). It
  still needs one entry per group that names the window. In a damaged store that is unbounded per
  position, and it buys nothing but skipped re-reads on damaged stores. Cost: about 15 lines plus
  a new bound to justify, against the 10 lines deleted.
- **Also bounded:** `committed_root`'s per-root `segment_of` map now keeps only window chunks
  (`orphan_identity.rs:1313`). It was per root, not per pass, but it held every chunk of a
  segmented root.

### F2 — every staged occurrence indexed under its upload

- **Was:** `name_staged` appended the position to `by_upload` for every staged record naming it,
  even after the position's evidence had overflowed (v3 `:1080`). Session obligations then cloned
  and walked that vector (v3 `:1275`).
- **Fix:** `add_staged` reports whether it kept the namer (`orphan_identity.rs:803`). A position is
  listed under an upload only when the namer was kept and no kept namer of the same upload listed
  it already (`:1198-1228`). So `by_upload` holds at most `STAGED_NAMERS = 2` entries per window
  position.
- **Why it changes no verdict:** a namer past the bound only sets `staged_overflow`, which blocks
  every verdict that reads staged evidence (`verdict`, `:883-928`). The obligation check only ever
  tested the position's kept namers (`owes` over `evidence.staged`), so an overflow occurrence in
  the index never had an effect.
- **Also:** session obligations walk the index only when their payload owes staged records at all
  (`{session}` or `{parts}`), and walk it by reference, not by clone (`:1418-1438`).
  `own_obligation` walks `by_token` by reference too (`:1459`).

### Bounding the whole pass state, and testing it

- `Reading::retained()` (`orphan_identity.rs:958`, test-only) counts every mark, its evidence, and
  every key and entry of every index. It destructures `Reading` field by field, so a pass-wide
  accumulator added later must be counted or the crate does not compile. `Evidence::retained()`
  (`:773`) does the same.
- New and extended unit tests, each over the in-memory redb store through the production readers:
  - `p2_the_evidence_one_position_keeps_does_not_grow_with_its_namers` (`tests.rs:642`) now also
    asserts the whole reading's state is equal at 2 and 200 obligations.
  - `p2_an_unrelated_segmented_backlog_costs_the_reading_nothing_it_keeps` (`tests.rs:711`):
    a window of 0 or 1 marks, and 2 or 64 pending segmented generation obligations, each its own
    group. State equal at both sizes; empty window keeps 0.
  - `p2_many_staged_namers_of_one_position_cost_the_reading_a_constant` (`tests.rs:770`): one
    marked position named by 3 vs 60 uploads, 3 vs 60 parts of one upload, and 2×2 vs 20×5, each
    upload with a `{session, parts: all}` teardown obligation so the index is walked. State equal
    within each pair, at most 12, verdict a staged block.
- Red: re-adding v3's group set fails the backlog test (`with 0 marks in the window`: 2 vs 64
  groups differ). Restoring v3's unconditional push fails the namer test (`13 at 3 uploads of 1
  parts`, past the bound of 12). Table below.

### T2 when the fence generation repeats (restoring the same backup twice)

- **Was:** a lap's first pass read "no lap record", and every later commit of that pass was
  conditioned on that absence plus the fence bytes. The post-restore pass derives the new
  generation from the image's own fence record (`crates/core/src/multipart/fence.rs:44-55`,
  `crates/custodian/src/restore.rs:918-934`), so two restores of one backup write identical fence
  bytes, and a restored image also has no lap record. A certification or lap position in flight
  across the second restore landed.
- **Fix:** a lap **begins by writing its record**, before it reads the window
  (`orphan_identity.rs:561-595`). The begin commit requires the fence, the marker and the lap
  record as read. Every later drop (`drop_batch`, `:1672`), position and marker commit (`guarded`,
  `:641-644`) requires that record's exact bytes.
- **Why an image cannot carry the record:** the record names the fence generation the lap began
  under. In any consistent image, a lap record names a generation no newer than the image's own
  fence. The post-restore pass opens a newer one as its first write. So whatever lap record the
  second restore brings back, it is not the one the in-flight pass requires.
- The record also carries `started=<ms>`, the loop clock's reading when the lap began
  (`Lap`, `:265-355`). That tells two laps of one generation apart, so a stalled pass of an earlier
  lap cannot commit a position into a later lap. Two laps beginning in the same millisecond would
  share it; that needs a lap to begin, end and another to begin within one millisecond.
- New codec: `fence=<g|none> started=<ms> clean=<yes|no> after=<head|d:c:i>`. `clean=no
  after=head` is refused as a state the walk cannot be in (W1). All W1 cases, in the unit test
  (`tests.rs:162`, `:252`) and the file (`orphan_identity_cleanup.rs:2837`), now carry `started=1`,
  so each is refused for its own fault rather than for the missing field. The unit test checks the
  well-formed spelling they depart from does decode.
- **Rejected alternative — a restore nonce in the fence record** (#508's restore-scoped signal).
  It changes `FenceGeneration`'s persisted shape in `wyrd-core`, its exact decode, and the
  post-restore pass, which this brief keeps out of scope; the adversary called it a human call.
  The lap record fix stays inside this child's own record.
- **What drops still do not require:** the fence bytes. A drop needs the judged records' exact
  bytes and the lap record. A drop that lands after a restore deletes a stale mark on a position
  the same bytes still name. That never makes a fragment reclaimable early: the unreference that
  later frees it writes, or has the drain write, a fresh mark. The marker is what a restore must not
  let through, and its commit requires the fence.
- Tests:
  - `t2_restoring_the_same_backup_twice_lands_no_marker_in_flight`
    (`orphan_identity_cleanup.rs:2780`): the adversary's probe as a leg. Restore #2 of the same
    image lands at the certify commit; same fence bytes, stale mark back, no marker. Then the
    cleanup re-walks and certifies, a production Complete supersedes, and GC before the drain
    keeps every fragment.
  - `t2_a_second_restore_of_the_same_image_lands_no_lap_position_in_flight` (`tests.rs:909`,
    window 2, five stale marks): restore #2 lands at the first position commit, which loses; the
    lap then judges and drops every restored stale mark before it certifies.
  - K2 gained the begin race (`tests.rs:459`): a second pass begins and walks a lap between this
    pass's read and its begin commit; this pass writes nothing.

### A forward jump of the loop clock pins the gate shut

- **Was:** a marker certified while the clock ran ahead names an instant the corrected clock does
  not reach for as long as it had jumped. The gate stays closed until then, and every cleanup pass
  answered `Satisfied` without walking.
- **Fix:** a valid marker whose instant is ahead of the loop clock's reading by more than the
  clock-skew budget (`crate::gc::DELTA_CLOCK_MILLIS`, 1 s — the reaper's and the tombstone
  judgement's own test) is named on the audit seam (`marker-ahead-of-clock`, `:1916`) and walked
  again (`:542-560`; `ahead_of`, `:698`). The begin commit requires the ahead marker's bytes, and
  the certification replaces it with one stamped on the corrected clock. The gate then opens one
  grace window from now.
- The gate itself is unchanged: an ahead marker reads as younger than one grace, the safe side
  (doc at `:433-436`).
- One clock (ADR-0009): the comparison reads `max(now_millis, clock.now_millis())`, the loop's one
  `LoopClock` that the certification instant came from.
- Tests: `g4_a_marker_certified_ahead_of_the_clock_is_walked_again` (`orphan_identity_cleanup.rs:1328`)
  certifies at `T0 + 1000·grace`, sets the clock back, unlinks, and needs the fragments gone within
  6 full passes, each only after its mark's grace and the new marker's grace. The unit test
  `a_marker_ahead_of_the_clock_past_the_skew_budget_is_walked_again` (`tests.rs:980`) pins the
  budget's edge: `+DELTA` is valid, `+DELTA+1` is walked again.

### The T4 TEST-GAP (seeded DST)

The brief declines seeded DST for this child (#660). Last round's rejection file claimed in-code
`deferred: #660` markers that this tree did not have. They are now in the code: the dispatch
(`crates/custodian/src/reconciliation.rs:211`), the module doc (`orphan_identity.rs:98`) and the
test file's header (`orphan_identity_cleanup.rs:38`). `review-rejected.md` is rewritten against
the current lines, including the new finding's anchor `reconciliation.rs:211`.

## What the change does (whole patch)

1. **New module `crates/custodian/src/orphan_identity.rs`** (1,937 lines with docs; unit tests in
   `crates/custodian/src/orphan_identity/tests.rs`, 1,082 lines).
   - **Records**, both under `custodian:` beside the reaper's position record, so no reference-set
     scan or ledger walk reads them (ADR-0046 decision 1). Only `reconcile`/`run` writes them.
     - The marker, `MARKER_KEY = custodian:orphan-identity-marker` (`:172`), value
       `fence=<N|none> certified_at=<T>`, exact decode. Replaced only by a later certification;
       never deleted.
     - The lap record, `LAP_KEY = custodian:orphan-identity-lap` (`:184`), value above. Written at
       the head by the pass that begins a lap, rewritten by each pass that ends inside the ledger,
       deleted by the pass that ends the lap.
   - **Gate** `gate_open` (`:442`): open only when the marker decodes, names the current fence
     generation, and `now >= certified_at + grace`.
   - **Pass** `run` (`:521`): fence → marker (valid and not ahead: `Satisfied`) → lap record
     (resume, or begin with a commit) → one window → one reading of each class in GC's order
     (staged, committed through `metadata::resolve_chunk_map`, obligations) → verdicts → drops →
     one position or marker commit.
   - **Verdicts** (`Judged::verdict`, `:883-928`), drops and diagnostics as in iteration 3.
2. **GC gate** in `crates/custodian/src/gc.rs`: read once per pass (`:442-443`); a closed gate
   holds `reclaiming` marks (`:711`) and stamped marks past grace (`:729`) through `gate_hold`
   (`:792-794`, skip reason `orphan-identity-unproven`); the expired-lease arm is not gated and
   carries `// deferred: #1085` (`:774`).
3. **Dispatch** in `crates/custodian/src/reconciliation.rs`: the cleanup runs on the reconstruction
   arm after the retirement leg, whatever `reap()` answered (`:217`); its error joins last through
   `reconstruction_first` (`:256`); never on the no-fleet arm.
4. `crates/custodian/src/lib.rs:27`: `pub mod orphan_identity;`.
5. `crates/custodian/Cargo.toml:35-42`: `async-trait` and `bytes` move from dev-dependencies to
   dependencies (the `Observed` read-through implements `MetadataStore`). Both are already in
   `wyrd-traits`' closure; `Cargo.lock` is unchanged.
6. **Docs**: `docs/design/architecture/06-runtime-view.md:92`, one paragraph. This iteration adds
   two sentences: the lap's own record and the same-backup restore, and the marker ahead of the
   clock.

## Bounds (stated)

- **Passes per clean lap:** at most `⌈L / (W − a)⌉ + 1`, `L` ledger marks, `W = ORPHAN_WINDOW =
  65,536`, `a < W` marks added ahead of the position per pass. The begin commit is part of a
  lap's first pass and adds no pass. K3 (unit, window 16, ledger 40, `a = 6`, bound 5): the same
  count at 12 and 48 objects.
- **Reads per pass:** 3 keyed reads (fence, marker, lap record) and one clock reading; at most `W`
  ledger entries; every `mpu:`, `sidx:`, `part:`, `inode:`, `retire:bytes:` record once; each
  segmented root's `seg:` range plus the resolver's one root re-read; each segmented obligation's
  group once per obligation naming it (once per pass on any store the writers made); one keyed
  read per drop that loses its commit. P3 asserts `total ≤ 2 + ledger + reference records +
  segmented roots + lost drops`, with two lost drops.
- **Writes per pass:** one begin commit (a lap's first pass only), the drop batches, one position
  or marker commit.
- **Memory per pass:** O(W): each window mark, its evidence (≤ 4 records plus 2 staged namers),
  and index entries bounded per window position (`by_chunk` 1, `by_token` 1, `by_upload` ≤ 2).
  Per root while it is read: that root's resolved map and `seg:` records, as GC's own resolver
  use. Nothing of the retirement backlog or the staged class beyond the window's evidence.
- **Names per pass:** 16 (`NAMED_PER_PASS`), every diagnostic counted (K4).

## Where each leg lives

`crates/custodian/tests/orphan_identity_cleanup.rs` is new, 45 `#[tokio::test]` legs. It compiles
against the base API: records by key bytes, verdicts through the audit seam.

| Leg | Line(s) |
|---|---|
| G1 | `:1198` |
| G2 | `:1264`, `:1272` |
| G3 | `:1282` |
| G4 (new) | `:1328` |
| D1, D2, D3 | `:1363`, `:1403`, `:1454` |
| J1 | `:1489` |
| J2 | `:1540`, `:1548` |
| J3a, J3b/c | `:1558`, `:1594` |
| J4 | `:1631` |
| J5 | `:1671`, `:1724`; iteration-2 cycle `:1831` |
| J5a | `:1811`, `:1819` |
| J6 | `:1858`, `:1881`, `:1917` |
| J6a | `:1944` |
| J7, J8 | `:1998`, `:2014` |
| R1, R1+R3 | `:2047`, `:2117`; `:2073` |
| R2 | `:2256`, `:2272` |
| K1 (8 fixtures) | `:2323`–`:2465` |
| P1, P3 | `:2487`, `:2544` |
| T1 | `:2667` |
| T2 | `:2719`; same backup twice (new) `:2780` |
| W1, W2 | `:2834` (cases `:2837`), `:2891` |

Unit tests, `crates/custodian/src/orphan_identity/tests.rs`: codecs (`:120`, `:162`), W1 restarts
(`:252`), the gate (`:311`), K2 with the begin race (`:409`, `:459`), K3 (`:545`), K4 (`:561`),
P2 ×3 (`:642`, `:711`, `:770`), T2 same image (`:909`), the clock (`:980`), W2 (`:1013`).

## Existing tests touched

Unchanged from iteration 3: each gets a valid marker by fixture (certified at 0, no restore
generation), so the gate is open from `grace` on. No assertion is weakened. Files:
`crates/custodian/tests/{gc,gc_delete_backstop,gc_telemetry,reconstruction,
segmented_map_reconstruction,segmented_map_repoint,gc_ledger_walk,gc_mark_sweep,staged_repair,
gc_reclaim_intent,staged_protection}.rs`, `crates/server/tests/custodian_gc.rs` (a manual
`Default` plants the marker); `multipart_retirement_{drain,marks}.rs` and
`multipart_session_terminal.rs` (a `certified_backend()`); `staged_protection.rs` (`restore_pass`
plants a marker for the new generation; one healed GC pass moves to `NOW + GRACE`);
`restore_reconcile.rs` (runs the real cleanup after the restore, T1's behaviour);
`crates/dst/tests/custodian.rs` (`open_the_gate`, `:163`, in six GC fixtures, `:996`, `:1720`,
`:2502`, `:2978`, `:3547`, `:7190`). The base's new files since iteration 3's base
(`crates/server/tests/multipart_reaper_tombstone.rs`, the DST additions) needed nothing.

## Verification

- **Base red** (C4-verify's shape): on this worktree I checked out `be363db` for every modified
  file, kept only the added test file, and ran `cargo test -p wyrd-custodian --test
  orphan_identity_cleanup`. It compiles; **44 of 45 legs fail**. G1, G2 flat and G2 segmented fail
  at `assert_kept` with `(0, FragmentId { chunk: 1000 | 2000 | 3000, index: 0 }) was reclaimed`:
  the live gap. G4 fails in `certify` (no cleanup on the base); the new T2 leg fails at its
  `fired()` check (no marker commit to interrupt). D2 passes on the base by construction and is
  red under its own mutation.
- **Previous attempt red:** with `iteration-v3`'s `orphan_identity.rs` in place and this test file,
  the two new legs fail: G4 `… not all gone within 6 full passes`, and the new T2 leg at
  `no marker over the backup's stale mark` (v3 wrote the marker).
- **Green:** `cargo test -p wyrd-custodian`: every target passes (95 lib tests, 45 in the new
  file). `cargo test -p wyrd-server --test custodian_gc --test multipart_reaper_tombstone --test
  multipart_operator_expire`: green.
- **DST:** `./engine/xtask.sh dst` (clippy under `--cfg madsim` plus every DST file): exit 0;
  `custodian.rs` 56 passed, 1 ignored (the existing known-gap row).
- **Full gate:** `./engine/xtask.sh ci` on the exact staged tree `patch.diff` was cut from
  (byte-compared after the run): `xtask ci: all checks passed`, exit 0. Every test binary reports
  0 failed; `tests/orphan_identity_cleanup.rs` 45 passed. An earlier run failed only on clippy
  `type_complexity` in `src/orphan_identity/tests.rs` (the restored-image mutex type), fixed with
  a `type Image` alias before this run.
- **Formatting:** `cargo fmt --all -- --check` clean.

## Demonstrated reds (mutations), re-run in this iteration

A script in scratch applied one mutation at a time to the worktree source, ran the named legs
through `cargo test -p wyrd-custodian` with a timeout, and restored the file from memory. Every
row is a test failure of a build that compiled.

| Mutation | Leg(s) | Failure |
|---|---|---|
| gate read as open with no marker → G1 | `g1_` | `(0, FragmentId { chunk: 1000, index: 0 }) was reclaimed` |
| cleanup only when `reap()` answers true → D1 | `d1_` | `the lap judged the ledger: []` |
| cleanup on the no-fleet arm → D2 | `d2_` | `assert_eq!` on the marker/lap fails |
| staged-named stale mark not blocked → J3 | `j3a_`, `j3b_j3c_` | outcome not `Blocked`; `drop-mark` emitted |
| committed drop over a staged namer → J3b | `j3b_j3c_` | `drop-mark` for the published part's position |
| whole-chunk namer allowed to drop → J4 | `j4_` | no block names the damaged inode |
| `reclaiming` under committed not blocking → J5 | `j5_a_reclaiming_mark_under_a_live_reference_blocks` | `inode:110: […]` |
| gate opened on the marker alone → J5a | `j5a_` (both) | `finished at 10015000, certified 10015000` |
| "another obligation" block removed → J6 | `j6_…committed_class_then_another…` | `another obligation: [… certified …]` |
| own-obligation exemption widened → J6a | `j6a_` | certified instead of blocking |
| drop without the judged records' bytes → R1/R3 | `r1_a_complete_before_the_drop_commits_wins` | `drop-mark` lands over the Complete |
| committed read before staged → R2 | `r2_` (both) | marker written with the mark in place |
| marker written after an unreadable record → K1 | all 8 `k1_` | outcome not `Blocked` / marker written |
| extents mismatch read as readable → K1 bounds | `k1_a_segment_extents_mismatch…` | outcome not `Blocked` |
| position/marker write not conditional on the lap record → K2 | unit `k2_` | `the raced pass's write lost its precondition` |
| **begin not conditional on the lap record as read → K2 (new)** | unit `k2_` | `the raced pass's begin lost its precondition` |
| a class read twice in a pass → P3 | `p3_` | `inode:400 handed out 2 times` |
| every diagnostic named → K4 | unit `k4_` | named count ≠ 16 |
| any position accepted (resumes past the ledger) → W1 | `w1_` (file) | `case 2` (`orphan:~`) |
| window stops at a malformed key → W2 | unit `w2_` | assertion fails (pinned) |
| marker read without its generation → T1 | `t1_` | GC reclaims after the restore |
| marker commit not pinned to the fence bytes → T2 | `t2_a_restore_before…` | `no marker for the old generation` |
| **v3's lap begin: no record, commits conditioned on its absence → T2 same backup (new)** | unit `t2_`, file `t2_restoring_the_same_backup…` | `its position commit lost`; `no marker over the backup's stale mark` |
| **v3's group set re-added → F1 (new)** | unit `p2_` | `with 0 marks in the window` (state grows with the backlog) |
| **v3's unconditional `by_upload` push → F2 (new)** | unit `p2_` | `13 at 3 uploads of 1 parts` (over the bound) |
| **marker ahead of the clock trusted → clock (new)** | unit `a_marker_ahead…`, file `g4_` | no certification; `not all gone within 6 full passes` |
| **skew budget edge `>` → `>=` (new)** | unit `a_marker_ahead…` | the within-budget marker is walked again |

- **K3 not re-run.** Iteration 3's K3 mutation (classes re-read per 4-mark sub-window under a
  256-read budget) went red on `k3_` with the pass counts differing at 12 and 48 objects. This
  iteration does not touch the window or class-reading loops; the begin commit adds a commit, not
  a pass, and K3 passes unchanged. P3's simpler mutation (a class read twice) was re-run above.
- **The F1 mutation adds a field and counts it.** `Reading::retained()` names every field of
  `Reading`, so the re-added set must be counted for the crate to compile. That is the point of
  the exhaustive destructure: a pass-wide accumulator cannot hide from the P2 count.

## Refute my own test

- **(a) Genuine red?** Yes.
  - With every modified file reverted to `be363db` and only the new test file kept, 44 of 45 legs
    fail; G1 and both G2 legs on the reclaimed stale-marked fragment (the base's live gap).
  - D2 is green on the base (nothing to run on the no-fleet arm) and red under its mutation.
  - With iteration 3's module in place, the new G4 and T2 legs fail for the reasons the findings
    name.
  - Every brief-named mutation and every new one above is red (27 of 27 run; K3 carried).
- **(b) Production path?** Yes.
  - File legs drive `reconcile_step` with the deployed contexts and one `ManualClock`; the writers
    are the production write path, `metadata::unlink`, `commit_overwrite`, `create_session`,
    `complete_upload`; restores run `reconcile_after_restore` (the new T2 leg also replaces every
    record with the backup image first, as a real restore does).
  - The unit tests call the same `run`, `gate_open` and `Reading` readers `run` uses, over real
    redb, and their restore helper calls the production `reconcile_after_restore`.
  - The store wrappers only observe, count, or run another real writer at a chosen instant.
- **(c) Fixture includes the fault?** Yes.
  - The same-backup legs restore the *same* image twice and assert the fence bytes are identical
    after both (`orphan_identity_cleanup.rs` T2 leg; `tests.rs` T2), and that the racing restore
    actually ran (`fired()`, the image consumed).
  - The clock leg certifies at a clock 1000 grace windows ahead and then sets it back.
  - The memory legs grow the very populations the findings name (unrelated segmented obligations
    under a 0- or 1-mark window; staged namers of one position across and within uploads) and
    count every pass-wide field.

## Not done / for the human

- **No GC pass past the scan cap** in the capped legs (GC's own `inode:` read is one whole-prefix
  scan, out of scope), as in iteration 3.
- **No seeded DST for the cleanup** (#660, declined by the brief); see `review-rejected.md`.
- **R3's inode guard** is not isolated by R3's own fixture: the overwrite rewrites the mark, so the
  mark precondition alone stops that drop (the adversary's note). The inode guard is covered by
  R1's Complete leg, which writes no mark; the R1/R3 mutation row above is red there.
- **Drops do not require the fence bytes** (reasoned above, T2 section). A human may prefer them
  pinned too; it is one precondition per batch.
- **The adversary's test-fidelity note** (existing fixtures plant a marker rather than run a lap)
  is unchanged; the brief's posture allows it, and J3c covers the staged-repair clearing rule.
- **No NEEDS-HUMAN item.** No external dependency was missing.
- **Scratch left for the harness to reclaim** (704 KB, no build caches): the run logs
  (`base-red.log`, `dst-1.log`, `ci-1.log`, `ci-2.log`) in
  `$PDCA_SCRATCH/pdca-builder-1083-logs/` and the mutation script with its per-row results in
  `$PDCA_SCRATCH/pdca-builder-1083-mut/`. I removed nothing: the filesystem rule says the harness
  reclaims its own roots and no `rm` is warranted. The worktree has no unstaged changes; every
  mutation was restored, and `patch.diff` byte-matches the staged tree CI passed on.
