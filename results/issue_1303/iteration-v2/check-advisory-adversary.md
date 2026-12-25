# Adversarial review — issue 1303

**Result:** I could not refute the fix. The behaviour holds on every input I tried. I did find two
small defects in the operator signal it adds.

Line numbers are for `bd13ee0` plus `patch.diff`, in a scratch clone. `$PDCA_TARGET` is checked out
at `00e8c93`, which predates that base (no `rows_under` in `desired_state.rs`), so they do not match
that checkout.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/rebalance.rs:882`: no test covers the new counter
  `rebalance_unreadable_drain_records` or the action `unreadable-drain-record` (`:885`), yet
  `docs/design/architecture/06-runtime-view.md:45` publishes both names. **Failing case:** I deleted
  the counter line, and `unreadable_drain_record`, `oversized_value_readers` and `rebalance` all
  stayed green. Blanking the `fault` text also stays green (first two suites). The cause is
  `Audit::naming` (`crates/custodian/tests/unreadable_drain_record.rs:195`), which accepts any audit
  event with any field equal to the key. The repo already treats this as a gap for the sibling event
  in the same loop: `crates/custodian/tests/segmented_map_rebalance.rs:459` says an action check
  alone leaves the counter "free to be dropped or renamed", and that the counter "is what an
  operator's alert is wired to". `C5-mutants` will not catch it: the mutant
  `emit_unreadable_drain -> ()` does not build under `-D warnings`. Fix: in `blocked_pass`, assert
  the action, and one counter tick per unreadable row.
- NEEDS-HUMAN [impl] — `crates/custodian/src/rebalance.rs:888`: the audit message gives a wrong
  remedy for a key that names no server. It says the pass certifies nothing "until the record is
  written again or deleted". **Failing case:** I put `not-a-lifecycle`, then `draining`, then
  `decommissioning` under `desired:dserver:x`. Every pass answered `Blocked` with the same message.
  Only deleting the row clears it. The patch's own test shows this too: it expects `Blocked` for the
  value `draining` under that key (`unreadable_drain_record.rs:361`). The doc comment at `:879` says
  the same. Low severity, since the `fault` field gives the true cause. Fix: say that a row whose
  key names no server can only be deleted.

## What I tried and could not break

- **Red→green.** Reproduced: 8 of 8 fail on `bd13ee0`, 8 of 8 pass with the patch, all through the
  production `reconcile_step`. One limit: every red stops at the same line (`:325`, the `Blocked`
  answer), so the red leg never reaches the placement assertions. I tested those by mutation.
- **Hand mutations, one at a time.** Each of these turns the new test red:
  - the held server is not excluded as a destination (fails exactly the destination cases);
  - only the first unreadable row is named, or only its server is held (the round 1 finding, now
    covered);
  - no row is named;
  - held servers are emptied too;
  - the hold wins over a readable row for the same server;
  - a key that names no server is skipped.
- **`cargo mutants` on this diff.** 11 mutants: 4 caught, 0 missed, 7 did not build. I read the
  build logs of two of the 7, and both failed on unused variables under `-D warnings`. A clean C5
  row therefore covers only 4 mutants.
- **Other key spellings.** An unreadable `desired:dserver:+2` or `desired:dserver:0002` holds
  server 2 and is named.
- **Store fault after the drain read.** With the `inode:` scan failing, the pass returns the error
  and the record is still named once, as the comment at `rebalance.rs:187` claims. No test pins that
  order: naming the rows after the scan stays green. Not worth a round by itself.

## Notes, not sign-off items

- `reconciliation_status` can disagree with the loop about a held server. With the loop at
  `Blocked`, it answers `Pending` if the server holds fragments and `Satisfied` if it holds none.
  Its docs say `Pending` means an evacuation "is running and will finish"
  (`crates/custodian/src/desired_state.rs:115`), which is not true of a held server. The brief puts
  this query out of scope and the patch does not change it, so it belongs in a follow-up issue.
- No deployed role runs rebalance today. Nothing outside tests builds a `RebalanceContext`, and its
  own doc says so (`rebalance.rs:95`). The PR's user-impact line should not imply that running
  clusters are affected.

<!-- pdca:leaf-complete -->
