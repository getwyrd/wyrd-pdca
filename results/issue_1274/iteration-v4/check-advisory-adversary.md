# Adversarial review — issue 1274 (iteration 4)

I could not refute the core fix in `crates/core/src/write.rs`. I did refute one claim about the 60 s limit added in this round, and found that no test covers the line that turns that limit on for `wyrd put`. All runs were in a scratch copy.

## Findings

- NEEDS-HUMAN [impl] — **The 60 s limit does not cover the whole call, so the wait can still last forever.** `docs/design/architecture/06-runtime-view.md:34` says a write a connected D server never answers "therefore fails after 60 s"; `crates/server/src/cli/store.rs:158-163` and `crates/core/src/write.rs:518-521` rely on the same limit.
  - Cause: tonic's channel timeout ends when the response headers arrive (`tonic-0.14.11/src/transport/service/grpc_timeout.rs`, `ResponseFuture::poll`).
  - Failing case: a peer that accepts the request, sends the response headers and then nothing more. A fragment write dialed through `connect_put_fanout` was still pending after 60 times the timeout (paused clock). The same peer without the headers failed with `Timeout expired`, as intended.
  - The T4 gate's three `store.rs:179` findings are this one defect, and they are correct.
  - The window is narrow with a healthy D server, which normally sends headers and answer together. It takes a connection lost in between, or a faulty or hostile server.
  - Fix: bound the complete call, or narrow all three texts to "begins no answer", as the constant's own doc already does (`store.rs:149`). The note at `crates/chunkstore-grpc/src/client.rs:425-426` that a per-call bound was "rejected as a duplicate" does not hold for this case. If a per-call bound is added, correct that note too.

- NEEDS-HUMAN [impl] — **No test covers the line that gives `wyrd put --endpoints` its timeout.** I changed `crates/server/src/cli/put_get.rs:227` back to `connect_fanout`, and every `wyrd-server` test still passed. The coverage gate reports the same line as its only miss (`gate-logs/C4-diff-cov.log`, `MISS crates/server/src/cli/put_get.rs:227`). The new test calls `connect_put_fanout` itself (`crates/server/tests/gateway_cluster.rs:301`), so it proves the helper works, not that the command uses it. Undoing that one line would bring back the endless wait with all tests green. Fix: have the test drive the same dial-and-put composition the command runs.

- NEEDS-HUMAN [human] — **The patch now sets a fixed time limit on every `wyrd put --endpoints`, which the brief put out of scope.** The brief excludes "a deadline on these writes" and leaves the bound to the chunk store. `crates/server/src/cli/store.rs:155` applies 60 s to every fragment write, with or without a metadata fault, and there is no flag to raise it. Failing case: a D server started with `--request-timeout-secs 120` that takes 90 s over a fragment. That PUT could succeed before and now fails; `store.rs:154` says so. With the default 30 s server limit nothing is lost. The earlier rounds asked for this decision and the builder took one side of it. Please either accept the limit as part of #1274, or split it into its own issue and keep the wait documented as unbounded.

## Smaller points, no decision needed

- `docs/design/architecture/06-runtime-view.md:34` describes what `wyrd put --endpoints` answers "after a lost lease". That command cannot lose a lease this way: its clock always reads 0 (`crates/server/src/cli.rs:109`), so no renewal ever comes due (`crates/core/src/write.rs:798`). Only a failed lease can start the wait there.
- `crates/server/src/lib.rs:305-306` still says a buffered PUT that loses its lease "waits out the writes already in flight". The corrected text (`crates/core/src/write.rs:491-494`) says it also begins the leased chunks not begun yet.
- `crates/server/src/cli/s3_role.rs:178` says it mirrors `cluster_put`'s `connect_fanout`. `cluster_put` no longer uses that function.

## Attempted and not refuted

- **Red→green is real and runs production code.** With the original `write.rs`, the same two core tests fail as in the gate log, and so do both seeded fault tests and the new server test. With the fix, all pass.
- **The tests catch a broken fix.** The core and seeded tests both failed for each of these changes: never setting the stop flag, reading it once per chunk, ending the wait at the first failed chunk, not waiting after a failed lease, and not waiting after a failed renewal. The `C5-mutants` sweep is still deferred, so these five are the only mutation evidence so far.
- **The server test depends on the timeout.** Dialed without it, the test fails. It passed 60 runs out of 60.
- **The seeded run is not passing by luck.** 2000 seeds passed. Over the 64 fixed seeds, the six situations it must reach were hit 34, 14, 13, 7, 32 and 38 times.
- **The earlier findings I re-checked are fixed.** These are chunks of more than 30 fragments, the count of GC deletions taken too late (now read before the next await, `crates/dst/tests/network.rs:2161-2166`), and the check that every fragment of the kept object survives.

<!-- pdca:leaf-complete -->
