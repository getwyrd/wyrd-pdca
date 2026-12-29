# Build notes: issue 562 / custodian-reconnects-peer-down-at-boot (iteration 3)

Line numbers are on the patched tree. The base is `origin/main` at `40298bb`.

**This round corrects text and tightens one test.** The last review found the code right and one
sentence in the architecture doc wrong. No production logic changed since the last attempt.

## What was wrong

`connect_fleet` logged a D server that was down at startup and returned only the ones it reached
(base `crates/server/src/custodian.rs:271-284`). Nothing after that knew the missing one existed:

- GC's gate (`fleet.len() == operator_fleet_size`) could never be true again in that process.
- `live_reconstruction_view` built `unreachable` only from what it was handed (base `:793`), so the
  missing server's fragments counted as confirmed gone.

## The change

- `connect_fleet` returns two lists: the servers that connected, and the ones that did not
  (`custodian.rs:328`, `AbsentDServer` at `:246`). Every endpoint is in exactly one of them.
- Each pass first dials the absent ones again, all at once, and moves each that connects into the
  fleet (`redial_absent`, `:277`, called at `:883`). Those still absent are added to `unreachable`
  (`:888`).
- `cmd_custodian` hands the second list to the loop (`cli/custodian_role.rs:373`, `:505`).
- The dial has its own timeout (`AbsentDServer::dial`, `:258`). The gRPC client's covers the TCP
  connect only, so a name lookup that hangs would have outlasted it.

GC's whole-fleet gate, the failure when no server is reachable at startup, and the restore
one-shot's refusal are unchanged.

## What the carry-forward asked for

| Finding | What was done |
|---|---|
| `06-runtime-view.md:130` still says the role "never dials a server again after startup" | It now gives the reason the code comment gives: a role that is up over an empty fleet hides the outage from its supervisor |
| The same paragraph leaves the dials out of what bounds a pass | Added: one connect timeout for all of them together |
| Prior art (closed or rejected work) not confirmed | Checked this time, see below |

The doc sentence was a missed copy, so I searched the repo for more statements this change makes
false. These are corrected too:

- `crates/server/src/custodian.rs:232`: an `Err` from a dial is no longer only a startup matter.
- `crates/custodian/src/reconstruction.rs:108` and `:873`: where the `unreachable` set comes from.
- `crates/server/tests/custodian_gc.rs:969`, `:1024`: the late server was "silently dropped".
- `crates/custodian/tests/multipart_session_terminal.rs:759`: a server left out at startup was "not
  unreachable either".
- My own paragraph at `06-runtime-view.md:47` claimed too much in two places. It now speaks of
  *erasure-coded* chunks (see the last point under "For sign-off"), and no longer says that an
  unreachable fleet is the only thing that stops the role.

**The unit test** (`custodian.rs:1138`) now has a limit of its own. With the dial's timeout removed it
used to hang. Now it fails at once: "every dial ends, one way or the other".

**Prior art: nothing found.** GitHub's public search worked this time. The merged pull requests that
mention #562 or `connect_fleet` built or moved this behaviour; none tried to fix it. Of the 31 closed
without merging, 28 are dependency bumps and two are documents. The last, #647 (segmented chunk maps),
touches neither `connect_fleet` nor the run loop. The two open ones are dependency bumps.

## Evidence

| Leg of the new test file | Base | With the fix |
|---|---|---|
| (a) garbage reclaimed after the late server answers | red: never dialed again | green |
| (a) two servers return one after the other | red: the first is never taken back in | green |
| (b) chunk reported unreachable, not lost | red: "DATA IS LOST" | green |
| (c) drops again after it reconnected | red: never taken back in | green |
| (d) dials do not add up | green, as the brief expects | green |
| restore one-shot refuses a partial fleet | green | green |

- `run-verify.sh`: PASS, 6 tests ran, 4 red without the fix. I ran the project's script on this
  patch, on a clone in my scratch directory, so it changed nothing in your checkouts.
- `./engine/xtask.sh ci` on the final tree: all checks passed.
- Clippy with `tikv,etcd`: clean.
- From the last round, on the same logic and the same simulation: 22,000 seeds passed.

### Refuting the tests

- **(a) Genuine red? Yes.** With only the production files reverted, 4 of 6 legs fail, for the
  reasons in the table. The simulation and the unit test call the new signatures, so they cannot
  build on the base. The fix was broken on purpose instead. I repeated the first row's unit test this
  round and added the last row; the rest was measured last round.

  | Broken on purpose | Simulation | Unit test | Binary test |
  |---|---|---|---|
  | `break` after the first server connects | red | red | red |
  | absent servers not counted as unreachable | red | green | red |
  | GC gate compares with the connected servers only | red | green | red |
  | dials one after the other | red | red | red |
  | never dialed again | red | green | red |
  | the fence lets a deposed role through | red | green | green |
  | the dial has no timeout of its own | green (reviewer) | red | not run |

- **(b) Production path? Yes.** The binary test runs the built `wyrd custodian` on redb over real
  gRPC. The D servers are the production `DServer` role inside the test process. The simulation runs
  the real `connect_fleet` and run loop; only the D servers and the network are modelled.
- **(c) Fixture includes the fault? Yes.** The down servers are configured endpoints that refuse or
  never answer. (d) checks that the startup dials ran out their timeouts, and the simulation checks
  that passes ran with all late servers down, with some, and with none.

## Alternatives ruled out

- **A lazy gRPC channel** that reconnects by itself: about 10 lines, and it fixes (a) to (c). But the
  dial then happens inside the health probe, and those run one after the other, so three down servers
  cost three timeouts, which (d) forbids. The brief puts the probe order out of scope.
- **A store wrapper that dials when first used.** About 60 lines of forwarding, with the same
  one-after-the-other problem.
- **A background task per absent server.** It would not hold a pass up at all, but it adds shared
  state and task lifetimes. Dialing at the start of the pass meets the brief's bound.

The price of the chosen shape is a new argument, so 13 existing test calls in five files gain a line.

## For sign-off

- **Possible conflicts.** Besides the files the brief names, the patch edits six existing test files:
  `crates/dst/tests/custodian.rs`, and `custodian_day_one.rs`, `custodian_gc.rs`,
  `closed_write_path.rs`, `s3_bucket_delete.rs` and `multipart_reaper_tombstone.rs` in
  `crates/server/tests`. This round adds comment edits in `crates/custodian/src/reconstruction.rs` and
  `crates/custodian/tests/multipart_session_terminal.rs`. The brief's "shares no file with another
  bundle" may not have counted these.
- **The first dials at startup** still run one after the other. The first pass then dials the absent
  servers again right away, so with a server that never answers, the first repair pass starts up to
  one connect timeout later than before (10 s by default).
- **Health probes:** order unchanged. A server that comes back is probed like the others, so if it
  then stops answering it adds up as any connected server does today. No issue asks for concurrent
  probes. File one if it matters.
- **A server that accepts connections but answers nothing** counts as connected, as it already does at
  startup. It is reported unreachable every pass, so GC stays paused, correctly.
- **More log lines:** one per down server per pass, beside the existing "gc pass deferred" line.
- **Older behaviour, noticed and not changed:** a queued chunk stored without redundancy
  (`EcScheme::None`) is always reported as lost, even when its server is only unreachable
  (`crates/custodian/src/reconstruction.rs:1000`). Being down does not queue such a chunk, so this
  patch does not make it more likely.
