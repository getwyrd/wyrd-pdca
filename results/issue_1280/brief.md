- **Slug:** oversized-value-error-and-core-readers
- **Track:** alpha
- **Defect:** no caller can tell "this one row's value is too large to read" from "the store is
  failing". There is no type for it, and `wyrd-core`'s readers `?` every read error. So when a store
  starts refusing oversized values (#674, the last sibling of this split), one bad row would stop
  gateway startup, the lease sweep and every pass that resolves a segmented object. Today each of
  those contains and names such a row.
- **Success criterion:** `crates/core/tests/oversized_value_readers.rs` passes on **two** stores: a
  test-local wrapper over `RedbMetadataStore::in_memory()` that refuses values over 100,000 bytes
  with the new typed error (Design §1), and plain in-memory redb. On both, for a value of 100,001
  bytes that does not decode:
  (a) an oversized `inode:<id>` with the highest id still sets the recovered floor to that id and is
  named, with healthy rows on both sides of it handled;
  (b) `sweep_expired_leases` lists an oversized `pending:` row as skipped and still reclaims the
  expired leases on both sides of it;
  (c) an oversized `seg:` row under a live root is `ChunkMapError::SegmentValueOverCeiling`, from a
  resolve and from `repoint_chunk`; under a root that has moved on, the resolve restarts;
  (d) an oversized root met on a re-read is `ChunkMapError::RootRecordUndecodable`.
  `cargo xtask ci` is green.
- **Falsifiability:** the wrapper store produces the red: with the new type present and the reader
  edits removed, the `?` lets the typed error escape and (a)-(d) fail on the wrapper legs. The
  plain-redb legs are green on `origin/main` by design. They pin today's behaviour and become the
  live path when the sibling that makes redb refuse lands.
- **Verification posture:** net-new type. The test must name it, so C4-verify's red leg cannot
  compile and scores UNVERIFIABLE. That is expected here, not a defect. Do captures the red by hand:
  apply only the `wyrd-traits` and constant changes plus the test, run it, and paste the failing
  output into `build-notes.md`.
- **Production reach:** no shipped store raises the error yet; only the test wrapper does. The
  sibling that adds the contract clause wires in every store. Production behaviour is unchanged by
  this child.
- **Invariant to restore:** a fault confined to one stored row is attributed to that row and never
  stops the work on healthy rows (`docs/principles.md` §5 C-1; ADR-0045 decision 3), over every
  reader in `wyrd-core`, including when the store itself reports the fault.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** `n/a` on a shipped store. On the wrapper store: seed `inode:1`, an oversized
  `inode:9` and `inode:3`, then call `metadata::high_water_marks`. It returns the store's error, not
  `9`.
- **Scope:** the typed error, the one ceiling constant, and `wyrd-core`'s handling of that error
  (Design §1-§4). / out of scope: any store raising it, the `MetadataStore` contract text and the
  conformance suite (sibling); any `wyrd-custodian` file (sibling); changing `get` / `scan` /
  `scan_page` return types; moving a reader between `scan` and `scan_page`; any write-side change.
- **External dependencies:** none
- **Test file:** `crates/core/tests/oversized_value_readers.rs` (NEW, the patch's only added
  `*/tests/*.rs`)
- **Difficulty:** medium
- **Size budget:** accepted — one defect; one or two files over, and this is already a split child of #674
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for the type:
  `ScanCapExceeded`, `crates/traits/src/lib.rs:288-324`.
- **Ordering note:** first of three. PR #1273 (issue 560) edits the buffered PUT paths in
  `crates/core/src/write.rs`; this child edits only `sweep_expired_leases` there, so no conflict is
  declared.
- **Disposition hint:** new-feature

## Design

**§1. The type and the constant, in `wyrd-traits`.** A public constant of 100,000 bytes. Exactly the
ceiling is admissible; one byte over is not. `wyrd_core::metadata::MAX_VALUE_BYTES`
(`crates/core/src/metadata.rs:510`) becomes that constant, so the two cannot drift.

The typed error is defined once and is downcastable, like `ScanCapExceeded`. It carries:

- every oversized key the read met, as full key bytes in key order, each with its value's length,
  and the ceiling;
- for `scan` and `scan_page`, every admissible row of the same read, in key order. These are the
  rows the read would have returned had the oversized keys been absent;
- for `scan_page`, the page's `next`. An oversized row **counts as a row of the page**: it uses a
  slot of `limit`, and `next` is what the page would have carried had the value been small. If it
  did not count, a short page would wrongly say the prefix was exhausted.

`Display` names the first oversized key, rendered injectively (as `escape_ascii` does in
`paging.rs:36-42`), and how many there were. The oversized value itself is never carried.

**§2. The rule for readers.** An oversized row takes the branch an undecodable value under the same
key takes today. Every admissible row of the read is handled as before. A reader that stops on both
keeps stopping.

**§3. The readers found at Plan.**

- `checked_page` (`crates/core/src/metadata/paging.rs:26-45`) passes the store's error straight up.
  It must hand oversized keys to its caller in their place in the walk, and hold the page contract
  over the **merged** key sequence. Logging and skipping is not enough: the caller needs the key.
- `high_water_marks` (`ops.rs:791-850`) reads the key "first and unconditionally" into the floor. An
  oversized row must still raise it, then be attributed as an undecodable record is.
- `sweep_expired_leases` (`write.rs:752-784`): into `skipped`. The reclaim of the others still
  commits.
- `read_group_range` (`resolve.rs:244-296`): an oversized `seg:` row becomes the `GroupRange::Anomaly`
  that `:277` already builds, with the length from the error. The checks on key grammar, group and
  claim that run before it keep their order. `retired_or` still decides retired or corrupt.
- `repoint_chunk` (`resolve.rs:1155-1169`): the same fault from the `get`.
- Root re-reads by id (`resolve.rs:140`, `:624`): `RootRecordUndecodable`, through the
  same arm a decode failure takes. GC contains an object only if the resolver answers a
  `ChunkMapError` (`crates/custodian/src/gc.rs:1431`), so an untranslated error ends the pass.
- Named reads (`resolve.rs:749-767` and the error arm after `:914`) report a fault in a record only
  once one commit shows the name still binds that record's exact bytes. A refused read has no bytes,
  so that check cannot be made. The architecture settles this case: "a check that cannot be made
  reports its own failure, never the error it could not confirm" (`06-runtime-view.md:31`). Default:
  if the name's dirent has changed, restart or answer `Moved` as today; otherwise return the store's
  typed error unchanged, never `RootRecordUndecodable`.

**§4. Architecture document.** `docs/design/architecture/06-runtime-view.md:31` describes the
resolver and the named reads. Say there how both answer for a value the store refuses. `AGENTS.md`
("Docs currency") requires it in the same PR.

**§5. Audit.** `build-notes.md` lists every `get`, `scan` and `scan_page` caller in
`crates/core/src` and `crates/server/src` that does anything with an unreadable value other than
`?`, and how it now handles the error. Include `staged_publication.rs:1131`,
`multipart/complete.rs:1253` and the `Stop::Record` / `Stop::Store` split in `multipart/`: where a
stop would now be reported as a store fault instead of a damaged record, say so. A reader that fits
no rule is a NEEDS-HUMAN item there, never a silent choice.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: The design is right: keep the `stored_value.rs` adapter and the readers already converted. Fix only the list below, in files the patch already touches. 1. Inode counter (human decision). An oversized `meta:next_inode` must not stop gateway startup. `seed_floor` (`crates/core/src/inode_alloc.rs:373`) names the refused counter on the audit seam, warns, and returns `Ok(())`, like its existing gave-up arm. The give-up path's own re-read (`witness.settle`) must not let the error escape either. `allocate` (`:210`) fails closed: it returns the store's typed error and writes nothing. Do not replace the counter without its compare-and-set, since two writers could then get the same id. Correct the doc comments that say an allocation never fails on a counter it cannot read. Add a two-store test: on the refusing store `seed_floor` is Ok and leaves the counter as it was, and `allocate` returns `ValueCeilingExceeded`; on plain redb both behave as today. 2. Bucket records (human decision). `BucketPin` marker and creation reads, and `rename`, keep returning the store's error (fail closed, limited to that bucket or that rename). No change needed. 3. Blocking test gap, `crates/core/tests/oversized_value_readers.rs:895`. Replace the count of 900 `orphan:` keys with the exact expected key/value set: chunks 1-100, fragments 0-8, their placements, and each value the `T0` mark. The exact-set assertion at `crates/core/src/metadata/retirement/tests.rs:698` is a pattern to reuse. Keep the absence checks. 4. Add a first-upload settle case that covers the second part read at `crates/core/src/multipart/commit.rs:1061`. It must go red when that read is reverted. 5. `ValueCeilingExceeded`'s derived `Debug` prints every admissible row's full value. Print a summary instead, and test that a sentinel value does not appear. Out of scope for this round: the multipart classification differences (`abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`) and the `wyrd-server` reads. They go to a follow-up issue that must land before #1282. Do not convert more readers; list any new one in `build-notes.md`.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The design is right: keep the `stored_value.rs` adapter and the readers already converted. Fix only the list below, in files the patch already touches.

  1. Inode counter (human decision). An oversized `meta:next_inode` must not stop gateway startup. `seed_floor` (`crates/core/src/inode_alloc.rs:373`) names the refused counter on the audit seam, warns, and returns `Ok(())`, like its existing gave-up arm. The give-up path's own re-read (`witness.settle`) must not let the error escape either. `allocate` (`:210`) fails closed: it returns the store's typed error and writes nothing. Do not replace the counter without its compare-and-set, since two writers could then get the same id. Correct the doc comments that say an allocation never fails on a counter it cannot read. Add a two-store test: on the refusing store `seed_floor` is Ok and leaves the counter as it was, and `allocate` returns `ValueCeilingExceeded`; on plain redb both behave as today.
  2. Bucket records (human decision). `BucketPin` marker and creation reads, and `rename`, keep returning the store's error (fail closed, limited to that bucket or that rename). No change needed.
  3. Blocking test gap, `crates/core/tests/oversized_value_readers.rs:895`. Replace the count of 900 `orphan:` keys with the exact expected key/value set: chunks 1-100, fragments 0-8, their placements, and each value the `T0` mark. The exact-set assertion at `crates/core/src/metadata/retirement/tests.rs:698` is a pattern to reuse. Keep the absence checks.
  4. Add a first-upload settle case that covers the second part read at `crates/core/src/multipart/commit.rs:1061`. It must go red when that read is reverted.
  5. `ValueCeilingExceeded`'s derived `Debug` prints every admissible row's full value. Print a summary instead, and test that a sentinel value does not appear.

  Out of scope for this round: the multipart classification differences (`abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`) and the `wyrd-server` reads. They go to a follow-up issue that must land before #1282. Do not convert more readers; list any new one in `build-notes.md`.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Keep the round 2 patch as it is. #1282 is scheduled in this run, so what it needs must land here, not in a follow-up issue. This overrides the brief's wyrd-core-only scope and round 1's deferral, for this list only. 1. crates/core/tests/oversized_value_readers.rs must pass unchanged when redb itself refuses oversized values (#1282 criterion c). Today the plain-redb leg hardcodes REFUSES = false (:83), and rows() (:281) unwraps a redb scan. Find out at run time whether the store refuses, and inspect rows without failing on a refused one. Do not weaken any assertion. Prove it with a temporary redb that refuses in get, scan and scan_page; paste the result in build-notes.md and leave that change out of the patch. 2. wyrd-server presence-only reads: a refused row is a row that exists. crates/server/src/lib.rs:527, :1199, :1234, :1285; multipart.rs:821; container_delete.rs:158, :207. At container_delete.rs:296 a refused fence is not this delete's fence. Expose one small public helper from wyrd-core; do not copy the downcast. Test on a refusing store. container_delete.rs:129 needs exact bytes and keeps failing closed. 3. Multipart: a refused value takes the damaged or present branch. abort.rs:547, expire.rs:344, complete.rs:1420 (FenceState::Gone, not Unknown), commit.rs:834, :855, :1051, :1313. Include gone_in_doubt's slot read. Two-store test for each. 4. Correct the text on a refused counter: crates/server/src/lib.rs:222-227, crates/server/src/cli/store.rs:86-90, docs/design/architecture/m4-first-deployment-blueprint.md:238-246. 5. Test the guards at inode_alloc.rs:540 and :594: with a torn value held, a generic store error and a refusal naming another key must each escape, leave the counter unchanged, and be audited once as outcome-unknown. Each test must go red when its guard is always true. Unchanged: the human decisions on allocate, BucketPin and rename. Out of scope: reads that stop either way and differ only in Stop::Record against Stop::Store. Do not convert others; if one would break #1282, list it in build-notes.md as NEEDS-HUMAN.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Keep the round 2 patch as it is. #1282 is scheduled in this run, so what it needs must land here, not in a follow-up issue. This overrides the brief's wyrd-core-only scope and round 1's deferral, for this list only.

  1. crates/core/tests/oversized_value_readers.rs must pass unchanged when redb itself refuses oversized values (#1282 criterion c). Today the plain-redb leg hardcodes REFUSES = false (:83), and rows() (:281) unwraps a redb scan. Find out at run time whether the store refuses, and inspect rows without failing on a refused one. Do not weaken any assertion. Prove it with a temporary redb that refuses in get, scan and scan_page; paste the result in build-notes.md and leave that change out of the patch.
  2. wyrd-server presence-only reads: a refused row is a row that exists. crates/server/src/lib.rs:527, :1199, :1234, :1285; multipart.rs:821; container_delete.rs:158, :207. At container_delete.rs:296 a refused fence is not this delete's fence. Expose one small public helper from wyrd-core; do not copy the downcast. Test on a refusing store. container_delete.rs:129 needs exact bytes and keeps failing closed.
  3. Multipart: a refused value takes the damaged or present branch. abort.rs:547, expire.rs:344, complete.rs:1420 (FenceState::Gone, not Unknown), commit.rs:834, :855, :1051, :1313. Include gone_in_doubt's slot read. Two-store test for each.
  4. Correct the text on a refused counter: crates/server/src/lib.rs:222-227, crates/server/src/cli/store.rs:86-90, docs/design/architecture/m4-first-deployment-blueprint.md:238-246.
  5. Test the guards at inode_alloc.rs:540 and :594: with a torn value held, a generic store error and a refusal naming another key must each escape, leave the counter unchanged, and be audited once as outcome-unknown. Each test must go red when its guard is always true.

  Unchanged: the human decisions on allocate, BucketPin and rename. Out of scope: reads that stop either way and differ only in Stop::Record against Stop::Store. Do not convert others; if one would break #1282, list it in build-notes.md as NEEDS-HUMAN.
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — mutants-in-diff: PARTIAL — budget of 1800s reached; 23 of 98 mutants reported, 2 missed. The nightly full sweep covers t
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Keep the round 3 patch as it is; the design is right. Fix only the list below. The slice stays whole (human decision on the size warning): do not split, and do not widen the scope. 1. Abort, crates/core/src/multipart/abort.rs:536 (the `Conflict` arm that calls `lost_any`). A refusal naming the session key must settle the doubt as a damaged session does, not end the Abort as InDoubt. In that `Err` arm, map a refusal of `session_key` (`metadata::refusal_of`) to `StoredValue::Refused` and let the loop continue; every other error still ends with `Stop::Store`. `lost` and `Lost` keep their public types. Two-store test: the first fence answers CommitUnknownResult { may_still_commit: true } and does not land; the session turns oversized right after the read that follows; the second fence then conflicts. Expect AbortError::Stopped with Stop::Record on `mpu:` on both stores. Today the refusing store gives InDoubt { may_still_commit: true }. 2. Part commit, crates/core/src/multipart/commit.rs:1052 (first session read of a lap in `settle`). Read it with `read_value` and pass a refusal to `seen_session` as damage (`into_bytes("mpu:")`, then `judge_session`), so the lap goes on to its later reads. Two-store tests: (a) a first upload's commit lands with an unknown outcome, the session is oversized at this read and restored right after it: expect Committed; (b) the commit lands between the lap's first part read and this read, and the session stays oversized: expect may_still_commit: false. Both fixes were tried in a scratch copy at sign-off, with a test for item 1 and for item 2(a): red before, green after, and the wyrd-core suite passes. 3. Add a two-store test for each of three conditions that can be made always true with the wyrd-core suite still green: the `refusal_of(..).is_some()` guards at crates/core/src/metadata/resolve.rs:785 and :970 (a generic store error on the root read while the name moves must be returned, not answered `Moved` or served as a restart), and `found.is(prior)` at crates/core/src/multipart/commit.rs:1037 (a re-upload in doubt over a damaged prior part must name the damaged `part:` record, not OutcomeUnknown). Show in build-notes.md that each test goes red when its condition is always true. Unchanged: the human decisions on `allocate`, BucketPin and `rename`, and the rule that reads which stop either way and differ only in Stop::Record against Stop::Store are out of scope. Do not convert other readers; list any that would give a different answer once #1282 lands in build-notes.md as NEEDS-HUMAN.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Keep the round 3 patch as it is; the design is right. Fix only the list below. The slice stays whole (human decision on the size warning): do not split, and do not widen the scope.

  1. Abort, crates/core/src/multipart/abort.rs:536 (the `Conflict` arm that calls `lost_any`). A refusal naming the session key must settle the doubt as a damaged session does, not end the Abort as InDoubt. In that `Err` arm, map a refusal of `session_key` (`metadata::refusal_of`) to `StoredValue::Refused` and let the loop continue; every other error still ends with `Stop::Store`. `lost` and `Lost` keep their public types. Two-store test: the first fence answers CommitUnknownResult { may_still_commit: true } and does not land; the session turns oversized right after the read that follows; the second fence then conflicts. Expect AbortError::Stopped with Stop::Record on `mpu:` on both stores. Today the refusing store gives InDoubt { may_still_commit: true }.
  2. Part commit, crates/core/src/multipart/commit.rs:1052 (first session read of a lap in `settle`). Read it with `read_value` and pass a refusal to `seen_session` as damage (`into_bytes("mpu:")`, then `judge_session`), so the lap goes on to its later reads. Two-store tests: (a) a first upload's commit lands with an unknown outcome, the session is oversized at this read and restored right after it: expect Committed; (b) the commit lands between the lap's first part read and this read, and the session stays oversized: expect may_still_commit: false.
     Both fixes were tried in a scratch copy at sign-off, with a test for item 1 and for item 2(a): red before, green after, and the wyrd-core suite passes.
  3. Add a two-store test for each of three conditions that can be made always true with the wyrd-core suite still green: the `refusal_of(..).is_some()` guards at crates/core/src/metadata/resolve.rs:785 and :970 (a generic store error on the root read while the name moves must be returned, not answered `Moved` or served as a restart), and `found.is(prior)` at crates/core/src/multipart/commit.rs:1037 (a re-upload in doubt over a damaged prior part must name the damaged `part:` record, not OutcomeUnknown). Show in build-notes.md that each test goes red when its condition is always true.

  Unchanged: the human decisions on `allocate`, BucketPin and `rename`, and the rule that reads which stop either way and differ only in Stop::Record against Stop::Store are out of scope. Do not convert other readers; list any that would give a different answer once #1282 lands in build-notes.md as NEEDS-HUMAN.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
