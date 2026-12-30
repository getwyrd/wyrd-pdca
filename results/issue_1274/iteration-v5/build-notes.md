# Build notes — issue 1274 (iteration 5)

**One decision is still yours: may this patch give `wyrd put --endpoints` a 60 s write timeout?** The brief may
put that out of scope. See "For sign-off".

"Base" is the worktree's starting commit `7cb030a` (`main` with bundles 1180 and 1181 integrated). "Patched" is
the tree with `patch.diff` applied. I started from the iteration-4 patch, which the brief points to.

## What was wrong

`lease_and_write` waited out its chunks when a renewal was *refused* (base `crates/core/src/write.rs:504-508`).
A lease or a renewal that returned an `Err` left through `?` instead (base `:492`, `:504`) and dropped up to
eight chunks' writes. The doc promised the opposite (base `:466-471`).

## The change

| Where (patched) | What |
|---|---|
| `crates/core/src/write.rs:546`, `:561`, `:575` | Both metadata errors go through `stop_on_fault`: set a stop flag, wait for every chunk in flight, return the metadata error. Unchanged since iteration 4. |
| `crates/core/src/write.rs:281-312` | Each fragment write reads the flag as it begins, so a partly begun chunk stops too. Unchanged since iteration 4. |
| `crates/chunkstore-grpc/src/client.rs:292`, `:341`, `:460` | **New.** A client dialed with a timeout holds each fragment write to it until the D server's answer is complete. |
| `crates/server/src/cli/store.rs:156`, `:242`, `cli/put_get.rs:230-240` | `wyrd put --endpoints` dials with 60 s. **New:** the dial, opening the metadata and the PUT are one function, `cluster_put_object`, which the command and the tests both call. |
| `crates/core/src/write.rs` doc, `docs/design/architecture/06-runtime-view.md:24-34` | How a buffered write ends early. The 60 s paragraph now matches the code. |
| `crates/dst/tests/network.rs`, `crates/server/tests/gateway_cluster.rs` | Tests added to existing files. The only new test file is the one the brief names. |

The signature of `lease_and_write` is unchanged. So are a refused renewal and a failing fragment write.

## The round-4 findings

| Finding | What I did |
|---|---|
| The 60 s limit stops at the response headers, so the wait can still last forever (T4, C5, T3, security, adversary) | Correct, and reproduced. Fixed in the client, and tested with a D server that sends headers and nothing more: `gateway_cluster.rs:415`. |
| No test covers the line that gives the command its timeout | The tests now call `cluster_put_object`, which makes that dial. The round-trip test also runs the command itself, `run(["wyrd", "put", …, "--endpoints", …])`. |
| The note in `client.rs` calls a per-call limit a duplicate | Corrected. The channel's timer does not cover the rest of the answer, so it is not one. |
| The runtime view describes a lost lease for `wyrd put --endpoints`, which cannot lose one | Reworded: its clock stands still, so no renewal comes due. |

## Refute your own test

**(a) Genuine red? Yes.** I made each change, reran, and restored:

| Change | Core test file | Silent-D-server tests | Seeded fault sweep |
|---|---|---|---|
| `write.rs` as on the base | 2 of 6 fail | both fail: the PUT answered with its writes open | fails |
| no whole-call limit (iteration 4) | not affected | the headers-only one fails: no answer | not affected |
| the command's function dials without a timeout | not affected | both fail: no answer | not affected |

The core tests that stay green on the base guard (d), (e) and the no-fault case. Iteration 4 also showed that
dropping the stop flag, or ending the wait at the first failed write, turns tests red. I did not repeat those
two, because that code is unchanged.

**(b) Production path? Yes.** The core tests call `write::lease_and_write` and the seeded sweep calls
`write::write_new_object`. The silent-D-server tests call `cluster_put_object` over real gRPC. Only the stores
and the D server's silence are test doubles.

**(c) Fixture includes the fault? Yes.** The core tests assert that all seven other chunks had writes open when
the metadata call failed. The silent D server has received eight writes by then and fully answered one. The
seed sweep fails if no seed reaches each case it is about.

## Checks run

- `engine/xtask.sh ci`: "all checks passed", exit 0, on the final tree.
- The real `wyrd put --endpoints` against a peer that sends only response headers: exit 1 after 60.1 s, with
  "the write was not fully answered within 60s".
- The two silent-D-server tests, 480 runs, 24 at once: no failures. They pause tokio's clock, so they do not
  wait 60 s.
- `cargo clippy` on `wyrd-server` with `tikv,etcd` and with `fdb`: green. My edit touches those arms.
- `patch.diff` applied to a clean copy of the base gives exactly the tested files. `gitleaks`, the commit hook's
  scanner, finds nothing in them.
- For single tests I used `cargo test` under `timeout`, because xtask has no single-test command and the brief
  names the plain cargo runner. Seeded runs used the flags xtask sets.

Prior art, 2026-12-30: of the 10 open PRs none touches `write.rs`, `client.rs`, `network.rs`, `store.rs`,
`put_get.rs`, `s3_role.rs` or `gateway_cluster.rs`. #1411 touches `cli.rs`. #1409, #1411 and #1414 touch
`06-runtime-view.md`. I did not repeat the search of closed work; the round-4 review did it and found nothing.

## For sign-off

**1. Keep the 60 s timeout?** The brief's Scope excludes "a deadline on these writes". It also says the wait
"stays bounded ... by the chunk store", which was not true for this command. I read "deadline" as the
publication deadline a write carries to the D server (`write.rs:282` on the base), which this patch still
leaves out. You may read it differently.

- **What it costs:** a D server started with `--request-timeout-secs` above 60 is still given only 60 s by this
  command, and there is no flag to raise it. A PUT to a silent D server now also fails after 60 s when no
  metadata call failed. It used to hang.
- **Why 60 s:** a D server cuts a request after 30 s by default, so it normally ends a slow one first.
- **To drop it:** pass `None` in `cluster_put_object` (`store.rs:242`), remove the two silent-D-server tests, and
  correct the last paragraph of both documents. The finding that the wait can last forever will then come back.

**2. The client fix also reaches the custodian.** It dials with `connect_with_timeout` too, so its repair writes
now fail at its own timeout if an answer is never completed. Before, they could hang.

**3. Left alone.**

- `get_fragment`, `delete_fragment` and `health` still have only the channel's timer, so an unfinished answer can
  hang them. Wrapping them is about three lines each, but a whole-call limit on a read would cut off a slow
  transfer that succeeds today. That deserves its own issue.
- `wyrd get` and the S3 role still dial without any timeout.
- After a metadata error, a chunk that was leased but never begun keeps its `pending:` entry (#1301). The brief
  puts leftover leases out of scope.
- The gateway's `put_object` doc (`crates/server/src/lib.rs:304-306`) is slightly loose about what is written
  after a lost lease. The brief names two documents, and this is neither.

## Ruled out

- **A timeout inside `lease_and_write`.** It would drop the open calls when it fired, which is the bug being fixed.
- **A timeout wrapper in the server crate instead of the client.** It needs a new type that forwards all six
  store methods (about 50 lines, against 11 in the client), and `connect_with_timeout` would still not keep its promise.
- **A timeout in `connect_fanout` itself.** About 15 lines shorter, but it would also change `wyrd get` and every
  S3 request. The brief covers neither.
- **Setting the stop flag on a refused renewal too.** The brief wants that path unchanged.
- **Making a skipped write return an error.** `try_join_all` would then end the chunk and drop its open calls.
