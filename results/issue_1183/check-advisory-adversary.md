# Adversarial review: issue 1183 (K3 steady marks ahead of the lap)

**Not refuted.** I found no defect that needs a rebuild or a human decision, so there are no NEEDS-HUMAN items. I re-ran everything below in a scratch copy of the target. The target's `tests.rs` is byte-identical to its HEAD plus `patch.diff`.

## Refutation attempts that failed

- **Red with the old keys: reproduced.** With `k3_servers` (`crates/custodian/src/orphan_identity/tests.rs:614`) forced to `[0, 1, 2]`, K3 fails at `tests.rs:688`: "marks added ahead of the lap before pass 2 over 12 objects, left: 4, right: 6". That is the red the brief predicted.
- **Red with the bound that ignores the marks: reproduced.** With `K3_BOUND` (`tests.rs:604`) set to `⌈L / W⌉ + 1`, K3 fails at `tests.rs:698`: "no marker within 4 passes over 12 objects".
- **Green for the wrong reason: no.** I traced both sizes. Each has 6 marks ahead on passes 1 to 5, over ledgers of 46, 52, 58, 64 and 70. Pass 4 ends on `orphan:62:5000004:2`, the last key of an exactly full 64-entry read, and pass 5 finds the end. This matches the brief's arithmetic and the documented reason for the `+ 1` (`crates/custodian/src/orphan_identity.rs:206-210`).
- **Parallel re-implementation: no.** The marks come from `metadata::unlink` and `commit_overwrite`, and the pass is the production `run`. The only fixture shortcut is setting the public `placement` field before the production commit.
- **Is the new fixture more sensitive than the old one? Yes.** I made `read_window` (`orphan_identity.rs:1127`) read two entries too few per pass. The patched K3 fails with "no marker within 5 passes", and the pre-patch K3 stays green on the same mutant.
- **Side effect on the module's other tests: none.** `create` now sets `[0, 1, 2]` explicitly (`tests.rs:84`), and I confirmed that `plan_write` already gives that placement. All module tests pass, and K3 passed on five repeat runs.

## Notes (no action required)

- `tests.rs:711`: `assert!(passes <= K3_BOUND)` can never fail, because `passes_to_the_marker` either returns a count from `1..=K3_BOUND` or panics. The upper bound is still enforced, by the panic at `tests.rs:698`. The pre-patch `small <= 5` had the same property.
- `tests.rs:704`: "a namespace with four times the committed objects" is inaccurate. The 20 `doomed-*` objects (`tests.rs:655`) are committed too, so the sizes are 32 and 68 objects, about 2.1 times. Only the `kept-*` objects are 12 and 48. The old comment had the same slip. Fix it if the file is touched again; it does not justify a round.
- `tests.rs:712-715`: the `> 4` assertion depends on the exact fit at 64 entries. If production later learned to end a lap on a full window that drains the ledger, K3 would fail with "cost it no pass: 4 passes" although the documented bound still held (I tried this mutant). The brief chose this on purpose, so it is only a hint for whoever meets that failure.
- `check-gates.json`, row `C4-verify`: its title says "red pre-fix, green post-fix", but its log says "PASS (green-only)". The row is not evidence of a red. The evidence is the two reproductions above. The brief declared this in advance.
- `check-gates.json`, row `C5-mutants`: still pending. The mutants I tried are a few targeted ones, not a replacement for that sweep.

<!-- pdca:leaf-complete -->
