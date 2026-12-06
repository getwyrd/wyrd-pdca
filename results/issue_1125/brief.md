# Brief — issue 1125 / health-probe-port-race

- **Slug:** health-probe-port-race
- **Track:** foundations
- **Defect:** `crates/server/tests/health_probe.rs` hands each server a health-probe address from `reserve_addr()` (`health_probe.rs:73-80`). That function binds `127.0.0.1:0`, reads the port, then **drops the listener**. The server binds that address later, inside the spawned `serve` task (`crates/server/src/dserver.rs:993`). The tests in this binary run in parallel, and every `DServer::bind(store, "127.0.0.1:0")` (`health_probe.rs:202`) and every other `reserve_addr()` call can be handed the freed port in that window. Then the health bind fails in the background task, and the test sees one of two things:
  - "cannot connect" for the whole 5 s retry budget of `health_client` (`:235`). This is getwyrd/wyrd#1125: `shutdown_publishes_not_serving_before_draining`, PR #1093 run 44992084078.
  - gRPC `Unimplemented` for `Watch`, when another test's data-plane server holds the port, so the client reaches a server without the health service. This happened in `checks_still_answer_with_watch_streams_held_open` (`:684`) on bundle 1142's C4-verify run (comment on #1125).

  Both failures are intermittent and unrelated to the change under test. Wyrd's CI is red for no reason, and the PDCA red→green gate needs a manual re-run.
- **Success criterion:** no test in `crates/server/tests/health_probe.rs` can be hit by another test taking its health port. Concretely: either (a) a test whose health bind fails retries with a fresh address, transparently, before it asserts anything; or (b) the address handed to the server cannot be taken in the window. The tests must still prove what they prove today: the server binds the probe **on the configured address** (`with_health_bind`, asserted at `:211-215`; not an OS-assigned port read back). `an_ephemeral_health_bind_refuses_at_the_builder` (`:939`) and `a_health_bind_failure_revokes_the_registration` (`:883`) keep their meaning. Every test passes in `cargo xtask ci`, and the binary passes under a stress run that reliably failed before the fix (see Verification posture).
- **Falsifiability:** red is the stress run failing at least once on origin/main: the binary run repeatedly with full test parallelism while a competing process churns ephemeral loopback ports. Green is the same run passing every time after the fix.
- **Invariant to restore:** a test fails only for a reason about the code it tests. Port allocation must not make a health-probe test fail.
- **Repo + branch target:** getwyrd/wyrd @ main (line numbers are origin/main c4644a2)
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Scope:** prefer a **test-only** fix in `crates/server/tests/health_probe.rs`, for example:
  - `serve_controllable_bounded` (`:190`) notices that the serve task ended with the health bind's `AddrInUse`, and retries with a new `reserve_addr()`, a bounded number of times;
  - or the helper confirms the health endpoint it dials is this server's own, before returning.

  Treat a production change to `crates/server/src/dserver.rs` as a last resort: only if no test-side fix can make the race impossible, and only as a small additive builder method, for example one taking a pre-bound `std::net::TcpListener` for the health probe. Say in build-notes why the test-side fix wasn't enough. Do not change the `--health-bind` CLI, the default health-bind policy, or any other test file. Do not hide the race by lengthening timeouts or by running the tests serially (`--test-threads=1`, a global mutex): parallelism is how the suite runs in CI.
- **Repro instruction:** `grep -n reserve_addr crates/server/tests/health_probe.rs` (12 call sites). Failing CI logs: #1093 run 44992084078 attempt 1, job 137115144997.
- **External dependencies:** none
- **Test file:** `crates/server/tests/health_probe.rs` (existing; the helper changes, and the tests themselves stay). If a deterministic regression test is possible, add it in the same file. For example: occupy the reserved port with a foreign listener before the server binds, and assert that the helper still yields a working, correctly bound health endpoint.
- **Verification posture:** (a) where a deterministic test exists: red on origin/main (the foreign listener makes the helper fail), green after. Otherwise (b) statistical: a stress command, recorded in build-notes, that fails at least once in N runs on origin/main and passes N/N after. For example, run the `health_probe` binary 50 times while a loop binds and drops `127.0.0.1:0` sockets. State N and the observed failure rate.
- **Citations expected:** Do must cite path:line on origin/main for every change.
- **Prior-art check (triage cycles):** no open PR touches `health_probe.rs`. #1125 is open with a guess at the cause, which the second symptom (#1125 comment, 2026-12-05) supports.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY happen during the cycle. The PR MUST NOT be marked ready or merged by the model.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Bound the new regression test's two shutdown joins (health_probe.rs:1118 `handle.await`, :1120 `foreign_handle.await`) with a timeout (tokio::time::timeout, a few seconds), and check their results instead of discarding them with `let _ =`: a panic or an error from either task must fail the test. Keep everything else, including the reserve/retry design and the stress evidence.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Make the regression test a_taken_health_port_is_retried_on_a_fresh_address (health_probe.rs:1088) prove that the retry happened, not just the outcome. Assert that the first attempt was handed the taken port and was refused, and that the helper then retried on a fresh address: for example, have the helper report its attempt count or the addresses it tried, and assert attempts >= 2 with the first equal to `taken`. A version without the retry must fail this test. Keep the rest: the retry design, the bounded joins, and the stress evidence. The extreme 4-churner envelope (11/50 exhausting the 8-attempt budget) is accepted as outside the requirement; do not raise the budget for it.
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
