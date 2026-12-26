# Adversarial review: issue 1298

**I could not refute the fix.** I re-ran the proof in a scratch copy of the target and found no input that breaks the patch. There are no NEEDS-HUMAN items. Two paths are correct but untested; they are listed below as notes.

## Untested paths (the code is right; not worth a round on their own)

Each variant below breaks a behaviour the sweep's doc comment promises. Each still passes the new test file, the `wyrd-core` unit tests and the six core test files that call the sweep. I did not run these two variants under DST or in the `server` tests. The brief's criterion asks for neither case, so I have not tagged them for a rebuild.

- `crates/core/src/write.rs:973-978`: **no test has a conflict in one batch with another batch after it.** I added a `break` after the lone retries, so a sweep that meets one changed entry drops every later batch and still answers `Ok`. All tests passed. Leg (d) (`crates/custodian/tests/gc_revoked_lease_sweep.rs:338`) has three leases in one batch, and leg (e) (`:389`) has no conflict. The patch itself is correct here: with 501 expired leases and three renewed in the gap, across the first two batches, it deleted and reported the other 498 and left the three. `C5-mutants` is still pending.
- `crates/core/src/write.rs:974`: **no test has a store error on a lone retry.** I changed that `await?` to treat an error as "not deleted", so the sweep answers `Ok` over a store fault. All tests passed. `gc_revoked_lease_sweep.rs:406-411` fails only a whole-batch commit. The patch itself is correct here: a fault on the second lone retry ended the call with that fault.

## What I tried, and could not refute

- **Red to green.** Green on the patch (5 of 5) and red on the base (0 of 5), both re-run by me. The test drives the production `reconcile_step` and `sweep_expired_leases` over a real redb store, not a copy.
- **The base failure is the reported one.** On the base, leg (a) (`gc_revoked_lease_sweep.rs:301`) stops at its first assertion, so the gate log never shows stranded fragments. I wrote a probe that ignores the sweep's answer: on the base all 3 fragments are still on disk two GC passes later, and on the patch none are.
- **Partial fixes are caught.** Each of these turns at least one new test red:
  - deleting by key alone (`write.rs:999`)
  - dropping the revoked check, or using `<` for `<=` (`write.rs:959`)
  - dropping the lone retries (`write.rs:973`)
  - doubling the batch size
  - dropping the key-spelling check (`write.rs:1014`)
- **The seeded leg.** Both DST tests pass with 500 seeds; the gate uses 50. The plain key-only partial fix goes red there for a side reason: the simulated store refuses its unconditional commit after a lost lock race (`crates/dst/tests/custodian.rs:8946`). So I gave that partial fix an unrelated precondition. It then failed on the intended assertion, that the sweep took the entry GC wrote (`:8966`). The leg does test the property.
- **Backends.** The sweep's batches always carry a precondition. On TiKV and FoundationDB a lost race is therefore a `Conflict` that the sweep retries, not an error (`crates/metadata-tikv/src/lib.rs:1371`, `crates/metadata-fdb/src/lib.rs:1482`). This is from reading the code; I ran no live cluster.
- **An ordinary lease with expiry 0.** The sweep would now leave one in place for good. The write path's leases are stamped clock plus TTL (`crates/core/src/write.rs:728`, `:762`), so a zero needs both to be zero. The only zero I found written under `pending:` in production is GC's revocation (`crates/custodian/src/gc.rs:2044`).
- **Earlier rounds' findings.** All are closed: the doc comment no longer promises an order, and the misspelled-key test (`gc_revoked_lease_sweep.rs:432`) covers expired, live and revoked entries.

<!-- pdca:leaf-complete -->
