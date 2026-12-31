# Build notes: issue 562 / custodian-reconnects-peer-down-at-boot (iteration 5)

Line numbers are on the patched tree. The base is `origin/main` at `40298bb`.

I started from the previous attempt's patch, because the carry-forward sends back details of it and not
its approach. Changes this round:

1. The role no longer waits for a hung name lookup when it exits. This was the one code finding.
2. A new assertion in the test answers the finding that kept the batched review red.
3. I checked the prior art again, against the full history and GitHub.

## Items sent back

### Ctrl-C waited for a hung name lookup: fixed

The finding is correct. A dial is given up at the connect timeout, but nothing can cancel the lookup it
started. That goes on in a thread, and dropping a tokio runtime waits for its threads.

The new tests found a second case. With **every** server down at startup, the role printed its failure
and then did not exit, so a supervisor would not have restarted it.

The fix is `RoleRuntime` (`crates/server/src/cli/custodian_role.rs:21`, used at `:216`). It lets the
runtime go without waiting, whether the role returns, fails or panics. Nothing else is cut short:

- Name lookups are the only blocking calls on this runtime. I searched the role's own crates, tonic,
  hyper-util, the OTLP exporter and the TiKV client.
- The store is closed, and the last telemetry export is sent or given up, before the runtime is dropped
  (`crates/telemetry/src/lib.rs:88-96`).

Two new test legs run the real binary with a real lookup that never ends (`mod
a_name_lookup_that_never_ends` in the new test file). They use no replacement library: glibc opens the
file named by `RESOLV_HOST_CONF` before its first lookup, and the test points it at a pipe nobody
writes to. They are compiled on Linux with glibc only.

### Batched review, `custodian_reconnects_a_peer.rs:595`: the finding is wrong

It says the first outage already moves fragment 2 to server 3, so the assertion after the second outage
proves nothing. Three reviewers refuted that last round. The test now states the precondition itself:
just before the second outage, every server holds exactly the fragment the write put there. It holds.

### Prior art: none found, but the reviewer cannot see that

**No earlier attempt exists, merged, open or rejected.** The reviewer's copy has one synthetic commit, so
this item will come back however often the patch is rebuilt. **It needs you to clear it.**

| Looked at, 2026-12-29 | Found |
|---|---|
| Commit messages on every ref naming #562 | None |
| Commits on any ref that add or remove `connect_fleet` | 10. They built, moved or reused it; none dials again |
| Pull requests that match 562 or `connect_fleet` | 8, all merged, none about this |
| Pull requests closed without merging | 30: 27 dependency bumps, #336 and #400 (documents), #647 (segmented chunk maps) |
| Open pull requests | 2 dependency bumps |

To check: `git log --all -S'connect_fleet' --oneline -- crates`, and on GitHub
`is:pr is:closed is:unmerged`.

## The defect and the change

`connect_fleet` logged a D server that was down at startup and returned only those it reached (base
`crates/server/src/custodian.rs:271-284`). Nothing after that knew the missing one existed. So GC's
whole-fleet gate stayed shut for good, and its fragments counted as confirmed gone.

- `connect_fleet` (`custodian.rs:329`) returns two lists: the servers that connected, and those that did
  not (`AbsentDServer`, `:246`). Every endpoint is in exactly one.
- Each pass first dials the absent ones again, all at once, and moves each that connects into the fleet
  (`redial_absent`, `:278`, called at `:884`). Those still absent count as unreachable (`:889`).
- `cmd_custodian` hands the second list to the loop (`cli/custodian_role.rs:399`, `:531`).
- Each dial has its own timeout (`:261`), because the gRPC client's covers the TCP connect only.
- `docs/design/architecture/06-runtime-view.md:47` and `:130` describe the new behaviour.

GC's whole-fleet gate (`:1034`), the failure when no server is reachable at startup, and the restore
one-shot's refusal are unchanged.

## Decision for you: health probes get slower in one case

The brief asks me to say if the change makes the serial health probes worse. In one case it does. A
server that was down at startup and comes back **hung** (it accepts connections but never answers)
counts as connected, so every pass then waits out its health probe, one such server after another.

An earlier review measured it with three such servers and a two-second timeout: passes came 7 s apart,
against 1 s on the base. I did not repeat that. GC stays paused in both, so nothing unsafe happens, and a
server that hangs mid-run already costs the same today.

I left it, because the brief puts the probe order out of scope and this is held for you. I know of no
issue that asks for either way to close it:

- Probe inside the dial, so that a server counts as connected only once it answers. About five lines in
  `AbsentDServer::dial`. It covers this case only, and changes what counts as reachable at startup.
- Run all the health probes side by side. This also covers servers that hang mid-run.

## Evidence

Run this round on the final tree:

- `./engine/xtask.sh ci`: all checks passed, both simulation properties included.
- `run-verify.sh`, on a clone in my scratch directory: PASS. 8 tests ran, 6 of them red without the fix.
- The new test file, five more times with 40 busy loops on the machine: 8 of 8 each time.
- Clippy with `tikv,etcd`, and with `fdb`: clean. Those two builds are compiled, not run.
- `cargo fmt --check`, and a gitleaks scan of the patch (the tool the commit hook runs): clean.

| Leg of the new test file | Base | With the fix |
|---|---|---|
| (a) garbage reclaimed after the late server answers | red: never dialed again | green |
| (a) two servers return one after the other | red: the first is never taken back in | green |
| (b) chunk reported unreachable, not lost | red: "DATA IS LOST" | green |
| (c) drops again after it reconnected | red: never taken back in | green |
| (d) dials do not add up | green, as the brief expects | green |
| hung lookup, then Ctrl-C | red: stuck in its first dial | green |
| hung lookups, no server reachable | red: stuck in its first dial | green |
| restore one-shot refuses a partial fleet | green | green |

On last round's code both hung-lookup legs were red for the reason in the finding: the role was done and
its process did not exit. When they fail they take 90 s, the test's limit for any one wait.

### Refuting the tests

- **(a) Genuine red? Yes.** With only the production files reverted, 6 of the 8 legs fail, as above. I
  also broke the fix on purpose. The simulation column is from earlier rounds: the code it covers has
  changed only in a comment since.

  | Broken on purpose | Binary test | Unit test | Simulation |
  |---|---|---|---|
  | the role waits for its runtime's threads | red | green | not run |
  | the same, on the panic only | red | green | not run |
  | the dial has no timeout of its own | red | red | green |
  | `break` after the first server connects | red | red | red |
  | absent servers not counted as unreachable | red | green | red |
  | dials one after the other | red | red | red |
  | never dialed again | red | green | red |

  Earlier rounds also broke GC's gate (binary test and simulation red) and the fence that stops a
  deposed role (simulation red).
- **(b) Production path? Yes.** The binary test runs the built `wyrd custodian` on redb over real gRPC,
  against the production `DServer` role. The simulation runs the real `connect_fleet` and run loop; only
  the D servers and the network are modelled.
- **(c) Fixture includes the fault? Yes.** The down servers are configured endpoints that refuse, never
  answer, or have a name whose lookup never ends. Leg (d) and the hung-lookup legs check that the dials
  did run out their timeouts.

## Alternatives ruled out

- **For the exit: `shutdown_background()` after `block_on` returns.** Two lines instead of about 17. It
  misses the panic when no server is reachable (second row of the table).
- **A lazy gRPC channel** that reconnects by itself: about 10 lines, and it fixes (a) to (c). But the dial
  then happens inside the health probe, and those run one after the other, so three down servers cost
  three timeouts, which (d) forbids.
- **A store wrapper that dials when first used:** about 60 lines of forwarding, with the same problem.
- **A background task per absent server:** it would not hold a pass up at all, but it adds shared state
  and task lifetimes. Dialing at the start of the pass meets the brief's bound.

The price of the chosen shape is a new argument, so 13 existing test calls in five files gain a line.

## Also worth knowing

- **Hung lookups can overlap.** Each pass starts a new one while the last may still run. A lookup that
  takes 30 s leaves about 10 threads per server with the test's settings, and at most one with the
  defaults (a 30 s interval and a 10 s timeout). Tokio caps the threads at 512.
- **Possible conflicts.** The patch edits existing test files the brief does not name:
  `crates/dst/tests/custodian.rs`, `crates/custodian/tests/multipart_session_terminal.rs`, and
  `custodian_day_one.rs`, `custodian_gc.rs`, `closed_write_path.rs`, `s3_bucket_delete.rs` and
  `multipart_reaper_tombstone.rs` in `crates/server/tests`. It also edits comments in
  `crates/custodian/src/reconstruction.rs`. "Shares no file with another bundle" may not have counted
  these.
- **The first dials at startup** still run one after the other. The first pass then dials the absent
  servers again at once, so with a server that never answers, the first repair pass starts up to one
  connect timeout later than before (10 s by default).
- **More log lines:** one per down server per pass, beside the existing "gc pass deferred" line.
- **Older behaviour, not changed:** a queued chunk stored without redundancy (`EcScheme::None`) is always
  reported as lost, even when its server is only unreachable
  (`crates/custodian/src/reconstruction.rs:1000`). Being down does not queue such a chunk, so this patch
  does not make it more likely.
