# Adversarial review — issue 1098 (multipart-reaper-completing-exit)

Inputs: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. Every `path:line` below is on the target source at `$PDCA_TARGET`.

## Summary

I could not break the reaper's `Completing` arms. I re-ran the proof myself: 7 of the 8 legs fail on the base and all 8 pass with the fix. A deliberate break of the residency-first rule was caught, the new crash and race rows ran in CI, and the clock identity holds. Two findings remain. A comment claims a test proves the deployed GC grace is wired to `G_orphan`; a break of that wiring keeps every test green (`[impl]`, a comment fix). The rollback at segment cursor 0 differs from Complete's own release on purpose, and a human should choose between the two (`[human]`).

## What I tried and could not break

- **Red→green, re-run independently.** I used a scratch copy with its own build directory and the real `wyrd custodian --reap-abandoned-uploads` binary. With the fix, all 8 legs of `crates/server/tests/multipart_reaper_completing.rs` pass. With the production files reverted to the base and the test kept, 7 fail. This matches `gate-logs/C4-verify.log`. The legs reach production only through the CLI and raw seeded records, so they do not test a copy of the code.
- **Negation 15′** (fence age judged before residency: keep any session whose fence is inside `W_completing` before the ceiling check in `judge_completing`, `crates/custodian/src/reaper.rs:1113`). I applied it and both test levels went red:
  - `over_age_completing_session_with_a_recent_fence_goes_straight_to_aborting`;
  - `the_completing_arms_judge_at_their_exact_and_neighbouring_ticks` (`crates/custodian/src/reaper/tests.rs:882`).
- **Round-1 surviving mutants.** Both are now pinned by new rows in the tick test:
  - fence stamped ahead on an over-age session: `crates/custodian/src/reaper/tests.rs:869`, asserted at `:899`;
  - `created_at` stamped ahead: `:874`, the guard at `reaper.rs:1126`.
- **Lost-fence classification over both obligation keys.** `lost_any` (`reaper.rs:1562`) is a line-for-line copy of core's private `lost_any` (`crates/core/src/multipart/abort.rs:559-574`). A taken `retire:records:` key behind a ceiling fence is held, not counted as contention (`reaper/tests.rs:1099-1123`).
- **One clock per lifecycle (ADR-0009).** `fenced_at_millis` is only ever stamped on the session's own `clock_source`: Complete refuses a request whose clock differs (`crates/core/src/multipart/complete.rs:969`). The reaper compares that same source before judging (`reaper.rs`, `visit`).
- **Race and crash coverage (Tier-0 DST, the deterministic simulation suite).** The Complete-vs-rollback row runs the production Create, Complete and reaper on a multi-segment upload, in both orders. The crash rows stop all I/O at the cut, then restart and check that the exit finishes. All five new rows ran in `gate-logs/C4-ci.log:5644-5689`.
- **Liveness of `W_completing` against a slow, healthy Complete.** At most 512 root segments, about 48 segment puts per batch and `R_PUBLISH = 3` (`crates/core/src/multipart/knobs.rs:383`). That is roughly a dozen 5-second batches per round. A live Complete stays well under 15 minutes, so the rollback cannot keep killing a healthy completer.

## Findings

- NEEDS-HUMAN [impl] — **The claim that a test pins the deployed GC grace to `G_orphan` is false.** `crates/server/tests/custodian_gc.rs:462-464` says its boundary legs "pin that the deployed loop honours `G_orphan` itself". `crates/custodian/tests/gc.rs:1826-1829` says the same. I changed `crates/server/src/custodian.rs:123` back to `const GC_GRACE_WINDOW_MILLIS: u64 = crate::cli::LEASE_TTL_MILLIS;`. It still compiles: every compile-time assert at `custodian.rs:129-144` holds at 60 000. All 17 `custodian_gc` tests still pass. No test can tell the two apart, because both constants are 60 000. This is the gap round 2's carry-forward named ("rests only on `custodian.rs:121`, which no test reads"), and switching `GRACE_MILLIS` to read `G_ORPHAN_MILLIS` does not close it. Runtime behaviour is the same today, so this is a claims fix, not a logic fix. Reword both comments to say the wiring holds by construction at `custodian.rs:123` and the value is pinned at `crates/custodian/tests/gc.rs:1846-1848`. In the same pass, fix two stale comments the patch left: `crates/custodian/tests/gc_mark_sweep.rs:16` and `:102-103` still say `GC_GRACE_WINDOW_MILLIS` = `LEASE_TTL_MILLIS`, which is no longer true.
- NEEDS-HUMAN [human] — **At segment cursor 0 the reaper's rollback charges the client an attempt that Complete's own release would give back.** `SessionRecord::completing_rollback` (`crates/core/src/multipart/session.rs:576-582`, used at `reaper.rs:1440`) always keeps `attempts` charged and installs `retire:records:{seg}`. At cursor 0, `release_batch` (`crates/core/src/multipart/complete.rs:1335-1336`) restores the pre-fence attempts and installs nothing. The patch says so openly (`session.rs:567-571`). Concrete case:
  - A completer dies before its first segment batch lands (for example, while it reads and validates the part list), three times.
  - `MAX_COMPLETE_ATTEMPTS = 3` (`knobs.rs:391`) is then used up, although no segment epoch was ever minted.
  - The upload sits `Open` with no Complete the fence will admit. The client must abort and upload every part again.

  The brief's instructions disagree here, so this needs a human call. Scope says "exactly as 0016's pseudocode spells them" (`brief.md:197-199`; `0016:2197-2198` installs the obligation unconditionally). The citations name Complete's release as the peer (`brief.md:337-339`). Matching the release at cursor 0 looks equally safe: the rollback's compare-and-swap on the session bytes blocks any segment batch still in flight, and with no obligation installed the attempt cap's bound on obligations (X58) is untouched. Pick one. If the choice is "match the release", the builder needs a one-branch change plus a tick row.

## Notes (no action needed)

- `check-gates.json` C4-verify says "8 test(s) ran red". Only 7 failed on the base; `profile_mismatch_rolls_back_and_fences_no_completing_session` (`multipart_reaper_completing.rs:841`) passed, as `brief.md:128` predicted. That leg cannot go red from anything in this diff: the profile guard runs once for the whole pass and predates it, and `judge_completing` never reads the profile. So H confirms existing behaviour; it is not red→green evidence for this patch. The wording comes from the harness, not the builder.
- The patch edits a doc comment at `crates/server/src/cli.rs:129-131`. The brief puts every line of `crates/server/src/*` except the `custodian.rs` grace constant out of scope (`brief.md:182-184`, `:217`). The edit is comment-only and keeps a cross-reference true after the constant moved, so I am not raising it.
- The `B_ops` calibration figures in `knobs.rs:232-262` (over the bound on replicated TiKV with a client 2 ms or more away) were already deferred to the human in earlier rounds. Per the rubric's deferral rule I am not raising them again.

<!-- pdca:leaf-complete -->
