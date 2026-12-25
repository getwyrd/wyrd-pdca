## Summary
**User impact:** When a request to drain a storage server is damaged and cannot be read, rebalance ignores it without saying anything. The operator may be told all is well while the server is never emptied, and data moved off other servers can land on the very server they are trying to retire.

This change makes rebalance report each unreadable request, stop short of declaring success, and keep new data off the server it names.

One limit: the deployed custodian does not run rebalance yet (`crates/server/src/custodian.rs` passes it no rebalance context). The fix is in the rebalance loop itself, so an operator of a running server will not see the warning until that loop is wired in.

## What to look at
The main choice to judge is "report and hold". A damaged request no longer says whether the server should be drained or decommissioned, so rebalance does not guess:

- it moves nothing off that server and places no evacuated data on it;
- it carries out every request it can read, including a readable one for the same server written under another spelling of its id;
- it reports that it is blocked until the operator writes the record again or deletes it. A record whose key names no server can only be deleted.

An operator with an old damaged record will now see a blocked pass and one warning per pass until it is fixed.

To try it: `cargo test -p wyrd-custodian --test unreadable_drain_record`. By hand, store `not-a-lifecycle` under `desired:dserver:2` with a fragment on server 2 and run one rebalance step. Before this change it reports success and says nothing.

## Root cause
`draining_servers` dropped any row whose value was not UTF-8, was no known lifecycle, or was refused by the store as too large. Rebalance saw only that filtered map, so it answered `Satisfied` when the map was empty and left the dropped server in the pool of destinations.

## Fix
- A new crate-private `drain_records` sorts every row under `desired:dserver:` into readable or unreadable, including keys that name no server. The public `draining_servers` returns the readable half, so its answer is unchanged.
- Rebalance names each unreadable row once, before any other work, with the action `unreadable-drain-record` and the counter `rebalance_unreadable_drain_records`. The fault gives the value's length, never its contents.
- Destinations now exclude every server that any drain row names. Only readable rows put a server up for emptying.
- Any unreadable row makes the pass answer `Blocked`.
- The architecture runtime view and the `Reconciled::Blocked` doc describe the behaviour. One test comment that no longer held is corrected.

Not covered: a drain recorded after a pass has read the records does not stop a move already under way (#1120). No shipped store refuses oversized values yet (#1282), so that case is tested with a wrapper over in-memory redb that returns the typed error.

## Verification
- **Claim:** every row under the drain prefix is either read or kept as unreadable.
  **Checked:** `crates/custodian/src/desired_state.rs:196`.
- **Claim:** an unreadable record is named and counted, and its message gives the right remedy.
  **Checked:** `crates/custodian/src/rebalance.rs:186-201` and `:882-895`.
- **Claim:** a held server is never a destination, and the pass does not report success.
  **Checked:** `crates/custodian/src/rebalance.rs:202-207`, `:254`, `:582`.
- **Claim:** readable drains still run, records are left byte for byte, and a replaced or deleted record recovers on the next pass.
  **Checked:** `crates/custodian/tests/unreadable_drain_record.rs:374-558`.
- **Test:** `crates/custodian/tests/unreadable_drain_record.rs` — all 8 tests fail without the fix and pass with it. `cargo xtask ci` passes.
- **Not tested:** that records are named before a later store error ends the pass. The code does this, but no test would catch a change in that order.

Fixes #1303
