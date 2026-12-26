## Summary
**User impact:** once the metadata store starts refusing very large records (over 100,000 bytes), a single such record would stop background maintenance: cleanup of unused data, repair, rebalancing and recovery after a restore would all fail on every run until an operator fixed that one record. No shipped store does this yet, so nothing changes in production today.

This PR makes the maintenance service treat a record the store refuses to return the same way it already treats a damaged record: set it aside, and carry on with the healthy ones.

Reported in [#1281](https://github.com/getwyrd/wyrd/issues/1281).

## What to look at
- **The rule:** for each reader, a refused record should give the same result and counters as a short record that cannot be decoded. Only message text may differ.
- **The exception to check closely:** when a fragment is moved, a refused "safe to delete after" mark on its old position no longer blocks the move. The mark is re-checked and re-stamped just after. See "Known gap" below.
- **To try it:** `cargo test -p wyrd-custodian --test oversized_value_readers`. The tests wrap the in-memory store so that it refuses large values, and run each case on the plain store as well.

## Root cause
The custodian's readers contained values they could not decode, but passed a store's `ValueCeilingExceeded` error straight up with `?`. That error ended the whole pass instead of affecting only its row.

## Fix
- Readers using `get`, `scan` and `scan_page` in `crates/custodian` now send a refused key to the branch an undecodable value takes. Paged walks keep refused keys in key order, so budget and progress checks cover them.
- Core's existing "bytes or refusal" type and page merge are made public and reused, rather than copied.
- Where a write would need the unread bytes as its precondition:
  - orphan-identity lap records and markers are replaced without it, under the other conditions already required;
  - the owned-walk bookmark is replaced or cleared without it;
  - a refused owned entry of an aborted upload is deleted under the session record's exact bytes;
  - a committed object's move goes ahead without pinning the refused mark, never overwrites it, and then settles it in a second commit;
  - an upload part's repair is withheld, as for a mark that does not decode.
- The reaper counts a session record that became refused under its fence as moved, not as a store fault.
- `06-runtime-view.md` is updated to match.

`draining_servers` still skips a refused record silently, as it skips an undecodable one (`deferred: #1303`).

**Known gap.** The move and the re-stamp of a refused vacated mark are two commits. It takes another writer replacing or clearing that mark while the move is in flight. Then a crash, store fault or unknown commit outcome before the second write leaves the older mark or none, and a GC pass in between can delete the old fragment inside its grace period. No precondition can name a value that no read returns, so closing this needs a durable record. It is not closed here, has no tracking issue yet, and needs closing before any store refuses values. The threat model (`14-threat-model.md`) does not record it yet.

## Verification
Paths and lines are for this branch.

- **Claim:** a refused record is handled like an undecodable one, and healthy rows on both sides of it are still processed.
  - **Checked:** `crates/custodian/src/gc.rs:2409` (`checked_page` merges refused keys into the page); `crates/custodian/tests/oversized_value_readers.rs:607` (the comparison harness).
  - **Test:** `crates/custodian/tests/oversized_value_readers.rs`: all 123 pass with the change; with the production code reverted, 63 fail and 60 pass. 59 of those 60 use the plain store, which the old code already handled. The other (a segment damaged during a move) covers behaviour the old code already had.
- **Claim:** a refused vacated mark does not stop a move, and a mark at least as new as the move is left alone.
  - **Checked:** `crates/custodian/src/premark.rs:605` (no precondition on the refused mark), `:653` (second write), `:671` (newer mark left), `:725` (a malformed placement writes nothing).
  - **Test:** same file, `:1700`, `:1761`, `:1813`, `:1869`; seeded simulation in `crates/dst/tests/custodian.rs:9143`. The simulation checks the grace period after the movers finish, so it does not cover the gap above.
- **Claim:** the reaper does not hold an upload whose record became refused under its fence.
  - **Checked:** `crates/custodian/src/reaper.rs:1591`.
  - **Test:** `oversized_value_readers.rs:2368`.
- **Claim:** an owned entry that could not be read survives if its session changes before the delete.
  - **Checked:** `crates/custodian/src/retirement/sessions.rs:599`.
  - **Test:** `oversized_value_readers.rs:2865`.
- **Claim:** replacing lap records stays safe when a restore or a second pass races it.
  - **Test:** seeded simulation in `crates/dst/tests/custodian.rs:8782`.
- **Full suite:** `cargo xtask ci` passed, simulation included.
- **Not covered:** no run against a real FoundationDB or TiKV store. The refusal is produced only by test wrappers.

Fixes #1281
