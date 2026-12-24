# Build notes — issue 1298, iteration 2

Line numbers are on the target base `00e8c93` unless marked "new".

## What changed

- `crates/core/src/metadata/pending.rs:1` — `REVOKED_EXPIRY_MILLIS` (still 0) moves here from
  `crates/custodian/src/gc.rs:393-402`, and `:111` gains `PendingEntry::is_revoked`. GC writes the
  constant (`gc.rs:2054`) and tests it with the method (`gc.rs:2111`); the sweep uses the same method.
  Stored bytes do not change. The field doc at `:44-46` is updated.
- `crates/core/src/write.rs:902-948` — `sweep_expired_leases`:
  - leaves every revoked entry, unreported;
  - deletes an entry only on condition that it still holds the bytes read;
  - commits at most `MAX_BATCH_OPS / 2` = 250 leases at a time, two operations each;
  - on a conflict, tries that batch's entries once more, one by one. One that conflicts again is left.
- `crates/core/src/write.rs:950-957` — `parse_pending_key` accepts only the key a writer spells.
- `crates/core/src/write.rs:22-25`, `:972-984`, `:1000` — module doc, the doc of
  `UnreadablePendingEntries`, and its message ("row(s)", since a key can now be the reason).
- `crates/core/src/write.rs:1148` — one unit test in the existing `mod tests`. `cargo mutants` runs
  only the mutated crate's tests, so the custodian test alone would leave core's mutants alive.
- `crates/dst/tests/custodian.rs:8767` (property 23), `:12994` (two campaign tests), `:13245` (replay
  list) — the seeded leg.

`// deferred: #1302` is where the sweep deletes the entry (new `write.rs`, `ExpiredLease::delete`).

## The carry-forward finding

Round 1 deleted an expired entry whose key names no chunk, and told nobody. It also answered
"reclaimed 7" for `pending:07` while GC's revoked `pending:7` still stood.

The sweep now applies GC's own rule (`gc.rs:2105-2110`): a key that `metadata::pending_key` does not
spell is left in place and named, here in `UnreadablePendingEntries.skipped` as
`RecordError::MalformedKey`. `an_entry_under_a_key_no_writer_spells_is_skipped_and_reported` covers
`pending:not-a-chunk`, `pending:01298` and `pending:+1298`, alone and beside a lease that is swept.

**Behaviour change to weigh at sign-off:** a store holding such a key now makes the sweep answer `Err`,
where the base answered `Ok`. As in GC, this holds whether or not that entry has expired.

The brief cuts the finding off mid-sentence, so I read its full text in
`iteration-v1/check-advisory-adversary.md`. My read of round 1's `patch.diff` and `build-notes.md` was
refused by the session's permission check. An earlier command of mine had already printed that patch,
but only the start of its output was shown, a directory listing, and I did not open the rest. This
patch is written from the brief and the finding, not from round 1's code.

## Evidence

All through the project's runners.

| Run | Result |
|---|---|
| `engine/xtask.sh ci`, final tree | all checks passed, incl. DST at 50 seeds, typos, deny |
| `engine/scripts/run-verify.sh`, final patch | PASS: 5 of 5 red with production reverted, 5 of 5 green |
| `engine/xtask.sh dst`, partial fix (skips revoked, no precondition) | red: both new seeded legs and the replay list; the other tests pass |
| `run-verify.sh`, same partial fix | red: (d) only |
| `run-verify.sh`, precondition but no revoked check | red: (a)/(c), (b), key test |
| `run-verify.sh`, no key check | red: key test only |
| `scripts/mutants-in-diff` | 17 mutants, 17 caught |

`run-verify.sh` ran with `WYRD_REPO` / `WYRD_VERIFY` pointing at a scratch clone.

The seeded leg under the partial fix fails on the property itself: "the sweep 2 ms in: GC revoked the
lease, and its entry is not as GC left it", left `None`, right `{"lease_expiry_millis":0}`. The coverage
leg fails one landing earlier, because the simulated TiKV answers `Err` to a blind batch that loses a
lock race.

My first `ci` and `dst` runs were red for a reason of my own: two constants in the seeded leg reused
names already in that file, so it did not compile. I renamed them and discarded both runs as evidence.

Commit hooks: `cargo fmt --check` is clean, and gitleaks (the repo's pre-commit hook) finds nothing in
the five files.

## Refuting my own test

- **(a) Genuine red? Yes.** With production reverted, all five fail on the defect: (a)/(c) reports 1298;
  (b) leaves 3 fragments on disk with no record; (d) answers `[1298, 2000, 3000]`; (e) sends one commit
  of 501 operations; the key test finds the entries deleted.
- **(b) Production path? Yes.** The tests call the real `reconcile_step`, `sweep_expired_leases` and
  `renew_pending`. Only the stores are doubles.
- **(c) Fixture includes the fault? Yes.** The revoked entry is written by a real GC pass, and
  `Rig::revoke` asserts the value changed and the fragments are still there. In (d) the pass and the
  renewal run between the sweep's read and its commit. The seeded coverage leg asserts all three orders
  are reached, including a revocation after the sweep's read.

## Alternatives ruled out

- **Skip revoked entries only.** Fails (d) and the seeded leg (above).
- **Leave a conflicting batch whole for the next sweep.** Saves the 6-line retry loop, but one changed
  entry would cost up to 249 others, which Scope forbids.
- **Report changed entries to the caller.** Scope says they are not a fault and are left out.

## Limits

- No networked backend was run. Conflicts were exercised on in-memory stores, redb and the
  simulated-TiKV model.
- If a commit's own result is unknown, the sweep returns the store's error, as before. The caller does
  not learn which entries earlier commits deleted; the doc comment says so.
- Unchanged, as scoped: fragments of an ordinary expired lease stay on disk (#1302), and GC keeps a
  revoked entry it has no fragment to reclaim for (#1301).
