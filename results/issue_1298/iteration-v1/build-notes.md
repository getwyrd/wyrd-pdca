# Build notes — issue 1298, lease-sweep-keeps-revoked-entries

Line numbers are the patched worktree's (base `main` @ 00e8c93), unless marked "base".

## What changed

- `crates/core/src/metadata/pending.rs:13` — `REVOKED_EXPIRY_MILLIS` (still 0) moves here from
  base `crates/custodian/src/gc.rs:402`, with its rationale. `PendingEntry::is_revoked` (`:127`)
  is the one test for it. The field doc (`:56-60`) says the sweep leaves such an entry.
- `crates/custodian/src/gc.rs:2044`, `:2101` — GC writes the core constant and calls `is_revoked`.
  No behaviour change and no change to the stored bytes. Three doc references follow.
- `crates/core/src/write.rs:966` — `sweep_expired_leases`:
  - skips revoked entries;
  - pairs each delete with a precondition on the exact bytes read (`ExpiredLease::delete`, where
    `// deferred: #1302` sits, `:922`);
  - commits at most `SWEEP_BATCH = MAX_BATCH_OPS / 2` leases at a time (`:908`);
  - on `Conflict`, retries each lease of that batch alone, and drops one that loses again.
  This is the shape of GC's `revoke_expired_leases`. The docs of the sweep, the module (`:22-27`)
  and `UnreadablePendingEntries` are updated.
- `crates/custodian/tests/gc_revoked_lease_sweep.rs` — new: legs (a)-(c), (d), (e), and (e) with a
  store fault on the second commit.
- `crates/dst/tests/custodian.rs` — "property 23": a seeded leg, a coverage leg, and an entry at the
  end of the regression-seed replay, so earlier properties keep their random streams.

## Decisions

- **Not taken: only skip entries read as revoked.** It fails (d); shown red below.
- **Not taken: one conditional batch, retried whole after a re-read.** One contended entry could keep
  costing the others, and the brief requires that a changed entry costs only itself.
- **A small behaviour change to know about: keys that do not parse.** Base deletes an expired entry
  under a key like `pending:junk` only if some parseable lease was reclaimed in the same call. That
  was a side effect of its `if !reclaimed.is_empty()`. Now such an entry is deleted whenever it is
  expired, and is still not reported, as before. Keeping the quirk needed a special case for an
  accident; a policy for such keys is outside this brief.
- **On a store error** the ids deleted by earlier commits are not returned, since the result is the
  store's error. The brief asks for that ("still ends the call, as today"), and the doc says so.
- **Architecture docs** are untouched: the brief puts them out of scope, as they already state the rule.

## Refuting the test

**(a) Genuine red? Yes.** Final test file, with the `src` changes reverted: all 4 tests FAIL.
- (a)-(c): the sweep returns {1,2,3} instead of {2,3}, so it took the revoked chunk.
- (d): it returns {1,2,3} instead of {3}.
- (e): "a commit of 501 operations".
- (e) with a fault: base sends a single commit, so the second is never reached.

With the fix all 4 pass. Two partial fixes were also tried:

| Variant | Custodian test | Seeded leg (50 seeds) |
|---|---|---|
| skips read-as-revoked, blind delete (the brief's partial fix) | (d) red | both red |
| conditional delete, no revoked check | (a) red | both red |

The brief's partial fix goes red in the seeded leg partly because the simulated store answers `Err`
to a blind batch that loses a lock race. So it was also run with those errors tolerated, and the leg
then fails on the invariant itself: "a committed revocation lost its entry", `left: None`,
`right: {"lease_expiry_millis":0}`.

My first version of the seeded leg passed that last variant: it took the winner from the sweep's own
report. It now takes it from what GC's commit was answered.

**(b) Production path? Yes.** The tests call `wyrd_custodian::reconcile_step`,
`wyrd_core::write::sweep_expired_leases` and `metadata::renew_pending`. Only the stores are doubles.

**(c) Fixture includes the fault? Yes.** A real GC pass writes the revoked entry, held by a
`retire:bytes:` row, and the revocation, with the fragments still on disk, is asserted first. In (d)
that pass and the renewal run inside the gap. The seeded coverage leg asserts that all three orders
occur: sweep first, GC first, and GC between the sweep's read and its commit.

## Checks run

- `cargo xtask ci` on the final tree: "all checks passed", which includes `wyrd-dst` at 50 seeds. It
  needed network access to `github.com` (advisory database) and `cdn.jsdelivr.net` (site check).
  Earlier runs failed those two steps on the sandbox's network block, and one failed clippy on a lock
  held across an await in the new test, since fixed.
- Red/green legs used `cargo test` for the one target, always under `timeout`. The engine's
  `run-verify.sh` was not run: its checkout is outside the directories this leaf may write.
- The repo's pre-commit hook is a secret scan (gitleaks); it was not run. `cargo fmt --check` is clean.

No external dependency was missing.
