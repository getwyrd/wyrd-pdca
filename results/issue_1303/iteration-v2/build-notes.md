# Build notes: issue 1303, round 2

Line numbers are on the patched tree, based on `bd13ee0`.

## What changed since round 1

Round 1 was sent back because no test put two unreadable drain records in one pass, so "every row is
named and held" was not tested. The production code already did it; only the proof was missing.

- New case `every_unreadable_row_is_named_and_its_server_is_held`
  (`crates/custodian/tests/unreadable_drain_record.rs:490`). Four rows are unreadable at once:
  `desired:dserver:02`, `:2`, `:4` and `:x`, with the three kinds of damage mixed among them. It
  runs once with no readable drain and once with server 1 draining. Each row is named once and kept
  byte for byte, the fragments on servers 2 and 4 stay, neither server receives one, and both passes
  answer `Blocked`.
- `blocked_pass` (`:319`) now takes all the unreadable rows of the pass.
- In `rebalance.rs`, one over-long comment line from round 1 is reflowed. No production code changed
  between the rounds.

## The change

- `crates/custodian/src/desired_state.rs:196` `drain_records` (new, crate-private) reads every row
  under the drain prefix and sorts it into `readable` or `unreadable`. No row is dropped. An
  unreadable row carries its key, the server the key names (if any) and the fault. The fault gives
  the value's length, never its contents. `draining_servers` (`:168`) is now its `readable` half, so
  its public answer is unchanged. The `deferred: #1303` marker is gone.
- `crates/custodian/src/rebalance.rs:189` names each unreadable row once, before any other work.
  With no readable drain it then answers `Blocked` (`:194`). Otherwise it plans from the readable
  servers only.
- `rebalance.rs:202`, `:222`: destinations exclude every server a drain row names, readable or not.
- `rebalance.rs:254`: any unreadable row withholds the certification.
- `rebalance.rs:881` `emit_unreadable_drain`: action `unreadable-drain-record`, counter
  `rebalance_unreadable_drain_records`, key escaped by `gc::object_name`.
- `rebalance.rs:580`: `deferred: #1120` where destinations are chosen.
- Docs: `docs/design/architecture/06-runtime-view.md:45`, and the `Reconciled::Blocked` doc
  (`reconciliation.rs:32`). One comment in `oversized_value_readers.rs:1650` said such a record "asks
  for nothing", which is no longer true. Only that comment changed there.

## Ruled out

- Changing what `draining_servers` returns: it is public, and an existing test pins it.
- Putting unreadable servers in the set the plan is built from: that empties them, which the brief's
  Decision 1 and ADR-0045 decision 3 forbid. Hence two sets, one to empty and one to avoid.
- `Partial` as the answer: the next pass would not finish the job (Decision 2).

## Refuting the test

All runs below used `engine/scripts/run-verify.sh` on a scratch clone.

- **(a) Genuine red? Yes.** With the production change reverted, the test compiles and all 8 tests
  fail (`Satisfied` or `Changed` where `Blocked` is due). With the fix, 8 of 8 pass. Those failures
  are all on the answer, because that assertion comes first, so I also broke the fix one part at a
  time:

  | Broken part | Tests that fail |
  |---|---|
  | only the first unreadable row is named | the new one only |
  | only the first row's server is held | the new one only |
  | only the last row's server is held | the new one only |
  | no unreadable row's server is held | the new one and both `it_is_not_chosen_*` |
  | held servers are emptied too | the new one and `the_readable_drains_on_both_sides_*` |
  | the answer ignores the rows once a readable drain exists | 5 of 8 |
  | no row is named | 8 of 8 |

  The first three are the gap from round 1: the seven older tests pass with each of them.
- **(b) Production path? Yes.** Every pass goes through `reconcile_step` with a `RebalanceContext`,
  over the real in-memory redb store. The D servers are in-process maps.
- **(c) Fixture includes the fault? Yes.** The damaged rows are in the store on every blocked pass.
  The refused form uses a wrapper that returns the seam's typed error, since no shipped store refuses
  a value yet (#1282). That leg shows the behaviour against the seam's contract, not against a
  shipped store.

## Gates

- `engine/scripts/run-verify.sh`: PASS, red without the fix and green with it (8 tests).
- `engine/xtask.sh ci` (`cargo xtask ci`): all checks passed on the final tree. It covers
  `cargo fmt --check`, clippy and `typos`.
- Commit hooks: the hook wrapper itself was not run. I ran its secret scan (gitleaks 8.30.1) on each
  file in the patch, with no finding, and no path matches its file-name rule. It has no formatter.

## For sign-off

- If two readable rows name one server with different lifecycles, the later key wins in
  `draining_servers`, as on the base.
- An operator with an old damaged row will see `Blocked` and one warning per pass until it is
  rewritten or deleted. That is the intended change.
- `clear_lifecycle` deletes only the canonical key, so a damaged `desired:dserver:02` has to be
  deleted by the key the audit event names.
- Two findings from round 1 were held for you in `deferred-findings.json`. I did not read or address
  them.
