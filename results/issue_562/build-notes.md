# Build notes: issue 562 / custodian-reconnects-peer-down-at-boot (iteration 6)

Line numbers are on the patched tree. The base is `origin/main` at `40298bb`.

I started from the previous attempt's patch (`iteration-v5/`, which the brief points to) and read its
findings there. They send back one part of it, how a dial is given up, and not the approach.

**What changed this round:** a dial that is not over when the pass stops waiting for it is now **kept**,
and the next pass goes on with it. Before, it was thrown away and a new one begun.

## Items sent back

### Hung name lookups piled up, and a slow one never connected: both fixed

The five code findings are two effects of one cause. A pass gave a dial up after the connect timeout, but
nothing can cancel the name lookup inside it.

- **Pile-up:** each pass left one more blocked thread per server. Enough of them stop the whole role.
- **Never connects:** a lookup slower than the timeout was started from zero every pass, so its server
  was never taken in, although the base does connect to it.

Now `AbsentDServer` holds its unfinished dial (`crates/server/src/custodian.rs:254`, `:270`). A server has
at most one lookup running, and a slow one connects once it ends. A pass still waits one connect timeout
at most, for all dials together.

If a kept dial fails, the server is dialed afresh in what is left of the same wait. The failure only says
that the server was down earlier. Without this, a server that is back could wait one pass more.

New checks, all red with last round's behaviour put back:

| Test | What it adds |
|---|---|
| Binary, `custodian_reconnects_a_peer.rs:780` | A real lookup hangs over five passes: the role's thread count does not grow, another late server is taken in meanwhile, and once the lookup ends its server takes part and GC resumes |
| Unit, `custodian.rs:1186` | Five servers over three passes, counting every dial begun |
| Simulation, `crates/dst/tests/custodian.rs:11328`, `:11797` | The seed can now pick a server whose lookup outlasts any number of passes; it must never get a second dial |

### Prior art: none found, but the reviewer cannot see that

**It needs you to clear it.** The reviewer's copy has one synthetic commit, so no rebuild can settle this.
I searched again on 2026-12-29. `gh` is not logged in here, so I used GitHub's public search.

| Looked at | Found |
|---|---|
| Commit messages on every ref naming #562 | None |
| Commits on any ref that add or remove `connect_fleet` | 10. They built, moved or reused it; none dials again |
| Pull requests that match 562 or `connect_fleet` | 8, all merged, none about this |
| Pull requests closed without merging | 30: 27 dependency bumps, #336 and #400 (documents), #647 (segmented chunk maps) |
| Open pull requests | 2 dependency bumps |

## Decisions for you

Both were already held for you. I changed the behaviour of neither.

**1. A role whose servers all have slow name lookups refuses to start.** If every lookup takes longer than
the connect timeout (10 s by default), the role fails with "NO configured D server was reachable at
startup". The base waits however long the lookup takes, and then starts. Keeping the dial does not help,
because the role stops before its first pass.

- As it is: a hung resolver gives a loud failure that a supervisor can act on.
- The other way: when nothing connected, wait for the kept dials, about five lines in `connect_fleet`
  (`custodian.rs:356`). A lookup that never ends would then hang the start, as on the base.
- The help text (`crates/server/src/cli.rs:290`) and the architecture doc now say that the timeout covers
  the lookup. If you choose the other way, both need changing.

**2. Health probes get slower in one case.** The brief asks me to say so. A server that was down at startup
and comes back **hung** (it accepts connections but never answers) counts as connected, so each pass then
waits out its health probe, one such server after another (`custodian.rs:426`). An earlier review measured
passes 7 s apart with three of them, against 1 s on the base. I did not repeat that. GC is paused in both,
and a server that hangs mid-run already costs the same today. The brief puts the probe order out of scope,
and I know of no issue for it. Two ways to close it:

- Probe inside the dial: about five lines, this case only.
- Run all the probes side by side: also covers servers that hang mid-run.

## The defect and the change

`connect_fleet` logged a D server that was down at startup and returned only those it reached (base
`crates/server/src/custodian.rs:271-284`). Nothing after that knew the missing one existed. So GC's
whole-fleet gate stayed shut for good, and its fragments counted as confirmed gone.

- `connect_fleet` (`custodian.rs:356`) returns two lists: the servers that connected, and those that did
  not (`AbsentDServer`, `:247`). Every endpoint is in exactly one.
- Each pass first dials the absent ones, all at once, and moves each that connects into the fleet
  (`redial_absent`, `:304`, called at `:912`). Those still absent count as unreachable (`:917`).
- `cmd_custodian` hands the second list to the loop (`cli/custodian_role.rs:400`, `:532`).
- The role's runtime does not wait for a hung lookup when the role ends (`RoleRuntime`,
  `cli/custodian_role.rs:22`, `:217`).
- `docs/design/architecture/06-runtime-view.md:47` and `:130` describe the new behaviour.

GC's whole-fleet gate (`custodian.rs:1062`), the failure when no server is reachable at startup, and the
restore one-shot's refusal are unchanged.

## Evidence

All on the final tree, except the table of broken versions, as noted there:

- `./engine/xtask.sh ci`: all checks passed, in 8 min 19 s.
- `run-verify.sh`, on a clone in my scratch directory: PASS. 9 tests ran, 7 of them red without the fix.
- The new test file, five more times with 40 busy loops on the machine: 9 of 9 each time.
- Clippy with `tikv,etcd`, and with `fdb`: clean. Those two builds are compiled, not run.
- `cargo fmt --check`, `typos`, and a gitleaks scan of the patch (the tool the commit hook runs): clean.

| Leg of the new test file | Base | With the fix |
|---|---|---|
| (a) garbage reclaimed after the late server answers | red: never dialed again | green |
| (a) two servers return one after the other | red: the first is never taken back in | green |
| (b) chunk reported unreachable, not lost | red: "DATA IS LOST" | green |
| (c) drops again after it reconnected | red: never taken back in | green |
| (d) dials do not add up | green, as the brief expects | green |
| hung lookup, then Ctrl-C | red: stuck in its first dial | green |
| hung lookup stays one, then its server takes part | red: stuck in its first dial | green |
| hung lookups, no server reachable | red: stuck in its first dial | green |
| restore one-shot refuses a partial fleet | green | green |

### Refuting the tests

- **(a) Genuine red? Yes.** With only the production files reverted, 7 of the 9 legs fail, as above. I also
  broke the fix on purpose, one way at a time. After most of these runs I changed two comments and put a
  time limit on the simulation's startup dials; the two rows marked * were run after the limit.

  | Broken on purpose | Binary test | Unit test | Simulation |
  |---|---|---|---|
  | the unfinished dial is thrown away (last round) | red | red | red |
  | a failed kept dial is not followed by a new one | green | red | red |
  | the dial has no timeout of its own * | red | red | red |
  | `break` after the first server connects | red | red | red |
  | absent servers not counted as unreachable | red | green | red |
  | dials one after the other * | red | red | red |
  | never dialed again | red | green | red |
  | the role waits for its runtime's threads | red | green | green |

- **(b) Production path? Yes.** The binary test runs the built `wyrd custodian` on redb over real gRPC,
  against the production `DServer` role. The simulation runs the real `connect_fleet` and run loop; only
  the D servers and the network are modelled.
- **(c) Fixture includes the fault? Yes.** The down servers are configured endpoints that refuse, never
  answer, or have a name whose lookup hangs. The hang is real: glibc opens the file named by
  `RESOLV_HOST_CONF` before its first lookup, and the test points it at a pipe nobody writes to. Those
  three legs are compiled on Linux with glibc only.

While working I ran single tests with `cargo test` under a time limit. The results that count are from
`xtask.sh ci` and `run-verify.sh`.

## Alternatives ruled out

- **A limit on lookups shared by all servers** (about 10 lines, a semaphore): it bounds the threads, but
  hung lookups could use it up and keep a healthy server waiting. A slow lookup would still never connect.
- **A background task per absent server:** it also keeps one dial, but adds tasks that must be aborted on
  drop and a channel back to the loop. Keeping the dial's future in the list needs neither.
- **A lazy gRPC channel** that reconnects by itself: about 10 lines, and it fixes (a) to (c). But the dial
  then happens inside the health probe, and those run one after the other, so three down servers cost
  three timeouts, which (d) forbids.

The price of the chosen shape is a new argument, so 13 existing test calls in five files gain a line.

## Also worth knowing

- **A lookup that never ends holds its server out until a restart.** The one dial waits for it, and no
  second lookup is started. The system resolver has time limits of its own, so this takes a broken one.
- **Possible conflicts.** The patch edits existing test files the brief does not name:
  `crates/dst/tests/custodian.rs`, `crates/custodian/tests/multipart_session_terminal.rs`, and
  `custodian_day_one.rs`, `custodian_gc.rs`, `closed_write_path.rs`, `s3_bucket_delete.rs` and
  `multipart_reaper_tombstone.rs` in `crates/server/tests`. It also edits comments in
  `crates/custodian/src/reconstruction.rs`. "Shares no file with another bundle" may not have counted
  these.
- **The first dials at startup** still run one after the other. The first pass then dials the absent
  servers at once, so with a server that never answers, the first repair pass starts up to one connect
  timeout later than before (10 s by default).
- **More log lines:** one per down server per pass, beside the existing "gc pass deferred" line.
- **Older behaviour, not changed:** a queued chunk stored without redundancy (`EcScheme::None`) is always
  reported as lost, even when its server is only unreachable
  (`crates/custodian/src/reconstruction.rs:1000`). Being down does not queue such a chunk, so this patch
  does not make it more likely.
