# Adversarial review — issue 562

I could not refute the fix itself: a server that was down at startup is dialed again, counted as unreachable meanwhile, and taken back in. I found one small defect in how the role exits. The finding that keeps the T4 gate red is false.

## Findings

- NEEDS-HUMAN [human] — **The one blocking T4 finding is false, so reject it on the record; do not send it to a rebuild.** `gate-logs/T4-batch-review.log` says of `crates/server/tests/custodian_reconnects_a_peer.rs:595` that "the first degraded pass already moves fragment 2 onto server 3", so `rebuilt(2)` would be true before the second outage. It is not. Nothing queues the object's chunk during the first outage: scrub visits only servers in the live fleet (`crates/custodian/src/scrub.rs:255`), and it finds every fragment there intact. The role's log shows `reconstruction_queue_depth=0` until the test loses fragment 1. I added an assertion just before `:582` that server `i` holds fragment `i` and no other server holds any. It passed 5 of 5 runs. Fragment 2 reached server 3 only after the second outage, so the leg does test repair around the reconnected server. If another round runs anyway, that assertion is worth adding, because it states the precondition the T4 pass misread.

- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:258`, `crates/server/src/cli/custodian_role.rs:191`: **with a name lookup that hangs, Ctrl-C now takes as long as the lookup, not the connect timeout.** The new timeout in `dial` ends the wait, but the lookup keeps running on a runtime thread. When `cmd_custodian` returns, dropping the runtime waits for that thread. Every pass starts another lookup, so one is nearly always running.
  - **Measured on the real binary:** one server up, one endpoint whose lookup hangs for 20 s (a `getaddrinfo` shim), `--connect-timeout-secs 2 --interval-secs 1`, SIGINT after 25 s in the loop. The base exits in 0.01 s, the patch in 18.9 s.
  - **Why it is in scope:** the brief bounds "any wait on such a server" by the connect timeout, and the comments at `:256` and `:1114` name this exact case. The unit test covers it only with a fake connector, which leaves no thread behind.
  - **Severity is low.** It needs endpoints given by name and a resolver that hangs. The shipped systemd unit is not affected: it stops the role with SIGTERM, which the role does not catch. The base already has the same delay for a connected server that drops mid-run (8.0 s in a similar run); the patch extends it to servers that were down at startup.
  - **A fix that worked here:** keep the result of `runtime.block_on(..)`, call `runtime.shutdown_background()`, then return the result. Exit took 1.9 s, the rest of the pass in hand. I did not check whether the OTLP exporter needs the runtime to flush at exit; if it does, use `shutdown_timeout` with a short limit.

## Attempted and could not refute

- **Red to green.** All 6 tests pass on the patch in my own build. `gate-logs/C4-verify.log` shows 4 red on the base, each for the stated reason; leg (b) fails on a real `DATA IS LOST` line. Leg (d) and the restore refusal are green on the base, as the brief says of (d). The tests drive the built `wyrd` binary, not a copy of its logic.
- **Weak tests.** I made four hand mutants of `crates/server/src/custodian.rs`, and each is caught: a `break` after the first server that connects, absent servers left out of `unreachable`, one dial after the other, and a wrong failure domain on the reconnected server. The first is the gap round 1 reported; the unit test and the "one by one" leg now both catch it. `C5-mutants` is still pending, and this does not replace it.
- **Seeded rows** (`crates/dst/tests/custodian.rs`). The gate runs 50 seeds. I ran 9,000 seeds of the late-servers property and 6,000 of the deposed-role property, with no failure.
- **Flakiness.** The new test file passed 3 of 3 runs with 40 busy loops on 32 cores.
- **Callers.** Every caller of the changed signatures is updated, the TiKV and FoundationDB arms included. No gate here compiles the FoundationDB arm; I only read it (`crates/server/src/cli/custodian_role.rs:1172`).
- **Fleet order.** A reconnected server goes to the end of the list. I found nothing in repair, scrub or GC that depends on the order.
- **Docs.** Line 130 of `docs/design/architecture/06-runtime-view.md`, the round 2 finding, is corrected, and its section references are right. I found no other text that still says a server is never dialed again.

<!-- pdca:leaf-complete -->
