# Adversarial review: issue 562

I could not refute the code change. One statement the patch makes false is still in the
architecture doc.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/architecture/06-runtime-view.md:130`: **the doc still gives the
  old behaviour as a reason, and now contradicts the paragraph this patch adds at `:47`.** Line 130
  says: "The role is not kept up on the empty fleet, because it never dials a server again after
  startup." Line 47 says: "Every pass dials the servers that were down at startup again." The patch
  corrected the same sentence in the code comment (`crates/server/src/cli/custodian_role.rs:394-395`:
  the loop would dial again, but a role up over an empty fleet hides the outage from its supervisor)
  and missed its copy in the doc. Fix: give line 130 that same reason. In the same paragraph, "A pass
  is bounded by what it may do …" also lacks the one connect timeout for the re-dials, which the patch
  did add to the matching doc comment (`crates/server/src/custodian.rs:797-800`). The three "NO
  FINDINGS" passes in `gate-logs/T4-batch-review.log` missed this.

- Minor, not worth a rebuild on its own; fold it in if the item above causes one.
  `crates/server/src/custodian.rs:1157`: the unit test awaits `redial_absent` with no bound of its
  own. I removed the `tokio::time::timeout` in `AbsentDServer::dial` (`:260`), which is the regression
  this test is there for. The test then hung instead of failing: it was killed at 100 s, exit 124. With
  the clock paused and no timer armed, nothing ever wakes it. A `tokio::time::timeout(10 * timeout, …)`
  around the call makes it a failure with a message. Both DST rows stay green with that regression,
  because the simulated peer ends its own silent dials. I have no result for it from the subprocess
  test: the hang came first.

- Nit: `crates/server/src/custodian.rs:232-234`: the `DServerConnector::connect` doc still says an
  `Err` "is a *startup-unreachable* peer". The run loop's re-dials now get that `Err` too.

## Attempted to refute, could not

- **The red→green evidence holds.** With `crates/server/src` put back to the base and the new test
  kept, 4 of 6 legs fail, as `C4-verify` says, and for the claimed reasons. (a), the one-by-one leg and
  (c) run out of passes waiting for the server to be taken back in. (b) fails on a real `DATA IS LOST`
  line from the base. (d) and the restore refusal are green on the base; the brief says so for (d). The
  legs run the built `wyrd` binary over real gRPC, not a copy of the logic.
- **Mutants by hand** (`C5-mutants` is still pending, so no gate covers this yet). Each was run against
  `wyrd-server --lib`, `custodian_day_one`, `custodian_reconnects_a_peer` and the two new DST rows:
  - `break` after the first server that connects (the survivor from round 1): now caught by the unit
    test, the one-by-one leg and both DST rows.
  - Dials one after the other: caught by the unit test, leg (d) and DST.
  - Absent servers left out of `unreachable` (`custodian.rs:888`): caught by leg (b) and DST.
  - GC gate on `configured.len()` instead of the operator's fleet size: caught by five legs and DST.
  - Re-dial after the server list for the pass is taken, so a returning server is in neither list for
    that pass: caught by leg (b) and DST.
- **A seed that breaks the new DST rows.** The gate sweeps 50 seeds. I ran 9,000 for each row (three
  ranges of 3,000): no failure.
- **Flaky timing in the subprocess test.** Three runs in a row, then four copies at once beside 40
  busy loops on 32 cores: all green, about 18.6 s each.
- **Several servers that accept a connection and never answer.** They count as connected, so their
  health probes add up one after the other. The brief puts that out of scope, and a server in that
  state at startup already behaves this way on the base, so I do not count it against the patch.

<!-- pdca:leaf-complete -->
