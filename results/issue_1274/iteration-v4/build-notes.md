# Build notes — issue 1274 (iteration 4)

**One thing here needs your decision: this iteration adds a 60 s request timeout to `wyrd put --endpoints`.**
Your brief may put that out of scope. See "For sign-off" for why I added it and how to take it out.

Line numbers: "base" is the worktree's starting commit `7cb030a` (`main` with bundles 1180 and 1181 already
integrated). "Patched" is the tree with `patch.diff` applied. I started from the iteration-3 patch, which the
brief points to.

## What was wrong

`lease_and_write` waited out its chunks when a renewal was *refused* (base `crates/core/src/write.rs:504-508`).
A lease or a renewal that returned an `Err` left through `?` instead (base `:492`, `:504`) and dropped up to
eight chunks' writes. The doc promised the opposite (base `:466-471`).

## The change

| Where (patched) | What |
|---|---|
| `crates/core/src/write.rs:545`, `:560`, `:574` | Both metadata errors go through `stop_on_fault`: set a stop flag, wait for every chunk in flight whatever each one answers, return the metadata error. |
| `crates/core/src/write.rs:281-312` | Each fragment write reads the flag as it begins, so a partly begun chunk stops too. |
| `crates/core/src/write.rs:484-521`, `docs/design/architecture/06-runtime-view.md:24-34` | Both documents say how the write ends, name the exceptions, and promise only that the client's calls have answered. |
| `crates/server/src/cli/store.rs:142-187`, `cli/put_get.rs:227`, `cli.rs:63-66` | **New.** `wyrd put --endpoints` dials with a 60 s request timeout. |
| `crates/dst/tests/network.rs`, `crates/server/tests/gateway_cluster.rs` | Tests added to existing files. The only new test file is the one the brief names. |

The signature of `lease_and_write` is unchanged. So are a refused renewal and a failing fragment write.
The logic in `write.rs` is the same as in iteration 3.

## The round-3 findings

| Finding | What I did |
|---|---|
| The wait can last forever on the CLI path (T3, T4, code review) | Bounded, with a test: `gateway_cluster.rs:292`. |
| The seeded test counts GC deletions made after the PUT returned | Fixed. The count is read when the PUT returns, before anything is awaited (`network.rs:2162`). |
| It should show a seed that really reaches the overlap | It now counts only deletions made *between the metadata fault and the PUT's answer* (`network.rs:1968`, `:2705`). 38 of the 64 seeds reach that. The old and new reading points gave the same count on all 64, so the old claim was true but not proven. |
| Prior art could not be confirmed (T4) | Re-checked, see below. |

## Refute your own test

**(a) Genuine red? Yes.** I changed the code and reran, on this iteration's tests:

| Change | Core test file | Seeded fault leg | Silent-D-server test |
|---|---|---|---|
| `write.rs` as on the base | 2 of 6 fail: 8 writes begun, 1 answered | both tests fail | fails: the PUT answered with its writes open |
| wait without the stop flag | 3 of 6 fail | sweep fails | not run |
| wait ends at the first failed write | 1 of 6 fails | sweep fails | not run |
| PUT dials without a timeout | not affected | not affected | fails: no answer |

The core tests that stay green on the base guard (d), (e) and the no-fault case.

**(b) Production path? Yes.** The core tests call `write::lease_and_write` and the seeded leg calls
`write::write_new_object`. The silent-D-server test calls `connect_put_fanout` and `cluster_store_put` over
real gRPC. Only the stores are test doubles.

No automated test covers the one line where the `wyrd put` command picks the bounded dial (`put_get.rs:227`),
because that function is private and builds its own runtime. I checked it with the real binary, against a
server that accepts the connection and never answers. It gave up after 60.0 s. Dialed without the timeout, it
was still hanging when I stopped it at 90 s.

**(c) Fixture includes the fault? Yes.** The core tests assert that all seven other chunks had writes open when
the metadata call failed. In the silent-D-server test the D server is holding seven writes at that moment.
The seed sweep fails if no seed reaches each case it is about.

## Checks run

- `engine/xtask.sh ci`: "all checks passed", exit 0, on the final tree. It covers fmt, clippy, the tests, DST at
  50 seeds, deny, conformance, typos and docs.
- The seeded fault test over 6,000 seeds: green.
- The silent-D-server test 960 times, 24 at once: no failures. It pauses tokio's clock, so it takes
  milliseconds, not 60 s.
- `patch.diff` applied to a clean copy of the base gives exactly the tested files.
- The commit hook is a secret scan. `gitleaks` finds nothing in the changed files.
- For single tests I used `cargo test` under `timeout`, because xtask has no single-test command and the brief
  names the plain cargo runner. Seeded runs used the flags xtask sets.
- The server half of the `host-tikv` compile gate (`wyrd-server` with `tikv,etcd`): green. I ran it because
  `put_get.rs:227` feeds the feature-gated arms. Not run: the same build with `fdb`.

## Prior art

Checked on 2026-12-30 through GitHub's public API. Of the 10 open PRs, none touches `write.rs`, `network.rs`,
`store.rs`, `put_get.rs` or `gateway_cluster.rs`. #1411 touches `cli.rs`. #1409, #1411 and #1414 touch
`06-runtime-view.md`. A search for `lease_and_write` finds only this issue, #1333 (streaming path) and the
merged #1273. A search for a timeout on `connect_fanout` finds nothing.

## For sign-off

**1. Keep the 60 s timeout?** The brief's Scope excludes "a deadline on these writes". It also says the wait
"stays bounded ... by the chunk store", and for `wyrd put --endpoints` that was not true. The earlier reviews
said this is your call, and iteration 3 left it to you. Round 3 then sent it back as work to build. I read
"deadline" as the brief uses it elsewhere: the publication deadline a write carries to the D server
(`write.rs:282`), which this patch still leaves out. A client timeout is the chunk store's own bound. You may
read it differently.

- **What it covers:** only `wyrd put --endpoints`, the one command that runs `lease_and_write` against remote D
  servers. `wyrd get` and the S3 role still dial without a timeout.
- **Why 60 s:** a D server cuts a request after 30 s by default (`crates/server/src/dserver.rs:73`), so it
  normally ends a slow request before the client does.
- **What it costs:** a D server started with `--request-timeout-secs` above 60 is still given only 60 s by this
  command. A PUT to a silent D server now also fails after 60 s when no metadata call failed. It used to hang.
- **Its limit:** tonic's timeout stops counting when the response begins. A D server that sends response headers
  and then stalls is not covered. A second bound inside the client was rejected in #508
  (`crates/chunkstore-grpc/src/client.rs`, doc of `put_fragment`).
- **To drop it:** revert `cli.rs`, `cli/put_get.rs`, `cli/store.rs` and `tests/gateway_cluster.rs`, and correct
  the last paragraph of both documents, which name the timeout. The rest stands without it, but the T4 finding
  will come back.

**2. Known and left alone.**

- After a metadata error, a chunk that was leased but never begun keeps its `pending:` entry, and GC does not
  retire an entry whose chunk has no fragment (#1301). The brief puts leftover leases out of scope.
- The gateway's `put_object` doc (`crates/server/src/lib.rs:304-306`) says a lost lease "waits out the writes
  already in flight". Chunks leased but not yet begun are written too, so it is slightly loose. The brief names
  two documents, and this is neither.

## Ruled out

- **A timeout inside `lease_and_write`.** It would drop the open calls when it fired, which is the bug being fixed.
- **A timeout in `connect_fanout` itself.** About 20 lines shorter (no second
  dial function), but it would also change `wyrd get` and
  every request of the S3 role, whose clients share one connection per D server. The brief covers neither.
- **Setting the stop flag on a refused renewal too.** The brief wants that path unchanged.
- **Making a skipped write return an error.** `try_join_all` would then end the chunk and drop its open calls.
- **Making chunks of more than 30 fragments fail at once.** The brief leaves how one chunk ends out of scope.
