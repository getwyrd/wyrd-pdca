# Build notes — issue 1083 / orphan-identity-cleanup-gate

Withheld from the reviewer. Base: `739c67f` ("pdca-integrate: issue_1019" on `48057b1`); every
`path:line` below is on the patched tree unless it says `base`.

## What the change is

GC's keyed protection (`gc.rs` `judge`, the stamped arm and `retirement_draining`) is gated on a
one-time **orphan-identity cleanup**, as proposal 0016 decision 4 (`0016:1251-1282`) and X111
require. Until the cleanup has certified, and for one grace window after the instant it did, GC
holds every marked fragment, `reclaiming` ones included.

| Piece | Where | What |
|---|---|---|
| The gate | `crates/custodian/src/orphan_identity.rs:317` (`gate`) | Open only when `custodian:orphan-identity:marker` decodes (strict, `Marker::decode` `:254`), names the current restore-fence generation (absent `mpufence` = 0, `read_fence` `:287`, `valid_marker` `:304`), and `now ≥ certified_at + grace`. |
| GC reads it | `crates/custodian/src/gc.rs:497-507`, `:516`, `:581-582` | Once per pass, two keyed reads, after the resume point is recorded (`:496`); the answer rides the `Sweep` (`gate` field); a closed gate is named once per pass (`emit_identity_gate_closed`, `gc.rs:2473-2484`). |
| GC holds | `crates/custodian/src/gc.rs:700-709` | A new first arm of the mark match: `Reclaiming`/`Stamped` while the gate is not `Open` → `skip "orphan-identity-unproven"` + held. The safety gate above it (`:681-695`, referenced/staged protection) is unchanged, and so are the `Unreadable` arm, the expired-lease arm (no mark) and the fragment-less sweep (out of scope, brief). |
| The cleanup | `crates/custodian/src/orphan_identity.rs:819` (`reconcile`), `:854` (`Pass::run`) | One bounded pass of the lap (module doc `:1-124` states the rules). |
| Dispatch | `crates/custodian/src/retirement.rs:602-615` (`run`) | Last in the retirement leg, so it runs on both arms of `reconcile_step`'s dispatch (`reconciliation.rs:184-209`, fleet and record-only) and after the pass's drain steps landed. |
| Module | `crates/custodian/src/lib.rs:27` | `mod orphan_identity;` (private: nothing exported). |
| Widened visibility | `gc.rs:1437` `read_owned_entry`, `gc.rs:1466` `read_part`, `gc.rs:2066` `ORPHAN_KEY_MAX_LEN`, `retirement.rs:1077` `segment_index` | `pub(crate)` only, so the cleanup applies GC's own staged rules and the drain's own segment-key rule instead of copies. |
| Docs | `docs/design/architecture/06-runtime-view.md:84` | One new paragraph in the GC section (§6.7 step 2), after the keyed-lookup paragraph; nothing rewritten. |

### The cleanup, per pass (`orphan_identity.rs`)

- Fixed reads (`:854-869`): fence, marker (a valid marker → `Satisfied`, nothing else read), lap
  record, position record, and — only for a non-canonical position — whether that key is still in
  the ledger (`resume` `:927`).
- Window: one `scan_page` of `orphan:` after the position, ≤ `WINDOW_MARKS = 32` (`:165`); a
  malformed key or undecodable mark is left and named (`read_window` `:990`).
- Classes, source before destination (`advance` `:1024`): staged (`staged` `:1066`: `mpu:` listing
  one session per page, its `sidx:` range, then its `part:` range, each record through
  `StagedSet::read_owned_entry`/`read_part` — GC's own rules), committed (`committed` `:1186`:
  `inode:` pages; a segmented root through its `seg:` range, `segments` `:1260`, checked
  `0..count` like the drain's walk), pending (`pending` `:1330`: `retire:bytes:` pages; a
  segmented generation through its `seg:` range; a session/parts obligation needs its session
  still listed, one keyed read, else it is a record the lap cannot read). Each class is read whole
  for the window before the next begins; a reading the budget stops is stored in the lap record
  and resumed in the same class and at the same cursor.
- Verdicts (`judge_one` `:1491`), with ≥ `READS_PER_JUDGMENT = 5` reserved per mark: mark re-read
  (changed or gone → not judged); `reclaiming` → block if committed/staged/whole names it, else
  left; structured with own obligation present (one keyed read) → block if committed, staged,
  whole or another obligation also names it, else left; otherwise block if staged/whole/
  own-session-staged names it, drop if a committed root or an obligation names it, else left.
- Drop (`drop_mark` `:1529`, `pins` `:1559`): the namer (and its `seg:` record) is read again and
  must still name the position; the batch requires the mark's exact bytes and every pinned
  record's exact bytes. `Conflict` → re-read the mark: still the judged bytes ⇒ unsettled (the lap
  will not certify), otherwise settled by the writer that took it.
- Certify (`certify` `:1646`): one batch requiring the fence bytes as this pass read them and the
  lap/position records as stored, putting the marker and deleting both. Persist (`persist`
  `:1670`): lap + position under the same two preconditions; a lost precondition is left for the
  next pass to read.

### Bounds (stated in code, asserted in tests)

- Reads per pass ≤ `READS_PER_PASS = 256` (`:184`), every page and keyed read counted:
  `FIXED_READS = 5` up front, one per page, one per session-scoped obligation, ≤ 5 reserved per
  judgment (`:198` const-asserts the shape). P3 counts them through the store wrapper.
- Memory per pass: ≤ 32 positions; per position a constant `Evidence` (`:403`) — first staged
  namer, first whole namer, first own-session staged namer, first committed namer, own flag, first
  other namer — however many records name it (P2, unit test `many_namers_of_one_position_keep_one_namer`
  `:2069`). Namer keys capped at `NAMER_KEY_MAX = 192` (`:204`); a longer key is kept only as a
  blocker.
- Lap record ≤ `LAP_VALUE_MAX` (`:211`), const-asserted ≤ `MAX_VALUE_BYTES` (`:221`); a lap that
  would not fit restarts, named.
- Diagnostics ≤ `NAMED_PER_PASS = 16` named events a pass, the rest counted in one
  `orphan-identity-unnamed` event (K4, unit test `diagnostics_are_bounded` `:2111`, 40 unreadable
  records → 16 named, 24 counted).
- Passes to completion (asserted in the new file): K3 marker within 4 passes under a steady
  stream of overwrites + unlinks; iteration-2 cycle converges within 8 passes at half a grace per
  pass; W2 (600 malformed keys, page cap 1) within 4 passes; G2 flat within 20 full passes,
  segmented within 40; J5a within 40.

## Why these choices; what was ruled out

1. **The gate's delay mechanism is the brief's** (marker carries `certified_at_millis`; gate opens
   at `now ≥ certified_at + grace`), read from `ReconstructionContext::clock` at certification
   (`orphan_identity.rs:1654`) and compared with GC's `now_millis` (`gc.rs:504`): in the deployed
   loop both read the same clock (`crates/server/src/custodian.rs:790`, `:915`), ADR-0009.
2. **Committed maps are not read through the shared resolver.** The brief's Design says "through
   the shared resolver", but its P1 and *Reading across passes* require paging past the scan cap
   and resuming mid-class. `metadata::resolve_chunk_map` reads a segmented root's whole group
   range in one call (up to `MAX_ROOT_SEGMENTS` segment pages) and cannot stop part-way, so one
   large root could exceed the 256-read pass bound or force a non-resumable read. The walk reads
   the same `seg:` range a page at a time and holds it to the resolver's structure (every key one
   of the group's segment keys, indices exactly `0..count`), as the drain's segmented step does
   (`retirement.rs:1077` `segment_index`, reused). Flat maps are the record's own list, as the
   resolver returns them. Cost of the alternative: unbounded per-root reads; of this choice:
   `segments` is ~60 lines (`orphan_identity.rs:1260-1322`).
3. **Own-session exemption (deviation from the literal J6/"staged ⇒ block" wording).** A drain of
   a session-scoped obligation marks a position in one batch and deletes the staged record that
   named it in a later batch (`retirement.rs`, the marking steps). So mid-drain, a mark of the
   session's own token sits over its own session's staged record. Taken literally, "staged names
   it ⇒ block" would block every in-progress session drain, and the existing session-terminal
   suites went `Blocked` until the drain finished. The exemption (`Evidence::own_staged` `:413`,
   `note_staged` `:1141`) treats that record as the own obligation's naming **only while the own
   obligation is present**; once the obligation is gone the same evidence blocks like any staged
   namer (`judge_one`, `ev.own_staged.is_some()` in the block condition). Another session's staged
   record still blocks (J6 staged case). Cost: one `Option<Vec<u8>>` per position.
4. **A non-canonical stored position is accepted only if it is still in the ledger and ≤
   `LEDGER_KEY_MAX_LEN = 10_000`.** W2 needs the walk to move past malformed keys longer than
   `ORPHAN_KEY_MAX_LEN` (73); GC's own `is_resumable_cursor` (`gc.rs:2068-2074`) accepts any
   `orphan:`-prefixed key ≤ 73 bytes, which W1 shows is too weak for this walk (`orphan:~` would
   skip every real mark). Presence is the stronger check; it costs one keyed read on a pass that
   resumes from a malformed key (counted in `FIXED_READS`). A canonical key past real marks is not
   detected (out of scope, brief; said in the module doc and the docs paragraph). A stored window
   must lie after the stored position, or the lap restarts (`resume` `:966-974`).
5. **Run in the record-only arm too.** `retirement::run` is shared by both arms, so the reaper's
   operator one-shot (`--reap-abandoned-uploads`) also advances the lap. That's ≤ 256 reads per
   one-shot pass; with a valid marker, 2 reads. Restricting it to the fleet arm would need a flag
   threaded through `run` (`reconcile` and `reconcile_record_only` both build a `Drain`), about 6
   lines, and would leave a record-only deployment never certifying. Not done.
6. **Session-scoped obligations whose session is gone are "unreadable".** A `{session}`/`{parts}`
   obligation names positions only through its session's staged records, which the staged class
   reads via the `mpu:` listing. If the session record is gone the lap cannot enumerate those
   positions, so the reference set is incomplete and the lap won't certify (one keyed read per
   such obligation, `pending` `:1368-1385`). Ruled out: treating it as naming nothing, which would
   certify over positions it may name.
7. **The lap record is binary** (magic `oil\x01`, `LAP_MAGIC` `:500`), decoded strictly with a
   re-encode identity check (ADR-0045); round-trip unit test `a_lap_round_trips_byte_for_byte_and_refuses_what_it_did_not_write`
   (`:1997`). The marker has a canonical text spelling with the same identity check (unit test
   `the_marker_round_trips_and_refuses_every_other_spelling` `:1972`).
8. **Commit outcomes.** Drop `Conflict` → re-read (above); any store `Err`, including a
   `CommitUnknownResult`, fails the pass via `?` before it writes anything of its lap. That's safe
   because every write is pinned: an unknown drop is re-judged by the next lap from the mark as
   it then is; an unknown certify either landed (valid marker) or didn't (the next pass reads the
   lap records as they are and continues); an unknown persist leaves the lap records either as
   they were or as written, and both pass `resume`.

## The test — `crates/custodian/tests/orphan_identity_cleanup.rs` (new, 29 tests)

Every pass goes through `reconcile_step` with the deployed contexts (reconstruction context,
`Tombstone::Retain`, as `custodian.rs:790`; GC context as `:915`), over
`RedbMetadataStore::in_memory()` (`with_scan_cap(n)` for R2-capped, W1, W2, P1) behind a wrapper.
Objects come from `write_new_object`, `commit_overwrite`, `md::unlink`, `complete_upload`;
restores from `reconcile_after_restore`. The file uses only the base's public API and reaches the
new records by key bytes (`custodian:orphan-identity:{marker,position,lap}`), so it compiles on
the base.

The wrapper (`Store`) taps the cleanup's reads (from its first read, the `mpufence` get, to the
step's end; the cleanup runs last in the step), and can: hide `retire:` ledger pages from the
drain walk (drain held off); run a production writer just before the cleanup's first scan of a
class prefix after its window read (R2), or just before a drop commits (R); make drops lose (P3);
fail the n-th read (K2). The fleet double records the clock reading at each fragment deletion, so
every "never before X" is checked against the instant GC actually deleted the fragment.

Leg map: G1 `g1_…`; G2 flat/segmented `g2_…` ×2; G3 `g3_…`; J1 flat/segmented `j1_…` ×2; J2 `j2_…`
(flat + segmented); J3 a/b/c `j3_a_staged_namer_…` + J3a sidx `j3a_…`; J4 `j4_…` (wrong-length
committed placement; undecodable `sidx:` value under a parsable key, beside a trusted committed
namer); J5 `j5_a_reclaiming_mark_under_a_reference_blocks` (committed/staged/untrusted) +
`j5_a_reclaiming_mark_under_an_obligation_or_nothing_…`; J5a `j5a_…` (flat + segmented);
iteration-2 `j5_the_iteration_two_cycle_…`; J6 `j6_a_drain_mark_under_its_own_obligation_is_left` +
`j6_a_drain_mark_also_named_elsewhere_blocks` (committed/staged/another obligation, each then
superseded and GC'd before the drain); J7 `j7_…`; J8 `j8_…`; R `r_…` (unlink/overwrite/Complete);
R2 `r2_a_reference_moving_during_a_pass_…` (5 runs: `mpu:`, `sidx:`, `part:` → dropped; `inode:`,
`retire:bytes:` → blocked) + `r2_between_passes_…` (page cap 1; fillers sized from a probe pass so
the first pass's budget ends exactly before staged / between staged and committed / committed
and pending / pending and judgments, each checked against the next pass's first budgeted read);
K1 `k1_…` (inode, `seg:`, `part:`, `sidx:`, obligation); K2 `k2_…`; K3 `k3_…`; W1 `w1_…` (5
positions); W2 `w2_…`; P1 `p1_…` (cap 4); P3 `p3_…`; T `t_…`. K4 and P2 are inline unit tests
(they need the module's types), as the brief allows.

### Red → green

- **Base red (C4-verify shape).** Every modified file reverted to `739c67f`,
  `orphan_identity.rs` removed, the new test kept: the file compiles and **all 29 tests fail**.
  G1, G2 flat and G2 segmented fail with `(0, FragmentId { chunk: 1000000, index: 0 }) was
  reclaimed`: the gap itself (GC reclaims the stale-marked fragment on the base, `gc.rs:702`,
  `:768-774` base).
- **Green** on the fix: 29/29.
- **Demonstrated reds** (one mutation each of `orphan_identity.rs`, applied to the fixed tree,
  leg run, restored; all red):

| # | Mutation | Leg | Red on |
|---|---|---|---|
| 1 | gate `None => Gate::Open` (open with no marker) | G1 | `… was reclaimed` |
| 2 | staged namer removed from the block condition | J3 (`j3_…`, `j3a_…`) | J3a: marker written (`no marker` assert) |
| 3 | whole-chunk namer removed from the block condition | J4 | marker written |
| 4 | `reclaiming` blocks only on staged/whole, not committed | J5 | committed case: marker written |
| 5 | own-obligation block on `referenced` only (no "another obligation") | J6 | another-obligation case: marker written |
| 6 | drop requires only the mark's bytes (namer pins filtered out) | R | `complete: the drop lost` — left `Some("inode:170")` |
| 7 | `unreadable` does not taint the lap | K1 | pass `Satisfied` (marker) where `Blocked` expected |
| 8 | any `orphan:`-prefixed position accepted | W1 | `orphan:~`: no `unusable-position` restart |
| 9 | position advanced to the last judged mark, not the window's last key | W2 | `pass 2: the position did not move` |
| 10 | `spend` always succeeds | P3 | `pass 0: 380 reads` |
| 11 | marker read without its generation | T | `… was reclaimed` after the restore |
| 12 | gate's grace term zeroed (`0 * grace`) | J5a | `finished at 10010000, before 10010000 + grace` |
| 13 | committed class read before staged (start + transitions) | R2 | within-pass and between-passes: `mpu:`/boundary 0 not dropped (leave over a torn reading) |
| 14 | block only when staged and **not** committed | J3b | J3b: dropped under `inode:100`, marker written |

  (Process note: the first mutation run restored the fixed sources from a tar archive, which
  kept their old mtimes, so cargo reused the base build and every "red" was a base red. Caught
  because the reasons were wrong: no tapped reads, no events. Re-ran after `touch`; the table is
  the re-run. Mutations 6, 11 and 12 were re-spelled to compile under the workspace's deny-warnings
  lints; same semantics.)

### Refute my own test

- **(a) Genuine red?** Yes. With the fix reverted (all modified files at `739c67f`, module
  removed) the file compiles and all 29 tests fail, G1/G2 with "was reclaimed"; each of the 14
  required mutations turns its leg red for the named reason (table above).
- **(b) Production path?** Yes. Every pass is `wyrd_custodian::reconcile_step` with the deployed
  contexts; the gate is read inside `gc::reconcile` and the cleanup runs inside
  `retirement::run`. Objects are written/overwritten/unlinked/published/superseded by the
  production functions, and restore is `reconcile_after_restore`. The store is the real redb
  backend; the wrapper only observes reads, delays commits behind a production writer, or turns a
  drop commit into `Conflict` (P3, which the backend itself returns for a moved precondition).
  The one stand-in is "drain held off": `retire:` pages hidden from the drain walk, so a
  production obligation stays pending while the cleanup reads it. The cleanup's own
  `retire:bytes:` reads are not hidden.
- **(c) Fixture includes the fault?** Yes. G2 plants the stale mark on a fragment of the prior
  and supersedes it with the real Complete, which marks nothing (the live gap); the base reclaims
  it. R/R2 run the racing writer inside the cleanup's pass at the exact read/commit points; K1
  plants each unreadable record type; W1/W2 plant the bad positions and malformed keys; T runs
  the real post-restore pass over a store holding a marker.

## Existing tests touched (marker planted, never a weakened gate)

Each plants `{"generation":0,"certified_at_millis":0}` at `custodian:orphan-identity:marker`, or
lets the cleanup certify, so GC judges marks as on the base from one grace window after 0. All
their clocks are already far past 0 + grace, so their timing is unchanged.

- `crates/custodian/src/reaper/tests.rs` — `a_record_only_step_holds_what_only_a_fleet_listing_could_retire`.
- `crates/custodian/tests/gc.rs` — helper `certified`; `honours_the_reader_safe_grace_window`,
  `reclaims_expired_lease_byte_and_orphan_through_reconcile_step` (and via `commit_reference` callers).
- `gc_delete_backstop.rs` — helper `certified`; `delete_orphans_fragment_reclaimed_by_gc_from_the_placed_dserver`,
  `overwrite_orphans_prior_fragments_reclaimed_by_gc_but_keeps_the_current`.
- `gc_ledger_walk.rs` — helpers `seed_certified`, `seed_mark`, `pass` (every test in the file).
- `gc_mark_sweep.rs` — `b3_a_listed_position_is_the_reclaims_not_the_sweeps`.
- `gc_reclaim_intent.rs` — the store's `new` starts certified (every test in the file).
- `gc_telemetry.rs` — `emits_gc_actions_on_the_durability_seam`.
- `multipart_retirement_drain.rs` — helper `pass_over` (marker planted unlogged, so the drain's
  read/commit bounds asserted there stay the drain's own).
- `multipart_retirement_marks.rs`, `multipart_session_terminal.rs` — `Rig::new` (every test).
- `restore_reconcile.rs` — `after_the_pass_gc_reclaims_the_stranded_fragment`,
  `without_the_pass_a_stranded_fragment_leaks_forever`.
- `segmented_map_reconstruction.rs` — `the_committed_namespace_is_read_once_per_pass`.
- `segmented_map_repoint.rs` — the store set-up (marker planted so "nothing written" is the move's own).
- `staged_protection.rs` — helpers `certified`, `elect`, `gc_pass`;
  `scrub_and_reconstruction_settle_after_a_published_chunk_is_moved`.
- `staged_repair.rs` — `a_chunk_two_parts_name_is_repaired_against_the_first` (a comment corrected
  after a debug run: the mark it counts is on the position the move vacated).
- `crates/dst/tests/support/mod.rs` — new builder `seeded(key, value)` (a record the run starts
  with, no simulated hop); `crates/dst/tests/custodian.rs` — `certified` + `adoption_races_gc`,
  `drain_races_gc`, `gc_walk_under_a_concurrent_unlink`, `staged_handoffs_under` seed it.
- `crates/server/tests/custodian_gc.rs` — helper `certified`;
  `deployed_role_defers_gc_and_preserves_a_skipped_servers_evidence`,
  `deployed_role_reclaims_at_the_exact_grace_boundary`,
  `deployed_role_reclaims_orphaned_bytes_after_grace_elapses`.
- `crates/server/tests/multipart_operator_abort.rs` — `abort_fences_an_open_session_and_the_one_shot_tears_it_down`.
- `crates/server/tests/multipart_reaper.rs` — helper `certified`;
  `idle_arm_never_reaps_a_progressing_upload`,
  `what_only_a_fleet_listing_could_retire_is_held_and_fails_the_one_shot`.

## Self-review against the target's rubric (`AGENTS.md`, *Review rubric & protocol*)

- One clock per lifecycle: the marker's instant and GC's comparison read the loop's one clock
  (point 1 above); no wall-clock read added.
- Narrow seams: one private module; GC gains one keyed-read pair and one arm; widened items are
  `pub(crate)`.
- Decode-time validation: marker and lap are strict, with re-encode identity; a stored position is
  validated before it reaches a backend as a cursor.
- No DST-reachable global mutable state: none added.
- Docs currency: the persisted records are new, so `06-runtime-view.md` gains a paragraph; module
  doc has the records table (key, value, writer, deleter, which scans see it — none of the
  reference-set scans; `orphan_identity.rs:104-124`). A misplaced doc comment from my own `gc.rs`
  insertion (the new emitter had landed between `emit_skip`'s doc and `emit_skip`, so `emit_skip`
  lost its doc) was found in self-review and fixed (`gc.rs:2473-2488`).
- Serialization identity: round-trip unit tests for marker and lap.
- Absent entries: absent fence = generation 0 (stated); absent marker → gate closed, named; lap
  without position, position without lap, unreadable lap → named restart.
- Transactions: point 8.
- Await discipline: every await is a store call, bounded by the implementation's own deadline,
  as for every other custodian read (#508/#636).
- Test fidelity: real backend, production writers, deployed dispatch. **Seeded Tier-0 DST for the
  cleanup is out of scope per the brief** (#660); the existing DST custodian campaign runs with the
  cleanup in its reconstruction steps (marker seeded) and stays green.

## Gates run locally

- `cargo xtask ci` on the patched worktree — typos, docs lint + `render_site --check`, the
  gitlink/unsafe/blackbox guards, `cargo fmt --all -- --check`, `cargo clippy --workspace
  --exclude wyrd-dst --all-targets`, build, `cargo test --workspace --exclude wyrd-dst`,
  cargo-machete, the three cargo-deny checks (advisories ok on the pinned database), conformance
  vectors, the statics and deploy guards, `cargo clippy -p wyrd-dst --all-targets` and `cargo test
  -p wyrd-dst` under `--cfg madsim`: **"xtask ci: all checks passed", exit 0.**
- After that run two comment-only edits were made (the `gc.rs` emitter moved above `emit_skip`'s
  doc comment; one doc line of `r2_between_passes_…`). Re-checked after them:
  `cargo fmt --all -- --check` clean, `cargo clippy -p wyrd-custodian --all-targets` clean,
  `cargo test -p wyrd-custodian` 37/37 binaries ok, `typos` clean on the touched files.
- `engine/scripts/run-verify.sh --classify patch.diff` → `ADDED_TEST
  crates/custodian/tests/orphan_identity_cleanup.rs` (+ `CRATE crates/custodian`, `crates/dst`,
  `crates/server`), as the brief's dry run expects.
- `git apply --cached --check patch.diff` against a throwaway index of `739c67f`: applies cleanly.
- Pre-commit (gitleaks, no machine-local files): the patch adds source, tests and one docs
  paragraph only; no credentials, no local paths, no `.claude/` or editor files.

No external dependency beyond the brief's list was needed; `cmake` (the `host-tikv` row) was not
exercised here.

## Scratch left for the harness

My own scratch dirs under `$PDCA_SCRATCH` (`/var/tmp/pdca/wyrd-pdca-0b1bd2ee/issue_1083/`); the
sandbox refused `rm -rf`, so they are left for the harness sweep: `pdca-builder-1083-dst-target`
(3.1 GB, the madsim clippy/test target), `pdca-builder-1083-fix` (2.5 MB, pre-revert copies),
`pdca-builder-1083-ci`, `-mut`, `-tools`, `-apply` (< 300 KB each). `wyrd-docs-build-*` there is
`cargo xtask ci`'s own render output. Nothing was written outside the worktree, the bundle and
`$PDCA_SCRATCH`.
