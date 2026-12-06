# Adversarial review — issue 1125 / health-probe-port-race

I tried to show the red→green evidence is wrong and that some input breaks the fix. I re-ran everything in a scratch copy of `$PDCA_TARGET` (toolchain available; scratch since removed). The fix held up. I found one weakness in the regression test. It does not affect correctness.

## Finding

- NEEDS-HUMAN [impl] — **The regression test can pass without the retry it is named for ever running** (`crates/server/tests/health_probe.rs:277`, `:1088`, `:1112`). `a_taken_health_port_is_retried_on_a_fresh_address` checks only the outcome: the returned address is not `taken`, and it tracks this test's store. It never checks that `taken` was tried and lost. Concrete case, built and run: in the helper I replaced `match first.take() { Some(addr) => addr, None => reserve_addr().await }` with `let _ = first.take(); reserve_addr().await`. The test still **passes 1/1**: the helper never touches the foreign port, and the retry path goes unexercised. C4-verify is green-only (see below), so this test is the only deterministic guard of the retry, and a later refactor could empty it silently. Low-severity fix: have the helper expose its `lost` addresses (or attempt count), and assert `lost == [taken]` in the regression test. Low severity, and a reasonable candidate for rejecting with a recorded reason: the helper the 13 other tests use is correct as written.

## Evidence I re-derived (the gates did not show red)

- **check-gates.json overstates C4-verify, but red is real.** The row is labelled "red pre-fix, green post-fix / pass". Its log ends `PASS (green-only) … the per-fix RED can't be isolated`, so the harness never showed red. I supplied it myself:
  - **Deterministic red:** I put the pre-#1125 single-attempt helper (no witness, no retry) under the new test. It fails at `health_probe.rs:386` with `Check RPC succeeds …: Status { code: Unimplemented }`, which is #1125's second symptom exactly. With the patch, the same test passes, and with `--nocapture` it prints the retry line for the taken port.
  - **Statistical red→green:** the brief's posture (b), run with 4 background processes each holding a rotating ring of 400 loopback listeners on `127.0.0.1:0`:
    - origin/main binary: **9/40 runs failed**. 8 of the failures were `ConnectionReset` (the test dialed a foreign listener on its stolen port); 1 was `Connection refused` on the reserved port (#1125's first symptom).
    - patched binary, same conditions: **0/40**.
    - patched binary, heavier churn (8 processes × 600 held): **0/60**.
    - 25 more patched runs with `--nocapture` printed 31 retry lines, 6 more than the 25 from the regression test alone. So the retry absorbed 6 real steals in normal tests, with 0 failures.

## Attacks that did not refute the fix

- **Is the witness sound?** The only `health()` reads are:
  - the refresher at `crates/server/src/dserver.rs:1087`, which is spawned only after the probe bind at `dserver.rs:993-999` succeeds;
  - the data-plane `Health` RPC at `crates/chunkstore-grpc/src/server.rs:209`, which needs a client, and the helper creates none.

  `WitnessedStore` (`health_probe.rs:164-197`) forwards all five methods of the `ChunkStore` trait (`crates/traits/src/lib.rs:1074-1181`), so wrapping the store changes no behaviour.
- **What if production starts reading health before the bind?** In scratch I added `let _ = store.health().await;` just before `dserver.rs:993`. The regression test goes **red** (`Unimplemented`). So this dependency on production ordering is guarded: it cannot quietly make the witness unsound.
- **Could the error type mask a failure?** `serve` returns the bind's `io::Error` as `Err(e.into())` (`dserver.rs:997`) into a `BoxError` (`traits/src/lib.rs:74`). The `downcast_ref` at `health_probe.rs:331` matches it. Any other error panics at `:341`, so the retry masks only `AddrInUse`. If a future change wraps the error, the regression test fails loudly; it does not loop.
- **Can the server steal its own port?** The attempt's own data-plane bind on `127.0.0.1:0` can be handed the port it just reserved. That is the same `AddrInUse` → retry path, so it is handled.
- **Scope and rubric:**
  - Only `health_probe.rs` changed: no change to `dserver.rs`, the CLI, or any other test file.
  - No serialisation or mutex.
  - `health_client`'s 5 s budget is unchanged.
  - Each new await is bounded (`:318` and the join after it at 5 s; `:1124` and `:1130` at 10 s), which meets the rubric's *Await discipline*.
  - The iteration-1 carry-forward is done: both shutdown joins are bounded, and their results are checked.
- **Do the other tests keep their meaning?** `a_health_bind_failure_revokes_the_registration` now holds its blocker from the moment it binds (`:995`, released at `:1034`), so its bind failure is deterministic. `an_ephemeral_health_bind_refuses_at_the_builder` is untouched. `with_health_bind` is still asserted on every attempt (`:298`). No other test file uses this reserve-then-bind pattern.

No `[human]` items: the approach is test-only, as the brief prefers, and in my runs it removes the race.
<!-- pdca:leaf-complete -->
