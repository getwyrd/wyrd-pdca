# Build notes — #1083 orphan-identity cleanup and the GC gate (Do, iteration 3)

Target: `getwyrd/wyrd` @ `main`, base `c378fc1`. Worktree `/home/eddie/wyrd/wyrd.pdca-wt-l0`.
Line numbers are on the patched tree unless marked "base".

## What the change does

GC stops judging a marked fragment by its mark's own stamp and event until a one-time cleanup has
walked the whole `orphan:` ledger and shown that every mark names the event that last unreferenced
its fragment. The cleanup records that in a small marker record, and GC reads it at the start of
every pass.

1. **New module `crates/custodian/src/orphan_identity.rs`** (1,781 lines with docs; unit tests in
   `crates/custodian/src/orphan_identity/tests.rs`).
   - **Records.** Both are under `custodian:`, the prefix the reaper's and the retirement walk's
     own position records use, so no reference scan (`inode:`, `pending:`, `orphan:`, `retire:`,
     `mpu:`, …) reads them (ADR-0046 decision 1). Only `reconcile`/`run` writes or deletes them.
     - The marker, `MARKER_KEY = custodian:orphan-identity-marker` (`orphan_identity.rs:147`).
       Value `fence=<N|none> certified_at=<T>` (`Marker`, `:196-250`). Its decode is exact:
       canonical decimals, fence ≥ 1, and the value must re-encode to the same bytes. It is never
       deleted.
     - The lap record, `LAP_KEY = custodian:orphan-identity-lap` (`:158`). Value
       `fence=<N|none> clean=<yes|no> after=<dserver>:<chunk>:<index>` (`Lap`, `:252-306`), with
       the same exact-decode rule. It is deleted at the end of every lap.
   - **Gate.** `gate_open(meta, now, grace)` (`:388-405`) is open only when all of these hold:
     - the marker decodes;
     - its fence generation equals the current `mpufence` generation (an absent fence counts as
       none; an undecodable fence keeps the gate closed);
     - `now >= certified_at + grace`.
   - **Pass.** `run(meta, clock, now, window)` (`:467-614`).
     - It reads the fence, then the marker (if valid, it answers `Satisfied`: two reads and
       nothing else), then the lap record. An undecodable lap record, or one from another fence
       generation, restarts the lap from the head and emits `lap-restarted`.
     - It then reads one window of at most `window` ledger entries after the stored position
       (`read_window`, `:862-911`).
     - Then it takes **one reading of every reference class**, each read whole and in pages,
       in GC's source-before-destination order:
       - staged (`read_staged`, `:953`): every `mpu:` session, its `sidx:` range, then its
         `part:` range;
       - committed (`read_committed`, `:1091`): every `inode:` page of 512, each committed root
         resolved through the shared resolver `metadata::resolve_chunk_map`, over the read-only
         recording wrapper `Observed` (`:1602-1665`);
       - obligations (`read_obligations`, `:1228`): `retire:bytes:` pages of 16; segmented
         groups are read through `seg:` pages, once per group.
   - **Verdicts** (`Judged::verdict`, `:780-826`):
     - an undecodable mark is left;
     - a `reclaiming` mark is blocked if a committed, staged or whole-chunk namer names it, and
       left otherwise;
     - a structured mark whose own obligation is present is blocked if any of these names it: a
       committed reference, a staged record its obligation does not owe, staged overflow, or
       another obligation. Otherwise it is left;
     - any other mark is:
       - blocked if a staged namer or a whole-chunk namer (an untrusted placement) names it;
       - **dropped** if a committed map or an obligation names it through a trusted placement;
       - left if nothing names it.
   - **Drops** (`drop_batch`, `:1527-1542`; `commit_drops`, `:1549-1595`).
     - Drops happen only when the reading met no unreadable record.
     - Each drop requires the mark's exact bytes, the lap record as read, and every record its
       verdict read: the inode, the `seg:` record holding the chunk, and the obligation with its
       group's `seg:` record.
     - A lost batch is retried one drop at a time. A single drop that still loses re-reads its
       mark:
       - gone or rewritten means **moot**, and the lap stays clean;
       - unchanged means **unsettled**, which blocks the lap.
   - **End of pass** (`:546-612`).
     - At the end of the ledger and clean: write the marker with
       `certified_at = max(now, clock.now())` (`:562`) and delete the lap record. The commit is
       conditioned on the fence bytes, the lap bytes and the old marker bytes.
     - Not clean, or no position to resume from: delete the lap record.
     - Otherwise: write the new position.
     - The pass answers `Changed` if it certified, or if it was clean and dropped marks. It
       answers `Blocked` if not clean, and `Partial` otherwise.
   - **Diagnostics** (`Diagnostics`, `:1673-1707`).
     - Every cause is counted.
     - At most `NAMED_PER_PASS = 16` are named per pass (`:184`); the rest are summed in one
       `unnamed` event.
     - The audit target is `wyrd.custodian.orphan_identity.audit`.
2. **GC gate** in `crates/custodian/src/gc.rs`.
   - `reconcile` reads the gate before anything else (`gc.rs:434-443`) and carries it on `Sweep`
     (`:523-524`, `:605-610`).
   - In `Sweep::judge`, with the gate closed:
     - a `reclaiming` mark is held (`:704-711`);
     - a stamped mark past its grace is held (`:729-730`). This check sits **after** the
       within-grace check, so every existing `within-grace` skip is unchanged.
   - `gate_hold` (`:790-796`) emits the skip reason `orphan-identity-unproven` and sets
     `gate_held`. That makes the pass answer `Partial` instead of `Satisfied` (`:560-565`).
   - The expired-lease arm is not gated and carries `// deferred: #1085` (`:774-778`). The
     cleanup's drop site carries one too (`orphan_identity.rs:1537-1538`), and so does the module
     doc (`:83-86`).
3. **Dispatch** in `crates/custodian/src/reconciliation.rs`.
   - The cleanup runs on the reconstruction arm after the reaper/retirement block, whatever
     `reap()` answered (`reconciliation.rs:200-218`).
   - Its error is joined after reconstruction's and the retirement leg's, by the generalised
     `reconstruction_first` (`:245-266`).
   - It never runs on the no-fleet arm (`:219-233`).
4. `crates/custodian/src/lib.rs:27` adds `pub mod orphan_identity;`.
5. `crates/custodian/Cargo.toml:35-42` moves `async-trait` and `bytes` from dev-dependencies to
   dependencies, because the `Observed` wrapper implements the `MetadataStore` seam.
   - Both are already in `wyrd-traits`' dependency closure.
   - `Cargo.lock` is unchanged; `cargo machete` and `cargo deny` pass.
6. **Docs**: one new paragraph at `docs/design/architecture/06-runtime-view.md:92`, after the drain
   paragraph (`:90`). It covers every item on the brief's docs-currency list:
   - the marker and what it gates;
   - marked reclamation stopped until certified, plus one grace window;
   - the cost against store size, with the `⌈L/(W−a)⌉ + 1` bound and the reads per pass;
   - what keeps the marker unwritten;
   - restore;
   - that the cleanup runs on every pass with a fleet, whatever the reaper answered;
   - the `--gc-expired-pending` caveat, naming #1085;
   - that a canonical-but-wrong stored position is not detected.

## Design choices and what I ruled out

- **One reading per pass, one window per pass.**
  - Iteration 2 re-read every class for each 32-mark window, and resumed class cursors across
    passes under a 256-read budget. The adversary measured 168 passes at 32k inodes.
  - Here a pass judges one window against one fresh reading, so the passes per lap depend only on
    the ledger.
  - Nothing of a class reading crosses a pass, so there is no class checkpoint to decode or
    resume wrongly.
  - Cost: while a lap is under way, each pass reads every reference record once (about one GC
    pass). Once certified, a pass makes two keyed reads.
- **The lap position is a canonical `(dserver, chunk, index)` triple, not a raw ledger key.**
  - W1 requires `orphan:~` and `orphan:\xff` to restart the lap. Storing a decoded position and
    re-encoding it with `orphan_key` means the walk only ever resumes from a position it could
    have judged.
  - The exact decode also rejects leading zeros, extra or missing fields, and trailing text.
- **A window that ends on malformed keys** stores the last *well-formed* position.
  - The malformed keys are re-read and named again next pass; they never pin the walk (W2).
  - A window made only of malformed keys has no position to resume from. It is named
    `no-resumable-position`, the lap is not clean, the lap record is deleted, and the next lap
    restarts (unit test, `tests.rs:603`).
- **The gate check in `judge` comes after the within-grace check.** This keeps every existing skip
  reason, and every existing test's expectations for marks inside grace. Only past-grace and
  `reclaiming` marks change behaviour.
- **Certification instant `max(now_millis, clock.now())`**, read after the class readings.
  - It is never earlier than anything the lap judged by.
  - One clock (ADR-0009): the deployed loop hands both readings the same `LoopClock`, and the
    module doc says so.
- **An undecodable `sidx:` value**:
  - with a parseable key, it still names its chunk, so it counts as a whole-chunk namer and
    blocks a mark on that chunk (as GC's staged reader does, J4);
  - with an unparsable key, it names nothing knowable, so it is an unreadable record (K1).
- **Existing tests change by fixture only, never by gate.**
  - They plant a valid marker certified at instant 0, under no restore generation.
  - The gate then opens at `grace`, which no mark stamped at or after 0 reaches earlier anyway.
  - No test weakens the gate.
- **Rejected:**
  - Running the cleanup inside GC's own pass. GC runs only with the whole fleet, while the
    reconstruction step runs every interval.
  - Gating the cleanup on `reap()`. That is the iteration-2 defect D1 reds on.

## Bounds (stated)

- **Passes per clean lap**: at most `⌈L / (W − a)⌉ + 1`.
  - `L` is the ledger's marks; `W = ORPHAN_WINDOW = SCAN_CAP / 16 = 65,536` (`gc.rs:135`,
    `crates/traits/src/lib.rs:286`); `a < W` is the marks added ahead of the position per pass.
  - The `+1` exists because a full page always carries a cursor: after an exactly full last
    window, one more pass is needed to find the end.
  - Nothing in the bound is the namespace size.
  - K3 (unit test; window 16, ledger 40, `a = 6`): the bound is `⌈40/10⌉ + 1 = 5`. Measured: the
    same number of passes at 12 and at 48 objects, between 3 and 5.
- **Reads per pass**:
  - 3 keyed reads (fence, marker, lap);
  - at most `W` ledger entries;
  - every `mpu:`, `sidx:`, `part:`, `inode:` and `retire:bytes:` record once;
  - each segmented root's `seg:` range, plus the resolver's one re-read of that root;
  - each segmented generation obligation's `seg:` range;
  - one keyed read per drop that loses its commit.

  P3 asserts `total ≤ 2 + ledger + reference records + segmented roots + lost drops`, with two
  lost drops. Counting begins at the marker read, so the fence read is outside the count.
- **Names per pass**: 16 (`NAMED_PER_PASS`), with every diagnostic counted. K4: 40 garbage inodes
  give a count of 40, 16 named, and one `unnamed` event.
- **Evidence per position** is bounded by `STAGED_NAMERS = 2`, plus one overflow key and one
  record per class. P2: 2 obligations and 200 obligations naming one position keep the same
  evidence, at most 4 records.
- **Window choice**: production uses GC's own `ORPHAN_WINDOW` (`orphan_identity.rs:421-430`:
  `reconcile` calls `run(…, ORPHAN_WINDOW)`). K3 and the window-ending W2 case need a lap of
  several windows on a small fixture, so they are inline unit tests that drive the same `run` at
  a lower window (16, and 3 or 2).

## Where each leg lives

- **`crates/custodian/tests/orphan_identity_cleanup.rs`** is new, with 43 legs.
  - It compiles against the base API: it reaches the new records by their key bytes, and the
    verdicts through the audit seam.
  - Every pass goes through `reconcile_step` with the deployed contexts.
  - Objects are written, overwritten, unlinked, published and superseded by the production
    functions, over `RedbMetadataStore::in_memory()`.

  | Leg | Line(s) |
  |---|---|
  | G1 | `:1195` |
  | G2 | `:1261`, `:1269` |
  | G3 | `:1279` |
  | D1 | `:1326` |
  | D2 | `:1366` |
  | D3 | `:1417` |
  | J1 | `:1452` |
  | J2 | `:1503`, `:1511` |
  | J3a | `:1521` |
  | J3b/c | `:1557` |
  | J4 | `:1594` |
  | J5 | `:1634`, `:1687` |
  | J5a | `:1774`, `:1782` |
  | J5 iteration-2 cycle | `:1794` |
  | J6 | `:1821`, `:1844`, `:1880` |
  | J6a | `:1907` |
  | J7 | `:1961` |
  | J8 | `:1977` |
  | R1 | `:2010`, `:2080` |
  | R1 + R3 | `:2036` |
  | R2 | `:2219`, `:2235` |
  | K1 (8 fixtures) | `:2286`–`:2428` |
  | P1 | `:2450` |
  | P3 | `:2507` |
  | T1 | `:2630` |
  | T2 | `:2682` |
  | W1 | `:2713` |
  | W2 | `:2765` |
- **Inline unit tests, `crates/custodian/src/orphan_identity/tests.rs`**:
  - the marker and lap codecs;
  - W1's lap-record restarts (`:225`);
  - the gate's open/closed cases (`:282`);
  - K2 (`:380`), K3 (`:492`), K4 (`:508`), P2 (`:576`);
  - W2's window-ending key and a window made only of malformed keys (`:603`).
- **P3 counts in a step**, not in a unit test. The store wrapper starts counting at the cleanup's
  marker read. The cleanup is the step's last leg, so nothing after it is counted.

## Existing tests touched

Every change is in a fixture: a valid marker (`Marker::new(None, 0)` at `MARKER_KEY`) is planted,
so the gate is open from `grace` on. No assertion was weakened.

- **A manual `Default` for the in-memory store plants the marker**:
  - `crates/custodian/tests/gc.rs:66`
  - `gc_delete_backstop.rs:50`
  - `gc_telemetry.rs:43`
  - `reconstruction.rs:65`
  - `segmented_map_reconstruction.rs:70`
  - `segmented_map_repoint.rs:90`
  - `gc_ledger_walk.rs:209`
  - `gc_mark_sweep.rs:201`
  - `staged_repair.rs:145`
  - `gc_reclaim_intent.rs:190`
  - `staged_protection.rs:181`
  - `crates/server/tests/custodian_gc.rs:149`
- **A `certified_backend()` replaces the bare `RedbMetadataStore::in_memory()`** in the `Store`
  constructors:
  - `multipart_retirement_drain.rs:251`
  - `multipart_retirement_marks.rs:223`
  - `multipart_session_terminal.rs:344`
- **`staged_protection.rs`**:
  - `:538-560`: `restore_pass` plants a marker for the post-restore fence generation, certified
    at the restore instant. (The restore invalidates the old marker, by design.)
  - `:2136`: the healed GC pass in the fault helper moves to `NOW + GRACE`, one grace after that
    certification.
- **`restore_reconcile.rs:594`, `:637-678`**: `after_the_pass_gc_reclaims_the_stranded_fragment`
  now runs the real cleanup through `reconcile_step` after the restore. It asserts the cleanup
  certifies under generation 1 before GC reclaims; this is T1's behaviour in an existing test.
- **DST `crates/dst/tests/custodian.rs`**:
  - `:158-171`: an `open_the_gate` helper.
  - It is called in the six GC fixtures that judge marks: `:996`, `:1720`, `:2502`, `:2978`,
    `:3547`, `:7190`.
  - All six run at `now ≥ grace` (1,000 to 10,000 ms, against a grace of 50 or 1,000), so the
    marker at 0 changes nothing for them.
  - The shared sim store (`tests/support/mod.rs`) is untouched.

## Verification

- **Base red.** I exported `c378fc1` with `git archive` into scratch, added only the new test
  file, and built with its own target dir.
  - It compiles, and **42 of 43 legs fail**.
  - G1 and G2 (flat and segmented) fail at `assert_kept` (`:1076`) with
    `(0, FragmentId { chunk: 1000 | 2000 | 3000, index: 0 }) was reclaimed`: GC reclaims the
    stale-marked fragment, the live gap.
  - D2 passes on the base, since no cleanup exists to run on the no-fleet arm. It goes red on
    its mutation below.
  - `patch.diff` applies cleanly (`git apply --check`) to a fresh export of `c378fc1`.
  - `./engine/scripts/run-verify.sh --classify patch.diff` prints
    `ADDED_TEST crates/custodian/tests/orphan_identity_cleanup.rs`.
- **Patched**: `cargo test -p wyrd-custodian` is all green (43 legs in the new file, 88 lib tests).
- **First `./engine/xtask.sh ci` run** (the project's gate) failed only two checks:
  - `typos`: a test name, now fixed;
  - the 11 DST GC rows: fixtures without a marker, fixed as above.

  Everything else passed: fmt, clippy, build, the workspace tests, machete, deny (advisories
  included), conformance, statics, deploy-guard, unsafe-guard, gitlink-guard, blackbox-guard, and
  the docs lint and render.
- **`./engine/xtask.sh dst`** after those two fixes (clippy under `--cfg madsim` plus every DST
  file, 50 seeds): exit 0.
  - `custodian.rs`: 53 passed, 1 ignored (the existing known-gap reaper row).
  - The first CI run had stopped at the failing `custodian` binary, so the later DST files
    (`multipart_abort`, `multipart_admission`, `network`, `segmented_publication`,
    `tikv_await_commit_interleaving`, …) first ran here. All pass.
- **Final `./engine/xtask.sh ci`** on the exact tree in `patch.diff` (after `cargo fmt`): `xtask ci: all checks passed`, exit 0. That covers typos, docs lint and render, all guards, fmt, clippy, build, the workspace tests (43/43 in the new file), machete, deny (advisories included), conformance, statics, deploy-guard, and DST under `--cfg madsim` (custodian 53 passed, 1 ignored as before).

## Demonstrated reds (mutations)

- **How they were run.** A script in scratch applies one mutation to the worktree source, runs
  that leg through `cargo test -p wyrd-custodian` with a timeout, and restores the file every
  time.
- **Build errors don't count.** The crate builds with warnings denied. A mutation that fails to
  compile (for example by leaving an enum variant unused) is not a red. I rewrote every such
  mutation to disable its branch, e.g. `.filter(|_| false)`, and re-ran it. Each row below is a
  **test failure** of a build that compiled.
- **Line numbers.** Panic lines are as of the mutation run. A final `cargo fmt` later moved test
  lines after `:1208` down by 4.

| Mutation (brief's list) | Production edit | Leg(s) red | Failure |
|---|---|---|---|
| gate read as open with no marker → G1 | `gate_open`: `return Ok(true)` when no marker | `g1_…` | `(0, FragmentId { chunk: 1000, index: 0 }) was reclaimed` |
| cleanup only when `reap()` answers true → D1 | `reconciliation.rs`: run the cleanup only if `reap` returned true | `d1_…` | `the lap judged the ledger: []` (no drop, no marker under a refusal) |
| cleanup on the no-fleet arm → D2 | `reconciliation.rs`: `orphan_identity::run(…)` in the no-fleet arm | `d2_…` | `assert_eq!(rig.marker(), None)` fails |
| staged-named mark not blocked → J3 | `verdict`: the staged block's `staged_any().filter(\|_\| false)` | `j3a_…`, `j3b_j3c_…` | j3a: the step's outcome is not `Blocked`; j3b: no block names `part:…:000001`, the mark is dropped |
| committed drop over a staged namer → J3b | the staged block applies only when `ev.committed.is_none()` | `j3b_j3c_…` | `drop-mark` emitted for the published part's position |
| whole-chunk namer allowed to drop → J4 | the whole-namer block `whole.filter(\|_\| false)` | `j4_…` | no block names the damaged `inode:101`, and the mark on chunk 10000, which a trusted placement also names, is dropped (`drop-mark`) |
| `reclaiming` under a committed reference not blocking → J5 | the reclaiming branch drops `committed` from its namers | `j5_a_reclaiming_mark_under_a_live_reference_blocks` | `inode:110: […]`: no block names the inode |
| gate opened on the marker alone, without grace → J5a | `gate_open` returns `current`, with no grace term | `j5a_…` (flat and segmented), `j8_…` | `finished at 10015000, certified 10015000`; j8 `… was reclaimed` at `C + grace − 1` |
| "another obligation" block removed → J6 | `other_obligation.clone().filter(\|_\| false)` | `j6_own_obligation_and_the_committed_…` | `another obligation: [… certified …]` |
| own-obligation exemption widened to the whole upload → J6a | `owes`: `true` for any staged record of the same upload | `j6a_…` | certified instead of blocking on part 2 |
| drop without the judged records' bytes → R1/R3 | `drop_batch`: guard records not required (`&& key.is_empty()`) | `r1_a_complete_before_the_drop_commits_wins` | the drop lands over the Complete (`drop-mark` emitted). The unlink and overwrite legs stay green: both rewrite the mark, so the mark-bytes precondition alone stops that drop. |
| committed read before staged → R2 | `read_committed` swapped ahead of `read_staged` | `r2_…` (both) | `mpu: page 1, cap None: [… certified …]`; `inode: page 2, cap Some(2): […]`: marker written with the mark in place |
| marker written after an unreadable record → K1 | `clean` ignores `reading.incomplete` | all 8 `k1_…` | at `k1_blocked_on`: outcome not `Blocked`, or a marker written (obligation fixtures) |
| committed read without the resolver's extents check → K1 bounds | `committed_root`: a `SegmentBoundsMismatch` is treated as a readable root | `k1_a_segment_extents_mismatch_…` | outcome not `Blocked` |
| lap write not conditional on the lap record → K2 | `guarded()` without the `LAP_KEY` precondition | unit `k2_…` | `the raced pass's write lost its precondition` |
| per-window class re-read → K3 | iteration 2's shape: classes re-read for every 4-mark sub-window under a 256-read budget, so marks per pass = `4 × ⌊256 / reads per class reading⌋` | unit `k3_…` | `the namespace's size costs no pass` (pass counts differ at 12 and 48 objects) |
| per-window class re-read → P3 | classes re-read once per 4-mark sub-window, no budget | `p3_…` | `inode:400 handed out 2 times` |
| every diagnostic named → K4 | `NAMED_PER_PASS` check disabled | unit `k4_…` | named count ≠ 16 |
| any position accepted → W1 | `Lap::decode` resumes from an unparsable position, modelled as resuming past the ledger's end, where `orphan:~` and `orphan:\xff` sort | `w1_…` (file and unit) | file `case 1` (`orphan:~`); unit `"…after=6f727068616e3a7e" restarts the lap` |
| resume not advancing past a malformed key → W2 | `read_window` stops the window at a malformed key | `w2_…` (file and unit) | file `no marker within 2 steps`; unit assertion at `tests.rs:630` |
| marker read without its generation → T1 | `gate_open` and the pass's `Satisfied` check ignore the fence generation | `t1_…` | GC answers `Changed`, not `Partial`, after the restore: the old marker reads as valid and GC reclaims |
| marker commit not pinned to the fence bytes → T2 | `guarded()` without the `MPUFENCE_KEY` precondition | `t2_…` | `no marker for the old generation` |

**Why K3/P3 use sub-windows.** The brief phrases this mutation as "one class reading per window
rather than per pass", which assumes several windows per pass. In this design one pass is one
window, so "per window" and "per pass" are the same thing. I wrote the mutation as smaller
windows inside a pass, each re-reading the classes:

- P3 catches the extra reads directly (keys handed out twice).
- K3 catches the iteration-2 consequence: with a read budget, the marks judged per pass shrink as
  the namespace grows.

## Refute my own test

- **(a) Genuine red?** Yes.
  - With the whole fix reverted (the base tree plus only the new file), 42 of 43 legs fail.
  - G1 and G2 fail with GC reclaiming the stale-marked fragment, the base's live gap (brief,
    Falsifiability).
  - D2 is the one leg green on the base. It is red under its own mutation (the cleanup run on
    the no-fleet arm).
  - Every leg family is red under the mutation the brief names for it (table above). Each was a
    test failure of a build that compiled, and each was re-run after I rewrote the mutations that
    had only failed to build.
- **(b) Production path?** Yes.
  - Every file leg drives `reconcile_step` with the contexts the deployed loop passes: a
    reconstruction context with the reaper's, or a GC context alone. The clock is one
    `ManualClock` behind both.
  - The cleanup, the gate, the reaper, the retirement drain and the post-restore pass
    (`reconcile_after_restore`) are the production functions.
  - Writers are the production functions too: the write path's `intent` / `write_fragments` /
    `commit_create` / `release`, `metadata::unlink`, `commit_overwrite`, `create_session` and
    `complete_upload`.
  - The store is the real `RedbMetadataStore`, behind a wrapper that only observes, counts, or
    runs another writer at a chosen instant. It never answers in the backend's place.
  - The unit tests call the same `run` and `gate_open` the step calls.
  - The fixtures that plant records directly are the damaged or legacy states the brief names
    (garbage records, stale marks, a restored image's marks).
- **(c) Fixture includes the fault?** Yes.
  - Each race leg checks that its interleaving actually ran (`rig.store.fired()`) and lands the
    other writer's real commit: unlink, overwrite, Complete, publish plus the records drain's
    exact deletes, or a restore's `open_generation`.
  - R2 runs the interleaving at the first page of each class, and also at a page boundary
    inside each class on a backend capped at 2 rows per page. It asserts both endings occur.
  - K1 plants each unreadable record beside a mark the cleanup would otherwise drop, and asserts
    no drop happens.
  - T1 runs the production post-restore pass over a store holding a valid old marker.
  - P1 and K3 exceed the backend's scan cap.
  - DST rows keep their own nemeses. Only a marker is added.

## Not done / for the human

- **No GC pass past the scan cap.** GC's own `inode:` read is one whole-prefix scan that fails
  past the scan cap on this base (`gc.rs` `referenced_fragments`, base `gc.rs:1241`; the brief
  keeps it out of scope). So the capped R2 runs (`r2_run` with `cap = Some(2)`) and P1 run no GC
  pass; the uncapped R2 runs do.
- **No seeded DST for the cleanup.** The rubric asks for seeded Tier-0 DST coverage of a new
  destructive or concurrent path. The brief declines seeded DST for this child (Scope, #660). The
  races are covered in-process by the R and T legs, with deterministic interleavings at each read
  and commit boundary.
- **T4 expired-lease finding.** If a reviewer raises one, it belongs in `review-rejected.md`,
  citing the brief's Scope and #1085. I did not write that file.
- **No NEEDS-HUMAN item.** No external dependency was missing: cargo-deny advisories pass on the
  patched tree, and `typos` and the docs renderer ran inside `xtask ci`.
