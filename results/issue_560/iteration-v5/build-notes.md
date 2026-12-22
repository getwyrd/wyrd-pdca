# Build notes: issue 560 / buffered-put-lease-keepalive (iteration 5)

**Target.** `getwyrd/wyrd` @ `main` = `6f1e868`. Line numbers below are in the patched tree unless
marked *base*.

**Base check.** `patch.diff` applies cleanly to `6f1e868`. I checked with `git apply --cached
--check` against a scratch index read from `6f1e868`.

**Where this iteration starts.** It starts from the iteration-4 patch, applied unchanged as the base
of this work. The brief's carry-forward block points at `iteration-v4/`, and the round-4 findings
are about that patch, so I read its `patch.diff`, `build-notes.md` and `finding-triage.md`. I read
nothing else from prior cycles.

**What changed against iteration 4.**
- Four tests added to the brief's test file. They close the one blocking finding.
- One doc qualifier, in five places, for an IMPL P3.

The production logic, the window, the gateway wiring, the DST and every other test are unchanged.

## Round-4 carry-forward, point by point

### P0: no test reaches the buffered helpers' commit-instant lease check (#490) (T4 blocking)

**The gap, confirmed.** The finding is real, and its cause is the progress-point clock read
iteration 4 added:

- **Where the clock is read.** For a one-chunk create the helpers read `now_fn` three times:
  - at the chunk's lease (`crates/core/src/write.rs:483`);
  - at its progress point (`write.rs:494`);
  - at the commit (`write.rs:553` plain, `write.rs:625` placed).
- **What the old tests do with that.** `buffered_lease_lapse.rs`'s `stalling_clock`
  (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on its second read. That is
  now the progress point. There the renewal is due, finds the lease lapsed, and returns `Conflict`
  before `commit_create`.
- **What I measured.** I replaced each helper's commit reading. All three `buffered_lease_lapse`
  tests and all six pre-existing `buffered_lease_renewal` tests still pass under every mutant
  below.

**The fix: four companion tests** in `crates/core/tests/buffered_lease_renewal.rs`. This is the
brief's file. `buffered_lease_lapse.rs` stays unmodified, as the brief requires.

- **`commit_instant_clock(commit_at)` (`buffered_lease_renewal.rs:527`).** It reads 0 at the lease
  and at the progress point, then `commit_at` from the third reading on. It counts its readings,
  and it is `Fn + Send + Sync`: an atomic counter, as the brief asks of clock closures.
  - At reading 2 the progress point is at 0, under `renew_at` = TTL/2. So no renewal is due and
    `then` is never called (`write.rs:706-714`).
  - So the commit's reading is the first one at which the lease can be lapsed.
- **`create_committing_at(helper, commit_at, ..)` (`:543`).** One `CHUNK` (one fragment under
  `EcScheme::None`) through `write_new_object`, or through `write_new_object_placed` over the
  one-server topology of `buffered_lease_lapse.rs:105-140`. It runs over real redb and
  `FsChunkStore`: `SlowChunks` with zero step, so it advances no clock and only counts puts.
- **`a_lease_that_lapses_at_the_commit_instant_refuses_the_create` / `…_placed_create`
  (`:672`, `:678`).** The commit reads `TTL`, the sweep's reap boundary
  (`metadata/pending.rs:276`, `lease_expiry_millis <= now_millis`). The test asserts:
  - the outcome is `Conflict`;
  - the clock was read exactly 3 times;
  - the one chunk was written;
  - `resolve` is `None`;
  - exactly one `pending:` entry is left, and its expiry is `TTL`: stamped at 0 and never renewed,
    so the refusal is the commit's and not a renewal's;
  - `sweep_expired_leases(TTL)` reclaims it.
- **`a_commit_just_inside_the_lease_publishes` / `a_placed_commit_…` (`:684`, `:693`).** The commit
  reads `TTL − 1`. The test asserts `Committed`, 3 readings, a byte-identical read-back, and that
  the pending entry is released. This is the expiry−1 boundary the finding asked for.

**Why the test counts readings.** The clock script works only if the commit takes the third
reading. If a later change adds or removes a reading before the commit, the script would quietly
stop testing the commit instant: the defect class that caused this finding. The count makes that
loud instead. The property itself (`Conflict`, nothing published, lease kept) is asserted directly.
The count only checks the test's premise.

**Mutants.** All eight were run. Each was applied by a script to a saved copy of `write.rs` and
restored byte-for-byte (`cmp`). The test files run were `buffered_lease_renewal` (10) and
`buffered_lease_lapse` (3).

| mutant at the commit reading | plain `:553` | placed `:625` | `buffered_lease_lapse` (3) |
|---|---|---|---|
| **MA** `0` (the reviewer's exact mutant: judged at the stamp instant) | killed by `a_lease_that_lapses…_create` (`:605`, `Committed ≠ Conflict`) and `a_commit_just_inside…` (`:652`, 2 readings ≠ 3) | killed by the `_placed` pair, same lines | all pass |
| **MB** `{ let _ = now_fn(); 0 }` (reads, then commits at a stale instant) | killed (`:605`) | killed (`:605`) | all pass |
| **MC** `now_fn() - 1` (commits one ms early) | killed (`:605`) | killed (`:605`) | all pass |
| **MD** `now_fn() + 1` (commits one ms late) | killed by `a_commit_just_inside…` (`:647`) | killed by `a_placed_commit…` (`:647`) | all pass |

The last column is the gap the finding reported. The new legs pin the commit instant exactly, on
both helpers.

### HUMAN P2 items (not build work; carried to sign-off unchanged)

- **Latency cost of the eight-chunk window** (`write.rs:435`). Round 4 measured 75.47 ms before vs
  499.39 ms after, on a 158-chunk, 20 ms-ack fixture.
- **Streaming does not re-check a late renewal.** `write.rs:792` passes `|| now_millis`.
- **Production reach of `wyrd put`.** Both CLI callers pass a frozen clock, so only the gateway's
  `put_object` runs with a moving clock.

The triage marks all three HUMAN. Under "Sign-off items" I say what each costs to change.

### IMPL P3: the liveness doc claim also assumes the renewal lands in time (fixed in this PR)

"Chunks less than half a TTL apart keep every lease live, however long that runs" is true only if
each renewal lands before the earliest lease lapses, since iteration 4 made a late landing fail the
write closed. I added that condition everywhere the claim is stated:

- `crates/core/src/write.rs:16-18` (module doc);
- `write.rs:447-449` (`lease_and_write`);
- `write.rs:652-653` (`InFlightLeases`);
- `crates/server/src/lib.rs:288-290` (`Gateway::put_object`);
- `docs/design/architecture/06-runtime-view.md:22` (§6.1).

These are wording changes only. Fixing it here costs five qualifiers and saves a follow-up issue.

### IMPL P3: the commit's twin, and late writes with no deadline (follow-ups, unchanged)

Both are pre-existing, and both are reasoned in the iteration-4 notes:

- `commit_create` / `live_lease_guards` judge at the commit's pre-read instant (`pending.rs:264-282`).
- Buffered fragment writes carry no deadline (`write.rs`, `put_fragment_at(.., None)` in
  `write_fragments`), so a GC pass that sees a partially landed chunk can retire its entry.

They stay proposed follow-up issues; see "Sign-off items".

## Tests: red → green

The runner is the brief's repro command, bounded by `timeout`: `cargo test -p wyrd-core --test
buffered_lease_renewal`. `engine/scripts/run-verify.sh` needs `patch.diff` inside the bundle, which
is read-only to me.

| test | base `write.rs` (test kept) | patched |
|---|---|---|
| **brief-named** `crates/core/tests/buffered_lease_renewal.rs` (10 tests, base API only) | **10/10 FAIL** | **10/10 ok** |
| ↳ the 6 binding legs (unchanged from iteration 4) | plain `:230` and placed `:266` `Conflict ≠ Committed`; half-TTL `:288` `Conflict ≠ Committed`; stall `:313` puts `8 ≠ 1`; late renewal `:461` puts `8 ≠ 2`; just in time `:490` `Conflict ≠ Committed` | ok |
| ↳ the 4 new commit-instant legs | lapse legs `:605` `Committed ≠ Conflict`; boundary legs `:652` readings `2 ≠ 3` | ok |
| `buffered_lease_lapse.rs` (3), `stream_lease_renewal.rs` (4), `stream_lease_lapse.rs` (5), all **unmodified** (no diff vs `6f1e868`) | ok | ok |
| `write::` lib tests (2), gateway `buffered_put` tests (2: `lib.rs:1619`, `:1656`) | n/a | ok |

**Why the four new legs fail on base.** This is not a #560 property. Base reads its clock twice,
at the stamp and at the commit, so its commit takes this clock's second reading, 0. These legs
guard the patched tree's commit reading; the six binding legs carry the brief's red→green.

**C4-verify.** The added file uses only API that exists at `6f1e868`:

- `write_new_object`, `write_new_object_placed`, `sweep_expired_leases`;
- `read::{resolve, read_path}`, `metadata::decode`, `PendingEntry`, `Topology`;
- the `ChunkStore`/`MetadataStore`/`WriteBatch`/`ScanPage` trait surface.

I confirmed it compiles there by running it against base `write.rs` (the run above).

**Gate.** `./engine/xtask.sh ci` (= `cargo xtask ci` in `$PDCA_WORKTREE`) **exited 0** with "xtask
ci: all checks passed". It ran:

- the prose gates: `typos`, `lint_docs`, and `render_site --check` with its link audit;
- the repo guards;
- `cargo fmt --check`, workspace clippy, build and tests (the brief's file 10/10);
- deny, conformance, statics and deploy-guard;
- the madsim DST tier: clippy plus `network.rs` 12/12.

**Re-run after the last edit.** During that run I reflowed three lines of a comment in
`write.rs:16-20`. The line count did not change, but the edit landed after the gate's early checks.
So I re-ran these on the final tree, and all were clean:

- `cargo fmt --all -- --check`;
- `typos` on the touched files;
- `cargo clippy -p wyrd-core -p wyrd-server --all-targets -- -D warnings`;
- `lint_docs`;
- `buffered_lease_renewal` (10) and `buffered_lease_lapse` (3).

## Refuting my own test (forced)

- **(a) Genuine red? Yes.**
  - With base `write.rs` and the test kept, the brief's file fails 10/10 (table above).
  - Under the reviewer's mutant (commit at 0) and three more commit-instant mutants, the new legs
    fail on each helper. The pre-existing 9 lease-helper tests pass under all of them, which is the
    gap closed.
  - Iteration 4's mutants M1 and M8–M13 target code this iteration does not touch. The tests that
    killed them are unchanged and still pass.
- **(b) Production path? Yes.** Every leg calls `wyrd_core::write::write_new_object` /
  `write_new_object_placed` over real `RedbMetadataStore` and `FsChunkStore`. The wrappers do only
  this:
  - `SlowChunks` advances a counter and delegates (the new legs give it a zero step);
  - the clock closure only scripts readings.
  - The commit is the production `commit_create` → `live_lease_guards` (`pending.rs:264-282`).
- **(c) Fixture includes the fault? Yes.**
  - The lease really is stamped to expire at `TTL`: asserted from the stored entry.
  - The commit really reads `TTL`: asserted by the reading count.
  - The written fragment really exists (one put), so a wrong commit really publishes. Under MA the
    test fails because the object was published.

## Design carried over from iteration 4 (unchanged; current-tree citations)

- **One lease rule, `InFlightLeases`** (`write.rs:671`).
  - Lease each chunk from its own dispatch instant (`lease`, `write.rs:743`).
  - At each progress point, once half a TTL has passed since the last stamp, renew every held lease
    a TTL ahead (`renew_if_due`, `write.rs:706`) through `metadata::renew_pending`, which never
    revives a lapsed or swept lease.
  - A renewal counts only if the write's clock, read again after it lands, is still short of the
    earliest expiry (`write.rs:733`, `lapses_at` maintained at `:737` and `:764`).
- **Buffered paths.** All three run `lease_and_write` (`write.rs:463`), with at most
  `BUFFERED_WRITE_WINDOW` = 8 chunks in flight (`:435`):
  - `write_new_object` (`:526`);
  - `write_new_object_placed` (`:596`);
  - `Gateway::put_object` (`crates/server/src/lib.rs:314`).

  The gateway therefore uses the same code, not a copy.
- **Streaming.** `lease_write_chunk` (`write.rs:779`) uses the same `InFlightLeases`, with its
  behaviour and clock reads unchanged (`:792`).
- **One clock per lifecycle.** All of the above reads are the caller's `now_fn`; the gateway's are
  `now_millis()`. The public signatures of the two helpers are unchanged.
- **Seeded Tier-0 DST** (`crates/dst/tests/network.rs`). It runs the real gRPC D servers, the real
  custodian GC under `Reclaim` beside the write, and a `PacedClock` (`:1106`). Its legs:
  - steady (`:1977`);
  - refused renewal with late server-side writes reclaimable (`:2010`);
  - the renewal/GC brink race (`:2054`) and its 64-seed sweep (`:2065`).

## Sign-off items (for the human; no external dependency is missing)

1. **Window latency** (HUMAN P2): accept the eight-chunk window's latency cost, or tune
   `BUFFERED_WRITE_WINDOW` (`write.rs:435`, one constant).
2. **Streaming re-check** (HUMAN P2). As built, the buffered paths re-check a late renewal and
   streaming does not (`write.rs:792`).
   - Flipping it costs about 7 lines: `lease_write_chunk` takes `&mut now_fn` and passes it as
     `then`; its two call sites change; `stream_lease_renewal.rs:58`'s clock gains one reading.
   - The brief freezes streaming, so either approve that in-PR or file "streaming renewal can land
     after its deadline". I cannot file issues: `gh` has no credentials in this sandbox.
3. **`wyrd put` reach** (HUMAN P2). Both CLI callers pass a frozen clock, so the moving-clock
   buffered path in production is `Gateway::put_object`.
4. **Follow-up issues** (IMPL P3, pre-existing, not introduced here):
   - the commit-time lease guard can apply after expiry (stale pre-read instant,
     `pending.rs:264-282`);
   - late buffered fragment writes with no deadline can outlive a GC pass that retired their entry
     (with #638 write deadlines).
5. **`buffered_lease_lapse.rs`'s header** still describes the helpers' old two-reading clock. Its
   three tests now stop at the progress-point renewal, and the commit-instant coverage lives in the
   four new legs. I left the file unmodified, as the brief requires. A one-paragraph header refresh
   is the human's call.
6. **Prior art**: unchanged since round 3 (no competing or rejected renewal PR).

## Rubric self-review (this iteration's delta)

- **One clock per lifecycle.** No new clock read in production. The test clock is the helpers' own
  `now_fn` seam.
- **Test fidelity / absent entries.** The new legs assert the property directly: no publication, a
  retained lease, sweep reclamation. The reading count checks only the premise, never stands in for
  the property.
- **Docs currency.** No port, API, RPC, CLI flag or persisted field changes in this iteration. The
  §6.1 wording now matches the code's late-renewal rule.
- **`#![forbid(unsafe_code)]`** is still on the test file. No statics, no new crate.
- **Commit-ready.** These checks are clean:
  - `cargo fmt --all -- --check`;
  - `cargo clippy -p wyrd-core -p wyrd-server --all-targets -- -D warnings`;
  - `typos` on every touched file.

## Scratch

The throwaway files were in `$PDCA_SCRATCH/pdca-builder-560-mut`:

- the saved `write.rs`;
- `mutate.py`;
- `ci.log`;
- a scratch git index for the apply check.

They are removed at the end. The worktree holds only the patch. `write.rs` was verified identical
to the saved final copy with `cmp` after every mutant.
