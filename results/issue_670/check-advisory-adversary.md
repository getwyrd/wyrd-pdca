# Adversarial review: #670 CompleteMultipartUpload (advisory)

**What I did.** I re-ran the new suite on a scratch copy of `$PDCA_TARGET`: 16/16 green. I then ran 20 hand-written mutants of the production code against it. A mutant here is one small deliberate bug, used to check whether the tests notice. The frozen red leg (`gate-logs/C4-verify.log`) shows all 16 tests failing at the first Complete call (`501 NotImplemented`). So the red leg only proves "Complete was not served". It says nothing about whether each leg's later assertions can catch a bug. C4 diff coverage was never measured (the patch does not apply on `origin/main`), and C5 mutants are deferred. The mutants below are the only evidence of test strength this round.

**What I tried and could not break.** These mutants were all caught:
- dropping the 5 MiB minimum, checking the last part too, or dropping the ascending-order check (`multipart_complete.rs:367`, `:386`, `:383`);
- answering a refused listing as an error;
- the restore gate failing open on an unreadable record (`gateway-s3/src/multipart.rs:312`);
- skipping the signed-digest check (`multipart_complete.rs:206`);
- accepting unsigned streaming bodies (`:212`);
- removing the post-Complete drain, its superseded-generation row, or its re-stepping (`custodian/src/retirement.rs`);
- `unrecorded_etag` ignoring list order;
- mapping a stopped Complete to `NoSuchUpload`;
- core treating an in-doubt fence as its own (`core/src/multipart/complete.rs:1026-1028`). The (H2) test now catches this one, so that carried-forward finding is fixed.

I also checked and ruled out:
- an EntityTooSmall bypass through uppercase ETags (`Digest::from_hex` takes lowercase only, `core/src/multipart/keys.rs:238-252`);
- a cut-off `list_parts` listing (it scans every `psum:` record, `server/src/multipart.rs:686`);
- a second production S3 front door that skips the restore gate (`serve_s3` is the only one, `server/src/cli/s3_role.rs:481`).

## Findings

- NEEDS-HUMAN [impl] — **None of the three new clock reads is pinned by a test. Each one can be set to `0` and all 16 tests stay green.** The three surviving mutants:
  - `crates/server/src/multipart.rs:504`, `fenced_at_millis: now_millis()` → `0`;
  - `:508`, the flip clock `now_millis` → `|| 0`;
  - `:1112-1114`, `AccessClock::now_millis` → `0`.

  What each would cause in production:
  - A fence stamped at 0 looks past `W_completing` (how long a fence may stand before the reaper rolls it back) to the reaper as soon as it is written, so a running reaper would roll back every Complete still in progress.
  - A flip stamped at 0 publishes an object whose Last-Modified is 1970. The rubric's *Serialization identity* rule forbids that. It also expires the tombstone at once, so a later identical retry gets `404` instead of `200`.
  - Orphan marks stamped at 0 are past their GC grace as soon as they are written. That is the "premature GC" class: an in-flight GET of the replaced object could lose its fragments.

  The rubric's first MUST (one clock per lifecycle) is stated in comments but no test checks it. **Fix:**
  - (H1) already captures the fence batch (`s3_multipart_complete.rs:2511`). Decode its session bytes and assert `fenced_at_millis` falls between wall-clock readings taken before and after the call.
  - In (A), assert the published object's `last_modified` falls in the same kind of window.
  - In (D), assert one orphan mark's stamp falls in that window.

- NEEDS-HUMAN [impl] — **The size check's "same ETag" clause and its duplicate boundary are untested.** `crates/gateway-s3/src/multipart_complete.rs:378`: replacing `Some(part) if part.etag == *etag` with a guard that ignores the ETag survives. Concrete case: an open upload with part 1 (5 MiB), part 3 (900 B) and part 4 (10 B), and a Complete naming `[(3, <part 1's ETag>), (4, e4)]`. The patch answers `400 InvalidPart` (core's answer, as the brief requires for "a different ETag"). The mutant answers `400 EntityTooSmall`. Separately, `:367` with `<=` weakened to `<` survives. Case: `[(3,e3),(3,e3),(4,e4)]` should be `400 InvalidPartOrder` from core, and the mutant answers `EntityTooSmall`. `NamedParts::new` does not reject duplicates (`gateway-core/src/lib.rs:726-732`), so this input does reach the check. **Fix:** add both lists to `complete_refusals_on_an_open_upload_publish_nothing` (`s3_multipart_complete.rs:1714-1750`).

- NEEDS-HUMAN [impl] — **The adapter's own target check is untested, and it guards more than an inode.** `crates/server/src/multipart.rs:461`: replacing `session_on_target` with a plain read of `mpu:<id>` survives, because core re-checks the target for well-formed lists. But the non-hex-ETag branch (`:468`, `unrecorded_etag`) never reaches core. Concrete case: Complete of upload `U` (created on `/b/k`) sent to `/b2/k` with an MD5-shaped ETag. The patch answers `404 NoSuchUpload`. The mutant answers `400 InvalidPart`, which reveals the state of an upload on another target, and it also mints an inode for a wrong-target request. That breaks the module doc's promise that a Complete on another target is answered "before its ETags are judged or an inode is minted for it". (E) (`s3_multipart_complete.rs:2161-2166`) sends only valid ETags and does not check the inode counter. **Fix:** in (E), send one wrong-target Complete with an MD5-shaped ETag through `refused_without_an_inode` and expect `(404, "NoSuchUpload")`.

- NEEDS-HUMAN [impl] — **The checksum allowlist is narrower than the docs claim (low reach).** `crates/gateway-s3/src/multipart_complete.rs:311-314` accepts five `Checksum*` members and answers any other `400 MalformedXML`. The doc at `:99-102` says these are "every checksum member S3 defines". The aws-sdk-s3 version locked in this repo (1.161.0) also writes `ChecksumSHA512`, `ChecksumMD5`, `ChecksumXXHASH64`, `ChecksumXXHASH3` and `ChecksumXXHASH128` inside `<Part>`. A client that sets any of them gets `MalformedXML`, where S3 accepts the body. Reach is small today: stock clients copy these from UploadPart responses, and Wyrd's UploadPart returns none. Also, `:35` says checksums are "read for their form", but no form is checked. `<ChecksumCRC32>not base64</ChecksumCRC32>` is accepted. **Fix:** either accept the five new names, or fix the doc wording. Accepting them raises `WIDEST_PART_BYTES` to about 718, and the compile-time check at `:126-131` (cap ≥ 2 × the widest legal list) then fails at 8 MiB. So also decide between raising the cap and dropping the 2× margin.

- NEEDS-HUMAN [human] — **How I'd judge the four T4 blocking findings in this round's gate (`gate-logs/T4-batch-review.log`).** Under the rubric's protocol, each must be fixed or rejected with a recorded reason.
  - (1) `multipart_complete.rs:422`, "unvalidated ETag": **a false positive.** `publication.etag` is the display form of `MultipartEtag`, a type that can only be built from validated values: 64 lowercase hex characters, `-`, then a plain decimal count (`core/src/multipart/answers.rs:49-100`). It cannot contain a quote or control character, and it is also XML-escaped. Reject it with that reason.
  - (2) `multipart_complete.rs:312`, "checksums silently discarded": the brief's (B) requires these members to be tolerated. Whether the rubric's *Absent or unsupported entries* rule overrides the brief is a scope decision for sign-off. Integrity is still enforced through the SHA-256 ETag.
  - (3)/(4) `server/src/multipart.rs:1082`, the drain task's handle is dropped: this does conflict with the rubric's wording ("spawned helper tasks are aborted on drop"). The comment's defence, that the task is bounded by `STEPS_PER_PASS`, caps the number of steps, but each step's metadata awaits have no timeout, and the task outlives `serve_s3`. Real-world harm is small: steps are conditioned and idempotent, and the custodian's walk finishes whatever is left. The fix is mechanical: hold the handles in a `JoinSet` or `AbortOnDrop` owned by the gateway. Human: fix it, or record the rejection.

- Note, no action proposed: the brief calls `EntityTooSmall` "the one cell where the S3 layer answers before the state". There is a second case. Because `short_part` calls `list_parts` first (`multipart_complete.rs:370`), any `list_parts` error answers `500` before core's state answer. Example: a `Completing` session on a foreign clock (`server/src/multipart.rs:678-683`) with a list of two or more ascending parts gets `500`, where 0016's table says `409 OperationAborted`. The brief allows this ("answer as the S3 layer answers any seam error"), and only a restore or hand edit can produce that session. I mention it so the sign-off list of departures from the table is complete.

<!-- pdca:leaf-complete -->
