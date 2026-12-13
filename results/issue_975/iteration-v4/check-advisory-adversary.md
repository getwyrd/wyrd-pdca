# Adversarial review — issue 975 (iteration 4)

The test leg holds up. Two doc problems remain, plus two follow-ups for a human: the `gc.rs`
citations that four rounds have not fixed, and code comments that now cite 0016 lines the patch
moved or contradicted.

## Findings

- NEEDS-HUMAN [human] — **The `gc.rs` citations are still 40 lines too high on the harness base.
  This is the fourth round to raise it, so treat it as a base mismatch, not a builder slip.** On
  the target, the `event-may-await-write` arm is `crates/custodian/src/gc.rs:1044-1047`, the
  `draining-retirement` arm is `:1037-1043`, the late-landing trade is `:972-988`, the sweep's
  rules doc is `:962-1009` and the `within-grace` check is `:766-772`. The patch cites
  `gc.rs:1084-1087` (15 times), `:1077-1083` (5), `:1012-1028` (4), `:1002-1039`, `:1063-1090`
  and `:805-813` (2). On this tree, `:1084-1087` is `commit_sweep`'s error doc and `:805-813` is
  the expired-pending `None` arm. The bad citations are on these lines of the patched
  `docs/design/proposals/draft/0016-multipart-commit-protocol.md`: 1370, 1429, 1430, 1435, 1439,
  1445, 1560, 1644, 1673, 1694, 1697, 1903, 1913, 2648, 2649, 2719, 2756, 2757, 2760, 2769, 2831
  and 2852. Every citation into other files lands correctly here (`traits/src/lib.rs:1128-1141`,
  `retirement/sessions.rs:89-90`, `orphan.rs:119-126`, `premark.rs:497-510`, `staged.rs:17-19`,
  `keys.rs:722-726`, `retirement.rs:184-188`), as do the `gc.rs` citations at or below line 302.
  The brief and the body of getwyrd/wyrd#1225, both written at Plan against `origin/main`
  `6a34d54`, also cite `gc.rs:1084-1087`. Every gate ran in the builder's worktree
  (`gate-logs/C4-ci.log:4`, `PDCA_WORKTREE: /home/eddie/wyrd/wyrd.pdca-wt-l0`). So the builder's
  `gc.rs` probably differs from the harness base (`01d4403`) by 40 lines somewhere between line
  302 and line 766. A human needs to decide which tree the PR targets. Then either re-run Check
  on that base, or have the builder re-cite. A fifth `[impl]` round will not converge.

- NEEDS-HUMAN [impl] — **X96 is the one acceptance-grep hit still left unqualified, and the
  patch's own residual (3) contradicts it.** `0016:2765` (X96, unchanged; it contains `W_write`,
  one of the brief's grep words) says outcome (a), "unreferenced and unevidenced", is closed by
  making the sweep wait for a listing taken after `orphaned_at + W_repoint + W_write + δ_clock`.
  That implies such a listing proves the position stays empty. Here is a case that breaks it,
  taken from the patch's own text at `0016:1690-1697` and its X91 note at `0016:2760`. A staged
  re-place rebuilds a committed part's fragment in place, with no mark of its own. Abort's
  teardown then marks that position under `s:<id>:<epoch>`, and the obligation drains. A
  post-deadline listing shows the position empty, and `gc.rs:1037-1043` sweeps the mark. The
  straddling publication then lands with no mark and no record: X96's outcome (a). The patch
  added a #975 note to X87, X88 and X91 but not to X96. Fix: add the same one-line note to X96.
  The post-deadline listing licenses the delete only for marks written after their fragment, or
  for a drained retirement's mark, which accepts the late landing (residual (3), #1225). Marks
  written ahead of their fragment are kept.

- NEEDS-HUMAN [human] — **Code comments that cite 0016 by line number now point at unrelated
  text, and several paraphrase the claim this patch retracts.** The patch adds 134 net lines to
  0016, starting at line 870. Code comments cite 0016 by line number in about 645 places past
  that point, and no gate checks them (`cargo xtask ci` passed). The worst cases cite exactly the
  passages the patch rewrote:
  - `crates/traits/src/lib.rs:828-829` cites `0016:1557-1564` for "the bound is on when the write
    *takes effect*, not on when it was accepted". The patched 0016 now says the opposite, and
    that range is now knob-table rows.
  - `crates/custodian/src/gc.rs:200-201` says "a fragment write lands within `W_write` … or not
    at all", citing `0016:1551-1576`.
  - `gc.rs:946-949` says "every `orphan:` mark has a deleter", citing `0016:1406-1408`. The patch
    qualified that sentence (now `0016:1485`), and residual (1) contradicts it.
  - `crates/traits/src/lib.rs:890-891` and `crates/chunkstore-fs/src/lib.rs:415` say late bytes
    are "garbage their position's evidence covers", which residuals (2) and (3) contradict.

  #975's invariant ("a stated invariant must be sourced") now fails from the code side. The brief
  rules out production changes, so a human should decide: allow comment-only edits in this PR, or
  file a follow-up to re-anchor these citations (by section name, not line number).

- NEEDS-HUMAN [human] — **getwyrd/wyrd#1225 does not yet list everything the patch now assigns to
  it.** Its body names residual (1) and the undecodable-entry case only. It also repeats "GC keeps
  every structured, non-`reclaiming` mark that carries an event forever", the overclaim that
  iterations 1 and 2 removed from 0016. The patch makes #1225 the owner of three more cases:
  - the damaged-placement case (`0016:1688-1689`);
  - residual (3), the staged re-place's in-place rebuild (`0016:1690-1697`);
  - a committed object's in-place repair whose publication straddles its deadline (`0016:878-880`,
    `0016:1137-1139`, `0016:1453-1454`).

  The rubric treats "Deferred — tracked in #N" as settled, so the issue has to say what it
  tracks. Edit #1225's body before merge.

## Refutation attempts that failed

- **The red→green proof.** I copied the target into scratch and ran it. The new leg
  `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark` passes, as
  do E2 and E3. With the `event-may-await-write` arm removed (`gc.rs:1044-1047`), the new leg
  fails at `crates/custodian/tests/multipart_session_terminal.rs:1806` ("survives the setup's
  past-grace pass"). That is what its rewritten doc comment says (`:1791-1795`); the iteration-1
  comment fault is fixed. E2 and E3 still pass under that negation, so the new leg is the only
  test that catches it.
- **Whether the three long GC passes matter.** I limited the arm to keep marks only for 100 s
  instead of forever. The setup capture then passes, and the leg fails at `:1819` on the
  byte-identical assertion (`left: None`). So the passes past `LATE_WRITE + GRACE` do catch
  time-bounded retention.
- **Production path.** Marks come from the real reaper walk (`drain_until_ended`), and GC runs
  through `reconcile_step` (`:947-972`). Nothing is mocked or copied. The late landing is
  simulated with `fleet.store_at`, as E2 and E3 already do. That is the right tool, because what
  the leg pins is GC's retention, not the store's `Unknown`.
- **"A compensated attempt adds no fourth" (`0016:1698-1705`).** This holds.
  `crates/core/src/multipart/commit.rs:1715-1720` calls `commit_part`, the only path to
  compensation, only on `StageOutcome::Staged`. A staging stop (`Unknown`, or an abandoned write)
  returns `UploadPartError::Stage` without compensating (`stage.rs:40-44`).
- **Acceptance grep.** I searched the patched 0016 for `arbitrarily late`, `cannot land`,
  `can not land`, `lands within`, `strictly before`, `no straggler` and `has a deleter`. Every hit
  is qualified (`:1485`, `:1560`, `:1669`, `:1701`, `:2648`, `:2719`). Among unchanged lines that
  mention `W_write` or stragglers, only X96 (finding above) still makes the claim.
- **Gates.** C4-verify is green only, as the brief expected (no production change to revert). I
  supplied the red above. T4 batch review reported no findings.

<!-- pdca:leaf-complete -->
