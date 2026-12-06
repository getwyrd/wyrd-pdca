## Summary
**User impact:** contributors' pull requests could go red in CI for no reason. A
d-server health-probe test failed at random on changes that had nothing to do
with it, and the only remedy was to re-run the job. Wyrd users are not affected.
This is a flaw in the tests, not in the server.

This PR makes those tests wait until their server really owns the network port
it was told to use, and try a fresh port if another test took it first. Only
the test file changes.

Reported in #1125, with a second failure mode added in a comment on that issue.

## What to look at
- The serve helper in `crates/server/tests/health_probe.rs`
  (`serve_controllable_trying_first`). It chooses a port, waits for proof that
  this server bound it, and retries on a fresh port when the port was taken.
- The new regression test `a_taken_health_port_is_retried_on_a_fresh_address`.
  It reproduces the race on every run by handing the helper a port another
  server already holds.
- To try it: `cargo test -p wyrd-server --test health_probe`. To see the old
  flakiness, run the test binary repeatedly while another process keeps opening
  and closing loopback ports. The stress numbers are under Verification.

## Root cause
`reserve_addr()` binds `127.0.0.1:0`, reads the port, and drops the listener.
The server binds that address only later, inside the spawned `serve` task.
Tests run in parallel, so another test's `DServer::bind(.., "127.0.0.1:0")` or
another reservation can take the port in that window. The probe bind then fails
in the background, and the test dials a socket that is not its server's. It sees
either "cannot connect" for the whole 5 s budget of `health_client` (CI run
44992084078 on #1093), or gRPC `Unimplemented` for `Watch` when another test's
data plane holds the port (`checks_still_answer_with_watch_streams_held_open`).

## Fix
- The helpers now pick the probe address themselves and return it with the
  server, instead of taking it from the caller. The 10 tests that call them drop
  their own `reserve_addr()`. The assertion that `with_health_bind` is honoured stays, so
  the tests still dial the operator-configured address, not an OS-assigned port
  read back from the server.
- Each attempt wraps the store in a `WitnessedStore` that signals on the first
  `health()` read. `serve` binds the probe listener before it starts the
  readiness refresher, and those refresher reads are the only `health()` calls
  while the helper waits. So the signal proves this server holds the configured
  port. A listener that merely answers on the port proves nothing, because a
  foreign server answers too.
- If `serve` ends without that signal, the helper joins the task with a bound.
  On `AddrInUse` it records the lost address and retries on a fresh
  reservation, up to `HEALTH_BIND_ATTEMPTS = 8`. Any other error, or running
  out of attempts, fails the test. Timeouts and `--test-threads` are not
  changed. The tests still run fully in parallel.
- `a_health_bind_failure_revokes_the_registration` now holds its blocker port
  from the first bind, instead of reserving a port and binding it again. That
  removes the same window from the one test that occupies a port on purpose.
- New regression test `a_taken_health_port_is_retried_on_a_fresh_address`. A
  foreign `DServer` data plane, which serves no health service, holds the first
  address the helper is given. The test asserts:
  - the first lost address is that taken port;
  - at least two attempts were made;
  - the returned address is a different one;
  - the probe there reports SERVING, then NOT_SERVING when this test's store
    goes unhealthy, so it is this server's probe and not the foreign one.

  Both servers' shutdown joins are bounded and checked, so a hang, an error,
  or a panic fails the test.

## Verification
- **Claim:** a health-probe test can no longer be failed by another bind taking
  its probe port, and the tests still bind the probe on the configured address.
- **Checked (origin/main `c4644a2`):**
  - `crates/server/tests/health_probe.rs:73-80`: `reserve_addr()` drops its
    listener, so the port is free again.
  - `crates/server/tests/health_probe.rs:202-208`: the server is configured with
    that address.
  - `crates/server/src/dserver.rs:993-998`: the probe is bound only later, in
    `serve`, which returns the `AddrInUse` error after revoking the lease. That
    error is what the helper now detects.
  - `crates/server/tests/health_probe.rs:212-215`: the configured-address
    assertion, kept in the new helper.
- **Regression test:** `crates/server/tests/health_probe.rs`
  `a_taken_health_port_is_retried_on_a_fresh_address`. origin/main's helper
  takes the address as a parameter, so this test cannot compile against it. Red
  was shown by breaking only the retry and keeping the test:
  - helper skips the taken port: **fails** at the first-attempt assertion;
  - only one attempt allowed: **fails** when attempts run out;
  - origin/main's shape, spawn and return with no wait or retry: **fails** at
    the first-attempt assertion.

  The unmodified patch passes all 14 tests in the file.
- **Stress:** the `health_probe` binary was run repeatedly with full test
  parallelism while 2 background processes kept a rotating pool of loopback
  ports open:
  - origin/main: **102 of 200 runs failed (51%)**, with both "cannot connect"
    and `Unimplemented` failures, across 10–11 of the 11 affected tests;
  - this patch: **0 of 100 runs failed**. The retry absorbed 51 real port
    losses before any test made an assertion. Two earlier versions of the
    same retry design also passed 200 of 200.
- **Gates:** `cargo xtask ci` passes. `cargo fmt --check`, `cargo clippy
  -D warnings`, `typos`, and gitleaks are clean.

Fixes #1125
