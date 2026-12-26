# Build notes: issue 1298, lease-sweep-keeps-revoked-entries (iteration 3)

Line numbers are on the patched tree over `00e8c93` (`origin/main`), unless marked "base".

## What changed

- `crates/core/src/metadata/pending.rs:15`: `REVOKED_EXPIRY_MILLIS` moves here from the custodian
  (base `gc.rs:393-402`). Same value (0), same stored bytes. It is now the only definition.
  `crates/custodian/src/gc.rs:134` imports it. GC's code is otherwise untouched.
- `pending.rs:57-62`: the `lease_expiry_millis` field doc says no sweep deletes a revoked entry.
- `crates/core/src/write.rs:944` `sweep_expired_leases`:
  - `:959` skips a revoked entry. It is not reported as a fault.
  - `:994-1000` every delete requires the exact bytes the sweep read (base `:922`, `:934-942` deleted
    by key alone). `// deferred: #1302` is on that delete.
  - `:908`, `:965` commits hold at most `MAX_BATCH_OPS / 2` leases, two operations each.
  - `:973` when a commit conflicts, each of its leases is retried alone, so a changed entry costs
    only itself. This is GC's own shape (base `gc.rs:2117-2133`).
  - `:1007` `read_lease` refuses a key that is not the chunk's own `pending_key` spelling.
- Docs: the module doc (`write.rs:22-26`), the sweep's doc (`:911-943`) and the doc of
  `UnreadablePendingEntries` (`:1044-1050`). Its message now says "row(s) of the pending ledger",
  because a skip can now be about the key and not only the value.
- Tests: `crates/custodian/tests/gc_revoked_lease_sweep.rs` (new) and property 23 in
  `crates/dst/tests/custodian.rs:8768`, registered at `:13245`, `:13251` and in the
  regression-seed replay at `:13507`.

I built this from `brief.md` and the peers it cites. I did not open `iteration-v1/` or
`iteration-v2/`.

## The carry-forward findings

1. **Round 1: an expired entry whose key names no chunk was silently deleted.** It is now skipped and
   reported through `UnreadablePendingEntries` as `RecordError::MalformedKey`.
   - This also covers keys that parse to a chunk but are not its own key (`pending:07`, `pending:+8`).
     The base deleted those and reported chunk 7 or 8, which may hold a live lease of its own.
   - **Behaviour to know about:** a *live* lease under such a key now makes the sweep answer `Err`,
     where the base answered `Ok([])`. GC does the same: it names such keys whatever they hold
     (base `gc.rs:2104-2110`).
2. **Round 2: the doc promised key order, which `scan` does not give.** I dropped the promise. The doc
   says "in no particular order", and the tests sort before comparing. Sorting in the sweep would
   have added a guarantee nobody asked for.
3. **Round 2: only expired misspelled keys were tested.** The test now has expired, live and revoked
   entries under misspelled keys, plus a key that parses to nothing. It runs a second sweep with
   nothing else to delete, which is the round 1 case.

The one finding deferred to the human was not touched.

## Alternatives ruled out

- **Only skip entries read as revoked** (one condition on the base). It leaves the race open; see the
  partial-fix results below.
- **One commit per lease.** It is simpler: it saves the batch arm, about 8 lines. But a sweep of n
  leases always costs n commits, against n/250 when nothing changed.
- **Sharing GC's `parse_pending_chunk` and `CONDITIONAL_BATCH` with core.** Not needed for the
  invariant, and it would touch more of `gc.rs`, which #1281 also edits.

## Refuting my own test

**(a) Genuine red? Yes.** I reverted the production files, kept the test and re-ran:

- Base: 5 of 5 fail.
  - (a) the sweep answers `[1, 2, 3]`, which includes the revoked chunk.
  - (d) it answers `[1, 2, 3]` where only `[3]` is right.
  - (e) it sends one commit of 501 operations. The store-error test finds no second commit to fail.
  - Misspelled keys: it answers `Ok([8, 7, 7, 9])`.
- Partial fix (skip revoked, still delete blindly): 4 of 5 fail, including (d). Only the (a)-(c)
  test passes, as the brief predicted.
- With the change: 5 of 5 pass.

Seeded leg, 50 seeds:

- Partial fix: red. For example `MADSIM_TEST_SEED=1798092505132989514`, sweep at 4 ms stalled 2 ms:
  "the revocation committed, and the sweep took the entry GC wrote" (left `None`).
- Base sweep: red. For example `MADSIM_TEST_SEED=1798092511781161338`, sweep at 7 ms, no stall.
- With the change: green. The companion test walks all 45 schedules and shows that all three outcomes
  happen: the sweep wins, GC revokes between the sweep's read and its commit, and the sweep reads the
  entry already revoked.

**(b) Production path? Yes.** The tests call the real `reconcile_step`, `sweep_expired_leases` and
`metadata::renew_pending`. The metadata store is the production redb store on its in-memory backend.
The test-local wrapper only forwards, adds the one gap, counts operations and can fail one commit.
The D servers are in-memory doubles; the change does not touch the chunk store.

**(c) Fixture includes the fault? Yes.** A real GC pass writes the revocation, and each test first
asserts that the entry changed and that all three fragments are still on disk. In (d) the pass and
the renewal run between the sweep's read and its commit, and the test fails if that gap never ran.

## Gate runs

- `engine/xtask.sh ci` on the patched tree: "all checks passed", exit 0. That includes typos, the docs
  checks, fmt, clippy, cargo-deny, cargo-machete and the DST tier. An earlier run failed on one clippy
  lint in the new test (a redundant conversion), which I fixed.
- While that run was still building I reworded one comment in the new test and one assertion in the
  DST leg. The DST steps ran after that edit. I re-ran the new test, clippy on core and custodian, fmt
  and typos on the final tree, all clean.
- **Not run:** `engine/scripts/run-verify.sh`. It resets a separate worktree outside my write roots.
  I did the same red and green runs in `$PDCA_WORKTREE` instead, with `cargo test` under a timeout.
- **Not run:** the gitleaks commit hook. The patch adds no credentials or machine-local files.

## For sign-off

- Nothing in production calls the sweep, so this protects a later caller.
- The sweep still strands the fragments of an ordinary expired lease (#1302), and GC still keeps a
  revoked entry that has no fragment to reclaim (#1301). Both are out of scope, and the sweep's doc
  claims neither is fixed.
- If a store error ends the sweep part-way, the leases already deleted are not listed anywhere. The
  brief asks for this, and the doc comment says it.
