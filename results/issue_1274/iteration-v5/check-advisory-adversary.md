# Adversarial review — issue 1274, round 5

**Result:** I could not refute the core fix in `lease_and_write`. One of its regression tests does not work: the test for the whole-call write limit, which the last round asked for, almost always passes without that limit. One side effect on PUTs that meet no fault needs a human decision.

## Findings

- NEEDS-HUMAN [impl] — **The "never ends its answer" test passes without the fix it guards** (`crates/server/tests/gateway_cluster.rs:381`, `:413-417`; the fix is `crates/chunkstore-grpc/src/client.rs:341`).
  - **Failing case:** I changed `put_timeout: Some(timeout)` to `None` in `connect_with_timeout`. That brings back the round 4 defect: only the channel's timer is left, and it stops at the response headers. The unmodified test still passed 97 of 100 runs, and 194 of 200 in an earlier batch. The whole `wyrd-chunkstore-grpc` suite passed too, so nothing reliably catches this line being undone.
  - **Cause:** the test calls `tokio::time::pause()` as soon as the D server has *received* the eighth write. The paused clock can then jump 60 s before the response headers reach the client over the real socket. The channel's timer ends the call, so the test repeats the "never answers" case. The comment at `:413` ("so it does not end this one") is wrong for those runs.
  - **Check of the cause:** I kept polling the PUT for 300 ms of real time before the pause. The test then failed 30 of 30 runs without the fix and passed 30 of 30 with it.
  - **Fix:** make sure the client holds the response headers before the clock is paused. Or test it in `chunkstore-grpc` in real time, with a short `connect_with_timeout` against a server that sends headers and no end. The existing unit test (`client.rs:640-657`) sets the private field itself, so it does not cover `connect_with_timeout`. The production code is correct; only the test needs work.

- NEEDS-HUMAN [human] — **`wyrd put --endpoints` now fails some PUTs that used to succeed, with no fault involved, and no flag changes the limit** (`crates/server/src/cli/store.rs:156`, `:250`).
  - **Failing case:** a D server that takes 70 s to answer one write, which `wyrd d-server --request-timeout-secs 120` allows (`crates/server/src/cli/dserver_role.rs:185-189`). The previous composition (`connect_fanout`, then `cluster_store_put`) commits after 70 s. `cluster_put_object` fails at 60 s with `Cancelled: Timeout expired`.
  - **Who is affected:** only deployments that raised the D server's limit above 60 s. At the default 30 s the D server gives up first.
  - **Why a human:** the code comment admits this (`store.rs:155`), but the architecture doc (`docs/design/architecture/06-runtime-view.md:34`) and the command's usage text do not. The brief covers only how a write ends after a metadata failure. Accept the fixed 60 s, or ask for a flag.

## Smaller point, no action required

- **No test would notice `wyrd put` going back to a dial without a timeout** (`crates/server/src/cli/put_get.rs:230`). I put `connect_fanout` plus `cluster_store_put` back in the redb arm, and every test in `gateway_cluster.rs` passed (I ran only that file). The new tests call `cluster_put_object` directly; the one that runs the command has no silent D server. The builder did what round 4 asked, so this is a remaining gap, not a missed instruction.

## Tried and could not refute

- **Red to green.** `gate-logs/C4-verify.log` shows real failures on the old code: 8 writes begun, 1 answered. The tests call the production `lease_and_write`, not a copy. That gate runs only the `wyrd-core` test file, so its pass says nothing about the gRPC limit in the first finding.
- **The core fix.** I broke `crates/core/src/write.rs` in six ways, and each made at least one core test fail:
  - never setting the stop flag;
  - checking the flag once per chunk instead of once per fragment;
  - ending the wait at the first failed write;
  - returning at once from a failed lease;
  - returning at once from a failed renewal;
  - dropping the wait after a refused renewal.
- **The seeded simulation test.** It passed on 36,000 seeds in four separate ranges, so I found no schedule that breaks the fix and no sign of flakiness. It failed when I never set the stop flag, and when I ended the wait at the first failed write.
- **The limit itself.** With the headers certain to have arrived, a half-finished answer ends within the limit and the PUT returns the metadata error (30 of 30). The shipped test did not flake in 100 runs of the shipped code.
- **Other callers.** The S3 front door does not use the buffered path (`crates/server/src/lib.rs:308`), so its dial without a timeout does not reach this wait.

I ran no `cargo mutants` sweep. The `C5-mutants` row is still pending; the changes above were made by hand.

<!-- pdca:leaf-complete -->
