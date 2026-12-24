# Build notes: issue 1298, lease-sweep-keeps-revoked-entries

Target `getwyrd/wyrd` @ `main`, base `00e8c932fe75`. "Base" line numbers are that commit's; "patched"
ones are the tree with `patch.diff` applied.

No external dependency was missing. `cargo xtask ci` ran whole and green, prose gates included.

## What changed

| Where (base) | Where (patched) | Change |
|---|---|---|
| `crates/custodian/src/gc.rs:393-402` | `crates/core/src/metadata/pending.rs:3-14` | The one definition of "revoked", `REVOKED_EXPIRY_MILLIS` (still 0), moves to core. GC imports it (`gc.rs:134`). This is the only change to `gc.rs`: no logic, no stored byte. |
| `crates/core/src/write.rs:918-948` | `write.rs:905-1004` | The sweep skips revoked entries. It deletes each other expired entry only on the exact bytes it read, in commits of at most `MAX_BATCH_OPS` operations (250 entries). When a commit loses, each of its entries is tried alone, as GC does (`gc.rs:2117-2133`). |
| `write.rs:950-958` | `write.rs:1006-1017` | A key only counts as a chunk's if it is the key a writer spells for it. |
| `write.rs:22-25`, `:902-917`, `:972-975`, `pending.rs:44-46` | `write.rs:22-26`, `:929-961`, `:1032-1037`, `pending.rs:57-61` | Docs: module, sweep, `UnreadablePendingEntries`, `lease_expiry_millis`. |
| none | `write.rs:922` | `// deferred: #1302` where the entry is deleted. |
| none | `crates/custodian/tests/gc_revoked_lease_sweep.rs` | The brief's test, 5 legs. |
| none | `crates/dst/tests/custodian.rs:8768` on | Property 23: seeded leg, coverage leg, and a row in the committed-seed replay. |

## The carry-forwards

I built from `brief.md` alone and did not open `iteration-v1/` to `iteration-v3/`: my role limits me to
the brief. So I cannot say how this patch differs from the earlier ones line by line.

- **Round 1** (an expired entry whose key names no chunk was silently deleted): such an entry is now left in
  place and reported in `UnreadablePendingEntries`, whether or not anything else is swept.
- **Round 2, order:** the sweep makes no order promise. Its doc says "in no particular order", which is
  what `MetadataStore::scan` allows. The new tests compare sets or single results.
- **Round 2, misspelled keys:** the test now covers expired, live and revoked values under `pending:07`,
  `pending:+7` and `pending:seven`, each alone and beside an ordinary expired lease.
- **Round 3, prior art:** not a code finding. Evidence, gathered 2026-12-24:
  - `git log -S` for `sweep_expired_leases` and `REVOKED_EXPIRY_MILLIS` over the full history: only
    #557's `dc7d416` introduced the revoked value, and nothing taught the sweep about it. The last change
    to the sweep is `6a886cb` (#1280 / PR #1293, oversized values).
  - Tracker search for `sweep_expired_leases`, `1298`, `lease sweep revoked` and `pending ledger sweep`,
    open and closed: only #1298, #1301 and #1302 describe this area as open work. Every PR those searches
    returned was merged.
  - All 28 closed, unmerged PRs: dependency and CI bumps, two docs PRs, and #647 (segmented chunk maps).
    #647 changes one line of `write.rs`; no diff line GitHub returned for it names the sweep or the
    revocation. GitHub omits patches for very large files, so its `metadata.rs` was not checked that way.
  - Two open PRs: #1309 (a docs proposal) and #1307 (`reconstruction.rs`). Neither touches these files.

## For your judgement

- **The sweep now reports misspelled keys, which the brief does not ask for.** A store holding only a *live*
  lease at `pending:07` returns `Err(UnreadablePendingEntries)`, where the base returned `Ok([])`. It is
  what GC does with such a key, and round 2 accepted the behaviour and asked for the test. Nothing in
  production calls the sweep.
- `UnreadablePendingEntries`' message now says "entry(ies)" instead of "value(s)", since a key can be the
  reason.

## Alternatives ruled out

- **Only skip entries read as revoked.** About 3 lines, but it restores half the invariant. It fails (d),
  and the seeded leg shows it deleting a revoked entry (below).
- **Re-read each entry just before a blind delete.** Costs a `get` per entry and still leaves a gap between
  that read and the commit.
- **One conditional commit for the whole sweep.** About 10 lines less, but one changed entry would cost every
  other lease its sweep, and 501 leases would be 1,002 operations against a bound of 500.
- **An `is_revoked()` method besides the constant.** GC also has to *write* the value, so the constant is
  needed anyway, and a second name is a second thing to keep in step. It would also touch more of
  `revoke_expired_leases`, which 1281 edits.

## Refuting the test

**(a) Genuine red? Yes.** Run through `engine/scripts/run-verify.sh` against a scratch clone at the base,
on the exact `patch.diff` shipped: green 5/5 with the fix, red 5/5 with production reverted. Each failed on
an assertion, not a compile error:

- (a)-(c): the sweep returned `{1, 2, 3}`, expected `{2, 3}`; it had taken the revoked chunk 1.
- (d): it returned `[1, 2, 3]`, expected `[3]`; X, Y and Z all deleted.
- (e): "one commit carries 501 operations".
- store fault: the base sends one commit, so the fault on the second never happens and it answers `Ok`.
- misspelled key: the base reported chunk 7 as reclaimed for `pending:07`.

**The seeded leg, against the partial fix** (entries read as revoked are skipped, the precondition is
dropped), under `engine/xtask.sh dst` in a scratch clone: 3 tests red.

- `committed_regression_seeds_stay_green`: "GC revoked the lease, and its entry is not as GC left it (sweep
  2 ms in, pausing 1 ms: [SweepRead, Revoked, Swept])", left `None`. This is the defect itself.
- `lease_sweep_never_deletes_a_revoked_entry` and `lease_sweep_reaches_every_order`: the blind delete met
  GC's lock and the store answered `Err`, so the sweep failed.

With the fix all three pass. The coverage leg also asserts that each order is reached: the sweep first, GC
before the sweep's read, and GC between the read and the commit.

**(b) Production path? Yes.** The tests call the real `write::sweep_expired_leases`, `reconcile_step` and
`metadata::renew_pending`. The custodian test runs over the redb backend (in memory) and `FsChunkStore`
D servers holding real encoded fragments. The only stand-in is a wrapper that forwards every call, records
commits, and lets others act in the gap or fails one commit.

**(c) Fixture includes the fault? Yes.** The revoked entry is written by a real held GC pass, and the test
first asserts that the entry changed and all three fragments are still on disk. In (d) both the revocation
and the renewal land inside the gap, and the test asserts that they did.

## Runs

- `engine/xtask.sh ci`: green on the final tree. An earlier run failed because two of my constants in the
  DST file clashed with existing names; I renamed them.
- `cargo fmt --check` clean; gitleaks (the repo's commit hook) finds nothing in the five files.
- Not run: the `host-tikv` compile row. The patch touches no feature-gated code.
- The DST leg is not in the per-fix gate; `cargo xtask dst` and `ci` run it.

## Still open, by the brief's scope

- An ordinary expired lease's fragments still stay on disk with no record once the sweep deletes the entry:
  #1302.
- GC keeps an entry it has no fragment to reclaim for: #1301. The sweep's doc says only that it leaves
  revoked entries to GC, not that GC always removes them.
