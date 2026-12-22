# Build notes: issue 560 / buffered-put-lease-keepalive (iteration 6)

**Target.** `getwyrd/wyrd` @ `main` = `6f1e868`. Line numbers below are in the patched tree unless
marked *base*. Files that this patch does not touch (`crates/custodian/src/gc.rs`,
`crates/core/src/metadata/pending.rs`, `crates/traits/src/lib.rs`) have the same lines on base.

**Where this iteration starts.** It starts from the iteration-5 patch, applied unchanged to `6f1e868`
(`git apply` was clean). The brief's carry-forward block points at `iteration-v5/`, so I read its
`patch.diff`, `build-notes.md`, `finding-triage.md`, the three `check-advisory-*.md` reviews and the
T4 log. I read nothing else from prior cycles.

**Summary of the change against iteration 5.**
- **Production.** One behaviour change, 3 lines. A refused or late renewal in `lease_and_write` now
  waits out the chunks already in flight instead of dropping them (`crates/core/src/write.rs:502-504`).
  The rest is doc wording.
- **Tests.**
  - The stop is now pinned on a 3-window object.
  - The wait-out is pinned in every test file.
  - The placed and gateway early returns now have binding tests.
  - The DST gate leg runs GC through staggered per-fragment landings, and states exactly what is
    left over.
- **Docs and comments.** The overclaiming wording is corrected, and the two CLI comments are updated.

---

## Round-5 carry-forward, point by point

### P0 (the T4 blocker): GC through staggered late landings

The finding is at `crates/dst/tests/network.rs:1720` in v5. That test stopped GC at 1.5 TTL and
published each parked chunk's fragments together. So it excluded the race the T4 reviewers named: GC
reclaims a chunk's early fragments and retires its `pending:` entry, and then the rest land.

**What I found when I built the interleaving they asked for.** I built it, and it shows a
pre-existing custodian gap, exactly as the round-5 adversary predicted.

How GC handles an expired lease:
- GC retires an expired chunk's `pending:` entry once it has reclaimed every fragment of that chunk
  its listing found (`crates/custodian/src/gc.rs:606-616`, `reclaimed()` at `:1255-1259`).
- A fragment that lands after that listing has neither a lease nor a mark, so GC keeps it forever
  (`gc.rs:889`, `None => self.held(..)`).

I measured it with a temporary probe on the new gate leg (since removed):
- **3,123 fragments** stranded across the 50 seeds `xtask dst` runs.
- That is about **62 of the 72 parked fragments per run** (8 parked chunks × 9 RS(6,3) fragments).

**Why the write cannot close it.** This race is GC's, not the write path's:
1. **It needs a stall, which the brief puts out of scope.** It needs a chunk whose own fragment writes
   outlast its lease. A chunk's lease expiry is always at least its last stamp plus the TTL
   (`InFlightLeases::lease` / `renew_if_due`). GC only retires an entry it reads as expired at pass
   start (`gc.rs:2014`). So a fragment that lands after the retiring pass's listing landed at least a
   TTL after its chunk was last stamped. That is a stall the write fails closed on, and it falls
   inside the brief's out-of-scope case ("a single chunk whose own fragment writes take TTL/2 or
   longer").
2. **`main` already has it, and worse.** `main`'s buffered PUT leaves *every* data phase longer than a
   TTL with fragments landing past their leases. A crashed writer does the same.
3. **The fix is in the custodian sweep, which the brief puts out of scope** ("out of scope: … the
   custodian sweep"). It needs a late-write bound on GC retiring a `pending:` entry, as
   `LATE_WRITE_DEADLINE_MILLIS` bounds sweeping an orphan mark (`gc.rs:303`). That bound is only
   sound for writers that carry a D-server write deadline. The ordinary write path writes with
   `None` by design (`crates/traits/src/lib.rs:1143-1146`).

**Write-side fixes I tried on paper and rejected, with their concrete cost:**
- **(i) Delete our own acked fragments after a refusal, keep the entries.**
  - GC only retires an entry for a chunk whose bytes it reclaimed in that same pass
    (`gc.rs:613-616`, `:1255-1259`).
  - So every refused PUT would leave up to `BUFFERED_WRITE_WINDOW` = 8 fragment-less `pending:`
    entries that GC never retires.
  - That trades a byte leak, which only happens if GC interleaves, for a metadata leak on *every*
    stalled write.
- **(ii) Delete the fragments, then release the entries.**
  - This breaks the frozen `crates/core/tests/buffered_lease_lapse.rs:99-103` ("a refused commit must
    NOT release the pending ledger"). Its single-chunk stall now stops in `lease_and_write`.
  - The brief requires that file to pass unmodified.
- **(iii) Delete only fragments whose entry GC already retired.**
  - The writer checks after the drain. A GC pass that listed before a landing but has not yet
    committed its retirement still strands the late fragment.
  - That narrows the gap but does not close it, and it adds a new destructive path to the write.
- **(iv) Carry a write deadline on the buffered paths.**
  - The deadline would have to come from the caller's `now_fn`. The CLI passes `|| 0`
    (`crates/server/src/cli/store.rs:197`), so its deadline would be 60 000 ms past the epoch.
  - Every D server would refuse every write. The public signatures cannot change either (brief,
    Scope).

**What I did instead:**
1. **Removed the cause the security review tied to this patch.** That was "the new return-and-drop
   path … accepted remote writes can continue after cancellation".
   - `lease_and_write` now **waits out the chunks in flight** on a refusal or a late renewal
     (`write.rs:502-504`), instead of dropping them.
   - When it returns, no write it started is still running. That is the end-of-write property the
     buffered paths had before #560, and the one the streaming path has: nothing is in flight
     between its chunks.
   - Cost: 3 lines.
   - On a real async store every write in the window was already sent when the renewal ran, because
     `FuturesUnordered` polls each pushed future before any completes. So the wait sends nothing new,
     and lasts at most as long as the slowest in-flight write, as on base.
   - The error path keeps `write_fragments`'s drop-on-first-error (`written?`), unchanged from base.
2. **Rewrote the gate leg** (`a_stalled_put_waits_out_its_writes_and_fails_closed_beside_gc`,
   `network.rs:2049`) to the reviewers' specification:
   - Each parked fragment publishes at its own seed-chosen instant across half a TTL (`Pace::Gate`,
     `network.rs:1130`).
   - GC is never stopped. It starts a pass every `GATE_GC_EVERY` = 50 ms across the landings
     (`network.rs:1101`, `GcPlan` `:1591`).
   - It asserts:
     - `Conflict`;
     - no chunk dispatched past the window;
     - `(outstanding, late) == (0, 0)`: nothing in flight or landing after the PUT answered
       (`:2072`);
     - a GC pass started between two landings of one chunk's fragments (`:2078`). This proves the
       interleaving is reached on every seed.
   - `paced_put` asserts every common invariant under that race: no revival, no publication over a
     retired lease or after a late renewal, and nothing published.
   - After a final GC pass, `paced_put` asserts that **no lease is left**, and that **every leftover
     fragment is one GC could not see**: its chunk's lease was retired by GC, and the fragment landed
     at or after the last expiry the write gave that lease (`network.rs:1933-1958`, expiries
     recorded by the `Ledger`, `:1380`).
   - That leftover check binds a stamping or renewal bug: a fragment landing while its lease was
     live and then left behind fails it.
   - The doc on `paced_put` (`network.rs:1701-1712`) states the gap and why it is GC's.
3. **Corrected the claims to match.** The v5 claims "the lease left behind is what lets GC reclaim
   it" (06-runtime-view.md) and "still evidenced by its chunk's lease" (network.rs) are gone. §6.1
   now says plainly that `pending:` entries have no late-write bound yet.

**Why this is a decline, not a fix.** The rubric's reviewer protocol says "a real finding outside the
PR's stated scope gets a decline-with-issue-reference". I could not file the issue:
- `gh` has no credentials in this sandbox.
- A read-only, unauthenticated tracker search found no existing issue for this gap. #557 is a
  different GC-ordering race (bytes reclaimed before the ledger is retired, against a commit). #723 is
  reconstruction/rebalance.

So this is sign-off item 1 below.

### P1: the placed helper's and the gateway's early returns were untested (fixed)

**Placed helper.** The late-renewal test now runs through both helpers
(`assert_late_renewal_stops_the_create`, `buffered_lease_renewal.rs:508`). The placed leg is
`a_renewal_that_lands_at_the_deadline_stops_the_placed_write` (`:560`).
- The fixture freezes the backend once the renewal has come due (`SlowChunks::slow`,
  `backends_slow_for`, `:157`). So the chunks in flight finish instantly, and the late batch leaves
  every lease live past the clock. The test asserts that premise (`:534-543`): a commit there would
  pass the lease guard.
- Why this matters. With slow drained writes, the leases would lapse during the wait, and the commit
  guard would refuse on its own. Then the early return would be untestable, which is the gap the
  adversary found.

**Gateway.** New test `a_buffered_put_whose_renewal_lands_past_its_deadline_does_not_commit`
(`crates/server/src/lib.rs:1762`).
- It uses a `MetadataStore` wrapper (`LateRenewal`, `:1705`) that holds the first renewal batch for
  0.6 TTL of real time, with TTL = 2 s.
- It asserts:
  - `GatewayError::Conflict`;
  - the renewal *applied*, late, rather than being refused;
  - all 8 chunks were written;
  - `resolve` is `None`;
  - 8 leases are left.
- Every timing margin is 800 ms, and a real sleep never ends early.

**`slow_gateway_over` (`lib.rs:1607`).** This makes the existing helper generic over the metadata
store. Nothing else changed.

### P2: the docs claimed a late fragment stays covered by its lease (fixed)

- **`docs/design/architecture/06-runtime-view.md:22`.**
  - "abandons the writes still in flight … the lease left behind is what lets GC reclaim it" is
    replaced by "waits out the writes already in flight".
  - It also gains an accurate sentence on the GC gap, placed after the liveness sentence so the
    "therefore" still reads correctly.
- **`write.rs:455-468`.** The `lease_and_write` doc.
- **`lib.rs:292-294`** (gateway doc) **and the `put_object` comment `:309-315`.** The comment now
  also names the late-renewal stop.
- **`network.rs`.** The `PacedDServer` doc no longer says the PUT abandons writes. The
  `paced_put`/gate docs are rewritten.

### P3: the CLI comments (fixed)

`crates/server/src/cli/store.rs:191` and `crates/server/src/cli/put_get.rs:118` now say that every
clock read (each chunk's lease, each completed chunk, the commit) returns the fixed zero, so no
renewal ever comes due.

### P3: the commit-instant tests are red on base only because of their clock script, and `reads == 3` is brittle (left as is, on purpose)

- These four legs (`buffered_lease_renewal.rs:754-775`) guard the patched tree's commit instant.
  They are **not** #560 red→green evidence.
- The `reads == 3` assertion only checks the test's premise. If a future change adds a clock read
  before the commit, the clock script would silently stop testing the commit instant, and this
  assertion is what makes that fail loudly.
- No count-free premise check exists:
  - nothing reaches the store between the progress-point reading and the commit reading of a
    one-chunk create;
  - the commit's `now_fn()` is evaluated before `commit_create` runs;
  - so the two readings cannot be told apart.

The triage lists this as a proposed follow-up issue, not build work.

### HUMAN items from round 5: not build work, carried to sign-off unchanged

The window latency, the streaming re-check and `wyrd put` reach are in "Sign-off items" below.

---

## Tests: red → green

The runner is the brief's repro command, bounded by `timeout`:
`cargo test -p wyrd-core --test buffered_lease_renewal`. `engine/scripts/run-verify.sh` reads
`patch.diff` from the bundle, which is read-only to me.

| test | base `write.rs`, test kept | patched |
|---|---|---|
| **brief-named** `crates/core/tests/buffered_lease_renewal.rs` (11 tests, base API only) | **11/11 FAIL** | **11/11 ok** |
| ↳ success criterion, plain `slow_buffered_create_that_keeps_progressing_commits` | `:248` `Conflict ≠ Committed` | ok |
| ↳ success criterion, placed `slow_buffered_placed_create_that_keeps_progressing_commits` | `:284` `Conflict ≠ Committed` | ok |
| ↳ half-TTL bound, late-renewal-in-time | `:306`, `:572` `Conflict ≠ Committed` | ok |
| ↳ stall stops (24 chunks) | `:334`: 24 of 24 written | ok |
| ↳ late renewal, plain and placed | `:512` `Committed ≠ Conflict` | ok |
| ↳ commit-instant guards (4; see P3 above, not #560 evidence) | `:687`, `:734` | ok |
| `buffered_lease_lapse.rs` (3), `stream_lease_renewal.rs` (4), `stream_lease_lapse.rs` (5), all **unmodified** | ok | ok |
| `write::tests` (2), gateway `buffered_put` (3) | n/a | ok |
| `wyrd-dst --test network` under `--cfg madsim`, `MADSIM_TEST_NUM=50` | n/a | **12/12 ok** (6.3 s) |

**C4-verify compatibility.** The brief's file uses only API that exists at `6f1e868`. The run above
compiled it against base `write.rs`. It names no `BUFFERED_WRITE_WINDOW`: the stall leg uses a literal
24-chunk object and asserts `puts < 24`.

## Refuting my own tests (forced)

- **(a) Genuine red? Yes.**
  - With base `write.rs` and the test kept, the brief's file fails 11/11 (table above).
  - I also ran five mutants of the production code, each applied by a script to a saved copy and
    restored byte for byte (`cmp`):

| mutant | killed by |
|---|---|
| **drop**: no wait-out, return at once (`write.rs:502-504`) | `write::tests` `write.rs:1142` (1 written ≠ 8); stall `buffered_lease_renewal.rs:351` (leased 8 ≠ written 1); late renewal plain and placed `:522`; gateway stall `lib.rs:1682`; gateway late `lib.rs:1791`; **DST gate `network.rs:2071`, `(13, 13) ≠ (0, 0)`** |
| **nostop**: ignore a refused or late renewal | `write.rs:1104` (the write ran on and committed with leases under half a TTL); stall `:334` (24 written); late renewal plain and placed `:512` (`Committed`) |
| **plain** `let _ = lease_and_write(..)` (`write.rs:550`) | `a_renewal_that_lands_at_the_deadline_stops_the_write` `:512` |
| **placed** `let _ = lease_and_write(..)` (`write.rs:622`) — round-5 P1 | `…_stops_the_placed_write` `:512` |
| **gateway** `let _ = write::lease_and_write(..)` (`lib.rs:316`) — round-5 P1 | `a_buffered_put_whose_renewal_lands_past_its_deadline_does_not_commit` `lib.rs:1781` (`expect_err`: the mutant published) |

  The frozen `buffered_lease_lapse` (3/3) passes under every mutant: each test is a single-chunk
  create.

- **(b) Production path? Yes.** Every test drives production code:
  - `wyrd_core::write::write_new_object` / `write_new_object_placed` over real `RedbMetadataStore`
    and `FsChunkStore`;
  - `Gateway::put_object` on the gateway's own wall clock;
  - in DST, the real gRPC `FanoutChunkStore` and D-server service, and the real fenced custodian
    `reconcile_step` under `ExpiredPendingPolicy::Reclaim`.

  The wrappers only advance a clock, count, delay a renewal batch, or schedule a publication.

- **(c) Fixture includes the fault? Yes.**
  - The stall is real: parked writes publish past the leases.
  - The late renewal really applies late: the premise is asserted (`buffered_lease_renewal.rs:534-543`,
    `lib.rs:1787`).
  - GC really runs through the landings: `gc_between_landings` is asserted per seed.
  - The probe shows GC really strands fragments on this fixture, so the leftover check meets real
    leftovers.

## Gate and commit-readiness

- **Gate.** `./engine/xtask.sh ci` (= `cargo xtask ci` in `$PDCA_WORKTREE`): **exit 0, "xtask ci: all checks passed"**
  on the final tree. It covers fmt, clippy, build, the workspace tests (the brief's file 11/11), deny, conformance, statics, deploy-guard, the prose gates and the madsim DST tier (`network.rs` 12/12, 50 seeds).
- **Formatting and lint.** `cargo fmt --all` was run. `cargo clippy -p wyrd-core -p wyrd-server
  --all-targets -- -D warnings` is clean, and so is `cargo clippy -p wyrd-dst --all-targets` under
  `--cfg madsim`.
- **Typos.** `typos` is clean on every touched file.
- **The target's commit hooks** (`.pre-commit-config.yaml`) are a secret guard: a forbidden-filename
  hook plus gitleaks.
  - Every touched file passes `gitleaks stdin --redact --ignore-gitleaks-allow`, as the hook runs it.
  - No forbidden filename is in the patch. The sandbox's `.mcp.json` and `.claude/*` placeholders in
    the worktree are excluded from `patch.diff`.

## Rubric self-review (this iteration's delta)

- **One clock per lifecycle.** No new clock read in production. The wait-out reads none.
  - The DST leftover check compares landings against expiries on the one `PacedClock`.
  - The gateway test's delay is real time, the clock the gateway reads.
- **Await discipline.** The wait-out awaits only fragment writes already sent. It is bounded as each
  write's await already was, by the chunk store, as base's `write_fragments` awaits them. Nothing is
  spawned.
- **Absent or unsupported entries.**
  - The DST states the GC gap and asserts the leftover's exact characterization, not a count.
  - The gap itself is declined as out of scope, with the reasons above. It needs a tracking issue
    (sign-off item 1).
- **Test fidelity.** The new seeded leg runs across 50 seeds in `xtask dst`. It exercises the
  interleaving the reviewers asked for, on the real adapters.
- **Docs currency.** No port, API, RPC, CLI flag or persisted field changes. The new
  `pub fn lease_and_write` and `pub const BUFFERED_WRITE_WINDOW` stay documented in §6.1 as in v5.
  The §6.1 text now matches the wait-out and the GC gap.
- **No statics, no unsafe.** The test file keeps `#![forbid(unsafe_code)]`.

## Sign-off items (for the human; no external dependency is missing)

1. **File the GC follow-up and record the T4 decline.** Title suggestion: "custodian GC: retiring an
   expired `pending:` entry has no late-write bound, so a fragment landing after the retiring pass's
   listing is kept with no record".
   - **Evidence:** about 62 of 72 parked fragments per stalled PUT on the property-9 gate leg under
     `Reclaim`. It reproduces on `main` for any buffered PUT whose data phase outlasts the TTL.
   - **Fix direction:** a late-write bound on retirement (as `LATE_WRITE_DEADLINE_MILLIS`), which
     needs writers to carry D-server deadlines.
   - **Exposure:** only under `ExpiredPendingPolicy::Reclaim`. The deployed default is `Defer`
     (`crates/server/src/custodian.rs:114`, `:477`).
   - **Once filed:** add `// deferred: #N` beside the leftover check (`network.rs:1933`) and in
     §6.1's sentence. Answer the T4 finding with "Deferred — tracked in #N".
2. **Window latency** (round-5 HUMAN P2): accept the eight-chunk window's latency cost, or tune
   `BUFFERED_WRITE_WINDOW` (`write.rs:435`, one constant). Unchanged here.
3. **Streaming re-check** (round-5 HUMAN P2): the buffered paths re-check a late renewal, but
   streaming does not (`write.rs:801`, `|| now_millis`). Flipping it is about 7 lines; the brief
   freezes streaming. Unchanged here.
4. **`wyrd put` reach** (round-5 HUMAN P2): both CLI callers pass a frozen clock, so the buffered
   path that runs with a moving clock in production is `Gateway::put_object`. Now noted in the CLI
   comments.
5. **Wait-out vs. drop.** This is a behaviour change against v5, not against base: base also waited
   for every write before its commit refused. On a refusal the PUT now answers once its in-flight
   window has finished, not at once.
6. **Prior art.** Unchanged since round 3: no competing or rejected renewal PR.

## Scratch

These throwaway dirs are removed at the end:
- `$PDCA_SCRATCH/pdca-builder-560-mut`: saved sources, `mutate.py`, `ci.log`;
- `$PDCA_SCRATCH/pdca-builder-560-madsim`: the `--cfg madsim` target dir.

After every mutant and the probe, the worktree sources were checked identical to their saved copies
with `cmp`.
