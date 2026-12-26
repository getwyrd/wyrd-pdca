# Adversary review: issue 1303

**Result:** I could not refute the fix. I found one gap in the tests and one question for sign-off.

**Which source the line numbers use:** `$PDCA_TARGET` is checked out at `00e8c93`, an ancestor of the brief's base `bd13ee0`, and `patch.diff` is written against `bd13ee0`. I exported `bd13ee0` from the target's own git objects into scratch and applied the patch there. Lines in `crates/custodian` refer to that patched tree. `crates/server/src/custodian.rs` is identical in both commits.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/tests/unreadable_drain_record.rs:318` (`blocked_pass`): no test puts two unreadable drain records in one pass, so "every row is named and held" is not tested.
  - **Failing case:** I changed `crates/custodian/src/rebalance.rs:189` and `:202-207` to name and hold only the first unreadable row. All 7 new tests still passed, and so did the rest of `cargo test -p wyrd-custodian`. With that change, the second damaged request is lost without a word, which is the defect this issue is about.
  - **The shipped code is correct.** My probe drained server 1 with unreadable records for servers 2 and 5. Each record was named once, neither server was chosen, and the fragment went to server 6.
  - **Fix:** add that case to the test file. No production change is needed.

- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:547-556`, `:841-850`, `:947-956`: the deployed custodian never runs rebalance, so this fix does not yet reach an operator.
  - These are the only three `reconcile_pass` calls in `crates/server/src`, and each passes `None` for `rebalance`. Only tests build a `RebalanceContext`.
  - The gap predates this patch and is not a reason to reject it.
  - It does affect two claims. The new sentence in `docs/design/architecture/06-runtime-view.md:45` says a damaged row "is named to the operator on the audit seam each pass". The PR's user-impact opener, not yet drafted, should not say operators will now see the alert.
  - **To decide:** is it enough to word the PR as a fix to the loop, with the wiring tracked separately? I found no tracking marker for it in the server source.

## What I tried and could not break

- **Red to green, re-run.** On the base sources all 7 tests fail. With the patch all 7 pass. They go through the production `reconcile_step`, not a copy of it.
- **Assertions hidden in the red run.** Every red failure stops at the same line, the `Blocked` check at `unreadable_drain_record.rs:323`, so C4-verify alone does not show that the later placement checks work. I tested those with one mutation each, and each was caught:
  - Excluding only readable drains as destinations fails both (b) tests, with the fragment landing on server 2.
  - Emptying the held server as well fails (c)/(d).
  - Letting the hold win over a readable row for the same server fails (f).
  - Dropping the unreadable rows from the final answer fails four tests.
- **Odd rows.** I tried an empty value, `draining\n`, `DRAINING`, and the keys `desired:dserver:+2`, a zero-padded `2`, `desired:dserver:` and an id too large to parse. Each pass answered `Blocked` and named the row once. Server 2 was never chosen when the key named it.
- **Everything held.** With unreadable rows for every free server, for a server outside the fleet, and two for server 2, nothing moved and every row was named.
- **Neighbouring suites.** The custodian unit tests, `oversized_value_readers`, `rebalance`, `segmented_map_evacuate` and `staged_drain_status` all pass with the patch.

## Not checked

- I did not run a `cargo mutants` sweep. The C5-mutants row is still pending, so the hand mutations above are the only mutation evidence so far.
- I did not re-run `cargo xtask ci`. I relied on the C4-ci log, which ends with "all checks passed".

<!-- pdca:leaf-complete -->
