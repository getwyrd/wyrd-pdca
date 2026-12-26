# Adversarial review: issue 1298, round 6

**Result: attempted to refute the evidence, the fix and the verdict; could not.** No finding needs a human or another build round.

I worked in a scratch copy of the target. I did not re-run `cargo xtask ci` (I read `gate-logs/C4-ci.log`), and I did not run against a real TiKV or FDB.

## The evidence

- **Red→green reproduces, for the right reason.** With the production files put back to the base, all 7 tests in `crates/custodian/tests/gc_revoked_lease_sweep.rs` fail; with the patch all 7 pass. On the base, leg (a) reports `{1298}` where nothing is expected (`:436`), leg (d) reports `{1298, 1299, 1300}` where only `{1300}` is (`:496`), and leg (e) sends 501 operations in one commit (`:170`). The tests call the production `reconcile_step` and `write::sweep_expired_leases`; only the stores are doubles.
- **The partial fixes stay red.** I tried four: no revoked check (`crates/core/src/write.rs:1013`), no condition on the value read (`:1022`), the condition only on the whole batch, and the condition only on the lone retries. Each one fails both the custodian tests and the two new seeded legs (50 seeds). So the brief's claim that a skip-only fix fails (d) and the seeded race holds.
- **The seeded legs are not flaky.** `crates/dst/tests/custodian.rs:8991` and `:9001` passed over 5,000 seeds. I looked for a schedule where GC and the sweep both lose a lease, which would break the "exactly one side" assertion, and found none.
- **The gaps from earlier rounds are closed.** I replayed them as mutants: stopping after the first lost batch, re-encoding the value read, swallowing a store error on a lone retry, and skipping the key check for live entries. Each now fails at least one test.
- **Hand mutants: 19 of 20 caught.** The survivor blanks the `key` text inside `RecordError::MalformedKey` (`crates/core/src/write.rs:1002`). It is cosmetic: the skipped key is also reported beside that error, and that copy is tested. Not worth a round.

## The fix

- **Inputs tried over a real `redb` store, with scans returned in reverse order:** chunk ids 0 and `u128::MAX`; expiries 0, 1, `now`, `now + 1` and `u64::MAX`; sweeps at 0, 100 and `u64::MAX`; and two concurrent sweeps over 1,200 leases. Every expired lease was deleted and reported exactly once, the entry with expiry 0 always stayed, and a sweep with nothing to delete sent no commit.
- **Writer races, by reading.** A publish only pins its lease and does not change it, so a sweep that commits after it can still delete the entry; the object then names the fragments. A sweep that commits first turns the publish into a `Conflict`. Neither order loses data.
- **Other code that could delete a revoked entry.** The only other production deletes under `pending:` are GC's own (`crates/custodian/src/gc.rs:639`) and a writer's release (`crates/core/src/metadata/pending.rs:202`). Every production caller of that release runs after a committed publish (`crates/core/src/write.rs:570`, `:642`; `crates/server/src/lib.rs:479`). The brief excludes both.

## The verdict

- **`C5-mutants` is `pending`, so `overall: pass` says nothing about mutants yet.** When it runs, check which tests it uses. The `wyrd-core` suite alone passes with all four partial fixes above, because the tests that catch them are in `wyrd-custodian` and `wyrd-dst`. If the gate runs only the mutated crate's tests, survivors at `crates/core/src/write.rs:1012-1023` may be a scoping artefact and not a test gap.
- **Already deferred, not raised again:** the fragments of an ordinary expired lease (#1302, marked at `crates/core/src/write.rs:1020`) and revoked entries whose chunk has no fragment left to reclaim (#1301).

<!-- pdca:leaf-complete -->
