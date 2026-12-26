# Build notes: issue 1303

Line numbers are on the patched tree, based on `bd13ee0`.

## The change

- `crates/custodian/src/desired_state.rs:196` `drain_records` (new, crate-private) reads every row
  under the drain prefix and sorts it into `readable` or `unreadable`. No row is dropped.
  An unreadable row carries its key, the server the key names (if any) and the fault. The fault
  gives the value's length, never its contents. `draining_servers` (`:168`) is now its `readable`
  half, so its public answer is unchanged. The `deferred: #1303` marker is gone and the doc comment
  is corrected.
- `crates/custodian/src/rebalance.rs:186` names each unreadable row once, before any other work.
  With no readable drain it then answers `Blocked`. Otherwise it plans from the readable servers only.
- `rebalance.rs:202`, `:222`: destinations exclude every server a drain row names, readable or not.
- `rebalance.rs:254`: any unreadable row withholds the certification.
- `rebalance.rs:881` `emit_unreadable_drain`: action `unreadable-drain-record`, counter
  `rebalance_unreadable_drain_records`, key escaped by `gc::object_name`.
- `rebalance.rs:580`: `deferred: #1120` where destinations are chosen.
- Docs: `docs/design/architecture/06-runtime-view.md:45`, and the `Reconciled::Blocked` doc in
  `reconciliation.rs`. In `oversized_value_readers.rs` one comment said such a record "asks for
  nothing", which is no longer true. Only that comment changed.

## Ruled out

- Changing what `draining_servers` returns: it is public, and an existing test pins it.
- Putting unreadable servers in the set the plan is built from: that empties them, which the brief's
  Decision 1 and ADR-0045 decision 3 forbid. Hence two sets, one to empty and one to avoid.
- `Partial` as the answer: the next pass would not finish the job (Decision 2).

## Refuting the test

- **(a) Genuine red? Yes.** With only `crates/custodian/src` reverted, the test compiles and all 7
  tests fail (`Satisfied` or `Changed` where `Blocked` is due). With the fix, 7 of 7 pass.
  Every one of those failures is on the answer, because that assertion comes first. So I also broke
  the other parts one at a time, with the answer left correct:
  - destinations exclude only the readable drains: the two `it_is_not_chosen_*` tests
    fail, as the fragment lands on server 2.
  - held servers are emptied too: `the_readable_drains_on_both_sides_are_carried_out` fails, as the
    fragment leaves server 2.
- **(b) Production path? Yes.** Every pass goes through `reconcile_step` with a `RebalanceContext`,
  over the real in-memory redb store. The D servers are in-process maps.
- **(c) Fixture includes the fault? Yes.** The damaged row is in the store on every blocked pass, in
  all three forms. The refused form uses a wrapper that returns the seam's typed error, since no
  shipped store refuses a value yet (#1282). That leg shows the behaviour against the seam's contract,
  not against a shipped store.

## Gates

`cargo xtask ci` (through `engine/xtask.sh`): all checks passed on the final tree. Two earlier runs
failed only `render_site.py --check` and the advisory database fetch, because the sandbox had not
been given their hosts (`cdn.jsdelivr.net`, `github.com`). Both pass with those hosts allowed.

The commit hooks were not run. They are gitleaks and a file-name check; there is no formatter hook,
and `cargo fmt --check`, clippy and `typos` are part of the gate above.

## For sign-off

- If two readable rows name one server
  with different lifecycles, the later key wins in `draining_servers`, as on the base.
- An operator with an old damaged row will see `Blocked` and one warning per pass until it is
  rewritten or deleted. That is the intended change.
