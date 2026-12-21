# Adversarial review — issue 1098 (multipart reaper `Completing` exits)

**Verdict: I could not refute the fix.** The red→green proof reproduces, the tests run the real one-shot CLI against real redb records, and every concrete attack below either failed or is already pinned by a test. Two minor items follow, one of them a scope question for the human.

## Evidence, re-run

- I re-ran the proof myself in a scratch copy of `$PDCA_TARGET`. Green: `cargo test -p wyrd-server --test multipart_reaper_completing` passed 8 of 8. Red: I reverted the seven production files (`crates/core/src/multipart/{knobs,retire,session}.rs`, `crates/custodian/src/{gc,reaper}.rs`, `crates/server/src/{cli,custodian}.rs`) and kept the new test. It still compiles against the base, and 7 of 8 fail on the same assertions as `gate-logs/C4-verify.log`. The test goes through the production path: it spawns the `wyrd` binary (`crates/server/tests/multipart_reaper_completing.rs:228-239`) and checks exact session bytes (`:606-611`, `:695-700`). It does not use a parallel copy of the logic.
- `check-gates.json`'s C4-verify `path_line` says "8 test(s) ran red". That overstates it. The red run is "1 passed; 7 failed" (`gate-logs/C4-verify.log`, and my own re-run). The test that stays green is the H leg, `crates/server/tests/multipart_reaper_completing.rs:841`. The brief predicts this (`brief.md:127`: "H is vacuous on the base"). The profile guard runs once per pass, before any session is judged (`crates/custodian/src/reaper.rs:635-639`), so it covers `Completing` sessions without any new code. This is a wording problem in the gate's summary, not a weak test.

## Findings

- NEEDS-HUMAN [human] — **The patch edits lines the brief puts off-limits.** The brief allows only the GC grace constant and its compile-time check in `crates/server/src/custodian.rs` (`brief.md:182-184`), and excludes "any other line of `crates/server/src/*`" (`brief.md:217`). The patch also changes:
  - the doc comment at `crates/server/src/cli.rs:129-131`;
  - the GC-wiring comment at `crates/server/src/custodian.rs:932-935`;
  - the test constant at `crates/server/tests/custodian_gc.rs:465` (a file not on the owned list);
  - `docs/design/architecture/06-runtime-view.md:116` (only `08-crosscutting-concepts.md` is listed).

  All four are comments, docs or a test constant, and each keeps the text true: without the `cli.rs` edit, its old line "the deployed GC pass shares this derivation exactly" would be false. Reverting them is not clearly better, so this is a scope call for the human: accept the overreach, or ask for it to be split out. Low severity.

## Refutation attempts that failed

- **Residency judged before fence age, and both clock guards.** The tick test covers: over-age with the fence stamped ahead, which goes to `Aborting`; `created_at` ahead, which is held; `created_at` exactly `δ_clock` ahead, which is rolled back; and the exact and neighbouring ticks of both windows (`crates/custodian/src/reaper/tests.rs:859-874`, `:897-924`). The two gaps flagged in iteration 1 are closed.
- **A taken obligation key on the second of two keys.** On the over-age edge, a `retire:records:` key already present beside an unchanged session is held, not counted as lost (`crates/custodian/src/reaper/tests.rs:1099-1123`). This kills the mutant where `lost_any` checks only the first key.
- **The rollback reaching another epoch's segments.** The group comes from `publish_target.epoch` (`crates/core/src/multipart/session.rs:481-486`). The integration leg seeds an `E+2` segment and checks it is left alone (`multipart_reaper_completing.rs:633-637`).
- **A session deleted while an older rollback obligation still stands.** The terminal delete scans the session's whole `retire:` range, every epoch included (`crates/custodian/src/retirement/sessions.rs:948-955`).
- **A healthy Complete outlasting `W_completing` (15 min) and being rolled back while still working.** One segment batch carries many segments within `MAX_BATCH_BYTES`, and a root has at most 512 segments (`crates/core/src/metadata.rs:186`). So the largest Complete needs about a dozen 5 s transaction envelopes, far under 15 minutes.
- **Charging the attempt at cursor 0** (`crates/core/src/multipart/session.rs:576-581`). This differs from Complete's own release, which gives the attempt back (`crates/core/src/multipart/complete.rs:31-38`). The cost: with `MAX_COMPLETE_ATTEMPTS = 3` (`crates/core/src/multipart/knobs.rs:375`), three completers that die right after their fence leave a fourth Complete answering `CompleteAttemptsExhausted`. But the charge is needed: Complete's in-doubt path relies on it (`crates/core/src/multipart/complete.rs:1029-1035`). That path tells that its own fence was rolled back by seeing an attempt spent since. If the reaper gave the attempt back, that Complete would fence again with a stamp already past `W_completing`. The code follows 0016:2197-2199 and documents why, so I am not raising it as a defect.
- **The `G_orphan` boundary test passing for the wrong reason** (the cleanup gate closed, instead of the mark's own grace). The marker is written once. Later passes return `Satisfied` without certifying again (`crates/custodian/src/orphan_identity.rs:568-579`), so the gate stays open, and the hold one tick early comes from the mark's own grace (`crates/custodian/tests/gc.rs`, the new leg).
- **A held foreign `Completing` session stalling the drain.** A held session only marks the step `Blocked`. The retirement leg still runs (`crates/custodian/src/reconciliation.rs:325-328`), the same as for a foreign `Open` session.
- **The DST rows not actually running.** All five new rows ran and passed in the CI gate (`gate-logs/C4-ci.log:5645-5689`). The race row checks both orders on a multi-part upload whose segment batch has landed.
- I did not re-raise the calibration figures in `knobs.rs`: they are an earlier deferred item, which the rubric treats as settled.

<!-- pdca:leaf-complete -->
