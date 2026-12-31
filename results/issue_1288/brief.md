# Brief — issue 1288 / published-write-answers-success

- **Slug:** published-write-answers-success
- **Track:** alpha
- **Defect:** a write that has taken effect can answer an error. Once the publishing commit lands, the
  write deletes its `pending:` entries in a second commit, `write::release`, and passes that commit's
  failure on with `?` (`crates/server/src/lib.rs:479-482`). A client told that its PUT or CopyObject
  failed may retry it over a later write. The same `?` follows the publishing commit in both functions
  behind `wyrd put`: `write_new_object` (`crates/core/src/write.rs:569`) and `write_new_object_placed`
  (`:641`).
- **Success criterion:** once the publishing commit has answered `Committed`, the write answers success,
  whatever happens to the removal of its pending entries. A new test,
  `crates/server/tests/published_write_release_fault.rs`, uses a metadata store that fails every commit
  that only deletes `pending:` keys:
  (a) a buffered PUT, a streaming PUT (new key and overwrite of each) and a CopyObject through
  `Gateway`, and `write_new_object` and `write_new_object_placed`, all answer success. The
  PUT and copy answers carry the same facts as with a healthy store, and the object reads back whole;
  (b) the same when the removal answers `CommitUnknownResult`, in both forms that error can take: the store
  did not apply the batch, and the store **did** apply it and then answered the error;
  (c) the failed removal is reported: one warning event per write, naming the key or the write, the number
  of entries whose removal was **attempted**, and the cause. It says that they may have been left behind.
  It does not say that they were, nor how many: after `CommitUnknownResult` nobody knows
  (`crates/traits/src/lib.rs:208-216`, `:243-250`). The text holds in both forms of (b);
  (d) entries left behind do no harm: the object is still readable, and an overwrite and a delete of it
  succeed afterwards;
  (e) a **publishing** commit that fails or loses still answers its error or conflict, exactly as today.
  `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner with a store wrapper over in-memory redb: on the
  base every write in (a) and (b) answers the injected error although the object is there. (e) is green
  before and after.
- **Invariant to restore:** a client's answer says what happened at the commit point. The commit is the
  one atomic step that makes the write exist, and nothing after it may turn success into failure.
  Sources: `docs/design/architecture/06-runtime-view.md` section 6.1, steps 1-4 ("the single atomic
  metadata mutation that *is* the commit point"); wyrd `AGENTS.md`, *Transactions*.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1328, 1274
- **Ordering note:** shares `crates/server/src/lib.rs` with 1328 and `crates/core/src/write.rs` with
  1274. None needs another.
- **Surfaces:** data
- **Difficulty:** medium
- **Scope:** the answer of every write path that removes pending entries after a winning commit: the
  gateway's shared commit step and the two whole-write functions in core. `write::release` itself may
  keep reporting failure to callers that want to know. / out of scope: retrying the removal; how expired
  pending entries are removed. State the leftover's fate truthfully in the comment at the call. It costs no
  bytes: GC never reclaims a fragment a committed object names, and after a delete the grace mark
  outranks the expired lease (`crates/custodian/src/gc.rs:903-912`, `:945-957`). But nothing removes it
  while the object lives. Where the operator arms `--gc-expired-pending`, GC deletes the entry together
  with the chunk's last fragment (`gc.rs:671-682`); in the default deployment nothing ever does. A crash
  between the two commits leaves the same entry today, so this adds no new kind of leftover.
  **This is a partial fix of the issue, on purpose.** The issue also expects the entries to be "cleaned up
  later". #1301 (open) owns that: its first case is an object published by a writer that failed to release
  its leases, and it names #1288. It covers a custodian run with `--gc-expired-pending`; without the flag,
  the default, GC does not touch these entries by design (#557). Put `// deferred: #1301` at each site
  where the failed removal is reported, and name #1301 in the PR text.
- **Repro instruction:** wrap the metadata store so that a commit with no puts whose deletes are all
  `pending:` keys returns `Err`, then PUT an object. The PUT answers the error; a GET returns the object.
- **External dependencies:** none
- **Test file:** `crates/server/tests/published_write_release_fault.rs` (NEW). It must be the only file
  the patch adds under a `tests/` directory, and must not name a symbol the patch adds.
- **Citations expected:** path:line on the target branch for every change. Peers Do may open: the store
  wrapper in `crates/server/tests/gateway_lease_expiry.rs:36-80`; the shape of a warning event in
  `crates/core/src/inode_alloc.rs:411-419`.
- **Prior-art check (triage cycles):** by path. Follow-up of #1286. No commit on `main` names #1288, no
  open PR touches these files, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): both findings hold; brief revised. (1) The warning now reports how many removals were attempted and
that entries may be left, and the test covers a batch that was applied although the store answered an
error. (2) The cleanup is assigned to #1301, which is already open for this case. **For the human at
sign-off:** accepting this and closing #1288 means accepting that the cleanup comes with #1301, and that a
custodian without `--gc-expired-pending` never does it.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — The patch describes the fate of a leftover `pending:` entry wrongly in two ways, although the brief asks for it to be stated "truthfully". The text is at `crates/core/src/write.rs:458-462`, in the call-site comments at `crates/core/src/write.rs:682-683`, `:757-758` and `crates/server/src/lib.rs:482-483`, and in the living doc at `docs/design/architecture/06-runtime-view.md:40`. The brief makes the same two statements, so the builder probably copied them.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote/history evidence to substantiate the brief's clearance (reviewer-prior-art.log:9, reviewer-prior-art.log:18, reviewer-prior-art.log:22; brief.md:63).; T5 Judgment — Fixture teardown must stop its S3 helper — World drops its temporary directory without stopping the detached serving task, violating the standing abort-on-drop rule (crates/server/tests/published_write_release_fault.rs:322, crates/server/tests/published_write_release_fault.rs:380; AGENTS.md:198).; `docs/design/architecture/06-runtime-view.md:36` claims too much: "Once its commit has **landed**, a PUT or a CopyObject answers success, whatever happens afterwards". **Failing case:** the publishing commit is applied and the store answers `CommitUnknownResult`. The write then answers an error although its commit landed. I ran this in a scratch copy, with the store wrapper applying the publishing batch and then returning the error: the streaming PUT answered `Err`, the object read back, 3 `pending:` entries stayed, and no warning was logged. The behaviour itself is what the brief asks for in (e). The sentence is what is wrong, because it promises that #1288's symptom is gone where it can still occur. The brief's own wording is right: "once the publishing commit has **answered** `Committed`". Say that, and add that a publishing commit whose outcome is unknown still answers its error, even if it landed. The patch's test leaves this case out: `Publishing::Unknown` is only the "Not applied" form (`crates/server/tests/published_write_release_fault.rs:94-95`), while the removal is tested in both forms (`:74-77`). A `Publishing` variant that applies the batch and then answers the error would pin it.; `crates/server/tests/published_write_release_fault.rs:380`: Retain the spawned S3 server's `JoinHandle` in `World` and abort it in `Drop`. Discarding the handle detaches the indefinitely running server, so dropping `World` removes its temporary chunk directory while leaving the listener and gateway alive until runtime teardown. This violates the rubric's requirement to abort spawned helper tasks on drop. The existing fixture at `crates/server/tests/s3_key_length_limit.rs:118` provides the pattern. Both entries in the frozen T4 batch-review log describe this same issue; count it once.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/core/src/write.rs:1080`: the patch makes an existing comment in the same file false. The doc of `sweep_expired_leases` says it reports skipped rows "through the one channel this module has, its result (it has no `tracing` seam)". That was true on the base, where `write.rs` had no `tracing` call. The patch adds `tracing::warn!` at `crates/core/src/write.rs:489`, so the module now logs. A reader would take the comment as the reason this sweep stays silent, and that reason no longer holds. Reword it to speak of the sweep only, for example "through its result; this sweep logs nothing".. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote, so the brief's clearance cannot be substantiated from this bundle (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`, `brief.md:63`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — ERROR cargo test failed in an unmutated tree, so no mutants were tested
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — `crates/core/src/write.rs:971-974`: the doc of `stream_write_data` is now wrong. It tells the caller to drive "phase 4 ([`release`]) exactly as the buffered path does". After this patch no write path in the tree does that: `write_new_object` (`:703`), `write_new_object_placed` (`:776`) and the gateway's shared commit step (`crates/server/src/lib.rs:483`) all call `release_published`. The new doc of `release` (`:444-445`) says the opposite of this one: a write that must answer its client goes through `release_published`. **Failing case:** a new front door follows this doc, calls `release(..).await?` after its commit, and answers an error for an object that exists, which is #1288 again. The effect today is on the comment only, since the one production caller is already right. Fix: name `release_published` there. This is the same kind of finding as round 3's, on another comment in the same file.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
