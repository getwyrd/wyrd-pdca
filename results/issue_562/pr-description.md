## Summary
**User impact:** if a storage server is down when the custodian (the background
repair and cleanup process) starts, the custodian never uses it again until
someone restarts the custodian. Cleanup of unused data stays paused even after
the server is back, so disk space is not reclaimed. While the server is down,
data that is only temporarily out of reach can also be reported as lost.

This change makes the custodian keep trying such servers on every pass. A server
takes part again once it answers, with no restart, and until then it is treated
as unreachable rather than gone.

## What to look at
To reproduce: start `wyrd custodian` with three servers configured and one of
them stopped, then start that server. Before this change, the "gc pass deferred
(2 of 3 ...)" line repeats for good. After it, the server is taken back in and
cleanup resumes.

Behaviour changes to weigh before merging:

- **Slow name lookups at startup.** The connect timeout now also covers looking
  up a server's name. If no server is reached within it, the custodian refuses
  to start, even if all of them are up and only slow to resolve. The one-off
  restore reconciliation refuses if any server is not reached in time. Before,
  both waited for the lookup. Raising `--connect-timeout-secs` avoids this.
- **A server that returns hung** (accepts connections, never answers) now slows
  each pass by one timeout, as a server that hangs while running already does.
- **A name lookup that never ends** keeps its server out until a restart.
- **First pass.** With a startup server that never answers, the first repair
  pass can start up to one connect timeout later than before.

Cleanup still waits for every configured server, and the custodian still fails
at startup when it reaches none.

## Root cause
`connect_fleet` logged a server it could not reach and returned only the others,
so the run loop had no record that it existed. The cleanup gate therefore never
saw a whole fleet, and the missing server was not in the pass's unreachable list.

## Fix
- `connect_fleet` now returns the connected servers and the absent ones; every
  configured endpoint is in exactly one list.
- Each pass dials the absent servers concurrently, moves those that connect into
  the fleet, and counts the rest as unreachable.
- An unfinished dial is kept across passes, because a blocking name lookup
  cannot be cancelled and starting a new one each pass would pile up threads.
- The role's runtime no longer waits for a hung lookup when the role exits.
- Help text, code comments and the runtime-view architecture doc are updated.

Existing tests change to pass the new list of absent servers.

## Verification
- **Claim:** every configured server is either in use or counted unreachable.
  **Checked:** `crates/server/src/custodian.rs:304` (retry) and `:917` (absent
  servers added to the unreachable list).
- **Claim:** a late server is used again, cleanup resumes, and several servers
  can return one after another.
  **Test:** `crates/server/tests/custodian_reconnects_a_peer.rs:466`, `:497`.
- **Claim:** a short chunk on a down server is not reported as lost, and a
  server that drops again is handled like any other.
  **Test:** the same file, `:535` and `:570`.
- **Claim:** retries of several down servers do not add up, and hung lookups do
  not accumulate.
  **Test:** the same file, `:666` and `:780`;
  `crates/server/src/custodian.rs:1186` counts the dials begun.
- **Claim:** staggered recovery preserves data until the fleet is whole, and a
  deposed custodian collects nothing.
  **Test:** seeded simulation tests,
  `crates/dst/tests/custodian.rs:11726` and `:11822`.
- **Claim:** the restore one-shot still refuses a partial fleet.
  **Test:** `crates/server/tests/custodian_reconnects_a_peer.rs:705`.
- **Red to green:** the new test file runs the real `wyrd custodian` binary
  against gRPC servers on loopback. Without the fix 7 of its 9 tests fail; with
  it all 9 pass. The two that pass either way guard the retry timing and the
  restore refusal. The hung-lookup tests build only on Linux with glibc.
- `cargo xtask ci` passes.

Fixes #562
