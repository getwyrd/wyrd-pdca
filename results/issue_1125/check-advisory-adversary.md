# Adversarial review: issue 1125 / health-probe-port-race

**Verdict: I tried to refute the evidence, the fix and the regression test, and could not.** I re-ran red→green myself: I built the test binary from a copy of `$PDCA_TARGET` and ran it under a process that keeps taking ephemeral ports. I also built origin/main (`HEAD` = c4644a2), ran it the same way, and broke the helper in three ways (mutants). The one open item is about the gates, not the code.

## The evidence

- **Stress run, red→green, reproduced here.** The test binary runs with full parallelism while one churner process keeps 2000 `127.0.0.1:0` listeners bound and replaces them in a tight loop. origin/main `crates/server/tests/health_probe.rs` failed **23/40** runs. The failures were spread over 9 different tests, so the race is real and affects the whole binary. With the patch it passed **40/40**. That is the brief's falsifiability criterion, confirmed by my own run rather than taken from build-notes.
- **The regression test checks the retry, not just the outcome.** `a_taken_health_port_is_retried_on_a_fresh_address` (`crates/server/tests/health_probe.rs:1059`) failed against each of three broken helpers:
  - M1: `HEALTH_BIND_ATTEMPTS = 1` (`:202`) panics at `:351`, "lost all 1 addresses".
  - M2: the helper ignores `first` (`:287`) and reserves a fresh port. `lost.first()` is `None` and the assert at `:1112` fails.
  - M3: the witness wait (`:324`) is replaced by `bound = true`, which is the origin/main behaviour. The same assert at `:1112` fails, with `lost=[]`.

  The test drives the same helper chain the other 12 tests use (`serve_controllable` → `serve_controllable_bounded` → `serve_controllable_trying_first(.., None)`), not a copy, and runs the real `DServer::serve`.

## The fix

I looked for an input that breaks it and found none.

- **Is the witness sound?** I checked whether `health()` can fire before or without the probe bind. It cannot:
  - In `serve`, `health()` is called in exactly one place, the readiness refresher (`crates/server/src/dserver.rs:1087`).
  - The refresher is spawned only after `TcpListener::bind(health_bind)` succeeds (`dserver.rs:993-999` → `:1041`).
  - On a bind failure, `serve` returns before the refresher exists, and that drops the only `Arc` holding the witness sender. So `wait_for` returns `Err` only when the bind failed.
  - `bind` (`dserver.rs:729-744`) and `register` (`dserver.rs:897-906`) never call `health()`.
  - The data-plane `Health` RPC (`crates/chunkstore-grpc/src/server.rs:203-209`) needs a client, and none exists while the helper waits.
- **Does the wrapper drop behaviour?** `ChunkStore` has exactly five required methods, ending with `health` at `crates/traits/src/lib.rs:1180`, and `WitnessedStore` (`health_probe.rs:164`) forwards all five. Nothing that `ControllableStore` overrides falls back to a trait default.
- **Other attacks I tried:**
  - Another socket holding the port (a reservation, another test's data plane, a client's outbound port, a `0.0.0.0` or `[::]` bind): on Linux each of these makes the probe bind fail with `AddrInUse`, which is retried at `:340`.
  - Any other `serve` error still panics.
  - The witness fires when `health()` is entered, so a `Stalling` store cannot hang the helper.
  - No test asserts the server's initial NOT_SERVING state (it fails closed until the first health read), so waiting for the first `health()` read hides nothing a test checks. `:870` already tolerates that state.
  - `a_health_bind_failure_revokes_the_registration` (`:1003`, `:1042`) now holds its blocker port the whole time and keeps its meaning.
  - The only remaining caller of `reserve_addr` is the retry loop (`:287`).
- **Heavier load fails only where iteration 2 accepted it.** With two churners holding about 12k ports, the patched binary failed 3/30 runs. All 4 failing tests in those runs exhausted the 8-attempt retry budget (`:351`); I saw no witness timeout, no non-`AddrInUse` error, no `Unimplemented`, and no "cannot connect". Iteration 2 accepted this extreme-load envelope, so I am not raising it. One detail: some failure lists contain the same port twice in a row, for example `34421, 34421`. When the kernel is nearly out of ports it hands back the port just lost, so even skipping already-lost ports in the reservation would not change this envelope.

## The verdict and gate claims

- NEEDS-HUMAN [human] — The C4-ci row is gating and `unverifiable` (`check-gates.json:33-42`, timed out at 7200 s), yet `overall` is `pass`. So the brief's "every test passes in `cargo xtask ci`" is not shown by any gate.
  - What did run: fmt and clippy passed, and `health_probe` passed 14/14 in the partial run (`gate-logs/C4-ci.log:3287-3305`).
  - Where it stopped: the run hung in `request_capacity_planes`, after its tests had run for more than 60 s (`C4-ci.log:3430+`).
  - That hang does not come from this diff: the file is untouched, and that binary passed 7/7 in 0.21 s here.
  - But cargo-deny, cargo-machete and conformance never ran.

  Decide whether to re-run C4-ci before sign-off, or accept the partial run for a test-only diff. The builder has nothing to fix.
- None of the passing rows shows the regression test going red:
  - C4-verify says "green-only… per-fix RED can't be isolated" (`gate-logs/C4-verify.log`).
  - C5-mutants reports "No mutants to filter", as expected for a diff that only changes a test file.
  - C4-diff-cov is n/a.

  Read alone, the gate table proves green only. The mutant and stress runs above supply the red, so I am not raising this as a separate item.

<!-- pdca:leaf-complete -->
