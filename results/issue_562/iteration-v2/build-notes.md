# Build notes: issue 562 / custodian-reconnects-peer-down-at-boot (iteration 2)

Line numbers are on the patched tree. The base is `origin/main` at `40298bb`.

**This round adds tests.** The production code is the previous attempt's, which its review called
correct; I only re-wrapped one comment (`cli/custodian_role.rs:391-405`). No production bug turned up.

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
- The comments the brief named are corrected, and `docs/design/architecture/06-runtime-view.md:47`
  says which fleet a pass works on, as the repo's `AGENTS.md` asks.

GC's whole-fleet gate, the failure when no server is reachable at startup, and the restore
one-shot's refusal are unchanged.

## What the carry-forward asked for

| Finding | What was done |
|---|---|
| No seeded simulation of the re-entry path | `late_server_rows` in `crates/dst/tests/custodian.rs:11284`, two properties, also added to the fixed-seed replay |
| No test where one absent server connects and another does not | Three: a new binary leg (`custodian_reconnects_a_peer.rs:490`), the unit test (`custodian.rs:1138`), and the simulation |
| Fixture network calls not bounded | Every call the test makes to the store or a D server goes through `Cluster::run`, with a 90 s limit (`custodian_reconnects_a_peer.rs:194`). The port check in `Server::stop` has a connect timeout (`:143`) |
| Prior art | See below. One part could not be checked |

**The simulation** runs the real `connect_fleet` and `run_reconstruction_until`; only the D servers
and the network are modelled. The seed picks which two or three of four servers are down, whether each
refuses or stays silent, when each returns, and which one drops again. It checks that:

- while any server is missing, the garbage and its lease entry are untouched;
- every pass counts exactly the servers that are down as unreachable, and never reports lost data;
- every absent server is dialed in every pass until it connects;
- referenced fragments, and one inside its grace window, are kept, and the latter goes afterwards;
- a role whose term is over is fenced and collects nothing, though its own dials made the fleet
  whole. The current role then collects the same garbage.

It goes in the existing campaign file, since the brief allows only one new file under `tests/`.

**Prior art.** No commit in the local clone, on any branch, mentions #562 or redialing in
`crates/server`. The commits on `main` that touch `connect_fleet` built the behaviour (#450, #461,
#551, #554, #557) or moved it; none tried this. I could **not** check closed or rejected pull requests: GitHub's public
API refused the search (rate limit). That part still rests on the brief.

## Evidence

| Leg of the new test file | Base | With the fix |
|---|---|---|
| (a) garbage reclaimed after the late server answers | red: never dialed again | green |
| (a) two servers return one after the other | red: the first is never taken back in | green |
| (b) chunk reported unreachable, not lost | red: "DATA IS LOST" | green |
| (c) drops again after it reconnected | red: never taken back in | green |
| (d) dials do not add up | green, as the brief expects | green |
| restore one-shot refuses a partial fleet | green | green |

- `./engine/xtask.sh ci` on the final tree: all checks passed, nothing skipped.
- Clippy with `tikv,etcd` and with `fdb` (arms I edited that are off by default): clean.
- The new test file: 12 of 12 runs passed with all 32 cores busy.
- The simulation: 20,000 seeds passed, then 2,000 more after a last small edit (a time limit).
- `run-verify.sh` itself was not run: it writes to `../wyrd-verify`, which this session may not touch.
  I ran its cargo command by hand, under a timeout, on the base's production files and on the fix.

### Refuting the tests

- **(a) Genuine red? Yes.** With only the production files reverted, 4 of 6 legs fail, for the
  reasons in the table. The simulation and the unit test call the new signatures, so they cannot
  build on the base. I broke the fix instead:

  | Broken on purpose | Simulation | Unit test | Binary test |
  |---|---|---|---|
  | `break` after the first server connects (the review's mutant) | red | red | red |
  | absent servers not counted as unreachable | red | green | red |
  | GC gate compares with the connected servers only | red | green | red |
  | dials one after the other | red | red | red |
  | never dialed again | red | green | red |
  | the fence lets a deposed role through | red | green | green |

- **(b) Production path? Yes.** The binary test runs the built `wyrd custodian` on redb over real
  gRPC. The D servers are the production `DServer` role inside the test process.
- **(c) Fixture includes the fault? Yes.** The down servers are configured endpoints that refuse or
  never answer. (d) checks that the startup dials ran out their timeouts, and the simulation checks
  that passes ran with all late servers down, with some, and with none.

**A flaw in my own simulation, found and fixed.** 50 seeds passed, but a sweep of 10,000 found one
that failed: with a delay of 0 to 3 ms the second outage was due before its setup was done. That was
the fixture, not the role. CI starts from a different seed each run, so it would have failed there now
and then.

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

- **Possible conflicts.** The patch edits `crates/dst/tests/custodian.rs`, `custodian_day_one.rs`,
  `custodian_gc.rs`, `closed_write_path.rs`, `s3_bucket_delete.rs` and `multipart_reaper_tombstone.rs`.
  The brief's "shares no file with another bundle" may not have counted these.
- **The first dials at startup** still run one after the other. The first pass then dials the absent
  servers again right away, so with a server that never answers, the first repair pass starts up to
  one connect timeout later than before (10 s by default).
- **Health probes:** order unchanged. A server that comes back is probed like the others, so if it
  then stops answering it adds up as any connected server does today. No issue asks for concurrent
  probes. File one if it matters.
- **A server that accepts connections but answers nothing** counts as connected, as it already does at
  startup. It is reported unreachable every pass, so GC stays paused, correctly.
- **More log lines:** one per down server per pass, beside the existing "gc pass deferred" line.
- **Left alone, outside the files the brief names:** the doc of `ReconstructionContext::unreachable`
  (`crates/custodian/src/reconstruction.rs:108-120`) still says the set comes from the probe alone.
- **Older behaviour, noticed and not changed:** a queued chunk stored without redundancy
  (`EcScheme::None`) is always reported as lost, even when its server is only unreachable
  (`reconstruction.rs`, `assess`). Being down does not queue such a chunk, so this patch does not make
  it more likely.
