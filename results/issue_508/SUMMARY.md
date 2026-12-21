# Result — issue 508 / multipart-s3-verbs

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the S3 multipart verb set — `CreateMultipartUpload`, `UploadPart`,
  `CompleteMultipartUpload`, `AbortMultipartUpload`, `ListParts`, `ListMultipartUploads` — served
  over the protocol #636 landed, so `aws s3 cp` of a large file works with default settings.
  Today every multipart form is hard-refused **501 NotImplemented** by the subresource denylist
  (`crates/gateway-s3/src/lib.rs:343-345`, object-route guard `:1696-1709`, bucket-route guard
  `:1650-1662`), so objects >5 GB are impossible and `aws s3 cp` / boto3 — which auto-switch to
  multipart above ~8 MB — fail on ordinary large uploads. (0016 decision 7's single-`PutObject`
  carve-out is **not** this slice's: #671 owns it, re-scoped with the human on 2026-10-14; see
  leg D.)
- Success criterion: two **NEW** test files (legs A, B, C, F in one; leg E alone in the
  other), both driving an **in-process gateway over the
  wire** — a real `aws-sdk-s3` client plus hand-signed raw requests for the forms an SDK cannot
  spell. Nothing is stubbed: the gateway, the S3 wire layer, the commit protocol and the chunk
  store are all production code; only the metadata *backend* is a test double, exactly as
  `RedbMetadataStore::in_memory` already is in `crates/server/tests/s3_list_objects.rs`.
  **(A) Verb semantics and the answer table** (`crates/server/tests/s3_multipart_upload.rs`).
  `create_multipart_upload` → `upload_part` × N submitted **out of order**, at least one non-final
  part that is **not** a whole multiple of the chunk size (e.g. 5 MiB + 7 B) →
  `complete_multipart_upload` succeeds, and a subsequent GET returns the object **byte-identical**
  to the parts concatenated in part-number order. `UploadPart`'s per-part ETag is that part's
  lowercase-hex SHA-256; the published multipart ETag is the composition #636 settled —
  `lowercase_hex( SHA-256( d₁ ‖ d₂ ‖ … ‖ d_N ) ) + "-" + N` over the **raw 32 binary digest
  bytes** in ascending part-number order over exactly the parts the client named, quoted like
  every other S3 ETag, **never MD5** (ADR-0047 closed the basis). The test computes the expected
  value itself from the part bodies. `list_parts` reflects the staged parts with genuinely
  computed pagination (`IsTruncated`); `ListMultipartUploads` lists `Open` sessions and does
  **not** list `Completed`/`Aborting` ones.
  Every cell of the decision-3 table reachable without a reaper, asserted as **exact HTTP status
  + exact S3 error code** — never "an error", because most of these forms already answer *some*
  error (501) on the base and an "any error" oracle would be inert:
  `UploadPart`/`Complete`/`ListParts` after Abort → **404 `NoSuchUpload`** (the same answer
  whether the session is still `Aborting` or already deleted, so no race); **Abort of an
  `Aborting` session → 204** (idempotent), asserted on a session **planted `Aborting`** as
  canonical bytes through the retained store handle, so no drain started by an earlier request
  can delete it under the assertion (a second Abort racing the first one's teardown could
  legitimately meet either state); **Abort after the session's drain and terminal delete have
  finished** (leg C's deadline poll) → **404 `NoSuchUpload`**: the record is absent, and
  `abort_answer` answers absence that way (`crates/core/src/multipart.rs:4805-4812` at
  `4bac538`, `0016:977`);
  an identical Complete retry inside the tombstone window → **200** + the
  recorded ETag; a Complete reusing the upload id with a **different** part list → **404
  `NoSuchUpload`** (the `complete_fingerprint` rule); wrong part list → **400 `InvalidPart`** /
  `InvalidPartOrder` **without publishing**; non-final part < 5 MiB → **400 `EntityTooSmall`**;
  part number outside `1..=10000` → **400 `InvalidArgument`**; a part whose chunk count exceeds
  `MAX_PART_CHUNKS` → **400 `EntityTooLarge`** with the session still usable; `GET /bucket?uploads`
  on an absent bucket → **404 `NoSuchBucket`**; a Complete body that is not well-formed XML, or
  over the size cap → **400 `MalformedXML`**; a create refused by admission → **503 `SlowDown`**;
  a create whose session record could not reach its later states inside the value ceiling
  (core's `Refusal::SessionTooLarge`, returned before any store read,
  `crates/core/src/multipart/create.rs:342-350`, doc `:232-235`) → **400 `MetadataTooLarge`**,
  `<Message>` naming the measured bytes and the limit. Reach it with a `Create` on a short key
  (≤ 1024 bytes, so no key-length refusal fires first) carrying a `Content-Type` of 100,000
  ASCII bytes — the record stores it, so its encoding crosses `MAX_VALUE_BYTES` = 100,000
  (`crates/core/src/metadata.rs:549`). Assert the exact status and code, and that nothing was
  written: no `mpu:` record, and `mpuctl.count` unchanged (or the ledger still absent).
  *(Added 2026-10-22. `MetadataTooLarge` is S3's own 400 code for request metadata too large to
  store; a Content-Type is system metadata. Plan settled the code so Do does not invent one; the
  human may change it at sign-off.)*
  **(B) Routing safety — the new surface must not be evadable** (same file, issue #491's
  interaction). Each ill-formed multipart form answers **400 `InvalidArgument`**, never a 2xx
  that overwrites or deletes the object: `PUT /b/k?partNumber=1` (no uploadId), a non-numeric
  `partNumber`, `PUT /b/k?uploadId=U` (no partNumber), `PUT /b/k?uploads`. **`DELETE
  /b/k?uploadId=…` is the Abort request shape, not an ill-formed one**, so it is pinned by the
  id it carries, and after each the object `k` must still answer HEAD `200`: a live upload's
  id → `204` (leg A); a well-formed id (32 lowercase-hex characters,
  `crates/core/src/multipart.rs:814-848`) that names no session → **404 `NoSuchUpload`**; an id
  that is **not** a well-formed token (e.g. `uploadId=zz`) → **404 `NoSuchUpload`** too, the
  answer S3 gives for an upload id it cannot resolve. The point of all three is that a DELETE
  carrying `uploadId` never reaches the object DELETE.
  **An upload id acts only on its own target.** Every verb that carries an upload id
  (UploadPart, Complete, Abort, ListParts) checks the request's bucket and key against the
  session's stored target before it acts: `SessionRecord::parent()` / `object()`
  (`crates/core/src/multipart.rs:2464-2472`), spelled exactly as Create spells them for a
  `PutObject` to the same key (`crates/core/src/multipart/create.rs:50-60`). A mismatch answers
  **404 `NoSuchUpload`** and changes nothing. The check is the adapter's: core's Abort takes only
  the store and the upload id (`crates/core/src/multipart/abort.rs:282-285`), so an adapter that
  passes the id straight through lets `DELETE /other/key?uploadId=U` abort `U`'s real upload.
  (The target never changes over a session's life, so a read before the core call is enough.)
  Test it with a live upload `U` on `/b/k` and a second existing bucket `b2`: `/b/other` and
  `/b2/k`, each with UploadPart, Complete, Abort and ListParts naming `U`, answer exact
  `404 NoSuchUpload`. Afterwards `U` is still `Open`, ListParts on `/b/k` lists its parts
  unchanged, and a Complete on `/b/k` publishes.
  **The target is checked only after the bucket is validated** (added 2026-10-22). The target
  is the root plus the flat name `<bucket>/<key>` (`crates/core/src/multipart/create.rs:50-60`),
  and the path is split on its first literal `/` before decoding
  (`crates/gateway-s3/src/lib.rs:1832-1834`), so `/b%2Fa/k` and `/b/a/k` produce the **same**
  parent and name. The base refuses a decoded bucket containing `/` with **400
  `InvalidBucketName`**, but only inside the ordinary PUT arm (`:1882-1893`). A multipart route
  dispatched outside that arm would pass the flat-name comparison above and act on the upload
  through the alias. So every multipart route, object- and bucket-scoped, refuses a decoded
  bucket containing `/` with that same **400 `InvalidBucketName`** before it reads a session,
  matches a target or calls core. Test it with a live upload `U` on `/b/a/k` (bucket `b`, key
  `a/k`): `POST /b%2Fa/k?uploads`, and UploadPart, Complete, Abort (`DELETE /b%2Fa/k?uploadId=U`)
  and ListParts on `/b%2Fa/k` naming `U`, each answer exact `400 InvalidBucketName` (hand-signed
  raw requests; an SDK will not spell the path). Afterwards `U` is still `Open`, ListParts on
  `/b/a/k` lists its parts unchanged, no second `mpu:` record exists, and a Complete on `/b/a/k`
  publishes. On the base each alias form answers `501`, so the leg reds on its exact status.
  And the percent-encoded form **`PUT /b/k?part%4Eumber=1`** must answer
  **400**, not a plain object PUT: `unsupported_subresource` matches **raw** keys (the residual is
  documented at `crates/gateway-s3/src/lib.rs:385-396`) while SigV4 canonicalisation
  decodes-then-re-encodes, so on the base that form reaches the plain PUT arm and answers
  **200, silently overwriting the object**. Removing `partNumber`/`uploadId`/`uploads` from the
  denylist must not leave that hole behind, and a multipart form carrying a **still-denylisted**
  subresource in its percent-encoded spelling
  (`PUT /b/k?partNumber=1&uploadId=U&t%61gging=1`, `GET /b?uploads&%61cl`) must still answer
  **501 `NotImplemented`** naming that subresource.
  **Three refusals the base gives only on a route this slice bypasses must survive** (added
  2026-10-22; at `4bac538`, line numbers in `crates/gateway-s3/src/lib.rs`). Each is a regression
  guard: the base already answers it, so it is green on both trees, and it must stay green.
  - **Bulk delete keeps refusing a multipart selector.** `POST /b?delete` is intercepted before
    the denylist (`:1766`) and refuses every other denylisted key through
    `foreign_subresource_on_delete`, which reads `UNSUPPORTED_SUBRESOURCES` (`:578-584`, list
    `:410`). Removing `uploads`, `uploadId` and `partNumber` from that list would let a valid
    `<Delete>` body through with them attached. So the bulk-delete route keeps refusing all
    three, decoded, with the answer it gives today: exact **`501 NotImplemented`** naming the
    key. Test with a well-formed `<Delete>` body naming two existing objects: `POST
    /b?delete&uploads`, `POST /b?delete&uploadId=U` and `POST /b?delete&part%4Eumber=1`
    (hand-signed raw requests) each answer exact `501 NotImplemented`, and both objects still
    answer HEAD `200` with their bytes unchanged.
  - **Create keeps the object-key limit.** The 1,024-byte limit on the decoded key's UTF-8
    (`MAX_KEY_BYTES`, `:501`, `400 KeyTooLongError`) is enforced only in the object `PUT` arm
    (`:1898-1905`), and core's Create does not check it (its preflight is the value ceiling,
    `crates/core/src/multipart/create.rs:342-350`). Create is a `POST`, so it must refuse a
    decoded key over 1,024 bytes with exact **`400 KeyTooLongError`** before admission. Test
    with multi-byte keys, so a character count would give the wrong answer: 512 × `é` (1,024
    bytes) creates a session; 512 × `é` + `a` (1,025 bytes) answers exact `400
    KeyTooLongError`, with no new `mpu:` record and `mpuctl.count` unchanged. (On the base the
    1,025-byte form answers `501`, so it reds.) The other upload-id verbs need no length check:
    no session can exist on a longer key, so the target check above answers them `404
    NoSuchUpload`.
  - **UploadPart refuses a copy request.** `x-amz-copy-source` on a `PUT` is refused before any
    body byte is read, because streaming a copy request's empty body as data overwrites the
    target (`:1853-1872`), but only inside the object `PUT` arm. `PUT
    /b/k?partNumber=1&uploadId=U` carrying that header (S3's UploadPartCopy, not one of the
    six verbs) must answer exact **`501 NotImplemented`** before anything is staged. Test with
    a live upload `U` whose part 1 is staged: the copy request for part 1 answers `501
    NotImplemented`; ListParts still shows part 1 with its original ETag and size; Complete
    publishes and GET returns the original part bytes.
  **Carried forward from the seventh attempt's own wire tests — these were demonstrated failures,
  and losing them is a regression in the plan, not a simplification.** Keep a named assertion for
  each: `UploadPart`'s per-part ETag is that part's lowercase-hex SHA-256 (not the composed
  multipart form); `ListParts` pagination is genuinely computed rather than a constant
  `IsTruncated=false`; `ListMultipartUploads` on an **absent bucket** answers `404 NoSuchBucket`
  rather than an empty list; a Complete body over the size cap answers `400 MalformedXML` rather
  than being read unbounded (the *Protocol input* rule, `../wyrd/AGENTS.md:159-165`); and the
  salvaged file at `results/issue_508/s3_multipart_upload.rs` is the reference for the exact
  request shapes that reached these paths.
  **(C) Publication and accounting, observed at the wire and in the store** (same file, through
  the retained store handle using base-visible `MetadataStore::scan`): after Complete **and its
  bounded drain** (poll to a deadline — see `Verification posture`), the session record is
  `Completed` (a tombstone; its deletion needs #625's `W_tombstone` and is out of scope),
  `part:`/`psum:` records for the **published** parts are gone, and **no `orphan:` record exists
  for any published chunk**. A Complete over an existing object orphan-marks the **prior**
  generation's chunks. For a create + abort round trip assert both halves separately: the abort
  **response** returns from the fence commit alone (teardown is not on the request path), and the
  admission count returns to its prior value **only after** the drain **and the terminal delete**.
  **Do NOT assert that a Complete releases admission capacity.** `mpuctl.count` counts every
  `mpu:` record in any state, tombstones included, and is decremented only in the terminal delete
  — after `W_tombstone`, which is **#625's** (`0016:348`, `:966-968`, `:2029-2031`). #636's brief
  was corrected on 2026-07-26 to match; the tombstone this slice's leg A depends on for the
  identical-Complete retry is the *same* record that holds the slot. A test here that expected
  capacity to return on Complete would contradict the prerequisite and could only be satisfied by
  deleting the tombstone early, breaking retry idempotence.
  **(D) REMOVED 2026-10-15 — the single-`PutObject` carve-out is #671's, and it could not run
  as written.** The leg asked for per-PUT chunk-size selection up to `⌈5 GiB / MAX_MAP_CHUNKS⌉`.
  `MAX_MAP_CHUNKS` is **158** (`crates/core/src/multipart.rs:4748-4759`), so that is
  **33,979,172 bytes (~32.4 MiB)** per chunk. Chunks are capped at **16 MiB**
  (`MAX_CHUNK_SIZE`, `crates/server/src/lib.rs:55-72`, enforced at `crates/server/src/cli.rs:2619-2626`)
  because each RS(6,3) fragment crosses the wire in one gRPC message under tonic's default 4 MiB
  receive limit; a 32.4 MiB chunk gives ~5.4 MiB fragments, and its networked PUT fails while a
  local-FS test passes. #671 (in this batch) was re-scoped with the human on 2026-10-14 to
  match: the chunk size stays the startup setting, a single PUT is capped at 158 × that size and
  refused `400 EntityTooLarge` from its headers, and a PUT must declare its length
  (`results/issue_671/brief.md:6-25`). **This slice therefore adds no chunk-size selection, no
  `chunk_size_max` knob and no lengthless-PUT sizing, and changes no single-PUT behaviour.**
  `crates/server/tests/s3_http_wire.rs:996-1036` (the lengthless wire test) must stay green
  unmodified.
  **(E) Multipart is REFUSED unless the deployment declares the durability plane — plus an
  alarmable, repeating signal.** *(Posture changed 2026-07-26, after the plan review corrected the
  fuse; see `Open questions` 1 for the full reasoning.)* 0016 makes it normative that a deployment exposing `CreateMultipartUpload` without a
  running reaper is **misconfigured**, and that the implementing slices must make that state
  visible — explicitly leaving the mechanism open, "a startup refusal **or** an operator-visible
  alarm" (`0016:264-268`). This slice ships **both** arms, because the plan review corrected the
  fuse: `mpuctl.count` counts **every** `mpu:` record including `Completed` tombstones, and the
  decrement happens only in the terminal delete after `W_tombstone` — which is **#625's**
  (`0016:348`, `:966-968`, `:2029-2031`). So with no reaper running, **every successful upload
  permanently consumes a slot**, and `MAX_SESSIONS` is derived and small (≈19–79,
  `0016:2836-2860`): a reaper-less deployment bricks multipart after a few dozen *successful*
  uploads, in ordinary use — not after a run of abandoned ones. Three properties are binding:
  (0) **The verbs are refused unless the deployment explicitly declares the durability plane is
  deployed** — a **local configuration acknowledgement**, evaluated at configuration load, **not** a
  liveness probe of a running custodian. Local config is the only reliable signal available: there
  is no custodian-liveness observable to read (`crates/custodian/src/leadership.rs:22`, `:46`
  publish a fencing token, not a heartbeat), and a probe that guessed wrong would refuse uploads
  while the reaper was in fact running, turning a maintenance-plane gap into a data-plane outage.
  Undeclared ⇒ every multipart verb answers a stated S3 error naming the configuration key;
  declared ⇒ the verbs serve. Assert **both** arms, and assert ordinary `PutObject` / GET / DELETE
  are **unaffected** while undeclared — this gate covers multipart only, never the object path.
  **The key, named here (2026-10-20):** the environment variable
  **`WYRD_S3_MULTIPART_REAPER_DEPLOYED`**, values `true` / `false`; absent means `false` (fail
  closed). Any other value is refused at load, never mid-stream: `cmd_s3` checks it before it
  binds, beside `parse_s3_chunk_size` (`crates/server/src/cli.rs:2348`), and `serve_s3`
  (`:2658`) reads and checks it again before it serves, as `serve_s3_role` re-checks the chunk
  size (`:2477-2479`). It is read in `serve_s3`, the one serve path every composition runs
  (`:2652-2657`), so the composition root owns it (ADR-0010); wherever it is carried below that,
  its default is not-declared. `serve_s3`, `serve_s3_role`, `S3Gateway::new` and `Gateway::new`
  keep their signatures. It is an environment variable and not a flag because a flag would have
  to reach `serve_s3` as a new argument, which no test file can call on the reverted base (see
  `Falsifiability`); the S3 role already reads its credentials this way (`WYRD_S3_ACCESS_KEY`,
  `cli.rs:2335`). A flag spelling can follow in a later slice. The refusal's `<Message>` names
  the variable.
  **How the tests reach it on both trees:** every gateway in both test files is served through
  `wyrd_server::cli::serve_s3(Arc<Gateway<…>>, credentials, region, listener, metrics)`
  (`cli.rs:2658-2664`; `pub` on `main` in the public `cli` module, whose sibling `serve_s3_role`
  `crates/server/tests/s3_gateway_cluster.rs:41` already imports and drives in-process), over a `Gateway` the test builds so it keeps its
  own store handle. The first file sets the variable to `true` once per process
  (`std::env::set_var`, safe on edition 2021; precedent `crates/server/tests/log_env_directive.rs:27`)
  and never changes it. Leg E's file sets and clears it inside its one sequential test function.
  On the reverted base the variable is ignored and every multipart form answers 501, so each arm
  reds on its exact-status assertion, not on a build error.
  **The exact response contract for BOTH new refusal gates** (this one and leg F's restored-image
  gate), settled here so Do does not invent status codes: each answers **`503 ServiceUnavailable`**
  with S3 code **`ServiceUnavailable`** and a `Retry-After`-less body whose `<Message>` names the
  condition — not `501 NotImplemented` (the verb *is* implemented), not `500` (nothing failed), and
  not `403` (nothing is unauthorized). `503` is the S3-conforming "temporarily cannot serve this"
  and is what a well-behaved SDK already retries/backs off on. Assert **status and code** for every
  one of the six verbs under each gate, exactly as leg A does — an "any error" oracle is inert here
  because the base already answers `501`.
  (i) **It is emitted on the durability-plane telemetry seam, not only as `tracing::warn!`** — a
  metric the `DurabilityTelemetry` `tracing`→OTel bridge counts **plus** an append-only audit
  event, exactly the shape every other operator signal in this workspace uses (`emit_malformed`,
  `crates/custodian/src/gc.rs:355-365`; `emit_reclaim`, `:338-349`; the seam itself,
  `crates/telemetry/src/lib.rs:79`, `:158`). A bare log line is not alarmable, and "operator-visible"
  then means nominally rather than actually.
  (ii) **It repeats for as long as the condition holds** — on an interval, not once at role entry.
  A startup line scrolls out of a log buffer within hours; a gateway that has been up for a month
  under this misconfiguration would otherwise show an operator nothing at all, which is precisely
  when the condition matters most.
  **Where leg E runs: its own NEW test binary, `crates/server/tests/s3_multipart_durability_gate.rs`,
  holding every leg-E assertion (both refusal arms and the telemetry) and nothing else.** `tracing`
  caches each callsite's interest in process-global state; a test in the same process that drives
  the same callsites with no capturing subscriber can cache them disabled and silently drop this
  leg's counters (the #214 race, `crates/custodian/tests/gc_telemetry.rs:6-13`). The other file's
  gateways run the same gateway code, so sharing a binary with them is exactly that race. Inside
  this binary: install **one** capturing subscriber **process-wide** (a global default, set once,
  before any gateway starts) — not a per-future `with_subscriber`, which does not reach the tasks
  the gateway spawns — and pass the same dispatch as `serve_s3`'s `metrics` argument, which is
  where the role's own signals go (`cli.rs:2683-2688`); run the leg's cases **in one test
  function, in sequence** (the
  gc_telemetry precedent has one, a `#[tokio::test]`, `:197-198`). The negative case reads the counter before and
  after the declared gateway runs for more than two intervals and asserts no change.
  Assert: that the metric and the audit event are emitted (read back in-process with the capturing
  subscriber / `gather_prometheus`, the idiom `crates/custodian/tests/gc_telemetry.rs` already
  uses); that a second emission follows the first without a restart; and — **the negative
  case, without which the oracle is vacuous** — that a deployment which HAS declared the durability
  plane emits **no** such signal. An implementation that alarms unconditionally satisfies every
  positive assertion while telling the operator nothing, and a permanently-firing alarm is
  indistinguishable from no alarm at all.
  **(F) A restored image: the guarantee is the deployment order, and the gateway's gate is defence
  in depth only.** *(Revised 2026-10-15; the earlier text made the gateway gate the guarantee,
  which the landed record cannot support.)* 0016 requires "the restore fence generation MUST
  complete before any gateway serves multipart verbs on the restored image", and allows two ways
  to meet it: the deployment runs the restore-fence pass **before re-enabling the gateways**, or
  the gateways refuse multipart until they observe the generation complete (`0016:3017-3021`;
  `:836-841`). Otherwise a client's retried Complete can fence a still-resurrected `Open` session
  and publish over reclaimed bytes.
  **The second way cannot be built on what landed.** #810 landed the record (`FenceGeneration`
  under `MPUFENCE_KEY`, `crates/core/src/multipart.rs:1925-1990`, key `:1141`; `39bf35a`), and its own doc says
  why it is not enough (`:1937-1945`): a restore rewinds the whole store, this record included, so
  an image captured after an earlier pass completed comes back reading `complete` until the next
  pass starts. Read alone, it cannot tell this restore's completion from one the image carried, so
  a gate on it serves multipart on exactly the image it exists to protect. The same holds for an
  image with no record (no pass had ever run when it was captured).
  **So this slice takes the first way, as the landed code says to "until then"** (`:1943-1945`):
  - **the guarantee** is the deployment order — the post-restore pass runs before any gateway is
    re-enabled. State it in the living architecture doc beside the new verbs (part of the
    docs-currency edit already in scope), with the reason the gate below cannot replace it;
  - **the gate, defence in depth:** while the record is present and **not** complete — a pass
    has started and not finished, or finished leaving a session for a human — every multipart
    verb is refused with the 503 contract below. Record absent, or `complete: true`: the verbs
    serve. Assert all three cases with exact status and code for each of the six verbs, and that
    ordinary `PutObject` / GET / DELETE are unaffected while refused;
  - this slice reads that record and nothing else. It MUST NOT write a generation counter of its
    own, add a restore-scoped signal, or infer completion from session states (the split-authority
    defect this stack keeps rejecting).
  ⚑ **Human:** making the gateway gate authoritative needs a restore-scoped signal beside the
  record (the code names this as #508's need, `:1943`). That is custodian and core work outside
  this wire slice, and no issue exists for it. File one if the deployment order is not an
  acceptable long-term guarantee.
  **(G) `cargo xtask ci` green**, and the off-Check large-object round trip — see
  `Verification posture`.
  **(H) A dropped request never drops a commit that may have been sent, and an in-doubt outcome
  is never answered as a result** (added 2026-10-20). Core's Create and Abort are documented **not
  cancel-safe once a commit is sent**: bound them through the store's deadlines, never by
  dropping the future (`crates/core/src/multipart/create.rs:328-335`, which names #668 as the
  owner of the caller's deadline wiring; `crates/core/src/multipart/abort.rs:277-281`). A handler
  future is dropped when its connection closes, and a timeout layer drops it too. Required:
  (i) every adapter call into a core multipart function that can send a commit (create, the
  part commit, complete, abort) runs to its end even when the request that started it is gone —
  for example, spawned on the role's runtime with the handler awaiting its handle; (ii) no
  timeout wraps a core multipart call anywhere between the router and core; (iii) a core in-doubt
  error (`CreateError::InDoubt`, `AbortError::InDoubt`, Complete's in-doubt error) — and
  Complete's stopped error, a fence it holds and could not release (#658's brief, revised
  2026-10-22) — answers **`500 InternalError`**, never a protocol answer, and is logged with the
  upload id when it carries one. **Test at the adapter boundary, base-visibly:** build the `Gateway` over a
  test-local store wrapper that logs every store call and can hold a chosen commit until
  released; call `MultipartGateway::create_multipart_upload` on it (a trait method on `main`,
  `crates/gateway-core/src/lib.rs:742-756`); once the wrapper reports the admission commit held,
  drop the future; release the commit.
  **How the held commit is released matters (revised 2026-10-22).** A commit released as plain
  `Committed` is a bad oracle: core returns straight away with no further store call — Create
  answers `Created` (`crates/core/src/multipart/create.rs:462`) and Abort answers `Fenced`
  (`crates/core/src/multipart/abort.rs:327`) — so a correctly detached adapter would show
  nothing after the release. So the wrapper releases the held commit by **applying its batch to
  the inner store and then returning `CommitUnknownResult { may_still_commit: false }`** (out of
  flight, and in fact applied). Core must then read to settle it: Create backs off and reads its
  own `mpu:<id>` again, finds its own bytes and answers `Created` (`create.rs:448-455`,
  `:369-372`); Abort reads `mpu:<id>` and answers `Fenced` (`abort.rs:345-346`, `:295-296`).
  The wrapper applies the batch only at release, inside the held commit's own future, so a
  dropped future never applies it. Assert, within a deadline: (a) the wrapper logs **a read of
  `mpu:<id>` after the release** (core's settling read; a dropped future makes none); (b) the
  held commit future ran to its return and was never dropped (a drop guard on the wrapper's
  commit future records an early drop); (c) the batch took effect. For Create, read the store:
  an `Open` `mpu:` record and `mpuctl.count` one higher (nothing deletes them afterwards). **For
  Abort, do not read the session state from the store after the fact** (revised 2026-10-22):
  `Aborting` is transient. Once core answers `Fenced`, the drain that leg C requires runs and
  the terminal delete removes the record (`AbortOutcome::Fenced` "is the response — byte
  reclamation is the drain's, asynchronously", `crates/core/src/multipart.rs:4637-4642`;
  `Aborting → drain → absent`, `0016:550`), and with no parts that can finish before the test
  looks. Instead the wrapper **records the bytes its settling read of `mpu:<id>` returned**, at
  the moment of that read, and the test asserts they decode to `Aborting`. The store afterwards
  shows the session **not `Open`** (either `Aborting` or already absent; either is correct).
  The same for `abort_multipart_upload`, holding its fence commit. Over the wire: with the wrapper answering every commit
  `CommitUnknownResult { may_still_commit: true }` unapplied, Create and Abort each answer exact
  `500 InternalError`. On the reverted base the verbs answer `NotImplemented` without a commit,
  so the wait for the held commit times out and the leg reds on that assertion.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the six S3 multipart verbs and their routing in `crates/gateway-s3`, **over the
  landed `MultipartGateway` seam** (#666, `b879e7b`): replace the six `NotImplemented` bodies of
  the composition-root impl (`crates/server/src/lib.rs:799-883`) with calls into the protocol
  slices below (#693, #894, #895, #926, #927, #658, #659), with the target-identity check and
  the three carried refusals (bulk-delete selector, Create key length, UploadPartCopy; leg B)
  and the cancellation ownership and in-doubt answer (leg H); the durability-plane declaration
  gate and alarm (leg E); the restore-image gate and the deployment-order statement (leg F); and
  the architecture-doc currency edit. **Do not add, move or reshape the trait or its bounds** —
  the trait (`crates/gateway-core/src/lib.rs:742`) and the S3 bound
  (`crates/gateway-s3/src/lib.rs:227-229`) are on `main`. Two seam changes are allowed, both
  arms of `MultipartRefusal` (`crates/gateway-core/src/lib.rs:519-565`) and nothing else:
  (1) **required:** a `SessionTooLarge { bytes: u64, limit: u64 }` arm mirroring core's
  `Refusal::SessionTooLarge` (`crates/core/src/multipart.rs:4515-4526`), which #894 added after
  the seam landed. The enum's doc says it mirrors core arm for arm (`gateway-core/src/lib.rs:513-517`)
  and protocol refusals must be answer values, never `Err` (`:719-723`), so without the arm the
  adapter can only map the refusal lossily — `EntityTooLarge` carries chunk counts, not bytes —
  or return it as an error. Keep the doc's arm-for-arm claim true. The same core arm is also
  Complete's value-ceiling refusal (#658's brief, leg I); the S3 part-number range (`1..=10000`,
  leg A) makes that one unreachable over the wire, so the arm has one mapping. Neither added test file may
  name the new arm (`Falsifiability`, *Corollary*): leg A asserts it only at the wire, as `400
  MetadataTooLarge`. (2) **optional:** how the
  503 gates of legs E and F reach the wire: either the S3 layer refuses before it calls the seam,
  or `MultipartRefusal` gains one arm for them; say which. ⚑ See the HOLD at the top: every item here is also owned by one of #667–#670.
  **The capability matrix (note added 2026-10-22, from #743's split into #937, #938, #939).** If
  `crates/validate/src/matrix.rs` exists on your base (#937 and #939 landed), its `pre-0.1`
  profile declares the six multipart operations `unsupported(#508)` → `501 NotImplemented`, and
  `crates/validate/tests/smoke_loopback.rs` runs the `smoke` scenario against this tree's
  gateway. Once this slice routes the verbs, smoke reports `unexpected-support` for them and that
  test goes red in `cargo xtask ci`. That red is the matrix doing its job: do **not** weaken the
  classifier, drop the rows, or delete or loosen a test. Resolve it by the pre-release rule #937
  writes into 0017 §3: in `pre-0.1`, edited in place (no new profile before the first tag), move
  the six rows to `supported, not checked (#750)`, and update the exact-row assertion in
  `crates/validate/tests/capability_matrix.rs` to match. Those two edits are in scope; nothing
  else under `crates/validate/`. If `matrix.rs` is not on your base, do nothing there: #937 and
  #939 record whatever the gateway on their base answers. If #508 and #939 are ever scheduled in
  one batch, declare `Conflicts with` between them first: built side by side on one base, each
  passes alone and the folded tree fails.
  **Out of scope:**
  every single-`PutObject` sizing change — chunk-size selection, a `chunk_size_max` knob,
  lengthless-PUT sizing, the single-PUT `EntityTooLarge` (#671); the commit protocol, records, ETag
  *computation*, admission control and drain (#636's successors); the staged-byte protection class and every
  custodian pass (#637) — do **not** re-assert its legs here; the reaper (#625); operator abort /
  terminal expiry (#633); `scan_page` (#634) and the segmented chunk map (#635); any file under
  `docs/design/adr/` or `docs/design/specs/`, and any edit to `0016`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — N/A — close disposition (no patch to verify)
- C3 Change: none — patch.diff
- C4 Verification (red→green): none — N/A — close disposition (no patch to verify)
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — N/A — close disposition (no patch to verify)
- T2 Shape: none — N/A — close disposition (no patch to verify)
- T3 Runtime: none — N/A — close disposition (no patch to verify)
- T4 Contribution: none — N/A — close disposition (no patch to verify)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — SKIPPED (close disposition)

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (split), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [x] **Leg H can reject a correct detached Abort because its required state is transient.** `brief.md:344-349` requires observing the session as `Aborting` after releasing the held commit, but leg C explicitly requires the background drain and terminal delete (`brief.md:178-180`). Target `crates/core/src/multipart.rs:4637-4641` makes reclamation asynchronous after the fence; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:550` shows `Aborting → drain → absent`. A conforming adapter can finish the settling read and delete an empty upload before the test next inspects the store; polling cannot recover that state. Revise the oracle to capture the applied fence/settling-read bytes in the wrapper, or hold terminal deletion until the assertion, while retaining the commit drop guard.
- [x] **Removing the shared denylist entries also changes bulk DeleteObjects, outside the enumerated routing tests.** `brief.md:683-686` removes `uploads`, `uploadId`, and `partNumber` while keeping the guards unchanged; `brief.md:740-741` promises unchanged DELETE behavior. On the target, `foreign_subresource_on_delete` derives its refusals from that same list (`crates/gateway-s3/src/lib.rs:578-584`), and the bulk-delete interception runs before the normal bucket guard (`:1766-1787`). Consequently, with a valid DeleteObjects body, `POST /b?delete&uploads`, `?delete&uploadId=U`, and `?delete&part%4Eumber=1` lose their existing refusal and reach deletion. Revise the dispatch requirement to reject mixed operation selectors before this early return, and add signed requests asserting the chosen exact error and that the named objects survive.
- [x] **The new Create route can bypass the existing object-key limit.** The brief explicitly relocates the bucket-slash check to multipart (`brief.md:139-153`) and assumes a key-length refusal exists (`:107-108`), but never requires or tests that refusal on Create. Target `crates/gateway-s3/src/lib.rs:489-501` requires the 1,024-byte decoded-key limit on creating paths; its implementation is inside ordinary `Method::PUT` (`:1895-1904`). Multipart Create is a POST, and core's `CreateRequest::object` accepts the caller's name (`crates/core/src/multipart/create.rs:46-60`); its preflight checks the much larger metadata-value ceiling (`:342-350`). Require Create to preserve `400 KeyTooLongError` before admission, with 1,024/1,025-byte decoded UTF-8 cases and unchanged session/admission state on refusal.
- [x] **UploadPart routing omits the existing copy-request refusal.** `brief.md:115-171` enumerates routing safety cases, and `:421-427` scopes implementation to six verbs, but neither addresses `x-amz-copy-source` on `PUT /b/k?partNumber=1&uploadId=U`. Target `crates/gateway-s3/src/lib.rs:1853-1871` explains why streaming a copy request's body as ordinary upload data is destructive and refuses that header only inside the ordinary PUT arm. A new multipart dispatch before that arm can instead stage an empty or supplied body, replacing a part, while passing the listed tests. Require this unsupported copy form to retain `501 NotImplemented` before staging; test a live upload with an existing part and verify its ETag and bytes remain unchanged. This preserves a refusal without adding a seventh verb.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating): split parent: children 667/668/669/670 landed; #508 closed completed 2026-12-13
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
