# Adversary review: issue 562

**Verdict: refuted for D servers configured by host name. It holds for servers configured by IP address.**
The red→green proof is genuine. The break is in how `dial` gives up a name lookup.

How the lookups were made slow: I ran the built `wyrd custodian` (base and fix) against real `wyrd d-server` processes, with a `getaddrinfo` replacement (`LD_PRELOAD`) that delays or blocks chosen names. No real slow resolver was used.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:261` (also `:282`): **a D server whose name takes longer to look up than the connect timeout is never taken in, although it is up. The base connects to it.** The new timeout covers the lookup as well as the connect. Each pass drops the unfinished lookup and starts again from zero, so no pass can ever succeed. GC then stays paused for good, which is the defect this issue is about.
  - Measured with both servers up, a 3 s lookup for one of them, `--connect-timeout-secs 2`, over 25 s. Base: connected at startup, 22 passes, GC never deferred. Fix: unreachable at startup, 8 of 8 retries failed, GC deferred in 8 of 8 passes.
  - The same happens at the default 10 s timeout with a 12 s lookup (4 of 4 retries failed; the base connected). A 5 s lookup at the default is fine. With the lookup at 0 s, base and fix behave the same.
  - It takes a slow resolver, for example several dead nameservers at glibc's 5 s each.
  - Fix: keep the unfinished dial in `AbsentDServer` and go on polling it next pass, for at most one connect timeout per pass. Add a leg with a lookup that is slow but does end: the current tests only have lookups that never end (`crates/server/tests/custodian_reconnects_a_peer.rs:743`, `:755`). `docs/design/architecture/06-runtime-view.md:47` ("such a server takes part again") is untrue in this case.
- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:282`: **the T4 gate's blocking finding is real, and the result is worse than it says: the whole run loop can stop.** Every pass leaves one more blocked thread per absent server whose lookup hangs.
  - With 3 hanging names the process grew by 3 threads a pass (39 to 57 in 7 passes) and kept working. With 90 it reached 545 threads, tokio's limit of 512 blocking threads plus its workers, by the fifth pass.
  - I then restarted a *healthy* server that is reached by name. Its health probe (`:402`) waited for a free thread and never returned. No pass ran in the 20 s after it was back, and the role was still running 6 s after Ctrl-C. In the 3-name control the passes went on and Ctrl-C worked. So `RoleRuntime` (`crates/server/src/cli/custodian_role.rs:21`) does not cover this case: the loop never gets as far as exiting.
  - Likelihood is low. With one such server at the default settings it takes about 512 passes of 40 s, or 5.7 hours (calculated), and the lookups must never end. Lookups that do end keep the count small.
  - The base does not pile up threads, but it is no better if the name already hangs at startup: it waits there without running a pass.
  - Keeping the unfinished dial, as above, fixes this too: at most one lookup per absent server.
- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:351`: **the startup dials now give up on a slow lookup too, so a role that used to start can refuse to.** With both servers up and both reached by a name that takes 3 s, at `--connect-timeout-secs 2`, the base starts and runs normally. The fix exits 101 with "NO configured D server was reachable at startup", and a supervisor would restart it into the same failure. Keeping the dial between passes does not help here, because the role stops before its first pass. The choice is between refusing to start (now) and waiting for the lookup however long it takes (before). If refusing is right, the description of `--connect-timeout-secs` should say that it covers the name lookup.

## Attempted, could not refute

- **The evidence.** I rebuilt both trees and ran the new test on each: 8 of 8 pass with the fix, 6 of 8 fail on the base, each for its intended reason. The two that pass on the base are leg (d), as the brief says, and the restore refusal, which is unchanged behaviour. The test drives the real binary over real gRPC.
- **Legs (b) and (d) can fail.** Without `unreachable.extend(...)` (`crates/server/src/custodian.rs:889`), leg (b) fails. With the dials made one after another, leg (d) fails with passes 7.0 s apart.
- **A server forgotten when another one connects** (round 1). The unit test (`crates/server/src/custodian.rs:1139`) and the new leg with two late servers both cover it.
- **Seeded coverage** (round 1). The two new DST rows go through `connect_fleet` and `run_reconstruction_until`, and both passed in `gate-logs/C4-ci.log:6610` and `:6621`. I read them and did not re-run them.
- **Work cut short by `shutdown_background`** (`crates/server/src/cli/custodian_role.rs:33`). I found no other `spawn_blocking` call in the workspace that the custodian role uses, so the comment's claim stands.

Not checked: the full `cargo xtask ci`, the TiKV and FoundationDB backends, and `C5-mutants`, which is still pending in `check-gates.json`.

<!-- pdca:leaf-complete -->
