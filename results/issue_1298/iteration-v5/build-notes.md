# Build notes: issue 1298, lease-sweep-keeps-revoked-entries (attempt 5)

I built this from `brief.md` and the peers it cites. I did not read `iteration-v1` to `iteration-v4`,
because the builder role limits Do to the brief. So the code may differ in shape from attempt 4.

Line numbers are on the base (`00e8c93`) unless marked "patched".

## What changed

- **`crates/core/src/metadata/pending.rs:1`**: `REVOKED_EXPIRY_MILLIS` (value 0) is now public here,
  beside the entry it describes. It is the only definition. The doc of `lease_expiry_millis`
  (`:44-46`) points to it.
- **`crates/custodian/src/gc.rs:393-402`**: the private constant is gone; GC imports core's
  (`:131-134`). GC's code is otherwise unchanged. The module doc (`:57`) no longer says that every
  reader takes a revoked entry for a lease long expired, since the sweep no longer does.
- **`crates/core/src/write.rs:902-948`**, `sweep_expired_leases`:
  - it leaves every revoked entry alone;
  - each delete requires the exact bytes the sweep read;
  - commits hold at most `MAX_BATCH_OPS / 2` leases, two operations each;
  - a batch that answers `Conflict` is sent again one lease at a time, and a lease that loses alone is
    left out of the result. This mirrors GC's own revocation (`gc.rs:2117-2133`).
- **Docs** the brief listed: `write.rs:22-25`, `:902-917`, `:972-975`. `// deferred: #1302` is where
  the entry is deleted.
- **`crates/custodian/tests/gc_revoked_lease_sweep.rs`** (new): legs (a) to (e), plus three below.
- **`crates/dst/tests/custodian.rs:8768`**: property 23, a seeded race of the sweep against a held GC
  pass, with a coverage leg. Registered at `:12996` and in the regression-seed replay at `:13245`.

## The carry-forward

| Round | Finding | Where it is handled |
|---|---|---|
| 4 | No test combined a lost commit with a sweep of several commits | `e_a_changed_entry_costs_a_large_sweep_only_itself`: 501 leases, one renewed and one released in the gap, both in the first commit. Every other lease must be gone and reported. |
| 4 | "Raw bytes, never a re-encoding" was untested | An expired lease spelled `{"lease_expiry_millis":100,"written_by":"a later build"}` is in leg (c) and in the test above. The helper asserts that its re-encoding differs. |
| 2 | The doc promised key order, which `scan` does not give | The doc says "in no particular order". The new tests compare sets. |
| 2 | The misspelled-key skip was tested only for expired entries | `an_entry_under_a_key_no_writer_spells_is_reported_and_kept` covers expired, live and revoked entries. |
| 1 | An expired entry whose key names no chunk was silently deleted | It is skipped and reported. The same test covers it alone and beside a swept lease. |

Round 3's finding (prior-art evidence) and the deferred finding are not build work. I did not touch
them.

## Refuting my own tests

**(a) Genuine red? Yes.** I put the base versions of the three source files back and re-ran:

- all 6 custodian tests fail. (a) reports `{1298}` as swept; (d) reports `{1298, 1299, 1300}` instead
  of `{1300}`; (e) sends one commit of 501 operations against a limit of 500;
- both DST properties fail;
- a temporary test (not shipped) ran the brief's repro to the end. On the base the entry is gone and
  all 3 fragments are still on disk after two more GC passes. With the fix, 0 are left.

I also broke the fixed code in one way at a time, on the final test files:

| Change to the fixed code | Custodian test | DST leg |
|---|---|---|
| Skip entries read as revoked, but delete by key alone (**the partial fix the brief names**) | red: (d), large sweep | **red** |
| No revoked check, only the condition | red | red |
| Report a lease that lost its lone retry | red | red |
| Stop after the first batch that loses (round 4) | red | green |
| Require a re-encoding of the entry (round 4) | red | green |
| Stop a lost batch at its first changed lease | red | green |
| No lone retry | red | green |
| `MAX_BATCH_OPS` leases per commit | red | green |
| Check the key only on expired entries | red | green |
| Drop a misspelled key without reporting it | red | green |

The DST leg is about who wins an entry, so it is not expected to catch the last seven.

Against the partial fix, the DST leg fails in two ways. In some schedules the assertion reports a
revoked entry that is gone. In others the simulated TiKV refuses the unconditional delete, because it
met GC's lock, and the sweep returns an error. The first is the defect; I saw both.

**(b) Production path? Yes.** The tests call the real `reconcile_step`, `write::sweep_expired_leases`,
`metadata::renew_pending` and `metadata::sweep_pending`. Only the stores are doubles.

**(c) Fixture includes the fault? Yes.** The revocation is made by a real GC pass, and each leg first
asserts that the entry changed and all fragments are still on disk. In (d) that pass runs between the
sweep's read and its commit, and the test fails if nobody was let in there. The DST coverage leg
asserts that all three orders occur: revocation before the sweep's read, between its read and its
commit, and the sweep winning.

## Checks run

- `engine/xtask.sh ci`: **all checks passed**, on the final code. A first run failed on one clippy lint
  in my new test; I fixed it and re-ran the whole gate.
- The DST leg also passed over 2,000 seeds (CI runs 50).
- `cargo fmt --check` and `typos` are clean, and I ran `gitleaks` over the five files.
- `patch.diff` applies to the base commit and gives exactly the files I tested.
- Not run: the harness's `C4-verify` script, which needs a worktree I cannot write to.

Single-test runs used `cargo test` under `timeout`, with the flags `xtask` uses.

## For sign-off

- **One behaviour change beyond the revoked entries.** A `pending:` entry under a key no writer spells,
  such as `pending:07`, is now always skipped and reported. On the base an expired one was deleted if
  anything else was swept, and a live one was ignored. So a store holding only a *live* misspelled
  entry now makes the sweep return `UnreadablePendingEntries` instead of `Ok`. GC names such keys
  whatever their expiry (`gc.rs`, `revoke_expired_leases`), and round 2 accepted this behaviour.
- **The commit bound counts operations, not bytes.** A lease this build writes is under 50 bytes. A
  batch could pass the byte limit only if entries carried very large unknown fields. GC's revocation
  has the same bound and the same gap.
- **Error text:** the sweep's message now says "row(s)" instead of "value(s)", since a key can be the
  fault. No test in the repo matches the old wording.

## Ruled out

- **Only skipping entries read as revoked.** It is the partial fix above and it fails (d).
- **Re-reading each entry just before deleting it.** It narrows the gap but does not close it; only a
  condition in the same commit does.
- **Sorting the leases to promise key order.** Nothing needs an order, so I dropped the promise.
