# Brief — issue 1328 / listing-page-reads-bounded

- **Slug:** listing-page-reads-bounded
- **Track:** alpha
- **Defect:** every ListObjects request reads the whole bucket. `Gateway::list_container`
  (`crates/server/src/lib.rs:1284`) scans every directory entry under the bucket in one `scan`
  (`:1298`) and reads every object's record (`:1316-1343`). Only then does the S3 layer cut one page
  out of the result (`crates/gateway-s3/src/listing.rs:310`, `compute_page` at `:73`). Listing a
  bucket page by page therefore costs work quadratic in the number of keys, and a bucket with more
  than `SCAN_CAP` (1,048,576) keys cannot be listed at all, because `scan` fails past its cap.
  Part of the issue is already fixed: PR #1349 made the record reads one `get_many` per 1,000 names
  instead of one `get` per name. The whole-bucket scan and the unbounded number of records read remain.
- **Success criterion:** the metadata a listing page reads is bounded by the page and by the unlistable
  names it has to step over, not by the bucket, and every listing that succeeds today answers exactly what
  it answers today. An *unlistable* name is one with no object record or an unpublished one. Only the
  record shows that, since the directory entry holds nothing but an id
  (`crates/core/src/metadata/inode.rs:304-307`). The fixed bounds in (a) to (c) are for buckets where every
  name is a published object. A new test,
  `crates/server/tests/listing_page_reads_are_bounded.rs`, drives the S3 HTTP surface over the
  production gateway and a metadata store that counts what it returns:
  (a) in a bucket of 3,000 keys, a page of `max-keys=10` from the start, from the middle
  (`continuation-token`, `start-after`, v1 `marker`) and at the end reads at most a small fixed number
  of directory entries and object records beyond the ten. The test states the bound as a literal, and
  the same bound holds in a bucket four times the size;
  (b) with a `prefix`, entries outside the prefix are not read;
  (c) with a `delimiter`, a page of common prefixes over groups of 1,000 keys each does not read the
  groups through: the same kind of literal bound per prefix returned;
  (d) a bucket holding more keys than the store's scan cap lists completely, page by page, each key
  once and in order (`RedbMetadataStore::with_scan_cap`, `crates/metadata-redb/src/lib.rs:179`, lowers
  the cap so the test can reach it);
  (e) names with no record, or with an unpublished one, are left out, do not count towards
  `max-keys`, never make `IsTruncated` true on their own, and never produce a common prefix on their own.
  Shown with exact answers for ten published keys followed by 2,500 unlistable names and then nothing
  (`IsTruncated` false), or then one published key (`IsTruncated` true, and that key is the next page); and
  for a delimiter group of only unlistable names, and one whose only published key is its last. No fixed
  bound on the total reads is asked for here: they grow with the names stepped over. But the request reads
  them a window of at most 1,000 at a time, never holds more than one window, and stops at the first name
  that settles the answer;
  (f) damage counts where it is read. A directory entry or a record that does not decode under `z/` does
  not fail a request for `prefix=a/`. One on the page that is asked for fails the request, as today
  (`500 InternalError`), and is never skipped.
  `crates/server/tests/s3_list_objects.rs` passes **unchanged**. The seeded listing race
  (`crates/dst/tests/listing.rs`) also walks a listing in several pages while its writers run: each
  object present throughout is listed exactly once, in order, with its own size. `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner, on in-memory redb. On the base (a) to (c) read
  all 3,000 entries for a ten-key page, (d) answers an error, since `scan` fails past the cap, and the
  first half of (f) answers `500`. The answers in (e) and the second half of (f) are green before and
  after: they guard the rewrite. No cluster is needed.
- **Invariant to restore:** the work one bounded request causes is bounded by what the request asks
  for and by what it must step over to answer it, never by the size of the namespace it reads from.
  Sources: `MetadataStore::scan_page` is "how a
  namespace larger than `SCAN_CAP` is enumerated at all" (`crates/traits/src/lib.rs`, its doc comment,
  #634); the listing seam's own doc names today's behaviour as bounded Alpha debt
  (`crates/gateway-core/src/lib.rs`, `list_container`); ADR-0046 left the paging contract [OPEN] until a
  ranged scan existed, and it now does.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1288, 1173
- **Ordering note:** shares `crates/server/src/lib.rs` with 1288 and
  `docs/design/architecture/05-building-block-view.md` with 1173. None needs another.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:** what a ListObjects v1 or v2 request reads: the container listing seam carries what a page
  asks for, and neither the gateway nor the S3 layer ever holds a whole bucket. This changes the seam
  of ADR-0046 decision 6, so it includes every implementer of `list_container` (`crates/server/src/lib.rs`,
  the doubles in `crates/gateway-s3/src/tests/responses.rs:540` and
  `crates/server/tests/multipart_gateway_seam.rs:426`) and the tests that call it
  (`crates/server/tests/listing_reads_inodes_together.rs`, `crates/dst/tests/listing.rs`). The seam keeps
  no S3 vocabulary (ADR-0010, ADR-0046 decision 6). Docs in the same PR: the seam's doc comment, and the
  last sentence of the point-reads section of `docs/design/architecture/05-building-block-view.md`
  ("paging that scan is open (#1328)"). / out of scope: keeping size, ETag and modified time in the
  directory entry (a format change); a listing reporting a re-issued inode's metadata (#1244: keep the
  `deferred: #1244` marker at the record read); paging ListBuckets (#1239) or ListMultipartUploads;
  the emptiness check of DeleteBucket.
- **Repro instruction:** on `main`, put 3,000 keys in a bucket over a counting store and request
  `GET /bkt?list-type=2&max-keys=10`. The store returns 3,000 directory entries and is asked for 3,000
  records.
- **External dependencies:** none
- **Test file:** `crates/server/tests/listing_page_reads_are_bounded.rs` (NEW). Go through HTTP, not
  through `list_container`: the seam's signature changes, and a test that names the new one does not
  compile on the red leg. It must be the only file the patch adds under a `tests/` directory.
- **Citations expected:** path:line on the target branch for every change. Peers Do may open: the
  counting store and world in `crates/server/tests/listing_reads_inodes_together.rs:44-130`; the HTTP
  rig in `crates/server/tests/s3_list_objects.rs:79-130`; the windowed record read `read::read_inodes`
  as `list_container` calls it, `crates/server/src/lib.rs:1325`.
- **Prior-art check (triage cycles):** by path. Merged: #1349 (record reads through `get_many`), whose
  description lists exactly this remainder. No open PR touches these files, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## Traps found at Plan

- **The resume point of a common prefix.** Today the v2 token after a common prefix holds the *last raw
  key of the group* (`listing.rs`, `next_key`), which can only be known by reading the whole group. The
  token is opaque to clients, so its payload may change, but a token must never list the group again,
  and v1 `NextMarker` must stay the common prefix itself. A token issued before this change must still work.
- **Cursor bytes.** `scan_page`'s `after` is exclusive, and it may be a key that does not exist (contract
  clause 2). Keys compare as raw bytes.
- **`IsTruncated` must be exact.** It says that a further *listable* entry exists, so the look-ahead has
  to skip names with no published record. In a bucket with a long run of such names this costs as many
  reads as the run is long. That is accepted: a page that stops early would have to guess `IsTruncated`.
- **A damaged record is seen by fewer requests.** Today any entry or record in the bucket that does not
  decode fails every listing of it (`crates/server/src/lib.rs:1305`, `:1325`), before the prefix is applied. After this, only a
  request that reads it fails. That is a decided change. Do not read more than the page needs to keep the
  old behaviour, and never turn a damaged record that was read into a missing key. The seam's doc comment
  says so.
- **A page is no longer one consistent cut.** That is allowed: `scan_page` promises that a key present
  throughout the walk is returned exactly once (clause 4), and nothing in S3 asks for more.

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): both findings hold; brief revised. (1) The fixed bound now holds for buckets of published objects.
Names that cannot be listed cost one read each, the answers stay exact, and (e) has the long-run and the
unlistable-group cases. (2) "Answers what it answers today" now covers listings that succeed today. The
brief says where a damaged record still fails the request and where it is no longer seen, and (f) tests
both. **For the human at sign-off:** a damaged record outside the requested range no longer shows up in
that listing.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct the group-token upper bound — reusing a token without its delimiter re-lists a consumed valid Unicode key, violating resume compatibility; `crates/gateway-s3/src/listing.rs:113`, `reviewer-adversarial.log:10`.; T5 Judgment — Strengthen the HTTP completeness assertion — it accepts a 100-byte body declared as 1,000 bytes, so it cannot establish the claimed wire-integrity property; `crates/server/tests/listing_page_reads_are_bounded.rs:294`, `reviewer-adversarial.log:4`.; `crates/server/src/container_listing.rs:116`: **no test covers the rule that grows windows over small groups.** I replaced `(found * per_entry)` with plain `per_entry`. All of `listing_page_reads_are_bounded`, `listing_reads_inodes_together` and `s3_list_objects` still passed (11, 5 and 24 tests). That rule is all that keeps small directories at 27 to 105 calls. The new test counts calls, but asserts on them only for the unlistable run (`crates/server/tests/listing_page_reads_are_bounded.rs:401`). Add a call bound to a `delimiter` page over small groups. `cargo mutants` does not generate this mutant, so the pending C5 row will not show it.; `crates/gateway-s3/src/listing.rs:113`: Appending `char::MAX` does not put the continuation token past every key in the consumed group. With keys `c/1`, `c/\u{10FFFF}z`, and `d`, a one-entry delimiter page returns `c/`; resuming its token with `prefix=c/` and no delimiter returns `c/\u{10FFFF}z` again. The previous last-key token returned no keys. Represent an exhausted group explicitly and add this case to the existing test that changes listing parameters between pages.; `crates/server/tests/listing_page_reads_are_bounded.rs:294`: The response-length assertion uses substring matching: a 69-byte body passes a declared `content-length: 690`. A complete-looking XML prefix can therefore pass the listing assertions despite an incomplete HTTP response. Parse the Content-Length header value and compare its numeric value exactly with the received byte count.; `crates/server/tests/listing_page_reads_are_bounded.rs:202`: Discarding the server's JoinHandle detaches it. Dropping `World` leaves its listener, gateway, and in-memory metadata alive until the test runtime shuts down, so successive worlds retain resources and violate the rubric's abort-on-drop requirement. Retain the handle and abort it on drop, following the existing fixture pattern at `crates/server/tests/multipart_gateway_seam.rs:289`.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Make consumed-group isolation hold for raw metadata names — `a/\xFFx` sorts past the cursor and causes HTTP 500 after `a/1` has settled the group; add coverage for both initial and resumed listings; `crates/server/src/container_listing.rs:139`, `crates/gateway-core/src/lib.rs:793`, `reviewer-adversarial.log:9`.; T4 Contribution — Confirm prior art by affected path across merged and closed/rejected work — the brief asserts that check, but the supplied target has only one synthetic commit and no remote, so it cannot substantiate the history claim; `brief.md:86`, `reviewer-grounding.log:7`.; `crates/server/src/container_listing.rs:138`: **a delimiter listing that answered 200 before the patch now answers 500.** This confirms the blocking T4 finding, and it is a regression, not only a broken doc promise. Bucket: `a`, `b/1`, `c`, plus an entry with the raw name `b/\xFFx`. For `GET ?list-type=2&delimiter=/`, the base answers 200 with `a`, `c` and the prefix `b/`; the patch answers `500 InternalError`. `past_group` ends the cursor at `b/\xFF`, and `b/\xFFx` sorts after that. So the walk meets a name of a group it has already listed and fails at the UTF-8 check (`:84`). `b/\xFF` and `b/\x80` in the same place answer 200, so the outcome depends on which byte is damaged. That contradicts the seam doc, which says a page that lists its group by an earlier name does not fail. The doc comment at `:134` ("past every name of `group`") is false for such names. One fix: skip raw keys that start with the listed group's bytes before decoding them, both within a window and after a resume. The existing test plants only `b\xFF` and never sends a `delimiter` (`crates/server/tests/listing_page_reads_are_bounded.rs:783`), so it cannot catch this.; `crates/server/src/container_listing.rs:139`: **[P2] The group cursor does not pass every raw name in the group.** A malformed name such as `a/\xFFx` sorts after the synthetic `a/\xFF` cursor. After a published `a/1` establishes the `a/` common prefix, that malformed name survives the skip at line 79 and fails UTF-8 decoding at line 84, producing `500 InternalError` for damage in an already-consumed group. This violates the new damage-isolation contract. Advance past the full raw-byte prefix range while preserving its first neighboring key (such as `a0`), and extend `crates/server/tests/listing_page_reads_are_bounded.rs:783` to cover damage inside a consumed group. This is the single defect reported twice by the frozen T4 review gate.; `crates/server/src/container_listing.rs:191`: **[P3] Reuse the admissible records from an oversized-read error.** The new recovery branch issues another `get_many` for every id before the first oversized record, although `ValueCeilingExceeded.admissible` already contains the other present records from that same read (`crates/traits/src/lib.rs:786`). This needlessly repeats up to 999 record reads and adds a serial backend round trip. Decode and associate the carried rows with the requested ids, retaining absent positions and per-record errors, preferably in the shared inode-reading helper.; `crates/server/src/container_listing.rs:74`: removing the whole-bucket `SCAN_CAP` also removes the aggregate work ceiling for a single listing. Missing or unpublished records advance the cursor without filling the page, so the loop can issue arbitrarily many successful metadata calls; the 1,000-row limit bounds each window only. The caller awaits the entire walk without a deadline (`crates/gateway-s3/src/listing.rs:232`, `crates/gateway-s3/src/lib.rs:500`). A signed request against a sufficiently long run of unlistable names can therefore occupy the gateway and consume metadata work without an overall service budget. Add a deadline spanning the complete listing and return an error when it expires. The brief permits work proportional to unlistable names; failing on deadline exhaustion preserves exact answers for successful requests. Add a regression asserting that many individually successful windows cannot keep extending that deadline: the current timeout is only in the test client (`crates/server/tests/listing_page_reads_are_bounded.rs:229`). Threat model: §14.2 access-layer boundary, §14.4 Denial of service / per-tenant fairness, and §14.6 abuse-case regression principle.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Make late completion fail as the page contract requires — the actual source accepts success at 61 seconds despite its 60-second bound; `crates/server/src/container_listing.rs:63`, `reviewer-deadline.log:72`.; T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's history claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:1`, `reviewer-grounding.log:6`.; T5 Judgment — Cover completion inside the final synchronous window — the current deadline regression exercises a long walk but misses the confirmed late-success case; `crates/server/tests/listing_page_reads_are_bounded.rs:945`, `reviewer-deadline.log:79`.; `crates/server/src/container_listing.rs:152`: **a `delimiter` page over groups of 8 or more keys makes about 2,000 store calls, one after the other, and the test stops at 7.** The next window is `found * 8` names. When a group fills the window, `found` is 1, so the window never grows. Every prefix then costs its own `scan_page` and `get_many`.; `crates/server/src/container_listing.rs:63`: **the blocking T4 finding is real, but its impact is small.** `tokio::time::timeout` polls the listing before it checks the timer. I gave a one-key bucket a store whose reads each hold the thread for 21 s: the request answered `200` after 63 s.; `crates/server/src/container_listing.rs:63`: A listing can succeed after its 60-second deadline. Tokio polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking the clock. A final synchronous metadata window can therefore cross `PAGE_BOUND` and return success; the yield at `crates/server/src/container_listing.rs:157` only helps unfinished walks. Capture one monotonic deadline and check it before accepting success. Extend the paused-clock regression at `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a final non-suspending window that finishes past the deadline: its current long-run cases expire between windows and miss this branch. This consolidates the three duplicate findings in the frozen T4 review log.; `crates/server/src/container_listing.rs:63`: **Reject listing success after the page deadline.** Tokio's timeout polls the wrapped future before its timer, and `Ok(answer)` is accepted without checking elapsed time. A final synchronous metadata window can cross the 60-second budget and return through `crates/server/src/container_listing.rs:129` or `crates/server/src/container_listing.rs:148` before reaching the cooperative yield. Production redb reads are synchronous (`crates/metadata-redb/src/lib.rs:221`). Consequently, an over-budget listing can answer success, contrary to **§14.5 “One S3 listing request…”** and **§14.7 “Endless object listing”**, which require an error. Capture one absolute monotonic deadline and check it before accepting success. Extend `crates/server/tests/listing_page_reads_are_bounded.rs:945` with a paused-clock case where the final non-yielding window crosses that deadline; expect `500 InternalError`, not a listing. The existing long-run cases exercise expiry between windows and miss this terminal case. The frozen `gate-logs/T4-batch-review.log` independently reports the same defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — C5 Causal adequacy — Preserve the store error when admissible rows name unrequested keys — the current conversion can silently report a requested record absent despite its documented error contract; `crates/core/src/metadata/stored_value.rs:186`, `crates/core/src/metadata/stored_value.rs:199`, `reviewer-refusal.log:5`.; T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the available history is one synthetic commit with no remote, so the brief's claim cannot be independently established; `brief.md:86`, `reviewer-grounding.log:4`, `reviewer-grounding.log:9`.; `crates/core/src/metadata/stored_value.rs:199`: **the blocking T4 finding is real, but its practical severity is low.** The check looks only at the refusal's `oversized` keys, though the doc at `:186` promises that a refusal naming *any* other key is returned as the store's own error.; `crates/core/src/metadata/stored_value.rs:199`: Validate admissible keys as well as oversized keys before recovering a refused read. For requested `[p:1, p:2]`, a malformed `ValueCeilingExceeded` containing oversized `p:1` and admissible `q:1` passes this check and becomes `Ok([Refused, None])`: the unrelated row disappears and `p:2` is treated as absent. This contradicts the new helper's promise to preserve refusals naming any unrequested key. Check both lists and add this case to the regression at `crates/core/src/metadata/stored_value.rs:439`. This confirms the finding in the frozen T4 review log.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1328/review-
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior art by every affected path across merged and closed/rejected work — the actual path queries expose only one synthetic base commit and no remote, so they cannot substantiate the brief’s history claim; `reviewer-grounding.log:3`, `reviewer-grounding.log:8`, `reviewer-grounding.log:29`, `brief.md:86`.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
