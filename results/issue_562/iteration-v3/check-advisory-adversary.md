# Adversarial review — issue 562

**Verdict: not refuted.** I found no input that breaks the fix, and the red→green proof holds. One measured side effect needs a human scope decision; nothing needs to go back to the builder.

## For the human

- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:883` with `:401`: **a server that was down at startup and comes back hung now slows every pass, which the base did not do.** Such a server accepts TCP but never answers. The dial succeeds, so the server moves into `configured`, and from then on its health probe runs out the whole connect timeout in every pass, one server after another. I ran the real binary with one live server and three down at startup that later hung this way (`--interval-secs 1 --connect-timeout-secs 2`). "gc pass deferred" lines came 7 s apart on the patched build and stayed 1 s apart on the base. GC stayed paused in both, so nothing unsafe happens. The brief puts the serial probes out of scope, and a server that hangs mid-run already behaves this way. But the brief also asks for `build-notes.md` to say so if the change makes them worse, and it does in this case; I cannot see that file. Decision: accept this as is, or file an issue for running the probes side by side (the brief says none exists).

## What I tried, and could not break

- **The red leg is red for the right reasons** (`gate-logs/C4-verify.log:28`, `:78`, `:174`, `:297`). On the base, (b) fails on a real `DATA IS LOST` line, and the other three fail because the late server is never taken back in. None is a compile or setup failure. The two legs that pass on the base are (d), as the brief predicts, and the restore refusal, which is existing behaviour.
- **The green leg is stable.** `crates/server/tests/custodian_reconnects_a_peer.rs` drives the built `wyrd` binary over real gRPC servers. It passed 6/6 in three runs in a row and in six copies run at once.
- **The seeded coverage asked for in round 1 is real** (`crates/dst/tests/custodian.rs:11262`). It drives `connect_fleet` and `run_reconstruction_until` themselves, not a copy. CI ran both legs under `--cfg madsim` (`gate-logs/C4-ci.log:6612`, `:6627`). I ran each over 3,000 seeds with no failure.
- **The tests catch a broken fix.** I made five hand mutations in a scratch copy, and every one was caught:
  - `break` after the first server that connects (the round-1 gap, `crates/server/src/custodian.rs:277`): caught by the unit test, the one-by-one leg and both seeded legs.
  - Absent servers left out of `unreachable` (`:888`): caught by leg (b) and a seeded leg.
  - GC gated on the dialed servers instead of the operator's count (`:1033`): caught by five subprocess legs and a seeded leg.
  - Dials run one after the other: caught by the unit test, leg (d) and a seeded leg.
  - No outer timeout on a dial (`:260`): caught by the unit test only (`:1138`).
- **The reason given for the outer timeout is correct** (`crates/server/src/custodian.rs:260`). In tonic 0.14.11, `Endpoint::connect` passes the connect timeout to the HTTP connector only, so a stalled name lookup would outlast it. I did not reproduce a stalled lookup.
- **False data-loss alarm on an unreplicated chunk.** `EcScheme::None` is always assessed as lost (`crates/custodian/src/reconstruction.rs:1000`), whatever `unreachable` says. But scrub and the read path queue such a chunk only for a missing, corrupt or unreadable fragment, never because its server is down, so I found no way for this outage to raise the alarm.
- **The round-2 doc finding is fixed.** `docs/design/architecture/06-runtime-view.md:130` now gives the same reason as `crates/server/src/cli/custodian_role.rs:394`, and includes the re-dial timeout.

## Minor, no action needed

- `crates/server/tests/custodian_gc.rs:529-531` still calls its setup "the exact input path `cmd_custodian` produces". It passes an empty `absent` list with an operator count above `configured.len()`, which the deployed role no longer does. The assertion is still valid, because it tests the operator-count gate alone.

## Not checked

- The `C5-mutants` sweep is still pending. The five mutations above are not a substitute for it.
- No gate compiled the FoundationDB arm the patch edits (`crates/server/src/cli/custodian_role.rs:1168`): `C4-ci` builds default features and `host-tikv` builds `tikv,etcd`. By reading, it is the same call as the redb and TiKV arms. The TiKV arm is compiled but was not run.

<!-- pdca:leaf-complete -->
