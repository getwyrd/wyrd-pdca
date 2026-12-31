# Build notes — issue 1274 (iteration 6)

**The one builder finding from round 5 is fixed: the "never ends its answer" test now fails whenever the limit
it guards is removed. One decision is still yours: may this patch give `wyrd put --endpoints` a 60 s write
timeout?** See "For sign-off".

"Base" is the worktree's starting commit `7cb030a` (`main` with bundles 1180 and 1181 integrated). "Patched" is
the tree with `patch.diff` applied. I started from the round-5 patch, which the brief points to. Apart from one
sentence in the runtime view, this round changes tests only. Production code is the same as in round 5.

## What was wrong

`lease_and_write` waited out its chunks when a renewal was *refused* (base `crates/core/src/write.rs:504-508`).
A lease or a renewal that returned an `Err` left through `?` instead (base `:492`, `:504`) and dropped up to
eight chunks' writes. The doc promised the opposite (base `:466-471`).

## The change

| Where (patched) | What |
|---|---|
| `crates/core/src/write.rs:546`, `:561`, `:575` | Both metadata errors go through `stop_on_fault`: set a stop flag, wait for every chunk in flight, return the metadata error. |
| `crates/core/src/write.rs:281-312` | Each fragment write reads the flag as it begins, so a partly begun chunk stops too. |
| `crates/chunkstore-grpc/src/client.rs:292`, `:341`, `:460` | A client dialed with a timeout holds each fragment write to it until the D server's answer is complete. |
| `crates/server/src/cli/store.rs:156`, `:242`, `cli/put_get.rs:230-240` | `wyrd put --endpoints` dials with 60 s, through one function that the tests also call. |
| `write.rs` doc, `docs/design/architecture/06-runtime-view.md:24-34` | How a buffered write ends early. **New:** the 60 s holds for every write of the command, and no flag changes it. |
| `crates/server/tests/gateway_cluster.rs:226`, `:261`, `:289`, `:365` | **Reworked:** the silent D server and the test over it. |
| `crates/chunkstore-grpc/src/client.rs:641` | **Reworked:** the unit test now goes through `connect_with_timeout`. |
| `crates/dst/tests/network.rs` | The seeded fault sweep. Unchanged since round 5. |

The signature of `lease_and_write` is unchanged. So are a refused renewal and a failing fragment write. The only
new test file is the one the brief names; it is unchanged since round 5.

## The round-5 findings

**The test passed without its fix.** Correct. I put `None` for `put_timeout` in `connect_with_timeout`
(`client.rs:341`), and the round-5 test passed 60 of 60 runs.

- **Cause:** the test paused the clock once the *server* had received the eighth write. The response headers were
  often still in the socket. The paused clock jumped 60 s, the channel's own timer fired, and the test silently
  repeated the "never answers" case.
- **Fix:** the D server now gives its one full answer last, after it has queued the headers of the seven answers it
  never ends. It knows they are queued because hyper asks a body for its first frame only after that
  (`PipeToSendStream` in hyper 1.13.1). Frames on one connection arrive in order, and the lease that fails is the
  one the PUT asks for after reading that full answer. So the client holds every header before the clock is paused.
  Nothing depends on a sleep.
- **The unit test had the same gap:** it set the private field itself. It now builds its store with
  `connect_with_timeout` and swaps in a channel that has no timer.

**Prior art (T4).** The gate's copy of the repo has no history, so I searched GitHub on 2026-12-30.

- **By topic:** no pull request, open or closed, attempted this. The matches that touch this code are the merged
  #1273 and #1376, which the brief already covers.
- **By path, closed without merging (31):** 28 are dependency or CI bumps, which I did not open. Of the other
  three, only #647 touches these files; its `write.rs` change is a one-line chunk-map type change.
- **By path, open (10):** #1411 touches `cli.rs`. #1409, #1411 and #1414 touch `06-runtime-view.md`. None touches
  the other files.

You still have to tick this item, but the search is done.

## Refute your own test

**(a) Genuine red? Yes.** I made each change this round, reran, and restored:

| Change | Core test file | Silent-D-server tests | gRPC unit test |
|---|---|---|---|
| `write.rs` as on the base | 2 of 6 fail | both fail: the PUT answered with its writes open | not affected |
| no whole-call limit (`client.rs:341`) | not affected | the "never ends" one fails: 100 of 100 runs, and 480 of 480 with 48 at once | fails |
| the command's function dials without a timeout | not affected | both fail: no answer | not affected |

With the fix in place, each of the two silent-D-server tests passed 100 of 100 runs, and the two together 480 of
480 with 48 at once. "Never answers" still passes without the whole-call limit. That is right: the channel's own
timer covers that case.

The core tests that stay green on the base guard (d), (e) and the no-fault case. I did not repeat the stop-flag
mutations or the seeded sweep against broken code. The round-5 adversary ran six mutations of `write.rs` and all
were caught, and that code has not changed.

**(b) Production path? Yes.** The core tests call `write::lease_and_write` and the seeded sweep calls
`write::write_new_object`. The silent-D-server tests call `cluster_put_object` over real gRPC. Only the stores
and the D server's silence are test doubles.

**(c) Fixture includes the fault? Yes.** The core tests assert that all seven other chunks had writes open when
the metadata call failed. The silent D server cannot give its one answer until it has gone silent on the other
seven writes. The seed sweep fails if no seed reaches each case it is about.

## Checks run

- `engine/xtask.sh ci`: "all checks passed", exit 0, on the final tree.
- `cargo clippy` on `wyrd-server` with `tikv,etcd`, warnings as errors: green. I did not repeat the `fdb` build;
  that code is as it was in round 5.
- `patch.diff` applied to a clean copy of the base gives exactly the tested files. `gitleaks`, the commit hook's
  scanner, finds nothing in them.
- For single tests I used `cargo test` under `timeout`, because xtask has no single-test command and the brief
  names the plain cargo runner.

## For sign-off

**1. Keep the 60 s timeout?** The brief's Scope excludes "a deadline on these writes". It also says the wait
"stays bounded ... by the chunk store", which was not true for this command. I read "deadline" as the
publication deadline a write carries to the D server (`write.rs:282` on the base), which this patch still
leaves out. You may read it differently.

- **What it costs:** a D server started with `--request-timeout-secs` above 60 is still given only 60 s by this
  command, and there is no flag to raise it. Such a PUT could succeed before. A PUT to a silent D server now
  also fails after 60 s when no metadata call failed. It used to hang.
- **Why 60 s:** a D server cuts a request after 30 s by default, so it normally ends a slow one first.
- **To drop it:** pass `None` in `cluster_put_object` (`store.rs:250`), remove the two silent-D-server tests, and
  correct the last paragraph of both documents. The finding that the wait can last forever will then come back.

**2. The client fix also reaches the custodian.** It dials with `connect_with_timeout` too
(`crates/server/src/cli/connector.rs:17`), so its repair writes now fail at its own timeout if an answer is never
completed. Before, they could hang.

**3. Left alone.**

- No test would notice `cluster_put` (`put_get.rs:230`) going back to a dial without a timeout. The command builds
  its own runtime, so a test cannot pause its clock and would take 60 s of real time. The round-5 triage proposes
  a follow-up issue for this.
- `get_fragment`, `delete_fragment` and `health` still have only the channel's timer, so an unfinished answer can
  hang them. A whole-call limit on a read would cut off a slow transfer that succeeds today. That deserves its
  own issue.
- `wyrd get` and the S3 role still dial without any timeout.
- After a metadata error, a chunk that was leased but never begun keeps its `pending:` entry (#1301). The brief
  puts leftover leases out of scope.

## Ruled out

- **Polling the PUT for 300 ms before the pause**, which is how the adversary confirmed the cause. It is about
  three lines against about twenty, but it only makes the race unlikely, and a loaded machine could bring the
  false pass back.
- **A timeout inside `lease_and_write`.** It would drop the open calls when it fired, which is the bug being fixed.
- **A timeout wrapper in the server crate instead of the client.** It needs a new type that forwards all six
  store methods (about 50 lines, against 11 in the client), and `connect_with_timeout` would still not keep its promise.
- **A timeout in `connect_fanout` itself.** About 15 lines shorter, but it would also change `wyrd get` and every
  S3 request. The brief covers neither.
- **Setting the stop flag on a refused renewal too.** The brief wants that path unchanged.
- **Making a skipped write return an error.** `try_join_all` would then end the chunk and drop its open calls.
