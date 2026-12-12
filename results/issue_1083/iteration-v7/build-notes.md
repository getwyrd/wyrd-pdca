# Build notes — #1083 orphan-identity cleanup and the GC gate (Do, iteration 7)

Target: `getwyrd/wyrd` @ `main`, base `be363db` (the worktree's base). Worktree
`/home/eddie/wyrd/wyrd.pdca-wt`. Line numbers are on the patched tree unless marked "base".

`patch.diff`: SHA-256 `fa0d17d8222a0ccf3fe5d0be5b71778f4bc82ece8a45b63fa04168ee40ca1aa7`,
465,526 bytes, 25 files. Applied to a clean `be363db` it gives tree `1df4224`, the staged tree.

## What this iteration is

The iteration-6 carry-forward returns one defect and one test gap. The design was not returned,
so I did not rebuild. I applied `iteration-v6/patch.diff` to this base (it applies cleanly) and
changed three files. The other 22 files of the patch are byte-identical to iteration 6
(`git diff --stat 8b58c44 1df4224`, the two staged trees):

| File | Change |
|---|---|
| `crates/custodian/src/orphan_identity.rs` | +62 −14 lines, 1,991 → 2,039: the counters (below). No other production line changed. |
| `crates/custodian/src/orphan_identity/tests.rs` | 2,389 → 2,994 lines, 33 → 42 unit tests |
| `crates/custodian/tests/orphan_identity_cleanup.rs` (the file the brief names) | 3,495 → 4,150 lines, 52 → 60 legs |

What I read besides `brief.md`: `iteration-v6/patch.diff` and `iteration-v6/build-notes.md`; the
iteration-6 check files the carry-forward block points at (`check-advisory-adversary.md` names
the two untested rules; the carry-forward text itself only says "two block rules"); the bundle's
`review-rejected.md`, which Do maintains; and `deferred-findings.json`, only to know which
findings are not mine to act on. I acted on none of them (last section).

## The defect (F1): the exported counter stopped at sixteen

**What was wrong.** A pass names at most 16 damaged records in the audit log (`NAMED_PER_PASS`,
`orphan_identity.rs:219`) and is meant to count all of them. In iteration 6 the metric
`orphan_identity_blocks` was incremented inside the function that writes a name, so it stopped at
16 too. Forty unreadable records exported 16. A cause first met after the sixteenth name
exported nothing. The counter also counted malformed ledger keys, which block nothing.

**The fix** (`crates/custodian/src/orphan_identity.rs`):

- `Diagnostics::note` (`:1903`) counts every record per cause, named or not, and only then decides
  whether to name it. Naming (`emit_named`, `:1960`) no longer touches a counter.
- `Diagnostics::finish` (`:1921`) exports the counts: one event per cause carrying that cause's
  whole count (`emit_counted`, `:1948`). It runs once (`finished` flag).
- `run` calls `finish` on the unreadable-fence return (`:591`) and at the pass's end (`:735`).
- A pass that a store fault ends returns through a `?` and never reaches `:735`. `impl Drop for
  Diagnostics` (`:1938`) exports what it had counted. Without this the counter would read zero
  for exactly the passes that met damage and then failed.
- Malformed ledger keys go to their own counter, `orphan_identity_malformed_keys`
  (`Cause::blocks`, `:929`). GC already counts the same keys on `gc_malformed_orphan_keys`
  (`gc.rs:2482`). A whole window of such keys is still a block (`no-position`).
- `counted` is keyed by `Cause` instead of its name string, so the export and the tests use the
  type.

**Alternative ruled out: keep the increment per record, just move it out of the naming branch.**
That moves one four-line `tracing::warn!` from `emit_noted` into `note` (about +4 −4) and fixes
the cap. I did not take it because it leaves the count tied to an event per record: 40,000
damaged records would emit 40,000 metric events in one pass, which is the cost the name cap
exists to avoid. The fix as built is +62 −14 in this file (`git diff --numstat 8b58c44 1df4224`,
doc comments included): `finish`'s loop, the `finished` flag, the `Drop` impl, `emit_counted`
and `Cause::blocks`. It bounds the events at 8 per pass, one per cause.

**Tests that read the real exporter.** The old test checked the internal map, which is why it
missed the defect. The new ones install the production metrics bridge
(`DurabilityTelemetry::new(ExporterConfig::Prometheus)`, the one `wyrd custodian` installs) and
read the Prometheus text it serves.

- Unit `k4_diagnostics_are_counted_and_a_bounded_number_named` (`tests.rs:694`), the test the
  carry-forward names: 40 unreadable inodes, one malformed key, and one staged-named mark, which
  is judged last and so is **a cause first met after the cap**. Exported:
  `orphan_identity_blocks{cause="unreadable-record"} 40`, `{cause="staged-named"} 1`, total 41,
  `orphan_identity_malformed_keys 1`. 16 names.
- Unit `a_pass_a_store_fault_ends_still_exports_what_it_counted` (`:760`): 20 unreadable inodes,
  then the obligations read faults. `run` answers `Err`; the exporter shows 20. The same store
  without the fault shows 20, not 40 (once, not twice).
- Unit `a_fence_record_that_does_not_decode_…` (`:2353`): the early return exports 1 while the
  pass is still held.
- File `k4_the_counters_count_every_record_whatever_the_pass_names` (`:3471`), through
  `reconcile_step`: 19 unreadable inodes, a malformed key and a staged-named mark. 16 names, an
  unnamed count of 5, blocks 19 + 1, malformed keys 1. After repair, the certifying step exports
  no block.

A note on the test harness, since it looks odd: `exported` (`tests.rs:652`) and
`Rig::step_exported` (file `:886`) hold a second `tracing` dispatcher alive while the work runs.
With one dispatcher alone, `tracing` settles a call site's interest by the first thread to reach
it, so another test's thread could switch a counter's call site off. The house fix in `tests/`
is a global default subscriber; under `crates/custodian/src/` the statics gate forbids that
(`xtask/src/main.rs:1222-1340`), so the unit tests cannot use it.

## The two untested block rules

| Rule (production line) | Mutant that survived iteration 6 | Tests that now fail |
|---|---|---|
| J4, staged side: a `part:` or `sidx:` record that decodes but whose placement no rule trusts names its chunk whole (`orphan_identity.rs:1252`) | `Err(_) => Vec::new()` | unit `j4_a_staged_record_with_an_untrusted_placement_names_its_chunk_whole` (`:1790`); file `j4_a_staged_record_with_an_untrusted_placement_blocks_never_drops` (`:1914`) |
| J6: a committed map naming the chunk whole blocks a mark under its own obligation (`:957`) | drop `.or_else(\|\| ev.committed_whole.clone())` | unit `j6_a_committed_map_with_an_untrusted_placement_blocks_a_mark_under_its_own_obligation` (`:1872`); file `j6_own_obligation_and_a_committed_whole_chunk_namer_block` (`:2324`) |

The file leg for J6 then runs a production supersede over the damaged object and checks the
mark is still blocked under the generation obligation, and that GC before the drain keeps the
fragments.

## More gaps, found by breaking the code on purpose

Two rounds of review each found rules with no test. I did not want a third, so I wrote 73 small
breaks of `orphan_identity.rs` by hand (each a one-place change: a rule removed, an order
swapped, a precondition dropped) and ran the unit tests and the named file against each.
Iteration 6 used `cargo mutants` for this; its changes are mechanical (swap an operator, delete
a branch) and it had already reported 2 misses of 256, so this time I wrote the breaks a
reviewer would think of. Scripts and results: `$PDCA_SCRATCH/pdca-builder-1083-v7/`
(`mutants{1,2,3}.py`, `final.json`, `final.jsonl`, `last.jsonl`).

**Result on the final tree: 72 of 73 fail a test. One does not, and cannot (see below).**

Seven further breaks failed to compile and are left out; each has a compiling variant in the 73.

Breaks that passed every test when first tried, and the test added for each:

| Production code | What survived | New or tightened test |
|---|---|---|
| `run` `:591` | no `finish` on the unreadable-fence return | unit fence test (`:2353`), exported count |
| `run` `:735` | no `finish` at the pass's end (left to `Drop`) | unit K4 (`:694`), which holds the pass across the read |
| `committed_root` `:1336` | an inode that is not `Committed` names positions | unit `an_inode_that_is_not_committed_names_nothing` (`:1993`) |
| `verdict` `:963-971` | a `reclaiming` structured mark keeps the own-obligation exemption | unit `j5_a_reclaiming_mark_is_not_exempt_under_the_obligation_its_event_names` (`:1933`) |
| `run` `:704` | certification instant from the step's instant only, or from the clock only | unit `the_marker_records_the_later_of_the_steps_instant_and_the_clocks_reading` (`:2032`) |
| `run` `:711` | a certified lap leaves its lap record behind | the same test |
| `run` `:709` | marker commit not conditioned on the marker as read | unit `a_marker_that_changed_under_a_certifying_pass_is_not_written_over` (`:2103`) |
| `obligation` `:1476` | an obligation that does not decode is not its marks' own obligation | unit `a_mark_whose_own_obligation_does_not_decode_is_still_under_its_own_obligation` (`:2144`) |
| `read_staged` `:1161` | an `mpu:` key that spells no upload is skipped silently | unit `a_session_key_that_does_not_parse_is_unreadable` (`:2200`); file `k1_a_session_key_that_does_not_parse_blocks_until_repaired` (`:3255`) |
| `owned_entry` `:1216` | an `sidx:` value that does not decode is "unreadable" rather than a namer of its chunk | file `j4_a_whole_chunk_namer_blocks_never_drops` (`:1746`), tightened: the cause is `staged-named`, and a stale mark on another object is dropped in the same pass |
| `committed_root` `:1353` | a store fault inside the resolver is swallowed as "no such root" | file `d3_a_store_fault_inside_a_committed_maps_read_is_the_steps_error` (`:1561`) |
| `run` `:658-661` | obligations read before the committed maps | file `r2_a_supersede_during_the_reading_…` (`:2918`), `r2_a_supersede_at_a_page_boundary_inside_a_class` (`:2928`) |
| `read_staged` `:1167`, `:1179` | a session's `part:` records read before its `sidx:` entries | file `r2_a_part_commit_during_the_reading_is_seen_by_one_staged_range_or_the_next` (`:3087`) |

Three of these would lose data if the break were real, and had no test:

- **A store fault inside a committed map's read** (`:1353`). Swallowed, the root names nothing,
  a stale mark on a live fragment is "unnamed", and the lap certifies over it. The new leg
  faults the cleanup's page read of a segmented root's `seg:` records: the step answers the
  error, no marker is written, the mark is untouched; the next step drops it and certifies.
- **Reading order, committed maps then obligations** (`:658-661`). A supersede moves a position's
  namer from the committed class to the obligation class. Read in the other order, a supersede
  between the two reads is seen by neither, and the lap certifies with the mark in place. The
  only test that caught the swap before did so by accident (it counted records before a fault).
  The new legs run the production Complete at the first page of `mpu:`, `inode:` and
  `retire:bytes:`, and at page 2 of each on two-row pages. Each run ends dropped or blocked,
  both endings occur, and the next step settles it.
- **Reading order inside the staged class** (`:1167`, `:1179`). A part commit deletes the owned
  `sidx:` entries and writes the `part:` record in one commit. The new leg stages a four-chunk
  part with the production `stage_part` and lands the production `commit_part` at the first
  page of the session's `sidx:` range, of its `part:` range, and between the two pages of its
  `sidx:` range. Each run ends blocked on a staged record of the session, with both marks kept.

**The one break no test fails** is at `:1400`: the arm "a resolved chunk no segment read names".
It is defensive. The shared resolver builds its chunk list only from `seg:` records it read
through the same read-through store this code then looks in, so the arm cannot be reached with
the resolver as written. I kept it because without it a future resolver that answered from
somewhere else would produce a drop with no `seg:` record to guard it.

The marker precondition (`:709`) is also beyond what any writer in the tree can exercise: every
writer that changes the marker also deletes or replaces the lap record, which the same commit
already requires. The test changes the marker alone through a store wrapper. I added it because
the doc comment on `MARKER_KEY` promises that condition, and a promise with no test is what the
last two reviews reported.

## What the change does (whole patch)

Unchanged from iteration 6 except item 1's diagnostics. Summary for the reader who has only this
file:

1. **New module `crates/custodian/src/orphan_identity.rs`** (2,039 lines with docs).
   - **Records**, both under `custodian:`, so no reference-set scan or ledger walk reads them.
     - The marker, `MARKER_KEY = custodian:orphan-identity-marker` (`:180`), value
       `fence=<N|none> certified_at=<T>`, exact decode. Replaced only by a later certification.
     - The lap record, `LAP_KEY = custodian:orphan-identity-lap` (`:192`), value
       `fence=<N|none> lap=<incarnation> clean=<yes|no> after=<head|d:c:i>`.
   - **Gate** `gate_open` (`:496`): open only when the marker decodes, names the current fence
     generation, and `now >= certified_at + grace`.
   - **Pass** `run` (`:575`): fence → marker → lap record (resume, or begin with a commit) → one
     window → one reading of each class in GC's order → verdicts → drops → one position or
     marker commit.
   - **Verdicts** `Judged::verdict` (`:947`), drops (`:1736`, `:1758`), diagnostics (`:1889`).
2. **GC gate** in `crates/custodian/src/gc.rs`: read once per pass (`:443`); a closed gate holds
   `reclaiming` marks (`:711`) and stamped marks past grace (`:730`) through `gate_hold`
   (`:792`, skip reason `orphan-identity-unproven`). The expired-lease arm is not gated and
   carries `// deferred: #1085` (`:774`).
3. **Dispatch** in `crates/custodian/src/reconciliation.rs`: the cleanup runs on the
   reconstruction arm after the retirement leg, whatever `reap()` answered (`:217`); its error
   joins last (`:224`); never on the no-fleet arm.
4. `crates/custodian/src/lib.rs:27`: `pub mod orphan_identity;`.
5. `crates/custodian/Cargo.toml:35-42`: `async-trait` and `bytes` move from dev-dependencies to
   dependencies. `Cargo.lock` is unchanged.
6. **Docs**: `docs/design/architecture/06-runtime-view.md:92`, one paragraph (unchanged).

## Bounds (stated)

- **Passes per clean lap:** at most `⌈L / (W − a)⌉ + 1`, `L` ledger marks, `W = ORPHAN_WINDOW =
  65,536`, `a < W` marks added ahead of the position per pass. K3 (unit `:636`, window 16, ledger
  40, `a = 6`, bound 5): the same count at 12 and 48 objects.
- **Reads per pass:** 3 keyed reads and one clock reading; at most `W` ledger entries (unit
  `:2407`); every `mpu:`, `sidx:`, `part:`, `inode:`, `retire:bytes:` record once; each segmented
  root's `seg:` range plus the resolver's one root re-read; each segmented obligation's group
  once per obligation naming it; one keyed read per drop that loses its commit. P3 (file
  `:3626`).
- **Writes per pass:** one begin commit (a lap's first pass only), the drop batches, one position
  or marker commit. Each drop batch is inside `MAX_BATCH_OPS` and `MAX_BATCH_BYTES` (unit
  `:2815`, `:2854`).
- **Memory per pass:** O(W): each window mark, its evidence (≤ 4 records plus 2 staged namers),
  and index entries bounded per window position (P2, unit `:940`, `:991`, `:1058`, `:2657`).
  The per-cause counts add at most 8 integers.
- **Names per pass:** 16 (`NAMED_PER_PASS`). **Metric events per pass (new):** at most 8, one per
  cause, each carrying its full count; plus one per dropped mark, as before.

## Where each leg lives

`crates/custodian/tests/orphan_identity_cleanup.rs`, 60 `#[tokio::test]` legs (52 in iteration
6). It compiles against the base API: records by key bytes, verdicts through the audit seam,
counters through the base's `DurabilityTelemetry`. **New** marks this iteration's legs.

| Leg | Line(s) |
|---|---|
| G1 | `:1267` |
| G2 | `:1333`, `:1341` |
| G3, G4 | `:1351`, `:1397` |
| D1, D2, D3 | `:1432`, `:1472`, `:1523`; a fault inside a committed map's read (**new**) `:1561` |
| J1 | `:1601` |
| J2 | `:1652`, `:1660` |
| J3a, J3b/c | `:1670`, `:1706` |
| J4 | `:1746` (tightened); obligation side with J5 `:1808`; staged side, untrusted placement (**new**) `:1914` |
| J5 | `:1973`, `:2026`; iteration-2 cycle `:2133` |
| J5a | `:2113`, `:2121` |
| J6 | `:2160`, `:2183`, `:2219`, `:2251`; committed whole-chunk namer (**new**) `:2324` |
| J6a | `:2390` |
| J7, J8 | `:2444`, `:2460` |
| R1, R1+R3 | `:2493`, `:2563`; `:2519` |
| R3 segment records | `:2691`, `:2697` |
| R2 | publish `:2796`, `:2812`; supersede (**new**) `:2918`, `:2928`; part commit (**new**) `:3087` |
| K1 (9 fixtures) | `:3132`–`:3319`; a tenth, the session key (**new**), `:3255` |
| K4 | audit events `:3387`; exported counters (**new**) `:3471` |
| P1, P3 | `:3569`, `:3626` |
| T1 | `:3749` |
| T2 | `:3801`, `:3862`, `:3967` |
| W1, W2 | `:4060`, `:4120` |

Unit tests, `crates/custodian/src/orphan_identity/tests.rs` (42, was 33). New: `:760`, `:1790`,
`:1872`, `:1933`, `:1993`, `:2032`, `:2103`, `:2144`, `:2200`. Rewritten or extended: K4 `:694`,
the fence record `:2353`. Carried: codecs (`:134`, `:178`, `:282`), W1 (`:341`), the gate
(`:402`), K2 (`:500`), K3 (`:636`), P2 (`:940`, `:991`, `:1058`, `:2657`), T2 (`:1273`,
`:1328`), the incarnation (`:1392`), the clock (`:1431`), W2 (`:1464`), early-window blocks
(`:1557`, `:1628`), damage-only rules (`:1690`, `:2238`, `:2297`), paging (`:2407`, `:2435`,
`:2489`), own-obligation rules (`:2540`, `:2596`), drop batches (`:2707`–`:2909`), the
read-through store (`:2962`).

## Existing tests touched

The same files and the same edits as iteration 6; this iteration changed none of them. Each gets
a valid marker by fixture (certified at 0, no restore generation), so the gate is open from
`grace` on. No assertion is weakened. Files:
`crates/custodian/tests/{gc,gc_delete_backstop,gc_telemetry,reconstruction,
segmented_map_reconstruction,segmented_map_repoint,gc_ledger_walk,gc_mark_sweep,staged_repair,
gc_reclaim_intent,staged_protection}.rs`, `crates/server/tests/custodian_gc.rs`,
`multipart_retirement_{drain,marks}.rs`, `multipart_session_terminal.rs`, `restore_reconcile.rs`
(runs the real cleanup after the restore), `crates/dst/tests/custodian.rs` (`open_the_gate`,
`:163`).

One existing leg of the named file is tightened, not weakened:
`j4_a_whole_chunk_namer_blocks_never_drops` (`:1746`) now also requires the `staged-named`
cause, no `unreadable-record` event, and a drop of an unrelated stale mark in the same pass.

## Verification

- **Full gate, the project's runner:** `./engine/xtask.sh ci` (`cargo xtask ci` in the worktree)
  under a timeout: `xtask ci: all checks passed`, exit 0. Log:
  `$PDCA_SCRATCH/pdca-builder-1083-logs/ci-v7.log`.
  - 242 test binaries report `ok`, none `FAILED`.
  - `tests/orphan_identity_cleanup.rs`: 60 passed. `wyrd-custodian` lib: 124 passed.
  - DST tier: `crates/dst/tests/custodian.rs` 56 passed, 1 ignored (the existing known-gap row).
  - `typos`, `lint_docs: OK`, `cargo-machete` clean, `cargo deny` with `advisories ok` on both
    legs, and the statics gate: `no DST-reachable shared mutable global state (ADR-0035)`.
  - `fmt` and `clippy` are steps of that gate. `cargo fmt --all -- --check` and `cargo clippy -p
    wyrd-custodian --all-targets -- -D warnings` are also clean on their own.
- **The gate ran on the tree `patch.diff` was cut from.** The staged diff's SHA-256 taken when the
  gate started (`ci-v7.start.sha`), taken again when it finished (`ci-v7.end.sha`), and
  `patch.diff`'s are the same (`fa0d17d8…1aa7`), and the worktree had no unstaged change at the
  end. Every break-it run and the base-red run ended before the gate started; each restored the
  file it changed, checked with `cmp`.
- **Base red** (the shape of the C4-verify gate): in the worktree I reverse-applied the patch for
  every file but the named test, so the tree was `be363db` plus only
  `crates/custodian/tests/orphan_identity_cleanup.rs`, and ran `cargo test -p wyrd-custodian
  --test orphan_identity_cleanup` under a timeout. It compiles; **59 of 60 legs fail** (`running
  60 tests`, `1 passed; 59 failed`). Log: `…/pdca-builder-1083-logs/base-red-v7.log`.
  - G1 and both G2 legs fail at `assert_kept` with `(0, FragmentId { chunk: 1000 | 2000 | 3000,
    index: 0 }) was reclaimed`: the live gap.
  - D2 passes on the base by construction (nothing runs on the no-fleet arm) and is red under its
    own mutation.
  - I did not run `./engine/scripts/run-verify.sh` myself. It resets and builds in the shared
    `../wyrd-verify` checkout, which is outside the two roots I may write to. The driver runs it
    at Check; the run above is the same two legs inside my worktree.
- **Runner note.** The quick loop while writing tests was `cargo test --locked --offline -p
  wyrd-custodian …`, always under `timeout`. The evidence above is from the project's gate.

## Demonstrated reds (mutations)

- **The brief's list**, re-run on the final production code: a script applied one mutation at a
  time, ran the named legs under a timeout, and restored the file. 34 mutations, 40 runs, **40
  red**, each a failed test of a build that compiled. Results:
  `$PDCA_SCRATCH/pdca-builder-1083-v7/brief-reds.jsonl`. Sample failures: G1 `(0, FragmentId {
  chunk: 1000, index: 0 }) was reclaimed`; D1 `the lap judged the ledger: []`; J5a `finished at
  10015000, certified 10015000`; P3 `inode:400 handed out 2 times`; T2 `no marker for the old
  generation`; K3 `no marker within 5 passes over 12 objects`.
  - This ran before the last unit test (`:2103`, the marker precondition) was added. That test
    is not one of the legs those 40 runs use, and no production line changed afterwards.
  - Under "marker written after an unreadable record → K1", 9 of the 10 `k1_` legs fail. The
    fence-record leg passes under that mutation because a pass that cannot decode the fence
    returns before the `clean` flag is computed. It has its own mutation (R7 in my list), which
    it fails.
- **This iteration's defect, as mutations** (in `final.jsonl`): "count only what was named"
  (iteration 6's behaviour) fails 3 tests; "a faulted pass exports nothing" fails the fault
  test; "a malformed key counted as a block" fails both K4 tests; "one per cause, whatever the
  count" fails 3; "export twice" fails 3.
- **The 73 hand-written breaks:** 72 red, one unreachable (above).
- **K3's namespace assertion** is carried, not re-run, as before: no small edit makes the pass
  count depend on the namespace; the brief pairs K3 with P3 for that class, and P3 is red.

## Refute my own test

- **(a) Genuine red?** Yes.
  - **Base.** With every other file reverted to `be363db` and only the named test file kept, it
    compiles and 59 of 60 legs fail. The gate legs fail on a reclaimed fragment, the live gap.
  - **Previous attempt.** With the counter put back as iteration 6 had it (count only what is
    named), the unit K4 test, the fault test and the file K4 leg fail. The two mutants the
    adversary named each fail a unit test and a file leg.
  - **The brief's mutations:** 40 of 40 runs red.
- **(b) Production path?** Yes.
  - The counter tests read the Prometheus text served by the production `DurabilityTelemetry`,
    fed by the production `tracing` events through the production metrics layer. Nothing reads
    `Diagnostics::counted` in place of the exporter; the internal map is asserted as well, not
    instead.
  - File legs drive `reconcile_step` with the deployed contexts and one `ManualClock`. Writers
    are the production write path, `metadata::unlink`, `commit_overwrite`, `create_session`,
    `complete_upload`, and new this iteration `stage_part` and `commit_part`.
  - Unit tests call the production `run`, `gate_open`, `Reading` readers and `Judged::verdict`
    over real redb. Nothing is re-implemented.
  - The store wrappers only forward. Their writes are the "another writer got in first" records
    (a moved marker, a faulted page), each made through the real store.
- **(c) Fixture includes the fault?** Yes.
  - K4: 40 records for a cap of 16, and the staged-named mark is asserted to be outside the 16
    names, so its cause really is first met after the cap.
  - Fault test: the fault is injected after the 20 records are read, and `run` is asserted to
    answer `Err`.
  - J4 staged side: the short placement is in the stored `part:` and `sidx:` records. J6: the
    short placement is in the stored inode.
  - D3 (new): the fault is the cleanup's own page read of the `seg:` range; the leg asserts the
    armed fault was consumed.
  - R2 (new): each leg asserts the racing writer ran inside the pass (`fired`), and for the part
    commit that the owned entries are gone and the part record is there afterwards.

## Not done / for the human

- **`deferred-findings.json` is untouched.** The carry-forward says these need human judgement
  and are not build work, so I changed nothing for them. Two are about how this patch behaves,
  and they still hold:
  - A reaper refusal still keeps the marker from being written whenever a stale mark is named by
    a staged record, because the drain that retires those records runs only when the reaper does.
    That is at odds with two sentences at `docs/design/architecture/06-runtime-view.md:92` ("a
    refused budget profile pauses multipart retirement and nothing else"; "clears without a
    human once the drain retires that part record") and with
    `crates/custodian/src/reconciliation.rs:203-207`. Whether to change the rule or the wording
    is a design call.
  - The existing GC suites plant a marker by fixture; they do not earn it through the cleanup.
- **A new metric name.** `orphan_identity_malformed_keys` is new this iteration, and
  `orphan_identity_blocks` no longer includes malformed keys. No dashboard or doc in the tree
  names either counter (`grep` over the repo), so nothing else needed to change. If the split is
  not wanted, it is `Cause::blocks` (`:929`) and one branch in `emit_counted` (`:1948`).
- **The docs paragraph says each blocking record "is named to the operator".** With more than 16
  in a pass, the rest are counted, not named. That wording is unchanged since iteration 4 and no
  review has raised it; I left it.
- **T4 Contribution, prior-art search:** unchanged from iteration 6's notes (no earlier or
  rejected attempt found in the real repository; the item is the human's to close).
- **`review-rejected.md` re-anchored and two lines added.** All lines are re-anchored to this
  tree by a script that finds each anchor by its text. Two new lines for the same brief decision
  (no seeded DST, #660) sit on this iteration's new race legs (file `:2918`, `:3087`). Delete
  them if you would rather see such a finding raised.
- **No seeded DST for the cleanup** (#660, declined by the brief), and **the expired-lease arm is
  unchanged** (#1085, declined by the brief). Both carry in-code `deferred:` markers.
- **Drops still do not require the fence bytes** (unchanged since iteration 4): a drop needs the
  judged records' exact bytes and the lap record.
- **No NEEDS-HUMAN external dependency.** Nothing the build or the tests needed was missing.
- **Commit-readiness.** Format, lint, typos and the docs lint are steps of the gate that passed.
  The commit itself needs `--signoff` (the target's DCO check), which is the publisher's step.
  The worktree's index holds the patch staged (`git add -A`); nothing is committed or pushed.
- **Scratch left for the harness to reclaim.** `$PDCA_SCRATCH/pdca-builder-1083-v7/` (the
  break-it scripts and results, the re-anchor script, saved copies of the two source files, a
  spare git index; no build caches) and `$PDCA_SCRATCH/pdca-builder-1083-logs/` (`ci-v7.log`,
  `base-red-v7.log`, the two hash files). I removed nothing: the filesystem rule says the
  harness reclaims its own roots.
