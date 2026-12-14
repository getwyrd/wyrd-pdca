# s3: object verbs answer NoSuchBucket for an absent bucket (511.3)

> Do reads ONLY this file. Third of four children of #511, split along the S3 verbs on
> 2026-12-13; it builds on #1221 (CreateBucket + HeadBucket). **Read first:** ADR-0046 decisions
> 2, 4 and 6 (`docs/design/adr/0046-bucket-model-real-namespace.md`). Line numbers are
> getwyrd/wyrd @ `origin/main` `6a34d54`; re-locate them on your base.

- **Slug:** s3-object-verbs-bucket-existence
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** the object verbs ignore the bucket record. `PUT /nobucket/k` succeeds and creates
  an object in a bucket that does not exist (the commit, `crates/server/src/lib.rs:341-366`,
  carries no bucket precondition); `GET`/`HEAD /nobucket/k` answer `404 NoSuchKey`
  (`crates/gateway-s3/src/object.rs:86`, `:390-396`) instead of `NoSuchBucket`; `DELETE
  /nobucket/k` answers `204`. ADR-0046 decision 4 makes all of these `NoSuchBucket`.
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_existence.rs` passes, served
  in-process as #1221's test is, with buckets created by #1221's CreateBucket. Bucket names are
  ones S3 allows (`photos` exists, `no-bucket` never does). Exact status and exact S3 code on every
  answer that has a body; a HEAD answer is checked by **status and an empty body** (hyper drops a
  HEAD body, `crates/gateway-s3/src/tests.rs:968-971`, so no S3 code is on the wire to check):
  - **(A) Absent bucket.** For a bucket that was never created: `PUT /no-bucket/k` →
    `404 NoSuchBucket` and nothing is written (no dirent, no inode, no committed object under
    `no-bucket/k`, read through the store handle); `GET /no-bucket/k` and a ranged GET →
    `404 NoSuchBucket`; `HEAD /no-bucket/k` → `404`, empty body; `DELETE /no-bucket/k` →
    `404 NoSuchBucket`; `POST /no-bucket?delete` naming keys → `404 NoSuchBucket`.
  - **(B) Existing bucket, unchanged behaviour.** In `photos`: PUT → `200`, GET of an absent key →
    `404 NoSuchKey`, HEAD of an absent key → `404`, empty body, DELETE of an absent key → `204`,
    PUT/GET/DELETE round-trip.
  - **(C) The precondition is on each commit, not only a read before it.** A store wrapper (on the
    base's public `MetadataStore` trait) runs a hook just before a chosen commit; the hook removes
    `bucket:photos` through the store handle. Three commit paths, one sub-leg each, because each
    commits through its own function:
    - **(C1) PUT that creates** (`write::commit_create`, reached at `crates/server/src/lib.rs:356`):
      `PUT /photos/new` → `404 NoSuchBucket`; no dirent, no inode for `photos/new`.
    - **(C2) PUT that overwrites** (`write::commit_overwrite`, `:347`): with `photos/k` already
      written, `PUT /photos/k` with new bytes → `404 NoSuchBucket`; the dirent, the inode and the
      bytes GET would serve are the old object's, and no retirement record for the old generation
      was written.
    - **(C3) DELETE** (`metadata::unlink`, reached at `:777`; its own batch,
      `crates/core/src/metadata/ops.rs:168-200`): with `photos/k` written, `DELETE /photos/k` →
      `404 NoSuchBucket`; the dirent and inode are unchanged and no grace record or retirement
      obligation for it was written.
    An implementation that reads the record first and commits without `require` on its bytes in
    the same batch fails the sub-leg for that path.
  - **(D) Every existing suite still passes,** migrated: HTTP-level tests that write objects
    without a bucket record create one (through CreateBucket or a raw seed), and no assertion is
    weakened.
- **Falsifiability:** assertion-red, in-process, on a base carrying #1221: on the base PUT into an
  absent bucket answers `200`, GET answers `NoSuchKey`, DELETE `204`, so (A) and (C1)–(C3) fail by
  assertion ((A)'s HEAD case is the same `404` on the base; it is there so the change cannot turn
  it into something else). (B) is a regression guard, green on the base. The test uses only #1221's CreateBucket and existing helpers, never a symbol this
  child adds. The C4 verify gate classifies the new file as an added test in crate `crates/server`.
  Record the base commit, #1221's commit on it, and the RED counts in `build-notes.md`.
- **Invariant to restore:** no object exists, or is ever written or deleted, under a bucket whose
  record is absent: every committing object write and delete carries `require` on the exact
  marker bytes in its own commit, and every read names a missing bucket as missing (ADR-0046
  decision 4, with decision 2's immutability making the exact-bytes precondition sound).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1221
- **Conflicts with:** 1222
- **Ordering note:** after #1221, because enforcing existence before a client can create a bucket
  over S3 would make the gateway unusable; shares `crates/gateway-s3/src/dispatch.rs` and the server
  `Gateway` with #1222. #1224 builds on this child's precondition site. Plan-cap override
  recorded on the parent's split proposal. DST follow-up of #511 (owner of the deferred seeded
  Tier-0 DST in Scope): #1226.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:** the S3 object verbs reached through the `ObjectGateway` seam — streaming PUT, GET
  (whole and ranged), HEAD, DeleteObject, and the per-key deletes of bulk `POST ?delete`
  (`crates/gateway-s3/src/bulk_delete.rs:254`) — honour the bucket record as the invariant says.
  How the bucket reaches the commit is Do's call, under one constraint: `ObjectGateway` stays free
  of S3 vocabulary (ADR-0046 decision 6). The flat `{bucket}/{key}` encoding is already a
  composition-root detail (`list_container` builds its scan prefix from it,
  `crates/server/src/lib.rs:836`). **One bucket precondition, not a second copy:** the object
  write and delete commits take their bucket precondition from the same composition multipart
  Create uses — move `require_bucket` out of `crates/core/src/multipart/create.rs:700-706` to
  where every caller reaches it, keeping its `// deferred: #511` marker on the moved helper.
  **Multipart Complete's flip is the fourth caller:** it pins the bucket by hand
  (`.require(bucket_key.to_vec(), fence.bucket_marker.clone())`,
  `crates/core/src/multipart/complete.rs:1925-1926`); route it through the moved helper too, with
  no change in behaviour (the same `require` on the same bytes; every existing Complete test
  stays green unchanged). Then #1224 adds the deletion fence in exactly one place and it covers
  object PUT, DeleteObject, multipart Create and Complete's flip. **Test migration without more copies:**
  migrate the existing HTTP-level tests that write objects without a record (in
  `crates/server/tests`, `crates/gateway-s3/src/tests*`, `crates/validate/tests`; `crates/dst`
  does not reach the S3 surface) by creating the bucket through #1221's CreateBucket over HTTP,
  never by adding another raw `bucket:{name}` writer. Where a migrated file already carries one of
  the eleven existing raw seed helpers (e.g. `crates/server/tests/s3_list_objects.rs:78-88`, the
  `s3_multipart_*.rs` files, `crates/validate/tests/smoke_loopback.rs:186-190`), replace it with
  CreateBucket where the file serves the gateway over HTTP; keep it only where the store is seeded
  before the gateway exists, and say which in `build-notes.md`. **Deferred (marker required):**
  seeded Tier-0 DST of the object paths' new bucket precondition (`AGENTS.md:203-205`,
  *Test fidelity*); the server composition root is not a `crates/dst` dependency, so this slice
  covers it with (C)'s Tokio legs only. Owner: #1226. Put `// deferred: #1226 — seeded Tier-0 DST of the bucket precondition` at the
  moved helper. Never weaken an assertion. Do not
  add a new shared test helper crate-wide: a new test file importing a helper this patch adds would
  fail to build on the base and turn the RED leg into a build error. Capability matrix rows only if
  an object row's cited answer changes. / out of scope:
  the deletion fence and DeleteBucket (#1224); multipart verb behaviour (they already pin the
  record; only the helper moves, and Complete's pin is routed through it unchanged); the inherent buffered `Gateway::put_object`
  (`crates/server/src/lib.rs:284`, used by the CLI demo and tests, not by the S3 front door) and
  the CLI's non-S3 cluster put; backfilling markers on existing deployments (ADR-0046: dev clusters
  backfill or reset).
- **Repro instruction:** on a base with #1221, serve the gateway with no bucket created and send
  `PUT /no-bucket/k` (answers `200`), then `GET /no-bucket/k` (`200`, the object exists in a bucket
  that does not), `GET /other-bucket/k` (`404 NoSuchKey`, expected `NoSuchBucket`).
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_existence.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsite for the precondition: multipart Create's `require_bucket`
  (`crates/core/src/multipart/create.rs:700-706`) — `require` on the exact marker bytes read,
  added to the same batch as the write. Peer for the existence read: `list_container`
  (`crates/server/src/lib.rs:818-830`). Peer for (C)'s pre-commit hook: the store wrapper `Watched`
  (`crates/server/tests/s3_multipart_sessions.rs:352`); `serve_s3` is generic over the store
  (`crates/server/src/cli/s3_role.rs:437-447`).
- **Prior-art check (triage cycles):** see the parent brief.
- **Disposition hint:** likely-fix

Plan-review response: all three findings accepted and the brief revised (2026-12-13). (1) HEAD
answers are now checked by status and an empty body, since hyper drops HEAD bodies; GET carries
the exact-code check. (2) (C) now has one forced-interleaving sub-leg per commit path — PUT
create, PUT overwrite and DELETE — each asserting nothing changed. (3) Scope now routes multipart
Complete's hand-written bucket pin through the moved helper, behaviour unchanged, so #1224's
"one place" claim holds. Also: bucket names S3 allows, and the seeded Tier-0 DST deferred with a
marker to #1226.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Obtain a complete successful CI verdict: independent regression and four-crate suites pass, but the frozen full gate timed out before completing tests, deny and conformance; this is incomplete evidence, not a confirmed patch defect; `reviewer-green.log:18`, `reviewer-suites.log:2504`, `gate-logs/C4-ci.log:7`.; T4 Contribution — Supply the affected-path merged and closed/rejected prior-art check: all 60 paths were inspected, but this target contains only one synthetic base commit and no remote; the referenced parent brief is absent, so earlier dispositions cannot be reconciled; `reviewer-prior-art.log:1`, `brief.md:117`.; T5 Judgment — Bound the new CreateBucket setup waits and finish the required HTTP migrations: setup can hang a test job, and direct fixture calls omit the promised wire path; `crates/validate/tests/s3_client_roundtrip.rs:380`, `crates/server/tests/s3_list_objects.rs:99`, `crates/server/tests/s3_gateway_cluster.rs:179`, `crates/server/tests/consistency_observable.rs:65`.; **Bulk delete and single-object verbs now check different buckets when the bucket name contains `%2F`.** The bulk pre-check reads the bucket named in the URL (`crates/gateway-s3/src/bulk_delete.rs:252`, `head_container(bucket)`). The object verbs read the key's first segment (`crates/server/src/lib.rs:397-399`, `key.split_once('/')`). Only PUT refuses a decoded `/` in the bucket (`crates/gateway-s3/src/dispatch.rs:269`). Concrete case, run in scratch with `photos` created and `photos/sub/k` stored:; `crates/validate/tests/s3_client_roundtrip.rs:380`: The new CreateBucket helper awaits `TcpStream::connect` and `write_all` before entering its `STALL` timeout. A stall in either step bypasses the intended setup deadline, contrary to the bounded-external-await rubric. Bound the whole exchange, or reuse this file's existing deadline-configured `client(addr)` with `Probe::CreateBucket` to avoid duplicating signing, transport and response handling. Confirmed against the source and `gate-logs/T4-batch-review.log`.; `crates/server/tests/s3_list_objects.rs:103` and `crates/server/tests/s3_gateway_cluster.rs:183`: The newly added SDK CreateBucket requests have no enclosing timeout; their client builders disable stalled-stream protection and configure no operation deadline. A stalled response can therefore hang fixture setup instead of failing within a test budget. Wrap these sends in a finite timeout or configure explicit operation deadlines. These are the new calls identified in `gate-logs/T4-batch-review.log`, not a request to repair unrelated existing awaits.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct the exhausted-retry classification and cover that boundary — deleting the bucket before the eighth unlink commit returns 409 OperationAborted instead of required 404 NoSuchBucket; `crates/server/src/lib.rs:840`, `crates/server/src/lib.rs:860`, `reviewer-delete-retry.log:16`.; `crates/server/src/lib.rs:834-865`: when a DELETE's bucket record is removed just before its **last** retry, the answer is `409 OperationAborted`, not `404 NoSuchBucket`. I reproduced this in scratch with a store wrapper. It answers `Conflict` to the first 7 unlink commits (standing in for racing overwrites) and removes `bucket:photos` just before the 8th. Result: `delete_object("photos/k")` made 8 attempts and returned `GatewayError::Conflict`. The object was kept, so only the answer is wrong. The comment at `:835-838` ("answers it on the next attempt's read") is false for the last attempt. Fix: after the loop, read `self.container(key)` and return `NoSuchContainer` if the record is gone, as `commit_written` already does at `:384`. This is the T4 blocker in `gate-logs/T4-batch-review.log`, and I confirm it is real. No production path removes a bucket record until #1224, so it cannot happen today. It becomes reachable then, and the gate blocks on it now.; `crates/server/src/lib.rs:791`: no test fails if HEAD's bucket read is removed. In a scratch mutant with that line removed, all 7 tests in `s3_bucket_existence.rs` still pass, and so does every other `wyrd-server` and `wyrd-gateway-s3` test target. The HEAD legs (`crates/server/tests/s3_bucket_existence.rs:643`, `:869`) check only `404` plus an empty body, and a missing key gives that answer too. So "HEAD names a missing bucket as missing" can break while the suite stays green: the rubric's *Absent or unsupported entries* class. The C4 diff-coverage gate counts the line as executed, but nothing asserts on it. A seam-level assertion that uses only base symbols catches it: build a `Gateway` and assert `head_object("no-bucket/k").await.is_err()`. That is red on the base, which answers `Ok(None)`. My scratch probe of exactly this went red under the mutant and green on the patch. The C5 mutants gate, deferred to the settled round, would probably flag it too.; `crates/server/src/lib.rs:840`: **DELETE misclassifies bucket disappearance on its final retry.** After seven unlink conflicts, removing the bucket immediately before the eighth commit makes its new bucket precondition fail. If the dirent remains, the loop exits and returns `GatewayError::Conflict` at `crates/server/src/lib.rs:865`, producing `409 OperationAborted` instead of `404 NoSuchBucket`. Bucket classification currently depends on a next iteration that never runs. Recheck the bucket after the final conflict, following the PUT path's post-conflict classification at `crates/server/src/lib.rs:384`. Add a regression that forces seven earlier conflicts and removes the bucket before the eighth commit, asserting `NoSuchBucket` and unchanged object/retirement records; the current hook at `crates/server/tests/s3_bucket_existence.rs:825` only exercises removal before the first matching commit. Confirmed by source inspection and consistent with the frozen T4 review evidence.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1223/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Supply or reconcile the affected-path merged and closed/rejected prior-art check — all 61 paths were queried, but this snapshot has one synthetic commit, no remote, and no parent brief, so previous dispositions cannot be established; `reviewer-prior-art.log:1`, `reviewer-prior-art.log:195`, `brief.md:117`.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — mutants-in-diff: PARTIAL — budget of 1800s reached; 28 of 43 mutants reported, 4 missed. The nightly full sweep covers t
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Accept the live-FDB fixture coverage gap or require its privileged run — the changed setup compiles, but its three-process topology was not exercised and the configured cluster file is absent; `crates/server/tests/consistency_run_fdb.rs:74`, `reviewer-feature-check.log:182`, `reviewer-fdb-doctor.log:4`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Accept the unexercised live-FDB fixture migration or require its privileged run — the configured cluster file is absent, so successful feature compilation and loopback tests do not establish three-process behavior; `reviewer-fdb-doctor.log:4`, `reviewer-features.log:182`, `crates/server/tests/consistency_run_fdb.rs:74`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
