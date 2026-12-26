# Adversarial review: issue 1303

**Result: I could not refute the fix.** I found one small test gap and no failing input. Nothing here needs a human decision or another build round, so no bullet carries a NEEDS-HUMAN tag.

I ran everything below in a scratch copy of the target, not from the gate logs.

## Finding

- `crates/custodian/src/rebalance.rs:187`: the comment promises that unreadable records are named "before any work, so a later store fault cannot cost the operator its name". No test covers that order. **Case:** I moved the naming loop (`:189`) to the end of the pass, and all 8 tests in `unreadable_drain_record.rs` stayed green. With server 1 draining, `junk` under `desired:dserver:2` and a store that fails the `inode:` read, the moved version returns the error and names nothing. The patch as shipped names the record once and then returns the error, so **the code is right** and only the test is missing. The brief does not ask for this case, so I would not rebuild for it alone.

## What I tried and could not break

- **The red→green evidence.** With the base `desired_state.rs` and `rebalance.rs`, all 8 tests fail. With the fix, all 8 pass. They call the real `reconcile_step` (`crates/custodian/tests/unreadable_drain_record.rs:348` asserts its answer), not a copy of it. 200 repeat runs of the test binary had no failure.
- **"Red for only one reason."** On the base, every test stops at the same `Blocked` assertion (`unreadable_drain_record.rs:348`), so the red run alone does not prove the checks on destinations, holding and readable drains. I broke each part separately, and each break was caught:
  - Destinations exclude only the readable drains (`rebalance.rs:582`): 3 tests fail, because the fragment lands on server 2.
  - Destinations exclude only the unreadable ones: 7 fail.
  - The held server is emptied too: 2 fail.
  - The pass stops early when any record is unreadable, without carrying out the readable drains: 5 fail.
  - The final answer ignores unreadable records (`rebalance.rs:254`): 5 fail.
  - A key that names no server is skipped (`crates/custodian/src/desired_state.rs:207`): 2 fail.
  - The counter is dropped (`rebalance.rs:887`): all 8 fail. This closes the gap reported in round 2.
- **Odd keys and values** (`desired_state.rs:199`). Each of these answers `Blocked`, counts one record and leaves the fragments in place: an empty id, `-2`, a space before or after the 2, an id too large for the type, an empty value, `draining` with a trailing newline, and `junk` under `+2`. A readable `+2` drains server 2, because the existing key parser accepts it.
- **The remedy text** (`rebalance.rs:884`). It now says that a key naming no server can only be deleted, and the test checks both wordings. For a row under a second spelling (`desired:dserver:02`), `set_lifecycle` and `clear_lifecycle` write only `desired:dserver:2`, so the pass stays `Blocked` after either call. The event names the exact row to fix, so the text is still correct.
- **Neighbouring tests.** `oversized_value_readers` (123), `rebalance` (10) and `segmented_map_rebalance` (5) pass with the fix.

## Limits

- `C5-mutants` is still pending in `check-gates.json`. The breaks above were made by hand and do not replace that sweep.
- `reconciliation_status` (`desired_state.rs:292`) still answers `Pending`, or `Satisfied` once the server is empty, for a server whose record cannot be read. The brief puts that function out of scope, so I do not raise it as a finding.

<!-- pdca:leaf-complete -->
