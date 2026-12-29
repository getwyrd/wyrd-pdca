# Adversarial review: issue 1180, round 4

**Result: I could not refute the fix. No NEEDS-HUMAN findings.** I re-ran the proof and my own probes in a scratch copy of `$PDCA_TARGET`. Everything ran on in-memory redb; nothing here exercises TiKV or FoundationDB.

## The evidence holds

- **Red→green reproduced.** With the fix, all 15 tests pass. With `crates/core` and `crates/custodian/src` reverted and the test kept, 9 fail and 6 pass, the same nine as `gate-logs/C4-verify.log`. The brief's check on (b) is met: the base holds the obligation with `value-past-ceiling: the advanced value is 100023 bytes, past 100000` (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1156`).
- **The tests catch the two regressions I tried by hand.**
  - Naming the group from `(inode, version)` alone at `crates/core/src/metadata/retirement.rs:463` fails only the late-drain test (`over_ceiling_flat_retirement.rs:1499`).
  - Deleting the `Unretirable::Obligation` arm at `crates/core/src/multipart/complete.rs:2019`, the survivor from iteration 2, fails the unsupported-scheme test (`over_ceiling_flat_retirement.rs:1253`).

## Attempts to break the fix, all failed

- **One chunk named in two different segment records** (100 repeats, 400 positions apart; the suite repeats only adjacent chunks). All four removals commit, nothing is held and every fragment is reclaimed (`crates/core/src/metadata/retirement.rs:436`).
- **GC running between every drain step, with the clock moved two grace windows each time.** Tried on that repeated list and on a 99,779-byte record of 2,770 one-fragment chunks stored without placements. The second becomes 18 segment records and a 44-operation batch. Both finish with no fragment, `orphan:`, `seg:` or `retire:` record left (`crates/custodian/src/retirement/marks.rs:1020`).
- **A stale overwrite sent after another removal won** (after an unlink, an unleased overwrite and a Complete). It answers `Conflict` and leaves the store byte-identical, so no stray `seg:` record is written (`crates/core/src/metadata/retirement.rs:411`).
- **A root that needs more than twenty segment records.** By arithmetic I found none: a record closes at 158 chunks or 50,000 bytes, and 100,000 stored bytes cannot fill a twenty-first (`crates/core/src/staged_publication.rs:736`).
- **Other readers of `seg:` records.** The orphan-identity cleanup reads the new group through its obligation, as it reads a segmented object's (`crates/custodian/src/orphan_identity.rs:1669`). Sessions open at epoch 0 and write segments only after a fence raises it, so epoch 0 is free (`crates/core/src/multipart/session.rs:350`).

## Notes, none worth another round

- **One sentence in the living doc is slightly too strong.** `docs/design/architecture/06-runtime-view.md:98` says the length of a flat object's record "never keeps the object from being … overwritten". A leased overwrite with 484 chunks commits over a prior whose obligation is 99,931 bytes, but is refused `OverBudget` (502 operations) when it is 99,932. The limit on the new version drops from 494 chunks to 482. The same paragraph describes that refusal, its text is accurate, and the gateway caps a single PUT at 158 chunks (`crates/server/src/lib.rs:95`), so only a library caller can reach it.
- **"Every sound flat object" does not cover overwriting records stored without a `placement` field.** At 600, 1,000 and 1,500 chunks the unlink commits, both overwrites answer `Conflict`, and a Complete answers `OperationAborted`. The cause predates this patch and does not depend on length: the commit requires the prior as re-encoded, not as stored (`crates/core/src/staged_publication.rs:1080`). The test says so openly (`over_ceiling_flat_retirement.rs:1467`). The placement backfill has the same condition (`crates/custodian/src/backfill.rs:268`): in my run it left the 600- and 1,000-chunk records unchanged and answered `Satisfied`. That deserves its own issue, not a change here.
- **For the pending `C5-mutants` row:** the deleted arm at `crates/core/src/multipart/complete.rs:2019` still survives `cargo test -p wyrd-core`; only the custodian test kills it. If the sweep runs only the mutated crate's tests, that survivor is already covered.

## Limits

- I ran no `cargo mutants` sweep, only the two hand-made mutations above.
- Seeded simulation of the new route is deferred to #660 (`crates/core/src/metadata/retirement.rs:59`), which I treat as settled.

<!-- pdca:leaf-complete -->
