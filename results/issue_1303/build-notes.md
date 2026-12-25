# Build notes: issue 1303, round 3

Line numbers are on the patched tree, based on `bd13ee0` (still `main` on GitHub today).

I started from the round 2 patch, which `brief.md` points to, and changed what its three findings
named. The behaviour of the pass is the same as in round 2; only the message text and the tests
changed.

## The three findings from round 2

1. **The counter and the action were not tested: fixed.** `blocked_pass`
   (`crates/custodian/tests/unreadable_drain_record.rs:342`), which every case goes through, now
   checks that each naming event is on rebalance's audit target with the action
   `unreadable-drain-record`, and that `rebalance_unreadable_drain_records` rises by exactly one per
   unreadable row. The recovery case (`:498`) checks that it stays at 0. The `fault` text is checked
   for each kind of damage and for a key that names no server.
2. **Wrong remedy for a key that names no server: fixed.** `emit_unreadable_drain`
   (`crates/custodian/src/rebalance.rs:882`) now says such a record can only be deleted. A record
   that names a server keeps "written again or deleted". The test (`:393`) checks both texts, that a
   valid lifecycle under `desired:dserver:x` still blocks, and that deleting the row clears it.
   `docs/design/architecture/06-runtime-view.md:45` says the same.
3. **Prior art: searched again, and the brief's conclusion holds.** Results as of 2026-12-25:
   - 563 PRs in total, none open, 27 closed without merging. I compared each of the 27 with its merge
     base, by path.
   - Only **#647** (closed 2026-07-30, segmented chunk maps) touches `desired_state.rs` or
     `rebalance.rs`. It left `draining_servers` skipping unreadable records, and changed other parts
     of both files. It is not an earlier attempt at this.
   - In merged history only `185f66a` (which added it) and `ebc2bb3` (#1313, which left the
     `deferred: #1303` marker) add or remove a mention of `draining_servers`.
   - `gh` has no login in my sandbox, so I used GitHub's public API and the public PR heads.

## The change

- `crates/custodian/src/desired_state.rs:196` `drain_records` (new, crate-private) sorts every row
  under the drain prefix into `readable` or `unreadable`. No row is dropped. An unreadable row
  carries its key, the server the key names (if any) and the fault, which gives the value's length
  and never its contents. `draining_servers` (`:168`) is its `readable` half, so its public answer is
  unchanged. The `deferred: #1303` marker is gone.
- `rebalance.rs:190` names each unreadable row once, before any other work. With no readable drain
  the pass then answers `Blocked` (`:194`).
- `rebalance.rs:202`, `:222`: destinations exclude every server a drain row names, readable or not.
- `rebalance.rs:254`: any unreadable row withholds the certification.
- `rebalance.rs:580`: `deferred: #1120` where destinations are chosen.
- Docs: `06-runtime-view.md:45` and the `Reconciled::Blocked` doc (`reconciliation.rs:32`). One
  comment in `oversized_value_readers.rs:1650` said such a record "asks for nothing", which is no
  longer true. Only that comment changed there.

## Ruled out

- Changing what `draining_servers` returns: it is public, and an existing test pins it.
- Putting unreadable servers in the set the plan is built from: that empties them, which Decision 1
  and ADR-0045 decision 3 forbid. Hence two sets, one to empty and one to avoid.
- `Partial` as the answer: the next pass would not finish the job (Decision 2).

## Refuting the test

All runs used `engine/scripts/run-verify.sh` on a scratch clone, with the final patch.

- **(a) Genuine red? Yes.** With the production change reverted the test compiles and all 8 tests
  fail. With the fix all 8 pass. Those failures are all on the answer, which is checked first, so I
  also broke the fix one part at a time. Every variant below compiled:

  | Broken part | Tests that fail |
  |---|---|
  | counter deleted, renamed, or ticked twice | 8 of 8 each |
  | action renamed | 8 of 8 |
  | event moved off the audit target | 8 of 8 |
  | `fault` blanked | `alone_*` and `a_key_that_names_no_server_*` |
  | a key that names no server gets the old remedy | `a_key_that_names_no_server_*` |
  | no row named | 8 of 8 |
  | only the first row named | `every_unreadable_row_*` |
  | only the first row's server held, or only the last | `every_unreadable_row_*` each |
  | no server held | `every_unreadable_row_*` and both `it_is_not_chosen_*` |
  | held servers emptied too | `every_unreadable_row_*` and `the_readable_drains_*` |
  | the answer ignores the rows once a readable drain exists | 5 of 8 |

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
- Commit hooks: the hook wrapper itself was not run. I ran its secret scan (gitleaks) on each file in
  the patch, with no finding, and no path matches its file-name rule. It has no formatter.

## For sign-off

- An operator with an old damaged row will see `Blocked` and one warning per pass until it is fixed.
  That is the intended change.
- `set_lifecycle` and `clear_lifecycle` write only the canonical key, so a damaged
  `desired:dserver:02` has to be fixed or deleted under the key the event names.
- If two readable rows name one server with different lifecycles, the later key wins in
  `draining_servers`, as on the base.
- The test pins two short phrases of the message, because the wrong remedy was the finding. Rewording
  them will need a test edit.
- `deferred-findings.json` holds findings kept for you. I did not read or address them.
- My scratch files are still there: `/var/tmp/pdca/wyrd-pdca-9c587031/issue_1303/do/pdca-builder-1303-*`
  (clones, a build cache, logs). The session's permission check refused the cleanup, so they are left
  for the harness or for you to remove. Nothing in the bundle depends on them.
