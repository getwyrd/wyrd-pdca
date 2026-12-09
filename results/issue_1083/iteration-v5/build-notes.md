# Build notes — #1083 orphan-identity cleanup and the GC gate (Do, iteration 5)

Target: `getwyrd/wyrd` @ `main`, base `be363db` (the worktree's base). That base already holds
#1019's fold (#1138 merged as `c4644a2`), so `Depends on: 1019` is met by `main` itself. Worktree
`/home/eddie/wyrd/wyrd.pdca-wt`. Line numbers are on the patched tree unless marked "base".

## What this iteration is

The iteration-4 carry-forward is implementation-level: one confirmed race in the previous attempt
and one rule with no test. The design was not returned. So I did not rebuild from scratch. I applied
`iteration-v4/patch.diff` to this base (it applies cleanly, every hunk) and fixed the two findings.

What I read besides `brief.md`: `iteration-v4/patch.diff` and `iteration-v4/build-notes.md`, which
the carry-forward block names as the previous attempt; the bundle's `review-rejected.md`, which Do
maintains; and the parser that reads it (`scripts/review-branch`, `load_rejected`), to get its
format right. Nothing else of earlier rounds, and not `deferred-findings.json` (the carry-forward
says those five are the human's, not build work).

## Finding 1 — a repeated clock value let an obsolete pass certify a replacement lap

### What was wrong

Iteration 4 told two laps apart by `(fence generation, start millisecond)`
(`iteration-v4` `orphan_identity.rs:581`). Both can repeat:

- restoring the same backup twice opens the same fence generation both times (the post-restore
  pass derives it from the image's own record, `crates/core/src/multipart/fence.rs:44-55`);
- the loop clock can read the same millisecond for two lap begins.

So this schedule passed every guard:

1. Pass A begins a lap, drops a committed object's stale mark, and stops just before its marker
   commit.
2. The same backup is restored again. The stale mark is back. The fence bytes, the absent marker
   and the absent lap record read as they did when A began.
3. Pass B begins a lap at the same clock reading and stops before it reads its window. Its lap
   record is byte-identical to A's.
4. A's marker commit lands: the fence, the lap record and the marker all match what A requires.

The marker then stands over a stale mark no lap judged. One grace window later the gate opens, a
Complete supersede writes no mark, and GC reclaims the fragment on the stale stamp before the
drain. That is the base's live gap (G2) again.

### The fix

A lap's record now carries an **incarnation**: a 64-bit value drawn when the lap begins, from
neither the store nor the clock.

- `Lap` holds `incarnation: u64` in place of `started_at_millis`
  (`crates/custodian/src/orphan_identity.rs:307-312`; the reason is in its doc, `:297-305`).
- `incarnation()` draws it (`:393-395`, doc `:376-392`).
- The lap begins with it: `Lap::begin(generation, incarnation())` (`:635`).
- The record is spelled `fence=<g|none> lap=<16 lowercase hex> clean=<yes|no> after=<…>`
  (`encode`, `:327-339`). `parse_incarnation` (`:399-409`) accepts exactly 16 lowercase hex digits
  and checks every byte before the radix parse, so no sign, prefix or other width gets through.
  Decode still requires `encode(decode(x)) == x`.
- No guard changed. Every drop, position and marker commit already requires the lap record's exact
  bytes (`drop_batch`, `:1726`; `guarded`, `:695-698`). Those bytes are now unique to one lap, so
  A's commit in step 4 finds B's record and writes nothing.

Why this closes the whole class, not just this schedule:

- **Across laps:** two laps never share an incarnation, whatever generation and clock they share.
- **Within one lap:** the record never returns to bytes it held before. The position only moves
  forward (a window is read strictly after the stored position) and `clean` only goes from `yes`
  to `no`. So the bytes a pass requires name one lap at one position.

### Where the draw comes from, and why

`RandomState::new().build_hasher().finish()`: std's per-thread hash keys, seeded from the OS once
per thread and advanced by every `RandomState` made on it.

- This is the crate's own precedent. A move's pre-mark nonce is drawn the same way for the same
  kind of reason: two moves of one chunk that pre-mark in the same millisecond must write different
  bytes (`move_event`, `crates/custodian/src/premark.rs:618-635`, base). `crates/server/src/lib.rs:371` and
  `crates/gateway-s3/src/request_id.rs:60` do the same.
- Within a process no two draws use the same keys. Two processes draw independent keys. A 64-bit
  hash under distinct keys repeats with chance about 2⁻⁶⁴ for a given pair of laps; the race needs
  one specific pair to collide.
- Under madsim the keys come from the run's seed, so a seed still replays. The pre-mark nonce's
  replay test already pins that for this source (`crates/dst/tests/custodian.rs`, property 21).
- It adds no `static` (ADR-0035), no crate and no `Cargo.lock` change.
- It is not a clock read, so ADR-0009's one-clock rule has nothing new to own. The lap record no
  longer holds a clock reading at all.

### Alternatives I ruled out, with their cost

- **Keep `started=` and add the incarnation beside it.** `started` then has no reader: identity
  was its only job. Cost of keeping: one more field to encode, decode strictly and test, for
  nothing. Removed instead (net −1 field).
- **A lap sequence number kept in the store.** A restore puts every record back, so lap B would
  derive the same number A had. It does not fix the race.
- **A restore nonce in the fence record** (so two restores of one backup write different fence
  bytes). It fixes the restore half only: two laps of one generation in one millisecond would still
  collide (the walk-again after a marker ahead of the clock begins such laps). It also changes a
  persisted record in `wyrd-core` (`FenceGeneration`, `crates/core/src/multipart/fence.rs:35-40`,
  closed and canonical, both of its writes compare-and-set on exact bytes) and the post-restore
  pass (`crates/custodian/src/restore.rs`), neither in this brief's file set, and it would need the
  same entropy source anyway. Iteration 4 rejected it for the same reason.
- **Entropy through a field on `ReconstructionContext`**, so a test could set it. The struct is
  built at 56 sites in 18 files on the base (`git grep -c "ReconstructionContext {"`), and the
  brief requires the test file to compile against the base's API, so that file could not set the
  field anyway.
- **A process-wide counter.** A `static` (the statics gate refuses it, ADR-0035), and it restarts
  at zero with the process, so a restarted custodian repeats it.
- **The `rand` crate.** It would add a dependency edge to `wyrd-custodian` in `Cargo.lock`, which
  the brief puts out of scope.

### Tests

- **File leg** `t2_a_lap_begun_again_at_the_same_instant_takes_no_marker_in_flight`
  (`crates/custodian/tests/orphan_identity_cleanup.rs:2974`), through `reconcile_step`. It runs
  the schedule above on one `ManualClock` that never moves:
  - Pass A is `Rig::step`. At A's marker commit the store wrapper runs the second restore of the
    same image (`restore_image_on`, `:2838`, which ends with the production
    `reconcile_after_restore`) and then pass B.
  - Pass B is a second `reconcile_step` (`step_over`, `:1112`) over `StoppedAfterBegin` (`:2918`):
    the same backend, whose ledger reads fail once a commit has written the lap record. So B
    begins its lap and stops before its window.
  - The leg checks the schedule really happened: A had a lap record, the restore removed it, B
    wrote one, the fence bytes are the same, the clock did not move, the stale mark is back.
  - Then the harm: the clock moves one grace window, a production Complete supersedes the object,
    and GC-only passes must keep every fragment. Then no marker, and B's lap record untouched.
  - Then the end state: full passes finish B's lap, certify and drain, and each fragment goes only
    after the grace of the mark the drain gave it (`full_passes_until_gone`).
- **Unit** `t2_a_lap_begun_again_at_the_same_instant_takes_nothing_from_a_pass_in_flight`
  (`crates/custodian/src/orphan_identity/tests.rs:1064`): the same schedule against both commits a
  pass can make. Window 2: A's **position** commit must lose (else the lap resumes past two
  restored marks it never judged). Window 8: A's **marker** commit must lose. In both the second
  lap then judges and drops all five restored marks before the marker.
- **Unit** `laps_begun_at_one_instant_under_one_generation_write_different_records` (`:1128`): 64
  laps begun on identical stores at one clock reading and stopped at one position; no two records
  are the same bytes, and they differ in the incarnation alone.
- **Codec** (`tests.rs:164`): the record round-trips for fixed and drawn incarnations; refused are
  an empty, short, long, signed, `0x`-prefixed, upper-case or non-hex incarnation, a missing one,
  and iteration 4's `started=` spelling. The W1 restart cases (unit `:267`, file `:3067`) carry
  the new spelling and two incarnation faults each.

Red without the fix: with the lap's identity taken from the clock again (iteration 4's rule), the
file leg fails at `assert_kept` with `(0, FragmentId { chunk: 51600, index: 0 }) was reclaimed`.
That is the premature reclaim the finding predicts, not just a marker assertion. The unit legs fail
at `window 2: its commit lost to the lap begun after the restore` and `no incarnation drawn twice`.
Rows are in the table below.

## Finding 2 — the "another obligation through a staged record" block had no test

The path is `crates/custodian/src/orphan_identity.rs:1475-1492` (the `if` at `:1487`): a structured
mark whose own obligation is present is blocked when another session obligation of the same upload
owes a staged record that names the position.

New file leg `j6_own_obligation_and_another_obligation_through_a_staged_record_block`
(`crates/custodian/tests/orphan_identity_cleanup.rs:1964`), through `reconcile_step`:

- Upload `U`'s part 1 names the position. The mark's own obligation is `U`'s `{parts: {1}}` at
  epoch 0, which owes that record, so the record is exempt.
- A second obligation of `U`, the teardown `{session, parts: all}` at epoch 2, owes the same
  record. The lap must block and name **that** obligation.
- It must not name the mark's own obligation, the exempt part record, or a third obligation of `U`
  at epoch 1 that owes only part 2 (no record naming the position is part 2).
- No marker; GC before the drain keeps the fragments; the mark is byte-identical.
- With the teardown obligation removed, the same store certifies in one step and the mark is still
  byte-identical. So that obligation was the only block.

I did not add a "Complete supersede" tail to this leg. The position is named only through `U`'s
staged record, and a production Complete of `U` over planted session obligations at three epochs is
not a state I could build honestly. J6's three listed cases keep their supersede tails
(`:1896`, `:1932`).

Three mutants of that `if` now die, where none did before:

| Mutant | Result |
|---|---|
| the block removed | new leg red: certified instead of blocking |
| any session obligation of the upload blocks (`names` ignored) | new leg red: the epoch-1 obligation is named |
| the mark's own obligation counted as another | new leg and J6a red |

## What the change does (whole patch)

Unchanged from iteration 4 except where marked **new**.

1. **New module `crates/custodian/src/orphan_identity.rs`** (1,991 lines with docs; unit tests in
   `crates/custodian/src/orphan_identity/tests.rs`, 1,269 lines).
   - **Records**, both under `custodian:` beside the reaper's position record, so no reference-set
     scan or ledger walk reads them (ADR-0046 decision 1). Only `reconcile`/`run` writes them.
     - The marker, `MARKER_KEY = custodian:orphan-identity-marker` (`:180`), value
       `fence=<N|none> certified_at=<T>`, exact decode. Replaced only by a later certification;
       never deleted.
     - The lap record, `LAP_KEY = custodian:orphan-identity-lap` (`:192`). **New** value:
       `fence=<N|none> lap=<incarnation> clean=<yes|no> after=<head|d:c:i>`. Written at the head
       by the pass that begins a lap, rewritten by each pass that ends inside the ledger, deleted
       by the pass that ends the lap.
   - **Gate** `gate_open` (`:495`): open only when the marker decodes, names the current fence
     generation, and `now >= certified_at + grace`.
   - **Pass** `run` (`:574`): fence → marker (valid and not ahead: `Satisfied`) → lap record
     (resume, or begin with a commit) → one window → one reading of each class in GC's order
     (staged, committed through `metadata::resolve_chunk_map`, obligations) → verdicts → drops →
     one position or marker commit.
   - **Verdicts** (`Judged::verdict`, `:937`), drops (`:1726`, `:1748`) and diagnostics as before.
2. **GC gate** in `crates/custodian/src/gc.rs`: read once per pass (`:442-443`); a closed gate
   holds `reclaiming` marks (`:711`) and stamped marks past grace (`:729`) through `gate_hold`
   (`:792-794`, skip reason `orphan-identity-unproven`); the expired-lease arm is not gated and
   carries `// deferred: #1085` (`:774`).
3. **Dispatch** in `crates/custodian/src/reconciliation.rs`: the cleanup runs on the reconstruction
   arm after the retirement leg, whatever `reap()` answered (`:217`); its error joins last through
   `reconstruction_first` (`:224`, `:256`); never on the no-fleet arm.
4. `crates/custodian/src/lib.rs:27`: `pub mod orphan_identity;`.
5. `crates/custodian/Cargo.toml:35-42`: `async-trait` and `bytes` move from dev-dependencies to
   dependencies (the `Observed` read-through implements `MetadataStore`). `Cargo.lock` is unchanged.
6. **Docs**: `docs/design/architecture/06-runtime-view.md:92`, one paragraph. **New** this
   iteration: one sentence saying each lap's record carries an identity of its own, drawn from
   neither the store nor the clock (docs currency: the lap record's persisted fields changed).

## Bounds (stated)

Unchanged from iteration 4.

- **Passes per clean lap:** at most `⌈L / (W − a)⌉ + 1`, `L` ledger marks, `W = ORPHAN_WINDOW =
  65,536`, `a < W` marks added ahead of the position per pass. The begin commit is part of a lap's
  first pass and adds no pass. K3 (unit, window 16, ledger 40, `a = 6`, bound 5): the same count
  at 12 and 48 objects. K3's window is lowered in an inline unit test that drives the same pass
  function (`run`), not the production window.
- **Reads per pass:** 3 keyed reads (fence, marker, lap record) and one clock reading; at most `W`
  ledger entries; every `mpu:`, `sidx:`, `part:`, `inode:`, `retire:bytes:` record once; each
  segmented root's `seg:` range plus the resolver's one root re-read; each segmented obligation's
  group once per obligation naming it; one keyed read per drop that loses its commit. P3 asserts
  `total ≤ 2 + ledger + reference records + segmented roots + lost drops`, with two lost drops.
  P3 counts in a step: the wrapper tells the cleanup's reads from the other legs' by the cleanup's
  own marker read.
- **Writes per pass:** one begin commit (a lap's first pass only), the drop batches, one position
  or marker commit.
- **Memory per pass:** O(W): each window mark, its evidence (≤ 4 records plus 2 staged namers), and
  index entries bounded per window position.
- **Names per pass:** 16 (`NAMED_PER_PASS`), every diagnostic counted (K4).

## Where each leg lives

`crates/custodian/tests/orphan_identity_cleanup.rs` is new, 47 `#[tokio::test]` legs (45 in
iteration 4). It compiles against the base API: records by key bytes, verdicts through the audit
seam.

| Leg | Line(s) |
|---|---|
| G1 | `:1213` |
| G2 | `:1279`, `:1287` |
| G3 | `:1297` |
| G4 | `:1343` |
| D1, D2, D3 | `:1378`, `:1418`, `:1469` |
| J1 | `:1504` |
| J2 | `:1555`, `:1563` |
| J3a, J3b/c | `:1573`, `:1609` |
| J4 | `:1646` |
| J5 | `:1686`, `:1739`; iteration-2 cycle `:1846` |
| J5a | `:1826`, `:1834` |
| J6 | `:1873`, `:1896`, `:1932`; through a staged record (**new**) `:1964` |
| J6a | `:2033` |
| J7, J8 | `:2087`, `:2103` |
| R1, R1+R3 | `:2136`, `:2206`; `:2162` |
| R2 | `:2345`, `:2361` |
| K1 (8 fixtures) | `:2412`–`:2554` |
| P1, P3 | `:2576`, `:2633` |
| T1 | `:2756` |
| T2 | `:2808`; same backup twice `:2869`; a lap begun again at the same instant (**new**) `:2974` |
| W1, W2 | `:3067`, `:3127` |

Unit tests, `crates/custodian/src/orphan_identity/tests.rs` (15, was 13): codecs (`:120`, `:164`),
W1 restarts (`:267`), the gate (`:328`), K2 with the begin race (`:426`), K3 (`:562`), K4 (`:578`),
P2 ×3 (`:659`, `:728`, `:787`), T2 same image (`:1009`), T2 a lap begun again (**new**, `:1064`),
the incarnation (**new**, `:1128`), the clock (`:1167`), W2 (`:1200`).

## Existing tests touched

The same files and the same edits as iteration 4; this iteration changed none of them. Each gets a
valid marker by fixture (certified at 0, no restore generation), so the gate is open from `grace`
on. No assertion is weakened. Files:
`crates/custodian/tests/{gc,gc_delete_backstop,gc_telemetry,reconstruction,
segmented_map_reconstruction,segmented_map_repoint,gc_ledger_walk,gc_mark_sweep,staged_repair,
gc_reclaim_intent,staged_protection}.rs`, `crates/server/tests/custodian_gc.rs` (a manual
`Default` plants the marker); `multipart_retirement_{drain,marks}.rs` and
`multipart_session_terminal.rs` (a `certified_backend()`); `staged_protection.rs` (`restore_pass`
plants a marker for the new generation; one healed GC pass moves to `NOW + GRACE`);
`restore_reconcile.rs` (runs the real cleanup after the restore, T1's behaviour);
`crates/dst/tests/custodian.rs` (`open_the_gate`, `:163`, in six GC fixtures, `:996`, `:1720`,
`:2502`, `:2978`, `:3547`, `:7190`). None of them spells a lap record, so the new spelling touched
none.

## Verification

- **Base red** (C4-verify's shape): on this worktree I reverse-applied the patch for every file
  but the added test, so the tree was `be363db` plus only
  `crates/custodian/tests/orphan_identity_cleanup.rs`, and ran `cargo test -p wyrd-custodian --test
  orphan_identity_cleanup`. It compiles; **46 of 47 legs fail** (`running 47 tests`, `1 passed; 46
  failed`). G1 and both G2 legs fail at `assert_kept` with `(0, FragmentId { chunk: 1000 | 2000 |
  3000, index: 0 }) was reclaimed`: the live gap. D2 passes on the base by construction. I then
  re-applied the patch and checked the staged diff byte-matched the one saved before.
- **Previous attempt red:** the two builds the carry-forward describes, as mutations of this tree
  (table below): the lap identity taken from the clock, and the staged-record block disabled. The
  new legs fail on both; before this iteration every test passed on both.
- **Green:** `cargo test -p wyrd-custodian --test orphan_identity_cleanup`: 47 passed.
  `cargo test -p wyrd-custodian --lib orphan_identity`: 15 passed.
- **Full gate:** `./engine/xtask.sh ci` (the project's runner, `cargo xtask ci` in the worktree,
  under a 50-minute timeout): `xtask ci: all checks passed`, exit 0.
  - 242 test binaries report `ok`, none `FAILED`.
  - `tests/orphan_identity_cleanup.rs`: 47 passed. `wyrd-custodian` lib: 97 passed.
  - DST tier: `crates/dst/tests/custodian.rs` 56 passed, 1 ignored (the existing known-gap row).
  - Prose gates ran (`typos`, `lint_docs: OK`, the docs render), `cargo-machete` clean, `cargo
    deny` including the all-features advisories leg `advisories ok`, and the statics gate: `no
    DST-reachable shared mutable global state (ADR-0035)`.
  - `fmt` and `clippy` are steps of that gate; `cargo fmt --all -- --check` is also clean on its
    own.
- **The gate ran on the tree `patch.diff` was cut from.** The staged diff's SHA-256 taken when the
  gate started, taken again after it finished, and `patch.diff`'s are the same
  (`fc66d123…8fb392`), and the worktree had no unstaged change. Applied to a clean `be363db`,
  `patch.diff` gives tree `62205e7`, the staged tree.

## Demonstrated reds (mutations), all re-run in this iteration

A script in scratch applied one mutation at a time to the worktree source, ran the named legs
through `cargo test -p wyrd-custodian` under a timeout, and restored the file. Every row is a test
failure of a build that compiled (the runner reported failed tests, not a build error). 34
mutations, 40 runs, all red. After the run the worktree byte-matched the staged tree.

| Mutation | Leg(s) | Failure |
|---|---|---|
| gate read as open with no marker → G1 | `g1_` | `(0, FragmentId { chunk: 1000, index: 0 }) was reclaimed` |
| cleanup only when `reap()` answers true → D1 | `d1_` | `the lap judged the ledger: []` |
| cleanup on the no-fleet arm → D2 | `d2_` | `assert_eq!` on the marker/lap fails |
| staged-named stale mark not blocked → J3 | `j3a_`, `j3b_j3c_` | outcome not `Blocked` |
| committed drop over a staged namer → J3b | `j3b_j3c_` | `drop-mark` for the published part's position |
| whole-chunk namer allowed to drop → J4 | `j4_` | no block names the damaged record |
| `reclaiming` under committed not blocking → J5 | `j5_a_reclaiming_mark_under_a_live_reference_blocks` | `inode:110: […]` |
| gate opened on the marker alone → J5a | `j5a_` (both) | `finished at 10015000, certified 10015000` |
| "another obligation" block removed → J6 | `j6_…committed_class_then_another…`, and the new staged leg | `another obligation: […certified…]` |
| own-obligation exemption widened → J6a | `j6a_` | certified instead of blocking |
| drop without the judged records' bytes → R1/R3 | `r1_a_complete_before_the_drop_commits_wins` | `drop-mark` lands over the Complete |
| committed read before staged → R2 | `r2_` (both) | marker written with the mark in place |
| marker written after an unreadable record → K1 | all 8 `k1_` | outcome not `Blocked` / marker written |
| extents mismatch read as readable → K1 bounds | `k1_a_segment_extents_mismatch…` | outcome not `Blocked` |
| position/marker write not conditional on the lap record → K2 | unit `k2_` | `the raced pass's write lost its precondition` |
| begin not conditional on the lap record as read → K2 | unit `k2_` | `the raced pass's begin lost its precondition` |
| a class read twice in a pass → P3 | `p3_` | `inode:400 handed out 2 times` |
| a pass judges a quarter of its window → K3 | unit `k3_` | `no marker within 5 passes over 12 objects` |
| every diagnostic named → K4 | unit `k4_` | named count ≠ 16 |
| any position accepted (resumes past the ledger) → W1 | `w1_` (file) | `case 2` (`orphan:~`) |
| window stops at a malformed key → W2 | unit `w2_` | assertion fails (pinned) |
| marker read without its generation → T1 | `t1_` | GC reclaims after the restore |
| marker commit not pinned to the fence bytes → T2 | `t2_a_restore_before…` | `no marker for the old generation` |
| iteration 3's lap begin (no record) → T2 same backup | unit `t2_`, file `t2_restoring_the_same_backup…` | `no marker over the backup's stale mark` |
| iteration 3's group set re-added → memory | unit `p2_` | `with 0 marks in the window` |
| iteration 3's unconditional `by_upload` push → memory | unit `p2_` | `13 at 3 uploads of 1 parts` |
| marker ahead of the clock trusted → clock | unit `a_marker_ahead…`, file `g4_` | `not all gone within 6 full passes` |
| skew budget edge `>` → `>=` | unit `a_marker_ahead…` | the within-budget marker is walked again |
| **lap identity from the clock (iteration 4's rule) → finding 1** | file `t2_a_lap_begun_again…`; unit `t2_a_lap_begun_again…`, `laps_begun…` | `(0, FragmentId { chunk: 51600, index: 0 }) was reclaimed`; `window 2: its commit lost to the lap begun after the restore`; `no incarnation drawn twice` |
| **lap incarnation a constant → finding 1** | the same three | the same three failures |
| **another obligation through a staged record not blocking → finding 2** | file `j6_…through_a_staged_record_block` | certified instead of blocking |
| **any session obligation of the upload blocks → finding 2** | the same leg | the epoch-1 obligation named instead |
| **the mark's own obligation counted as another → finding 2** | the same leg, and `j6a_` | its own obligation named |
| **incarnation spelled any way accepted → W1** | unit `a_lap_record_decodes…` | `"fence=none lap=1 clean=yes after=1:2:3"` decoded |

- **K3's namespace assertion.** The row above shows K3's pass bound binds. It does not show the
  "same count at two namespace sizes" assertion going red; no small edit to this walk makes its
  pass count depend on the namespace. Iteration 3 recorded that red with a larger mutation (classes
  re-read per 4-mark sub-window under a 256-read budget: the counts differed at 12 and 48 objects).
  I did not rebuild that mutation. The brief pairs K3 with P3 for this mutation class, and P3's row
  is red here.

## Refute my own test

- **(a) Genuine red?** Yes.
  - **Base.** With every modified file reverted to `be363db` and only the new test file kept, the
    file compiles and **46 of 47 legs fail**. G1, G2 flat and G2 segmented fail at `assert_kept`
    with `(0, FragmentId { chunk: 1000 | 2000 | 3000, index: 0 }) was reclaimed`: the base's live
    gap. D2 passes on the base by construction (nothing runs on the no-fleet arm) and is red under
    its own mutation.
  - **Previous attempt.** With iteration 4's lap identity put back, the new T2 file leg fails on a
    reclaimed fragment and the two new unit legs fail. With the staged-record block disabled, the
    new J6 leg fails. Before this iteration both of those builds passed every test.
  - Every brief-named mutation and every new one is red (34 of 34).
- **(b) Production path?** Yes.
  - File legs drive `reconcile_step` with the deployed contexts and one `ManualClock`. The writers
    are the production write path, `metadata::unlink`, `commit_overwrite`, `create_session` and
    `complete_upload`. Restores run `reconcile_after_restore`.
  - In the new T2 leg both passes are real `reconcile_step` calls. Pass B's store wrapper only
    fails its ledger reads after the begin commit has landed; it writes nothing itself.
  - The unit tests call the same `run`, `gate_open` and `Reading` readers `run` uses, over real
    redb, and their restore helper calls the production `reconcile_after_restore`.
- **(c) Fixture includes the fault?** Yes.
  - The new T2 legs contain every element of the reported schedule, and assert each one happened:
    the second restore of the *same* image (identical fence bytes asserted), pass B's begin (a lap
    record present where the restore left none), the unmoved clock, the restored stale mark, and
    A's commit running after all of that (`fired()`).
  - The new J6 leg contains the other obligation, the staged record it owes and the mark's own
    obligation owing the same record, plus a decoy obligation that owes a different part.

## Not done / for the human

- **Recorded rejections added ahead of the review.** `review-rejected.md` now also holds four
  lines for the expired-lease decision (class BUG, anchored at the drop,
  `orphan_identity.rs:1736`). The brief asks for that finding to be recorded-rejected citing its
  Scope and #1085. No such finding has been raised against this tree yet, so these lines clear one
  in advance. They are anchored in `orphan_identity.rs` only: a BUG finding in `gc.rs`, where the
  gate sits beside the arm, is not cleared. Delete the four lines if you would rather see the
  finding block. The DST lines are re-anchored to this tree and gained five sites (the incarnation,
  the begin commit, the unit race tests, the new T2 leg).
- **The new J6 leg has no Complete-supersede tail** (reason above).
- **K3's namespace mutation is carried, not re-run** (above).
- **No seeded DST for the cleanup** (#660, declined by the brief). The incarnation's replay under
  madsim rests on the same std source the pre-mark nonce uses and its existing replay test; I added
  no DST row for it.
- **Drops still do not require the fence bytes.** Unchanged from iteration 4: a drop needs the
  judged records' exact bytes and the lap record. A human may prefer them pinned too; it is one
  precondition per batch.
- **No GC pass past the scan cap** in the capped legs (GC's own `inode:` read is one whole-prefix
  scan, out of scope).
- **R3's inode guard** is not isolated by R3's own fixture (the overwrite rewrites the mark, so the
  mark precondition alone stops that drop). The guard is covered by R1's Complete leg.
- **No NEEDS-HUMAN item.** No external dependency was missing.
- **Scratch left for the harness to reclaim** (small, no build caches): run logs in
  `$PDCA_SCRATCH/pdca-builder-1083-logs/` (`ci-v5-*.log`) and the mutation scripts with their
  per-row results in `$PDCA_SCRATCH/pdca-builder-1083-mut5/` (`results.jsonl`, `base-red.log`). I
  removed nothing: the filesystem rule says the harness reclaims its own roots.
