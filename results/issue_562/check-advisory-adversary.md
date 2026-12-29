# Adversarial review: issue 562

One refutation landed: a regression from the base at startup, for a human to decide. The run-loop fix and its red→green evidence held up against everything else I tried.

- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:286` (used at startup by `:379`), `crates/server/src/cli/custodian_role.rs:409-451` and `:489`: **if name lookups take longer than `--connect-timeout-secs`, the role now refuses to start, or refuses the restore pass, although every D server is up. The base does both.** The new timeout around a dial also covers the lookup at startup. The run loop makes up for that by keeping the unfinished dial for the next pass. Two paths end before any next pass, so there the kept dial is dropped:
  - no server connected at startup: the role panics with "NO configured D server was reachable at startup", and a supervisor that restarts it gets the same result each time;
  - `--reconcile-after-restore`: it refuses as soon as one name is slow.

  **Reproduced** with the real binary, three D servers up on loopback, `--connect-timeout-secs 2`, and each `getaddrinfo` delayed by 3 s through a preloaded library:

  | Case | Base | Patch |
  |---|---|---|
  | Loop, all three endpoints by name | starts with 3 of 3, GC reclaims | exit 101, "3 endpoint(s) all unreachable" |
  | Restore one-shot, all three by name | exit 0, reconciliation complete | exit 101, same panic |
  | Restore one-shot, one of three by name | not run | exit 1, "only 2 of 3 configured D server(s) are reachable" |

  The default timeout is 10 s, so this needs a slow resolver, for example a dead first nameserver plus a search list (I did not measure that case). Raising `--connect-timeout-secs` avoids it, but also lengthens every request timeout. No test covers it: `does_not_hold_up_the_failure_when_no_server_is_reachable` (`crates/server/tests/custodian_reconnects_a_peer.rs:820`) only has lookups that never end.

  **Why this is a human's call:** the patch documents the behaviour as intended (`docs/design/architecture/06-runtime-view.md:47`, `crates/server/src/cli.rs:292`), and there is a real trade-off. The base waits for a slow name but hangs on a lookup that never ends; the patch does the reverse. Either accept it, or have these two paths wait longer for the dials they kept, up to a limit you choose. The brief's "unchanged" clause covers a fleet that is down, not one that is up with slow names.

## Attempted and could not refute

- **The red→green proof.** Re-run on separate copies of the base and the patch: 7 of 9 tests fail on the base, 9 of 9 pass on the patch, matching `gate-logs/C4-verify.log`. The tests drive the real binary over real gRPC. Leg (b) is red on the base for the claimed reason: its "no data is lost" assertion fails (`crates/server/tests/custodian_reconnects_a_peer.rs:545`). Leg (d) and the restore-refusal leg are green on the base; the brief says so for (d).
- **Flaky tests.** 24 runs of the new test file, 8 at a time, all passed. That includes the thread-count check at `:780` and the timing check in leg (d).
- **The seeded coverage.** The two new DST tests passed 5,000 seeds (`MADSIM_TEST_SEED=1000`); CI runs 50.
- **A kept dial that gives a stale answer** (`crates/server/src/custodian.rs:270-290`). If it fails, a fresh dial follows in the same wait; removing that step fails the unit test. If it connects to a server that has since gone down, the health probe still drops that server and GC stays paused.
- **A slow name in the run loop.** With one of three servers behind a 9 s lookup and a 2 s timeout, the role takes it in after a few passes and GC runs.
- **Exit without waiting for blocked threads** (`RoleRuntime`, `crates/server/src/cli/custodian_role.rs`). I searched the non-test code for other blocking calls this could cut short. The only ones are in `chunkstore-fs` and `validate`, which the custodian role does not run on this runtime.

The mutation gate (`C5-mutants`) is still pending in `check-gates.json`. I tried one mutant by hand and ran no sweep.

<!-- pdca:leaf-complete -->
