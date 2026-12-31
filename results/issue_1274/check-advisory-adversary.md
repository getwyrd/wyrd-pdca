# Adversarial review: issue 1274, round 6

**I tried to refute the fix and could not.** One scope decision is left for the human, and there is one small wording note. All runs below were mine, in a scratch copy of the target.

## For the human

- NEEDS-HUMAN [human] — **The patch adds a 60 s limit to every fragment write of `wyrd put --endpoints`, and it can fail a PUT that used to succeed** (`crates/server/src/cli/store.rs:156`, `:250`; `crates/chunkstore-grpc/src/client.rs:460`). The brief puts "a deadline on these writes" out of scope, but the findings of rounds 2 to 4 asked for this limit.
  - Failing case: a healthy D server, with no request timeout of its own, that takes 62 s to answer each write, and no metadata fault. The old composition (`connect_fanout` and `cluster_store_put`) answered `Committed`. `cluster_put_object` answered `Cancelled: Timeout expired`.
  - Who is affected: a D server ends its own requests after 30 s by default, so this needs one started with `--request-timeout-secs` above 60. No flag on `wyrd put` raises the limit.
  - The architecture doc states all of this (`docs/design/architecture/06-runtime-view.md:34`). The open question is whether #1274 should carry the change, or a separate issue. Without the limit, a D server that never finishes an answer would hold back the metadata error for good.

## Note, no rebuild needed

- The doc of the gateway's buffered `put_object` still has the old wording: at a lost lease it "dispatches no further chunk, waits out the writes already in flight" (`crates/server/src/lib.rs:305-306`). The patch corrected that sentence in `crates/core/src/write.rs:488-522` and in `06-runtime-view.md:22`, because chunks already leased but not begun are still begun and written. The gateway doc also says nothing about a failed metadata call. The code is right; only this copy lags.

## What I tried to refute, and could not

- **The red→green proof** (`crates/core/tests/buffered_metadata_fault_drains.rs`). It drives the production `lease_and_write`. All 6 tests pass with the fix, and the frozen log shows 2 failing without it, for the right reason: 8 writes begun, 1 answered. I broke `crates/core/src/write.rs` in eight ways, and the new tests caught every one:
  - no wait after the fault, a wait that ends at the first failed write, and a failed lease that returns at once;
  - a stop flag that is never set, one read once per chunk, and one also set after a refused renewal;
  - no wait after a refused renewal, and a wait there that ignores a failed write.
- **Round 5's finding, that the "never ends its answer" test passed without its fix.** This is resolved. With `put_timeout: None` at `crates/chunkstore-grpc/src/client.rs:341`, `crates/server/tests/gateway_cluster.rs:441` fails, and so does the new unit test in `client.rs`. Dialing without the limit at `store.rs:250` fails both silent-server tests. `C4-verify` does not cover this half of the patch, since it runs only the core test. The two silent-server tests did not flake in 450 runs, 300 of them 48 at a time.
- **The command path.** `wyrd put --endpoints` now calls `cluster_put_object` itself (`crates/server/src/cli/put_get.rs:230`), which is the function the tests drive. The FoundationDB arm at `:240`, which no gate builds, type-checks with `--features fdb`.
- **The simulated fault test** (`crates/dst/tests/network.rs:2644`). It passed on 20,000 further seeds. Its fixed 64 seeds reach every case it claims: 34 failed leases, 14 failed renewal reads and 13 failed renewal commits with writes open, 7 partly begun chunks, 32 refused writes beside others, and 38 runs where GC reclaimed fragments during the wait. It fails with the fix reverted, with the flag read once per chunk, and with a wait that ends at the first failed write.
- **The claims about tonic's timer** (`client.rs:323-325`). They match the tonic 0.14 source: the channel timer ends when the response headers arrive.
- **Not covered.** `C5-mutants` is still pending. My changes were chosen by hand and do not replace that sweep.

<!-- pdca:leaf-complete -->
