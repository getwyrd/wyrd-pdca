# Adversarial review — issue 1098 (multipart reaper `Completing` exits)

**Bottom line.** I could not break the core fix. I re-ran the red→green proof myself and got the same result. Two edge cases undercut the docs' promise that a rolled-back client "can complete again". Both follow 0016's design as written, so they need a human call, not a rebuild.

## Evidence re-run

- Re-ran on a scratch copy of the patched target. With the fix: `cargo test -p wyrd-server --test multipart_reaper_completing` gives 8 passed. With every tracked change reverted and only the new file kept: 1 passed, 7 failed. That matches `gate-logs/C4-verify.log:168`.
- The test drives the real production path. It runs the built `wyrd custodian --reap-abandoned-uploads` binary over a seeded redb store (`crates/server/tests/multipart_reaper_completing.rs:228-238`). It is not a copy of production logic.
- The one leg that stays green on the base is H (`profile_mismatch_rolls_back_and_fences_no_completing_session`). It passes there because the profile check runs once per pass, before any session is read (`crates/custodian/src/reaper.rs:632-636`). The brief predicted this ("H is vacuous on the base").
- **Unwarranted gate claim (harness wording, not the patch):** `check-gates.json:48` says "8 test(s) ran red". The log it summarises says `1 passed; 7 failed` (`gate-logs/C4-verify.log:168-171`). The PASS verdict holds, but the count is wrong.

## Refutation attempts that landed

- NEEDS-HUMAN [human] — **The reaper's rollback always uses up a Complete attempt, even when no segment was written. Complete's own release refunds it in that case.**
  - `SessionRecord::completing_rollback` keeps `attempts` as the fence left them and always installs the `{seg}` obligation (`crates/core/src/multipart/session.rs:573-579`). The unit test pins this for `segments_written = 0` (`session.rs:980`).
  - The brief names Complete's own release as the peer to mirror. That release gives the attempt back and installs nothing when the cursor is 0 (`crates/core/src/multipart/complete.rs:513`, `:1333-1337`).
  - Concrete case: `Open@2, attempts 2` → Complete fence → `Completing@3, attempts 3, segments_written 0` → the gateway dies while validating the part list, before any segment batch → the reaper rolls back to `Open@4, attempts 3`. The client's retried Complete is then refused with `CompleteAttemptsExhausted` (`complete.rs:978`). The parts are stranded until the client aborts or the idle reaper takes the session. The same failure handled by a live completer costs nothing.
  - The stated reason is factually wrong. `reaper.rs:113-114` says "a segment batch whose answer the completer never saw may have landed past the cursor". But each segment batch moves the cursor in the same commit that writes its `seg:` records (`require(from).put(to)`, `complete.rs:1602-1607`). The rollback is a CAS (compare-and-swap) on the exact bytes it read, so a committed rollback from cursor 0 proves no segment of epoch `E` exists.
  - The real trade-off: always installing the obligation guards against a damaged cursor (the `completing_teardown` rule, `session.rs:541`), and 0016:2196-2198 plus the brief's D criterion both ask for the obligation unconditionally. A refund at cursor 0 would keep the client's retry budget. That is a 0016 decision. Whichever way it goes, `reaper.rs:113-114` should be corrected.
- NEEDS-HUMAN [human] — **A session rolled back near its idle deadline is idle-reaped on the very next pass.**
  - After the rollback, the session is `Open@E+1`. The idle arm measures progress from `created_at`, slot reservations and `psum` stamps only (`reaper.rs:1046-1050`). The Complete fence does not count.
  - Concrete case: last part at `T`. Complete fenced at `T + 7d − 5min`. The completer dies. Rollback at `T + 7d + 10min`. The next pass (≤ 30 s later) finds `now − progress > W_open` with all leases lapsed and fences the session to `Aborting`. The client's retry window is one pass interval, and the upload is lost.
  - The builder knew about this: the DST race row sets its clock "well inside `W_open` of the session's last progress, so the session the rollback leaves `Open` is not idle" (`crates/dst/tests/custodian.rs:11935`).
  - 0016 handles the matching over-age case on purpose (no rollback first, `0016:1919-1927`) but is silent on this one. The docs promise "so the client can complete again" without qualification (`reaper.rs:110`, `docs/design/architecture/08-crosscutting-concepts.md:113`, `06-runtime-view.md:116`). The same promise also fails in the attempts-exhausted case above. Options: count `fenced_at` as progress for one window after a rollback (a 0016 change, so file an issue), or at least qualify the docs.

## Notes (not routed)

- **Scope bends, comment- and test-only.** The brief allows only `custodian.rs:115`/`:117-124` in `crates/server/src/*`. The patch also edits the comments at `crates/server/src/custodian.rs:932-934` and `crates/server/src/cli.rs:129-131`, plus `crates/server/tests/custodian_gc.rs` and `docs/design/architecture/06-runtime-view.md`, none of which are on the owned list. Each keeps a doc or test accurate after the in-scope change, but the human granted the server exception narrowly.
- **Calibration figures** (`crates/core/src/multipart/knobs.rs:236-238`) appear in no frozen gate log. C4-ci runs only the in-memory `calibration_tests`, and `host-tikv` only compiles. They rest on `build-notes.md`, which I can't see. This is already a deferred T3 item for the human, so I am not raising it again.

## Tried and could not refute

- **Residency first.** An over-age session with its fence stamped more than δ (the clock-skew budget) ahead goes to `Aborting` (row `over_age_fence_ahead`). Moving the fence-ahead hold above `over_age` breaks that row.
- **The `created_at` clock guard.** The row `created_ahead` is held, and the row `created_skewed` is rolled back, so deleting the guard is now caught.
- **Boundary ticks.** `>` versus `>=` on both windows. A window measured from `created_at` instead of `fenced_at`. Progress-relative `W_completing` (the integration test's kept leg has parts two days old and a one-minute-old fence).
- **Edge cases.** Epoch exhaustion. Obligation-key collisions across Complete's release, the flip, the restore fence, the operator abort and the rollback (all are keyed by the `Completing` epoch, so none can collide with an unchanged `Completing@E`). Lost-fence classification over two keys (`lost_any` matches core's private copy, `crates/core/src/multipart/abort.rs:559-574`). Batch budgets for the two-obligation fence.
- **Race with a live completer.** The CAS on the bytes read, plus the epoch bump, makes both the segment batch and the flip conflict. DST covers both interleavings on a two-part upload whose chunk count exceeds one segment map (`RACE_PART_CHUNKS`).
- **The orphan grace (`G_orphan`).** The boundary leg would catch an exclusive check, and an off-by-one check, on GC's inclusive comparison. `LEASE_TTL_MILLIS` and `DEFAULT_LEASE_TTL_MILLIS` are both now held `≤ G_orphan` at compile time (`crates/server/src/custodian.rs:129-130`), closing the round-2 finding. `custodian_gc.rs` reads the constant instead of a literal.
- **`W_completing` against the largest legal Complete.** 512 root segments ÷ 49 segment puts per batch is about 11 batches, so even at a 5 s deadline per batch and `R_PUBLISH` = 3 rounds it fits well inside 15 min. No livelock.

<!-- pdca:leaf-complete -->
