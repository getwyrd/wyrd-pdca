# Adversarial review — issue 560 / buffered-put-lease-keepalive

**What I re-ran.** I built a scratch copy of `$PDCA_TARGET` with the patch applied. `$PDCA_SCRATCH` is read-only in this sandbox, so the build went under `$TMPDIR` and has been removed.
- `cargo test -p wyrd-core --test buffered_lease_renewal`: 11/11 pass. `buffered_lease_lapse` (unmodified): 3/3. `stream_lease_renewal`: 4/4.
- `cargo test -p wyrd-core -p wyrd-server`: 1405 passed, 0 failed.
- `RUSTFLAGS=--cfg madsim cargo test -p wyrd-dst` with `MADSIM_TEST_NUM=50` (the CI count, `xtask/src/main.rs:1780`): every binary passes.
- Property-9 legs at fixed seeds 1–1000 each (steady, gate, brink): all pass.
- C4-verify's red leg is real for the binding legs: both helpers answer `Conflict` where `Committed` is expected (`gate-logs/C4-verify.log`).

## Findings

- NEEDS-HUMAN [human] — **The two gating T4 findings do not reproduce, and their premise does not hold in this harness.** The findings are at `crates/dst/tests/network.rs:1230/1231` in the frozen log; the code is now `crates/dst/tests/network.rs:1228` (`Pace::Steady`) and `:2014-2022` (the unconditional `Committed` assertion).
  - T4's claim: independent arrival orders can put a different chunk last on each D server, so the steady leg can return `Conflict` on valid seeds.
  - What I measured: the steady leg passes all seeds 1–1000. I traced `Pacer::received` at 33 seeds (3, 7, 100–130, 999). Each chunk's 9 RPCs reach all 9 D servers within about 1 ms, chunks arrive about 2 ms apart, and every D server sees the same chunk order. The first window's order, `[0,1,4,7,3,6,5,2]`, is the same at every seed.
  - So "a different chunk last on each D server" never arises in the first window, where it could matter.
  - Contrast: a Monte Carlo of the same `Steady` pacing, with the first window shuffled independently per D server, puts the first completion at or past the TTL in about 67% of runs. The leg's unconditional `Committed` therefore rests on a madsim delivery property that nothing asserts.
  - Production reaches the same order: each server's requests go out in the order the futures are polled, over one channel. So this is not a production defect.
  - Decision for the human: record the T4 finding as rejected with this evidence. Optionally, have the builder pin the dependency so a change to the harness fails with the right diagnosis rather than as a lease `Conflict`. Either assert that the per-server arrival order matches, or have `Pace::Steady` serve in chunk-id order.

- NEEDS-HUMAN [impl] — **A metadata error mid-write abandons in-flight fragment writes, which the new doc says cannot happen.**
  - The claim: `crates/core/src/write.rs:463-468` says "when this returns, no fragment write it started is still running". It excepts only a failing fragment write.
  - The gap: the `?` on `leases.lease(..)` (`write.rs:489`) and on `leases.renew_if_due(..)` (`write.rs:501`) returns at once and drops `writing`, with up to 7 chunks still in flight.
  - Concrete case: I wrote a probe with a redb wrapper whose renewal `commit` returns `Err`, a chunk store whose writes yield before finishing, and 24 one-byte chunks under `EcScheme::None`. `lease_and_write` returned `Err` with **9 fragment writes started and 2 finished: 7 abandoned**.
  - Why this is new: before #560 the buffered paths could not hit a metadata error while data writes were in flight. Intent ran before any write and the commit ran after all of them. This path is realistic: on TiKV a renewal that meets the GC's retire lock is an error, the "lock race" the new DST `Gc::pass` already expects on its own side.
  - Effect: a networked write whose RPC is dropped can still publish (`crates/chunkstore-grpc/src/server.rs:78-79`), after the PUT has already answered with an error. The gateway's `put_object` propagates this error with the same `?` (`crates/server/src/lib.rs:1908`).
  - Fix: either drain `writing` before propagating a metadata `Err`, as the `Conflict` path does at `:502-504`, or narrow the doc and the matching sentence in `docs/design/architecture/06-runtime-view.md:22`. In both cases add a failing-renewal test over a store that does not finish writes on first poll.

- NEEDS-HUMAN [human] — **The streaming path's late-renewal hole is declined without an issue reference.**
  - Where: `crates/core/src/write.rs:676` and `:796-800`, plus `docs/design/architecture/06-runtime-view.md:22` ("the streaming PUT … does not re-check yet").
  - What it means: a buffered PUT now fails closed when a renewal lands at or past the earliest expiry. A streaming PUT still relies on such a renewal, because it passes `|| now_millis`. So the brief's "one lease-keeping rule" invariant holds only partly, by design: the brief froze the streaming path.
  - Why it needs a human: the rubric (Reviewer protocol, *Out of scope*) wants a decline with an issue reference, but the "yet" carries no `#N`. A maintainer should open or link the tracking issue; it may already be among `deferred-findings.json`.

- NEEDS-HUMAN [human] — **C4-ci is UNVERIFIABLE because of the gate environment, not the patch (verdict provisional).**
  - The gate hit its 1800 s limit with 5 tests in `crates/server/tests/request_capacity_planes.rs` running over 60 s (`gate-logs/C4-ci.log:3847` onward).
  - With the patch applied, that binary passes here in 0.25 s. So do all of wyrd-core and wyrd-server (1405 tests) and the full wyrd-dst suite at 50 seeds. This looks like a gate-host networking hang (that test binds `127.0.0.1` listeners).
  - I did not re-run fmt, clippy, deny, conformance or the other crates' tests. The deterministic gate still needs a clean run.

- **The "11 tests ran red" headline overstates the red→green proof (no action needed).** Six of the 11 are red on `main` by construction, not because of #560:
  - The four commit-instant tests (`crates/core/tests/buffered_lease_renewal.rs:609`, `:694`, `:735`). Their clock flips on the third read; `main` reads twice, so its commit reads 0 and correctly publishes.
  - The two "lands at the deadline" legs. On `main` no renewal exists, and the clock only reaches TTL/2, so `main` correctly commits.
  - The legs that really show the defect or the new stop-early behaviour: the plain and placed slow-create legs, the just-under-half-TTL leg, the "just before the deadline" leg and the stall leg. The brief's binding legs are among them and fail for the right reason.

- **Mutation probes on the new lease logic.** No action needed; recorded so the next reviewer need not repeat them.
  - `lapses_at = lapses_at.min(expiry)` → `= expiry` (`write.rs:773`): survives every wyrd-core and wyrd-server test, because every core late-renewal test leases all chunks at one instant. The DST brink legs kill it at seed 1 (`network.rs:1844`, "published after a renewal that landed at or past its deadline"), and CI runs that tier.
  - Deleting the `Conflict`-path drain (`write.rs:502-504`): killed by `write::tests::a_refused_renewal_answers_conflict_and_stops_the_write` (`write.rs:1139`).

- **Attacks that failed:**
  - *Renewal rule.* With progress points less than TTL/2 apart, renewal always lands before expiry: `renew_at` is set to stamp + TTL/2, and the next progress point comes before stamp + TTL (`write.rs:715-750`).
  - *Window slides.* `lapses_at` stays a lower bound on every stored expiry as the window slides.
  - *Streaming equivalence.* `lease_write_chunk` behaves as before: after `renew_pending` succeeds, its `then()` reading (`now_millis`) is always below `lapses_at`, and the encode, lease and write order is unchanged.
  - *Gateway.* It runs the shared helper (`crates/server/src/lib.rs:1901-1912`), not a second copy.
  - *Empty plan.* A zero-chunk plan returns `Committed` immediately: `FuturesUnordered` is empty.
  - *TTL of 0 or 1.* It still fails closed at the first progress point, matching the old commit-time answer.
  - *Test fidelity.* The binding test drives the production `write_new_object` and `write_new_object_placed`, not a re-implementation.

<!-- pdca:leaf-complete -->
