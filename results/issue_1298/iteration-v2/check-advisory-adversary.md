# Adversarial review: issue 1298

I could not refute the data-safety fix. I did refute one documented guarantee, and one new behaviour has no test. All runs below were in a scratch copy of the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:927`: **the doc comment promises the reclaimed ids "in key order", and the code does not deliver that.** `MetadataStore::scan` says "Order is unspecified" (`crates/traits/src/lib.rs:1442-1443`). The sweep keeps whatever order the scan returned (`write.rs:968`, `:984`). Failing case: on a store backed by a `HashMap`, the shape of the double the sweep already runs over at `crates/core/tests/mutation_regressions.rs:34` and `:244`, six leases expired at `now` came back as `[2, 6, 1, 4, 3, 5]`. The same comment also says the sweep works "in any scan order" (`:961`). The brief asks for no order, so either drop ", in key order" or sort `expired` by key before batching. This confirms both blocking findings in the red `T4-batch-review` row; they are one defect.
- NEEDS-HUMAN [impl] — `crates/custodian/tests/gc_revoked_lease_sweep.rs:480-504`: **the skip of a misspelled key is tested only for expired entries.** The doc comment says "any value under a key no writer spells" is skipped and reported (`write.rs:953`). So a store holding only a *live* lease at `pending:07` now makes the sweep return `Err(UnreadablePendingEntries)`, where the base returned `Ok([])`. I changed the sweep to check the key only when the entry is expired and unrevoked, and all 5 tests in this file still passed. Add a live and a revoked entry under a misspelled key to that test. The behaviour itself matches GC, which names such keys whatever their expiry (`crates/custodian/src/gc.rs`, `revoke_expired_leases`), so only the test is missing.

## Note, no action required

- `crates/core/src/write.rs:946-948`: the comment says what "earlier commits deleted stays deleted" after a store error. It does not say that the failing commit may itself have landed. With a store that applies the commit and then returns `Err`, the call failed and both leases were gone. The code is right to pass the error on, as the base did. GC's matching comment does state this case, so a clause here would help if the comment is being edited anyway.

## Attempted, could not refute

- **Red→green proof.** Reproduced. All 5 tests fail with the three production files reverted to the base, and all 5 pass with the fix. They drive the real `reconcile_step` and `sweep_expired_leases`. Each red is an assertion about the defect, not a compile error.
- **Partial fixes.** Each of these made at least one test in the new file fail:
  - skipping revoked entries without a precondition fails (d);
  - a precondition without the revoked skip fails (a), (b) and the key test;
  - no one-by-one retry after a conflict fails (d);
  - a full `MAX_BATCH_OPS` leases per commit fails (e);
  - accepting non-canonical keys fails the key test.
- **Seeded leg** (`crates/dst/tests/custodian.rs:8768-9008`). `C4-ci.log` shows both new tests ran and passed. I ran them over 400 seeds with no failure. Both go red under the skip-only fix and under the precondition-only fix, so the race they claim to reach is real.
- **Concurrent revoke or renew.** The delete is conditional on the raw bytes read, and the retry uses those same bytes. I found no order in which a committed revocation or renewal is deleted.
- **An ordinary lease mistaken for a revoked one.** This needs a lease written with expiry 0. The server and CLI write leases with TTLs of 30 s and 60 s (`crates/server/src/lib.rs:128`, `crates/server/src/cli.rs:110`), so neither can produce one.
- **Deferrals.** Leftover fragments of ordinary leases (#1302) and revoked entries with no fragments (#1301) are tracked, so I did not raise them.

I did not run a `cargo mutants` sweep. `C5-mutants` is still pending, and the mutations above were made by hand.

<!-- pdca:leaf-complete -->
