# Adversarial review — #1224 DeleteBucket behind a deletion fence

I could not break the safety core. In a scratch copy I ran the 24 tests green on the patch, checked their red run in `gate-logs/C4-verify.log`, and re-ran two of the brief's negations plus a removal of this round's epoch check. All of them hold. Two findings need another build: the take's one-delete-at-a-time property has no test, and one living doc is now wrong.

- NEEDS-HUMAN [impl] — **No test pins that the fence take is exclusive.** This is the ADR-0046 decision 5 property the previous build was rejected for. `crates/core/src/metadata.rs:315` (`None => batch.require_absent(key)`, a fresh take requires no fence) and `crates/core/src/metadata.rs:314` (`Some(stale) => batch.require(key, stale)`, a take-over is a compare-and-set on the expired bytes) can each be weakened to a blind `batch`, and all 24 tests in `crates/server/tests/s3_bucket_delete.rs` still pass (5 runs and 3 runs). The reasons:
  - `e_a_second_delete_finds_a_live_fence_busy` (`s3_bucket_delete.rs:2045`) only sends the second DELETE after it can read the live fence. So it answers `Busy` at `crates/server/src/container_delete.rs:138` and never commits.
  - `e_racing_deletes_answer_exactly_one_204` (`:2021`) accepts `409` from either cause.
  - `e_a_live_delete_that_crosses_the_window_loses_its_fence` (`:2121`) has the test itself rewrite the first fence's bytes. The first delete then loses to that rewrite, not to the second delete's compare-and-set.

  **Concrete failing case, which I ran.** DELETE #2 reads no fence, and its take is held before it reaches the store (`hold(When::Before, puts(FENCE))`). DELETE #1 lands its fence and is held (`hold_fence`). Then #2 is released.
  - The real patch answers `409 OperationAborted` and leaves #1's fence bytes unchanged. Correct.
  - With `:315` weakened, #2 overwrites #1's live fence, deletes the bucket and answers `204`.
  - With a day-old fence planted first and `:314` weakened, the same sequence gives `204` instead of `409`.

  Fix: add these two tests. `cargo mutants` is unlikely to generate these mutants on its own, so C5 will probably not catch this.

- NEEDS-HUMAN [impl] — **The living architecture doc is now wrong in three places** (rubric: "Docs currency"; the patch alters a port). `docs/design/architecture/05-building-block-view.md:137` is untouched by the patch and still says:
  - "`ContainerGateway` creates, heads and lists a container". The seam now also deletes (`crates/gateway-core/src/lib.rs:580`, `delete_container`).
  - DELETE reads the record "before each attempt" and commits "under `require` on the record's exact bytes". DeleteObject now reads the bucket once, on its first attempt, and every commit also pins the creation key and requires the fence absent (`crates/server/src/lib.rs` `delete_object`, `metadata::require_bucket`).
  - "The buffered `Gateway::put_object` is made in no container and carries none". It is now pinned (`crates/server/src/lib.rs:297`, `name_pin`).

  Only `06-runtime-view.md` was updated.

- Not a refutation, coverage only: deleting a bucket whose record has no creation key (made before this patch, or planted bare) runs in no test. The diff-coverage log marks `crates/core/src/metadata.rs:330` (the `remove_bucket` arm for that case) as MISS. I ran it in scratch: a bare record plus an object gives `409 BucketNotEmpty`; after the object is removed, DELETE gives `204` and no key naming `photos` is left. It works. A test would hold the brief's "keeps working unchanged" promise.

- Design note, not tagged, because the brief requires this behaviour and #1235 tracks clearing orphaned fences: a fence stamped by a gateway whose wall clock ran ahead (say a bad forward step of one day), whose delete then dies before cleanup, cannot be taken over until real time catches up plus the 5-minute window (`crates/server/src/container_delete.rs:194-197`). Until then every write to the bucket answers `404 NoSuchBucket` and every DELETE `409`.

**What I tried that did not break it:**
- **Red→green evidence.** All 24 tests go red by assertion on the base's `400 InvalidRequest`, not by a build error (`gate-logs/C4-verify.log`). The tests drive the real served `Gateway` over HTTP, and the store wrapper forwards to the real redb store. `land_late` re-checks the late batch's preconditions through `inner.commit` (`s3_bucket_delete.rs:283-296`), so the late-take test is not a tautology.
- **This round's fix: the void on the fence epoch.** Removing the take's epoch precondition turns `e_a_fence_take_that_lands_late_leaves_no_fence` red. A late take can't land after the void on either distributed backend: TiKV locks every precondition key with `get_for_update` (`crates/metadata-tikv/src/lib.rs:1383-1405`), and FoundationDB puts it in the read-conflict range. A void that answers `Conflict` needs the record or the creation key to change, and neither comes back.
- **Brief negations (1) and (4), re-run.**
  - Dropping the fence's absence from writers' commits while keeping the read turns `d2_a_writer_held…` red.
  - Committing `write_new_object` with no pin turns both D2 tests and the G test red.
- **Writer coverage.** Every production dirent publisher goes through pinned commits: `commit_create`, `commit_overwrite`, `create_leased` and the Complete flip. Bulk DeleteObjects calls `delete_object` (`crates/gateway-s3/src/bulk_delete.rs:275`).
- **DeleteObject.** It keeps its first-read pin across retries. The G test catches a per-attempt re-read, because the replacement object changes the dirent bytes.
- **Emptiness prefix.** The emptiness scan's prefix `dirent:0/photos/` does not match `photos-archive`.
- **New key prefixes.** No production code scans the whole keyspace and would trip on the three new prefixes.
<!-- pdca:leaf-complete -->
