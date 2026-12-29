# Build notes: issue 562 / custodian-reconnects-peer-down-at-boot

Line numbers are on the patched tree. The base is `origin/main` at `40298bb`.

## What was wrong

`connect_fleet` logged a D server that was down at startup and returned only the ones it reached
(base `crates/server/src/custodian.rs:271-284`). Nothing after that knew the missing one existed,
so two things went wrong:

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
- The comments the brief named are corrected: `connect_fleet`'s doc, the run-loop doc, the GC gate
  comment, and the "never re-dials" one in `custodian_role.rs`.
- `docs/design/architecture/06-runtime-view.md:47` gets one paragraph on which fleet a pass works on.
  The brief does not ask for it. The repo's `AGENTS.md` says to keep that document current.

GC's whole-fleet gate, the failure when no server is reachable at startup, and the restore
one-shot's refusal are unchanged.

**A timeout around the dial (`AbsentDServer::dial`, `:258`).** The gRPC client's connect timeout
covers the TCP connect only. In `hyper-util` 0.1.22 `HttpConnector::call_async` awaits the name
lookup before any timeout applies. Deployments use host names, so a hanging lookup would have
outlasted "the existing connect timeout". The first dial at startup uses the same function, so it is
now bounded too.

## Alternatives ruled out

- **A lazy gRPC channel** (`connect_lazy`, which reconnects by itself). It is about 10 lines and
  would fix (a) to (c). But the dial then happens inside the health probe, and those run one after the
  other, so three down servers cost three timeouts: exactly what (d) forbids. Probing all servers at
  once would fix that, and the brief puts the probe order out of scope.
- **A store wrapper that dials when first used**, which keeps every signature. It needs its own
  forwarding of all six `ChunkStore` methods (about 60 lines, and one forgotten default method is a
  silent bug), and it has the same one-after-the-other problem.
- **A background task per absent server.** It would not hold a pass up at all, but it adds shared state
  and task lifetimes. Dialing at the start of the pass meets the bound the brief sets.

The price of the chosen shape is a new argument: 13 existing test calls gain a line, in five test
files. If another bundle touches `custodian_day_one.rs`, `custodian_gc.rs`, `closed_write_path.rs`,
`s3_bucket_delete.rs` or `multipart_reaper_tombstone.rs`, expect small conflicts. The brief's
"shares no file with another bundle" may not have counted these.

## Evidence

Run with the command `run-verify.sh` uses (`cargo test --quiet -p wyrd-server --test
custodian_reconnects_a_peer`) under a timeout. `run-verify.sh` itself was not run: it writes to
`../wyrd-verify`, which this session may not touch.

| Leg | Base | With the fix |
|---|---|---|
| (a) garbage reclaimed after the late server answers | red: still there after 5 more passes | green |
| (b) chunk reported unreachable, not lost | red: "DATA IS LOST" on every pass | green |
| (c) drops again after it reconnected | red: never taken back in | green |
| (d) dials do not add up | green, as the brief expects | green |
| restore one-shot refuses a partial fleet | green | green |

Plan had read (b) in the code and not run it. It is confirmed: the base raises the alarm.

The brief lists the restore refusal as "still tested", but I found no test for it, so I added the
last leg.

`./engine/xtask.sh ci` on the final tree: "all checks passed", nothing skipped. The backend arms I edited
are not in the default build, so I also ran clippy with `tikv,etcd` and with `fdb`: both clean. The
patch passes the repo's gitleaks hook.

### Refuting the test

- **(a) Genuine red? Yes.** With only the production files reverted, 3 of 5 fail, for the reasons in
  the table. (d) is green on the base, so I tested it against a wrong fix: dialing one server after the
  other puts the passes 7.01 s apart and fails it. Leaving absent servers out of `unreachable` fails (b).
- **(b) Production path? Yes.** The legs run the built `wyrd custodian` binary on redb, over real gRPC.
  The D servers are the production `DServer` role inside the test process, not the `wyrd d-server`
  binary.
- **(c) Fixture includes the fault? Yes.** The down server is a configured endpoint that refuses
  connections. In (d) the test checks that the startup dials really ran out their timeouts.

One unit test sits next to the code (`custodian.rs:1128`): three dials that never end are given up
together after one timeout, and none of the servers is forgotten.

### A flaky fixture, found and fixed

Under heavy load, 1 run in 6 failed in the test's own `Server::stop`: the port of a stopped server
still took a connection. It now waits, with a bound, until the port refuses. After that, 26 of 26 runs
passed under the same load. The likely cause is a process another leg was just starting, which holds a
copy of the listening socket until it runs its own program. That is **inferred, not proven**: the
check that would have shown it read other processes' open files under `/proc`, and the session's
permission check blocked it, so it was not run.

## For sign-off

- **The first dials at startup** still run one after the other. The first pass then dials the absent
  servers again right away, so with a server that does not even refuse, the first repair pass starts up
  to one connect timeout later than before (10 s by default).
- **Health probes:** order unchanged. A server that comes back is probed like the others, so if it then
  stops answering it adds up as any connected server does today.
- **A server that accepts connections but answers nothing** counts as connected once dialed, as it
  already does at startup. It is reported unreachable every pass, so GC stays paused, correctly.
- **More log lines:** one per down server per pass, beside the existing "gc pass deferred" line.
- **No simulation (DST) test was added.** The simulator drives the passes, not the role's run loop,
  where this change is.
- `ReconstructionContext::unreachable`'s doc (`crates/custodian/src/reconstruction.rs:108-120`) still
  says the set comes from the probe alone. It now also holds servers no dial has reached. I left it, as
  it is outside the files the brief names.
- As the brief says, no issue asks for concurrent health probes. File one if it matters.
