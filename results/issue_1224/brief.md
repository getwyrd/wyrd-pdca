# s3: DeleteBucket, behind a deletion fence every bucket write honours (511.4)

> Do reads ONLY this file. Last of four children of #511 (split 2026-12-13); it builds on #1223
> (object verbs require the bucket record). **This is a re-plan (plan round 2) after three
> builds.** The last build's fence protocol was sound (31 tests red→green, mutants caught), but it
> broke ADR-0046 in two places, and no code round could clear that: it added a per-creation
> `incarnation` **field to the bucket record** (decision 2: the record is "bucket name and
> creation time, nothing else"), and a `DELETE` **took over a fence of any age, so a second
> DELETE broke into a live first one at once** (decision 5: an overlapping delete's acquisition
> conflicts; only a fence "orphaned by a crash" is taken over). ADR-0046 is `status: Accepted` and
> frozen, so this brief keeps to it. The store cannot tell a crashed holder from a stalled one, so
> this brief reads "orphaned" as **expired**: a fence older than a take-over window sized for
> liveness is orphaned, as the reaper reads a stale `Completing` fence
> (`crates/custodian/src/reaper.rs:304-310`). Safety never rests on that guess: the take-over is a
> compare-and-set on the fence's exact bytes, which "atomically invalidates the previous owner's
> remaining steps" (decision 5), so a live holder that crosses the window loses its delete, never
> the bucket's contents (E).
> **Read first:** ADR-0046 decisions 2, 4 and 5 and its first [OPEN] item
> (`docs/design/adr/0046-bucket-model-real-namespace.md:73-79`, `:88-121`, `:158-160`). Line
> numbers are getwyrd/wyrd @ `ee3a011` (the integration branch carrying #1221, #1222 and #1223);
> re-locate them on your base.

- **Slug:** s3-delete-bucket-fence
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** `DELETE /{bucket}` answers `400 InvalidRequest` (`crates/gateway-s3/src/dispatch.rs:192-199`),
  so `aws s3 rb` fails, and no deletion fence exists: `require_bucket` records the gap with a
  `// deferred: #511` marker (`crates/core/src/metadata.rs:110-117`). A delete built as
  scan-then-commit would strand an object written between the emptiness scan and the record's
  removal (ADR-0046 decision 5). And once a bucket can be deleted, its name can be created again:
  the record holds only name and creation time (`crates/core/src/metadata.rs:93-102`, written at
  `crates/server/src/lib.rs:896-917`), so a creation in the same millisecond, or after a clock step
  back, writes the deleted bucket's exact bytes, and a writer that pinned the deleted bucket would
  then land in the new one.
- **Success criterion:** the NEW file `crates/server/tests/s3_bucket_delete.rs` passes, served
  in-process as #1221's `crates/server/tests/s3_bucket_create_head.rs` is. Bucket names are ones
  S3 allows (`photos`; `no-bucket` never exists). Exact status and exact S3 code on every answer
  with a body; a HEAD answer by status and an empty body.
  - **(A) Empty bucket.** `DELETE /photos` on an empty bucket → `204`; afterwards `HEAD /photos`
    → `404`, `PUT /photos/k` → `404 NoSuchBucket`, and the store holds no `bucket:photos` record,
    no fence, and no other key this slice keys by the bucket's name. `PUT /photos` then creates it
    again (`200`). The re-created record's bytes are exactly `{"name":…,"created_millis":…}`: the
    record's shape does not change.
  - **(B) Not empty.** With one object in `photos`: `DELETE /photos` → `409 BucketNotEmpty`; the
    record and every key this slice keys by the name are unchanged, no fence remains, and
    `PUT /photos/k2` then succeeds. The same with an `Open` multipart session and no object, and
    with a `Completing` one: `409 BucketNotEmpty`. A bucket is judged by its own objects and
    uploads only: an object and an `Open` upload in `photos-archive` do not keep `photos`.
  - **(C) Absent, and requests that are not DeleteBucket.** `DELETE /no-bucket` → `404 NoSuchBucket`,
    and so does a `DELETE` of a name S3's rules forbid that has no record (no naming rule applies,
    as for HeadBucket, `crates/gateway-s3/src/bucket.rs:401-404`). A `DELETE /photos` carrying a
    query key other than `x-id` (`?policy`, `?cors`, `?tagging`, an unknown one) is not
    DeleteBucket: it keeps its refusal and `photos` is unchanged. A `DELETE /photos` whose body is
    torn, past a fixed bound (CreateBucket's is 4,096 bytes), fails its signed payload digest, or (as `aws-chunked`) fails its
    framing or a chunk signature is refused as CreateBucket refuses such a body, with the record
    unchanged and no fence written.
  - **(D) No write slips into a bucket being deleted — both orders.** The writers are object PUT,
    DeleteObject, multipart Create, multipart Complete of a session opened before the delete, the
    buffered `Gateway::put_object`, and `wyrd put` against the same store, all naming `photos/…`.
    `wyrd put` has two compositions and the race legs drive both: `cluster_store_put`
    (`crates/server/src/cli/store.rs:387`, with `--endpoints`) and the local path, which is the
    private `local_store_put` (`crates/server/src/cli/put_get.rs:99-120`, without `--endpoints`,
    over redb, TiKV or FDB metadata) and so is driven by calling `wyrd_core::write::write_new_object`
    with the arguments it passes (`put_get.rs:109`); both reach that one function
    (`crates/core/src/write.rs:374`). Every S3 write refused here answers `404 NoSuchBucket`
    (ADR-0046 decisions 4 and 5) and **publishes or removes nothing**; the buffered PUT and both
    `wyrd put` compositions, called directly, return an error (or a non-`Committed` outcome) and
    publish or remove nothing. "Publishes or removes nothing" means: no dirent, inode or object
    under `photos/` is created, changed or removed, no session is created or flipped to
    `Completed`, and the bucket record, the per-creation key and the fence are as the delete left
    them. What a refused write's existing failure path already leaves is allowed, not forbidden:
    the lease intent of bytes it wrote, left for the sweep (`crates/core/src/write.rs:371-372`),
    the `meta:next_inode` counter `wyrd put` advances before it writes (`alloc_inode`,
    `crates/server/src/cli/store.rs:395`),
    and a Complete's session release (D2).
    - **(D1) Delete first.** With the delete held after its fence lands and before it removes the
      record (a hook in a wrapper over the store): each writer is refused. Resumed, the delete
      answers what (A) or (B) says for what `photos` held when it checked emptiness, and after a
      `409` the same writes succeed.
    - **(D2) Writer first.** Each writer is held **after its reads and before its own publishing or
      removing commit**; the delete then takes the fence and is held; the writer is resumed. Its
      commit must not land: it publishes or removes nothing (as defined above), and Create writes
      no session. A Complete held just before its flip loses the flip and is classified by the
      lost-flip re-read (`crates/core/src/multipart/complete.rs:1752-1761`) as a fenced bucket —
      `404 NoSuchBucket`, no object published, the session not `Completed`. That path releases the
      session fence as it does today for a missing bucket (`end_publication`, `:1761`, `:1791-1802`;
      `release_batch`, `:1330-1344`), and the test asserts that release, not an unchanged store:
      the session is back at `Open` with the epoch the release writes, and, when the Complete had
      written segments, its attempt's `retire:records:` obligation exists. A buffered or `wyrd put`
      write (each composition) to a name that had **no** bucket when it read never lands under a
      bucket created and then fenced under it. A writer that only *reads* the fence before committing passes (D1) and fails (D2); that
      is what (D2) is for.
    - The multipart legs serve the gateway with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`
      (`crates/gateway-s3/src/lib.rs:149`), every start in the file under one file-local lock held
      across `set_var` and the start, as the existing `crates/server/tests/s3_multipart_*.rs` do.
  - **(E) One delete at a time; only a crash-orphaned fence changes hands (decision 5).**
    - Two concurrent `DELETE /photos` on an empty bucket: exactly one `204`; the other
      `409 OperationAborted` (it found the live fence) or `404 NoSuchBucket` (the first had
      finished). Eight racing deletes: exactly one `204`.
    - With a delete held after its fence lands, a second `DELETE /photos` →
      `409 OperationAborted`, and the fence's bytes and the record are unchanged; the first,
      resumed, completes as (A) or (B) says.
    - A fence **older than the take-over window** (the test writes one with an old stamp, in the
      fence's own encoding, spelled out in the test) is taken over by a later `DELETE /photos`,
      which then answers as (A) or (B) says. **A live delete that crosses the window loses it.**
      Hold a delete after its fence lands, age that fence past the window (rewrite its stamp to an
      old one in the fence's own encoding; its bytes change, as a take-over's would), and let a
      second `DELETE /photos` take it over and finish. The first, resumed, finds every later step
      refused: it removes and releases nothing, never answers `204`, and answers
      `409 OperationAborted`; the bucket is as the second delete left it. Ownership expires, so
      this is the expected result whatever made a live holder cross the window (a stall, a forward
      step of the wall clock): it costs that delete its answer, never a stranded object. The
      container seam's doc states this answer (last round's doc and code disagreed).
    - A fence stamped **ahead** of the clock is not taken over (`409 OperationAborted`); a fence
      whose bytes do not decode answers `500 InternalError` and stays as it is (ADR-0045).
    - A client that hangs up after the fence lands does not stop the delete: the fence is gone
      afterwards, and the bucket removed or kept as (A) or (B) says.
    - A delete that fails part-way (a store error, or a commit whose outcome the store cannot
      report, after the fence lands) leaves no fence it could still remove. A session record the
      delete cannot decode fails it with `500 InternalError`, the record kept and no fence left,
      never skipped.
  - **(F) Terminal uploads outlive the bucket, and say so.** In `photos`, open an upload, stage a
    non-empty part, abort it (the session is `Aborting`, holding staged bytes and an admission slot
    until the reaper's terminal delete, `crates/core/src/multipart/abort.rs:8-17`), no object:
    `DELETE /photos` → `204` (only `Open` and `Completing` sessions block it). **Before the reaper
    runs**, an Abort replay of that upload → `404 NoSuchBucket`. Then run the multipart reaper in
    process (as leg L of `crates/server/tests/multipart_reaper_tombstone.rs:841` does): the staged
    bytes' retirement drains, the session record is deleted and `mpuctl`'s count drops by exactly
    one, with no bucket record present. Re-create `photos`: `GET /photos?uploads` lists nothing and
    the old upload id answers `404 NoSuchUpload`. The same for a `Completed` session whose object
    was then deleted: before the reaper, a Complete replay with the identical part list →
    `404 NoSuchBucket` (today `200`); after its tombstone window
    (`crates/custodian/src/reaper.rs:295`), the reaper ends it as above.
  - **(G) A re-created bucket never revives an old writer's pin.** Hold an object PUT, a multipart
    Create, a buffered PUT and both `wyrd put` compositions after their reads and before their commits; delete
    `photos` and create it again; then overwrite the new `bucket:photos` record with the deleted
    record's exact bytes (two creations in one millisecond, or across a clock step back). Resumed,
    none lands: the PUT answers `409 OperationAborted` (#1223's answer for a bucket re-created under
    a write, `docs/design/architecture/06-runtime-view.md:100`), multipart Create
    `409 OperationAborted` or `404 NoSuchBucket`, the buffered PUT and both `wyrd put`
    compositions (D) return an error or a non-`Committed` outcome, and none publishes anything
    (as (D) defines it). A DeleteObject whose first
    attempt read the deleted bucket and lost its commit never removes an object of the bucket
    created again: the replacement object survives and the DELETE answers `404 NoSuchBucket`.
- **Falsifiability:** assertion-red, in-process, on the integration base carrying #1223
  (`ee3a011`): `DELETE /{bucket}` answers `400` (`dispatch.rs:192-199`), so every leg fails by
  assertion — (A)–(C), (E), (F) and (G) need the delete to answer as stated, (D1)/(D2) need a
  delete and a fence. The test drives the races with a wrapper over the store on the base's public
  `MetadataStore` trait and plants raw bytes, never calling a symbol this child adds, so RED is
  never a build error. The C4 verify gate classifies the new file as an added test in crate
  `crates/server` (as it did for all three earlier builds). The local `wyrd put` legs call
  `wyrd_core::write::write_new_object`, public on the base and already called by
  `crates/server/tests/read_path.rs:43`, so they too go red by assertion. Beyond the base, Do
  demonstrates four negations and records each in `build-notes.md`: (1) drop the fence's absence
  from the object PUT's commit, keep a read of it — (D2) fails, (D1) passes; (2) leave the
  per-creation identity out of the writers' pin — (G) fails; (3) take over a fence younger than
  the window — (E)'s live-fence leg fails; (4) pin `cluster_store_put` alone, leaving
  `write_new_object`'s commit unpinned — the local `wyrd put` legs of (D2) and (G) fail. Record the base commit and the RED counts in `build-notes.md`.
- **Invariant to restore:** once a delete holds a bucket, no object or upload can be published or
  removed in it until that delete releases it; only the fence's holder can remove the bucket or
  release the fence; a fence changes holder only once it has expired (older than the take-over
  window on the clock that stamped it), and a holder that has lost its fence can complete none of
  its remaining steps, whether it crashed or is still running; a write pinned to one creation of a bucket never lands in, or removes from, a later
  creation of the same name; and the bucket record itself stays name and creation time, never
  rewritten (ADR-0046 decisions 2, 4 and 5). Every write that pins the bucket carries all of this
  in its own commit, never in a read before it (the store contract,
  `crates/traits/src/lib.rs:1262-1269`), so the property holds over every writer, not one module.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1223
- **Conflicts with:** 1222
- **Ordering note:** last of #511's chain: the fence and the per-creation identity sit in the
  bucket precondition #1223 threads through the object write paths. Shares the bucket route in
  `crates/gateway-s3/src/dispatch.rs`, `crates/validate/src/matrix.rs`,
  `crates/validate/tests/capability_matrix.rs` and `crates/validate/tests/s3_client_smoke_verbs.rs`
  with #1222, so the two never share a wave. Plan-cap: this is a repair of a brief already in the
  flow (plan round 2), not new intake; alpha was at 6/6 on 2026-12-15, so no split was proposed.
  Follow-ups this slice defers to: #1226 (seeded Tier-0 DST), #1234 (an upload replayed into a
  re-created bucket), #1235 (clearing a crash-orphaned fence on a non-empty bucket).
- **Surfaces:** data
- **Difficulty:** high
- **Size budget:** accepted — the delete, the fence, the writers' preconditions, the per-creation
  identity and the matrix row only make sense together (shipping the delete without the writer
  preconditions strands objects; the preconditions alone have no defect or S3-visible test), the
  alpha cap (6/6) rules out a split this round, and the human kept it whole at the 2026-12-15
  re-plan; last build was ~149 KB logic over 15 code files plus 3 docs.
- **Do model:** opus
- **Scope:** DeleteBucket over the container seam (a delete beside #1221's create, in container
  vocabulary, `crates/gateway-core/src/lib.rs:497`) and its composition-root implementation,
  filling in ADR-0046's first [OPEN] item **inside the ADR**, not past it:
  - **The record keeps its shape.** `BucketRecord` stays name and `created_millis`,
    `deny_unknown_fields` (`crates/core/src/metadata.rs:93-102`). What tells one creation of a name
    from the next lives under a key of its own (decision 2: per-bucket state "MUST live under
    separate keys"), written in CreateBucket's own commit (`crates/server/src/lib.rs:896-917`),
    removed with the record, and never repeating between creations whatever the clock does. The
    deletion fence is a key of its own too (decision 5). Neither new key shares the `bucket:`
    prefix ListBuckets scans (`crates/server/src/lib.rs:940`); add each new prefix to
    `no_key_prefix_is_a_prefix_of_another` (`crates/core/tests/multipart_keys.rs:593-611`). A
    bucket record with no per-creation identity (written before this slice, or planted bare by the
    existing core, custodian and DST tests) keeps working unchanged, with no backfill.
  - **Every write that pins the bucket** requires, in its own commit, the record as read, the
    creation it read, and no fence: object PUT and DeleteObject, multipart Create's admission,
    multipart Complete's flip (its validation, `complete.rs:1153`, and the lost-flip re-read,
    `:1752-1760`, read a fenced or re-created bucket as lost), the buffered PUT
    (`crates/server/src/lib.rs:285-310`, pinned to nothing today) and `wyrd put` in both its
    compositions — the pin goes in `write::write_new_object` (`crates/core/src/write.rs:374`,
    whose commit passes no bucket today, `:390`), the one function both call
    (`crates/server/src/cli/store.rs:397` with `--endpoints`, `cli/put_get.rs:109` without), never
    in one caller. The buffered PUT and
    `wyrd put` still write a key as named when its bucket has no record, but such a write lands
    only while the name still has no bucket. DeleteObject keeps the creation its first attempt read
    across its retries (`crates/server/src/lib.rs:830-876` re-reads it per attempt today), so a
    retry never removes from a later creation. Remove the `// deferred: #511` marker
    (`metadata.rs:111-114`).
  - **The delete.** Empty means no object and no **live** (`Open` or `Completing`) session naming
    the bucket. Terminal sessions (`Aborting`, `Completed`) do not block it and may outlive the
    record; their existing retirement still finishes, which (F) pins — the reaper does not read the
    bucket record, so no custodian change is expected, and none beyond what (F) needs is in scope.
    The fence is exclusively held, and every later step requires its exact bytes (decision 5).
    The fence records when it was taken, on the access layer's one wall clock (`now_millis`,
    `crates/server/src/lib.rs:1238`), the clock that also judges its age (ADR-0009, `AGENTS.md`
    "One clock per correctness lifecycle"; say so at the read). A `DELETE` that finds a fence
    younger than a fixed take-over window, or stamped ahead of the clock, answers
    `409 OperationAborted` and changes nothing; one older than the window is taken over by a
    compare-and-set on its exact bytes. This is expiring ownership, and it is this slice's
    reading of decision 5's "orphaned by a crash" (the store cannot tell a crash from a stall);
    the doc and `build-notes.md` say so, and that a holder that outlives the window gets
    `409 OperationAborted` (E). The window is a named constant sized for liveness (a live
    delete is a few commits and one bounded scan), as `W_COMPLETING_MILLIS` is sized
    (`crates/custodian/src/reaper.rs:297-314`). The delete runs on a task of its own that a dropped
    request detaches and never cancels (`crates/server/src/multipart.rs:13-24`). Its request body
    is read whole, bounded, and held to its signature before anything changes. A write refused by a
    standing fence answers `404 NoSuchBucket` (decisions 4 and 5).
  - **Multipart replays.** Complete and Abort answer `404 NoSuchBucket` when the bucket has no
    record (`crates/server/src/multipart.rs:396` and `:434` never read it today), as `list_uploads`
    does (`:729-733`).
  - **The route:** `DELETE /{bucket}` with no query key but `x-id` → DeleteBucket.
  - **Docs.** Do **not** edit ADR-0046 (frozen: `AGENTS.md:61-65`, `:113-118`). Describe the fence,
    the per-creation key, the take-over window and every answer in
    `docs/design/architecture/06-runtime-view.md` beside the bucket verbs (`:100`), naming ADR-0046
    decisions 2 and 5 and this issue, and keep that paragraph's "name and creation time and nothing
    else" true. If anything departs from decision 5's sketch rather than filling it in, say so in
    `build-notes.md` for the human.
  - **Capability matrix and validator tests, as #1221 and #1222 moved theirs**
    (`crates/validate/src/matrix.rs:283-289`): the `DeleteBucket` row (`matrix.rs:338`) becomes
    `Row::not_checked(Op::DeleteBucket, 735, …)`, never `Row::required`; drop the `invalid` helper
    (`:268-277`) if nothing else uses it. Update the exact-row and refusal lists in
    `crates/validate/tests/capability_matrix.rs` (`:325-340`, `:357-362`), and switch the tests that
    use `DeleteBucket` as their example of an unsupported row (`:726`, `:749`, `:777`, `:1091-1108`) to a
    row still unsupported (`CopyObject`). In `crates/validate/tests/s3_client_smoke_verbs.rs` the
    `DeleteBucket` probe case (`:1205-1213`, a name S3 forbids) now expects `404 NoSuchBucket`;
    fix the comment at `:1413` and any row listing that names it. **Retire**
    `crates/validate/tests/smoke_loopback.rs`'s
    `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` (`:3776-3778`) and
    `bucket_probe_answered_2xx` (`:3734`) if nothing else uses it: smoke sends that probe only for
    an `Unsupported` row (`crates/validate/src/smoke.rs:974`). Retire, never weaken; list each
    retired test in `build-notes.md`. No new smoke check (that is #735's).
  - **Deferral markers** (`AGENTS.md:215-218`, "Deferrals are settled"):
    `// deferred: #1226 — seeded Tier-0 DST of the bucket deletion fence` at the fence's
    composition and at DeleteBucket's implementation (the existing #1226 markers at
    `metadata.rs:115` and `lib.rs:908` stay); `// deferred: #1234 — an upload replayed into a
    re-created bucket` at the Complete and Abort bucket checks; `// deferred: #1235 — clear a
    crash-orphaned fence on a non-empty bucket` at the take-over.
  / out of scope: CreateBucket/HeadBucket/ListBuckets/GetBucketLocation beyond CreateBucket writing
  the per-creation key in its commit (#1221–#1222); deleting a non-empty bucket's contents (S3 does
  not); binding upload sessions to a bucket's creation (#1234); anything that clears an orphaned
  fence without a client `DELETE` (#1235); seeded Tier-0 DST (#1226); a new custodian algorithm;
  editing ADR-0046 or writing a superseding ADR.
- **Repro instruction:** on a base with #1223 (`ee3a011`), `PUT /photos` then `DELETE /photos` →
  `400 InvalidRequest`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_delete.rs` (new)
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer
  callsites:
  - The bucket precondition has one home, `metadata::require_bucket` and `BucketPin`
    (`crates/core/src/metadata.rs:104-138`); every writer reaches it — object writes through
    `ops.rs:557` and `commit_written` (`crates/server/src/lib.rs:352-389`), multipart Create's
    admission (`crates/core/src/multipart/create.rs:687`), Complete's flip (`complete.rs:1926`).
    Put the fence and the per-creation identity there once, not beside each caller.
  - Multipart's fenced, token-checked protocol (the table at `complete.rs:19-27`, every later step
    `require(mpu:<id> == the fence's bytes)`) is the in-tree pattern for "every later step
    preconditions on the exact fence bytes"; the reaper's `W_completing` exit
    (`crates/custodian/src/reaper.rs:98-123`, `:297-314`) is the pattern for a fence that ages out.
  - The detached task: `abort` (`crates/server/src/multipart.rs:396-427`). The bounded, signed body
    read: `read_intact_body` (`crates/gateway-s3/src/multipart.rs:544`) as CreateBucket calls it
    (`crates/gateway-s3/src/bucket.rs:340`).
  - Test harness: the store wrapper `Watched` (`crates/server/tests/s3_multipart_sessions.rs:155`),
    leg L of `crates/server/tests/multipart_reaper_tombstone.rs:841`, and #1223's
    `crates/server/tests/s3_bucket_existence.rs`.
- **Prior-art check (triage cycles):** by path (`crates/server/src/container_delete.rs`,
  `bucket-deleting`, `DeleteBucket` in `crates/gateway-s3/src/dispatch.rs` and
  `crates/validate/src/matrix.rs`) across getwyrd/wyrd's merged history, open PRs and closed PRs
  (2026-12-15): no DeleteBucket implementation was ever merged, proposed or rejected. The only hits
  are ADR-0046 (PR #593, the decision this implements), the validator's unsupported-op probe
  (PR #1042) and the open sibling PRs #1231–#1233 (#1221–#1223) this builds on. The three earlier
  builds of this bundle were never published.
- **Disposition hint:** likely-fix
- **Plan-review response:** all three 2026-12-15 findings taken into the brief. (1) Take-over is now
  stated as expiring ownership, this slice's reading of decision 5's "orphaned by a crash", with
  safety resting on the exact-bytes CAS the ADR names; (E) pins `409 OperationAborted` for a live
  delete that crosses the window, and the Invariant drops "never while its holder may be live".
  The human can still choose real orphan detection at sign-off; that would be a new ADR, out of
  this slice. (2) (D) now says "publishes or removes nothing" and defines it; the lease intents and
  the Complete's session release that the existing failure paths leave are allowed, and (D2)
  asserts the release state. (3) Both `wyrd put` compositions are in scope and in the race legs;
  the pin goes in `write::write_new_object`, which both call, and negation (4) proves it.

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Resolve R1 before considering failure cleanup adequate — an acquisition still in flight can install its fence after cleanup returns and strand a writable bucket; crates/server/src/container_delete.rs:130, crates/server/src/container_delete.rs:210, review-late-commit.log:3.; T5 Judgment — Extend criterion E's fault coverage to delayed acquisition — its current injector always sets may_still_commit=false, so the passing cleanup test cannot establish the distributed-store contract; crates/server/tests/s3_bucket_delete.rs:227, crates/server/tests/s3_bucket_delete.rs:380, crates/traits/src/lib.rs:240.; **A fence commit that lands late leaves a bucket that exists but refuses every write, and the code says this cannot happen.** Location: `crates/server/src/container_delete.rs:129-130`, with `release_then` at `:204-221`. The fence take can return `Err(CommitUnknownResult { may_still_commit: true })`. The trait says this flag means "a re-read that observes nothing does not prove it will never land" (`crates/traits/src/lib.rs:240-247`). TiKV sets it on every unknown result, and FoundationDB sets it on error 1031. In that case `release_then` sends one release. The release requires the fence's exact bytes, finds no fence yet, and gets `Ok(Conflict)`. That result is not logged, because the function only logs on `Err` (`:210`). The take then lands. **Reproduced:** I added a fault to the scratch copy of the test wrapper that returns this error without applying the batch and applies it once the DELETE has answered. Results: DELETE answered `500`. Then `HEAD /photos` answered `200`, `PUT /photos/k` answered `404 NoSuchBucket`, a second `DELETE /photos` answered `409 OperationAborted`, and the fence stayed in place. Writes stay refused until someone sends another DELETE after the 5-minute window. Nothing logs it. Three docs claim the opposite:; `crates/server/src/container_delete.rs:130`, `crates/server/src/container_delete.rs:210`: **Late fence acquisition can escape cleanup.** An acquisition returning `CommitUnknownResult { may_still_commit: true }` may still land after the error (`crates/traits/src/lib.rs:240`). If the sole cleanup release runs first, its exact-fence precondition conflicts; `release_then` ignores that outcome and returns. The acquisition can subsequently install a fence with no remaining owner to release it, refusing bucket writes until another DELETE takes over after the expiry window. Handle the outstanding acquisition without treating this cleanup conflict as settled. Add coverage for late application: the new fault helper always sets `may_still_commit: false` (`crates/server/tests/s3_bucket_delete.rs:232`). This confirms the defect repeated in the frozen T4 review, consolidated here into one finding.; **An uncertain fence acquisition can leave a surviving bucket unavailable without a crash.** `crates/server/src/container_delete.rs:130` sends acquisition errors to the single release at `crates/server/src/container_delete.rs:210`, which ignores `Conflict`. The store explicitly permits `CommitUnknownResult { may_still_commit: true }` to land later (`crates/traits/src/lib.rs:240`): the release can conflict before acquisition lands, after which the abandoned fence refuses bucket writes until a later DELETE takes it over. This extends a transient backend failure into persistent write denial (§14.4 Gateway denial of service; §14.6 failure-injection coverage; ADR-0046 decision 5). Settle or invalidate the in-flight acquisition before treating cleanup as finished. Add a regression asserting that delayed acquisition cannot leave a fence after cleanup; the current fault helper fixes `may_still_commit` to `false` (`crates/server/tests/s3_bucket_delete.rs:232`). This is the availability consequence of the same defect recorded in the frozen T4 review log, not the deferred crash-recovery work in #1235.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1224/review-
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — **No test pins that the fence take is exclusive.** This is the ADR-0046 decision 5 property the previous build was rejected for. `crates/core/src/metadata.rs:315` (`None => batch.require_absent(key)`, a fresh take requires no fence) and `crates/core/src/metadata.rs:314` (`Some(stale) => batch.require(key, stale)`, a take-over is a compare-and-set on the expired bytes) can each be weakened to a blind `batch`, and all 24 tests in `crates/server/tests/s3_bucket_delete.rs` still pass (5 runs and 3 runs). The reasons:; **The living architecture doc is now wrong in three places** (rubric: "Docs currency"; the patch alters a port). `docs/design/architecture/05-building-block-view.md:137` is untouched by the patch and still says:. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
