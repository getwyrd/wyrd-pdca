# Adversarial review — issue #1224 (DeleteBucket behind a deletion fence)

I rebuilt the patched tree in scratch and re-ran `crates/server/tests/s3_bucket_delete.rs`: 19/19 pass. Then I ran 12 hand mutations against that test file, plus two throwaway probe tests (scratch only, never written to the target).

- **The red→green evidence holds where it matters.** The gate's "19 tests ran red" (gate-logs/C4-verify.log) only shows the route answered `400` before the fix, so on its own it proves little. The mutations are stronger evidence. Removing `.require_absent(bucket_fence_key(bucket))` at `crates/core/src/metadata.rs:136` turns exactly the four (D2) tests red while (D1) stays green, which is the negation the brief asked for. The test also goes through the real gateway, using a store wrapper that holds commits (`crates/server/tests/s3_bucket_delete.rs:281-303`). Seven more mutants are caught:
  - dropping the fence check in Complete's validation (`complete.rs:1161`) or in its lost-flip re-read (`complete.rs:1787`);
  - Create ignoring the fence (`create.rs:414`);
  - the pin read skipping the fence (`metadata.rs:158`);
  - no take-over (`container_delete.rs:96`);
  - no token check on the removal step (3a) or on the release step (3b).

- NEEDS-HUMAN [impl] — **Nothing tests that a `Completing` upload keeps the bucket.** The check is at `crates/server/src/multipart.rs:817`. If it is changed to count only `Open` sessions as live, all 19 shipped tests still pass. I showed the concrete failure with a scratch probe:
  1. Hold a Complete just before its flip, so the session is `Completing`.
  2. Send `DELETE /photos`.
  3. On the real code the delete answers `409 BucketNotEmpty`, and the Complete then publishes.
  4. On the mutant the delete answers `204` and removes the record. The resumed Complete answers `404`, and its session is left `Open` with no bucket record: staged parts and an admission slot stranded, and the upload reappears if the name is created again.

  The brief says only `Open` and `Completing` block the delete, but (B) tests only `Open`. Add a (B) leg with a `Completing` session (the (D2) Complete hold already reaches that state).

- NEEDS-HUMAN [human] — **A dropped DELETE request leaves the bucket unable to take writes, and nothing clears it.** `container_delete::delete` (`crates/server/src/container_delete.rs:75-134`) is a plain future, and the server drops it when the client goes away. Probe: hold the delete right after its fence lands, then abort the client connection. The server's handler future was dropped (the hold's receiver was gone), and the fence stayed. After that:
  - `HEAD /photos` → `200`
  - `PUT /photos/k` → `404 NoSuchBucket`
  - `CreateBucket` would report that the bucket already exists.

  This lasts until someone sends `DELETE /photos`, which removes the bucket if it is empty. Nothing sweeps the fence, and no log or metric names it. The module doc (`container_delete.rs:39-43`) lists "a dropped request" as accepted, but ADR-0046 framed take-over around crashes (`0046-bucket-model-real-namespace.md:118-120`). A client timeout or Ctrl-C during steps 2–3 is a far more common trigger. The window is short (one dirent page, a full `mpu:` scan and one commit), so this is rare but it does not go away by itself. The ways out are design calls: detach the protocol from the request (which conflicts with the rubric's "spawned helper tasks are aborted on drop"), add a custodian sweep (which needs a clock lifecycle, ADR-0009), or accept it and document the operator remedy.

- NEEDS-HUMAN [human] — **The take-over rule departs from ADR-0046 decision 5.** `container_delete.rs:96` takes over *any* fence it finds, including a live one, so the *earlier* holder loses. The ADR's sketch says that for overlapping attempts "the loser's acquisition conflicts" (`0046-bucket-model-real-namespace.md:111-112`), and keeps take-over for a fence "orphaned by a crash" (`:118`). I could not break exclusivity: the token CAS on steps 3a and 3b holds, mutants M7–M9 are caught, and 8 racing deletes give exactly one `204`. The brief asks for any departure to be raised with the human. `06-runtime-view.md:104` explains the rule but does not call it a departure, and `build-notes.md` is withheld from me, so I cannot tell whether it was flagged. A human should confirm it counts as an "equivalent" under the ADR's [OPEN] item (`:158-160`).

- NEEDS-HUMAN [impl] — **Three surviving mutants, all untested paths in the new protocol.** Each leaves all 19 tests green:
  - (a) `container_delete.rs:196`: making `release_after` skip its release. The error-path cleanup the rubric's *Transactions* class asks for is written but never run. Diff coverage also lists `container_delete.rs:103,109,118,132,188-198` as MISS. A wrapper that fails the step-2 scan once should pin "`500` and no fence left".
  - (b) `container_delete.rs:145`: making `lost()` always answer `Superseded`. No test pins `404 NoSuchBucket` for a step-1 or step-3a loss after the record is gone; (E) accepts either answer.
  - (c) `container_delete.rs:157`: dropping the trailing `/` from the dirent prefix. Then `DELETE /photo` with `photos/x` present would answer `409`.

  (a) is the one worth a test before merge.

- NEEDS-HUMAN [impl] — **The trait contract does not match the implementation.** `crates/gateway-core/src/lib.rs:551-554` says an earlier delete that was taken over answers `Superseded` or `NoSuchContainer`. But `container_delete.rs:116` answers `NotEmpty` in that case, and `e_a_stopped_delete_is_taken_over_and_its_release_fails` asserts `409 BucketNotEmpty`. Fix the doc so it lists `NotEmpty` too.

- **Notes on the T4 blocking findings (gate-logs/T4-batch-review.log), for triage:**
  - *Delete and re-create with identical record bytes* (`container_delete.rs:126`). I tried to turn this into a real violation and could not:
    - A PUT or multipart Create whose commit lands after the re-create linearizes as a write into the new bucket, because its commit comes after the create.
    - A DeleteObject cannot match a new dirent's bytes.
    - A `Completing` session cannot survive a successful delete.

    In my reading this is not a breach of the invariant that no write lands while a delete holds the bucket.
  - *Body ignored on DELETE* (`dispatch.rs:197`, `bucket.rs:486`). The existing object DELETE does the same (`dispatch.rs:426-430`, never reads the body). This repeats an old pattern rather than adding a new defect; the human should decide whether to reject it on that basis or fix both.

- **Attacks I tried that did not succeed:**
  - Another write path skipping the fence. The buffered PUT pins no bucket (`crates/server/src/lib.rs:310`) but is not on the S3 path. Bulk DeleteObjects goes through `delete_object`. The reaper only rolls `Completing` back and never publishes.
  - A fence standing with no record. Every step-1 commit requires the record, and step 3a removes both in one batch.
  - Token collision. Even then, step 3a's record-plus-token CAS keeps "at most one `204`".
  - The lost-flip re-read racing a release. If the fence was already released, the Complete simply retries and publishes into a bucket that still exists.
  - Reads now ignoring the fence (`container_exists`). This matches the doc and the brief.

  The (D1)/(D2) answer of `404 NoSuchBucket` while a delete is checking a bucket that turns out non-empty is mandated by the brief and by ADR-0046 decision 5, so I did not raise it.

<!-- pdca:leaf-complete -->
