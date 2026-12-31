# Adversarial review: issue 562 / custodian-reconnects-peer-down-at-boot

**Result:** I could not break the fix. I did break its test suite: one mutant that brings #562 back
passes every test that covers the changed code. I ran everything below in a scratch copy of the
target, except where a bullet says otherwise.

## Needs action

- NEEDS-HUMAN [impl] — **No test covers a pass in which one absent server connects and another does
  not, so forgetting a server again would go unnoticed.** `redial_absent` empties the list first
  (`std::mem::take(absent)`, `crates/server/src/custodian.rs:282`) and relies on the `Err` arm to put
  each unreached server back (`:297`). I added a `break` after `configured.push(connected)` (`:289`),
  so the first server to connect drops every absent server after it. Result: `wyrd-server --lib`
  106/106, `custodian_day_one` 15/15 and `custodian_reconnects_a_peer` 5/5, all green. Concrete case:
  four servers configured, 2 and 3 down at startup, 2 returns, then 3 returns. The mutant never dials 3
  again and GC stays paused for good, which is the original defect. The tests miss it because legs (a),
  (b) and (c) have one absent server each, and in leg (d) and the unit test (`:1128`) every dial fails.
  The 100% in `C4-diff-cov` does not show this: both arms run, but never in the same pass. The shipped
  code is correct here. A leg I wrote for this case (two down, returning one after the other, with
  "3 of 4" passes in between) passes on the fix and fails on the mutant. Add that leg, or a unit test
  of `redial_absent` with mixed results that checks both lists.

## The failing T4 gate

- **Both T4 findings are fair, and the builder can fix both.** They already block through
  `T4-batch-review`, so I do not raise them again as separate items.
  - Seeded DST coverage (`crates/server/src/custodian.rs:277`): the rubric asks for it on a new
    concurrent path, and it looks feasible. `wyrd-dst` already depends on `wyrd-server`, which links
    `madsim-tokio` as `tokio` under madsim (`crates/server/Cargo.toml:119-120`), and `connect_fleet`,
    `DServerConnector` and `run_reconstruction_until` are public. I did not build such a test. The brief
    allows only one new file under `tests/`, so it would go into `crates/dst/tests/custodian.rs`. A
    seeded mix of which servers return, and when, would also close the gap above.
  - Unbounded awaits (`crates/server/tests/custodian_reconnects_a_peer.rs:220`, `:235`, `:253`): these
    helpers dial and call without a deadline, outside `BOUND` (`:66`).

## Attempted, could not refute

- **Red to green is real.** With only `crates/server/src` reverted, 3 of 5 legs fail, each for the
  stated reason: (b) at `crates/server/tests/custodian_reconnects_a_peer.rs:489` on a real
  `DATA IS LOST` line, (a) and (c) at `:395` because the server is never taken back in. With the fix, 5
  of 5 pass. The legs drive the built `wyrd` binary over real gRPC, not a copy of the logic. Leg (d) and
  the restore leg are green on the base; the brief says so for (d).
- **The other guards work.** Dialing one server after the other fails leg (d) and the unit test. Leaving
  absent servers out of `unreachable` (`crates/server/src/custodian.rs:887`) fails leg (b). Loosening
  the outer timeout in `dial` fails the unit test.
- **Flakiness.** Three rounds of six copies of the new test in parallel: 18 of 18 runs green.

## For information, no action asked

- **The change does make the serial health probes cost more, as the brief foresaw.** Three servers down
  at startup came back accepting connections but never answering. Passes went from 1 s to 7 s apart
  (interval 1 s, timeout 2 s) and stayed there: each counts as connected, then uses up its own probe
  timeout in turn (`crates/server/src/custodian.rs:401`). At the default 10 s timeout that would be
  about 30 s per pass. The base never dials them again, so by reading it stays at 1 s; I did not run the
  base for this. The brief puts probe order out of scope and asks for this to be stated in
  `build-notes.md`, which I cannot see. The doc sentence on what bounds a pass (`:797-799`) now names
  the dials but still leaves out the probes.
- **The startup dial now has a stricter limit.** `connect_fleet` goes through `dial`, so the connect
  timeout now also covers the name lookup, at startup and for `--reconcile-after-restore`. A lookup
  slower than the timeout used to succeed late and now counts as unreachable. This fits the brief's
  "bounded by the existing connect timeout". By reading only, not reproduced.
- **Small leftovers, only worth fixing in a round that happens anyway.** One comment line was not
  rewrapped (140 columns, `crates/server/src/cli/custodian_role.rs:398`). Comments at
  `crates/server/tests/custodian_gc.rs:968-971`, `:1024` and `:1556` still say `connect_fleet` drops a
  server that is down at startup.

<!-- pdca:leaf-complete -->
