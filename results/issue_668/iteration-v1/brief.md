# s3: CreateMultipartUpload and AbortMultipartUpload, behind the durability-plane gate (508.3)

> Do reads ONLY this file. Second of four children of #508 (tracker #668). It serves the two
> session verbs over #894's Create and #895's Abort, both merged, and the drain and terminal
> delete of #659's children, which are **not on `main`** (`crates/core/src/multipart.rs:108-120`)
> and reach your base through `Depends on` (see `Ordering note`). It adds the gate that refuses
> multipart unless the deployment declares a reaper. **Read first:** 0016's verb × state table
> and decision 3 (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:894-1037`,
> table `:969-978`) and `:234-268` (the reaper requirement). Line numbers are at getwyrd/wyrd
> `origin/main` @ `376b106`; re-locate them on your base. **Moves away from #668's issue text,
> agreed at the split:** ListParts and ListMultipartUploads went to #669, and leg E's gate and
> alarm came here from #670.

- **Slug:** multipart-session-verbs
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** after #667 Create and Abort are classified but answer `501 NotImplemented`, and
  their composition-root bodies are placeholders (`crates/server/src/lib.rs:816`, `:862`). Nothing refuses multipart on a deployment
  without a reaper, although such a deployment is misconfigured by 0016's rule (`0016:264-268`).
  `mpuctl.count` counts every `mpu:` record in any state and is decremented only in the
  terminal delete (`0016:348`, `:966-968`, `:2029-2031`), and `MAX_SESSIONS` is small (about
  19–79, `0016:2836-2860`), so without the reaper, sessions fill admission for good.
- **Success criterion:** the four existing suites Scope lists pass with their Create and Abort
  rows migrated, and two NEW test files pass, each serving the gateway in-process through
  `wyrd_server::cli::serve_s3` over a `Gateway` the test builds over
  `RedbMetadataStore::in_memory`, keeping its own store handle. Nothing else is stubbed.
  **`crates/server/tests/s3_multipart_sessions.rs`** sets `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`
  once per process (`std::env::set_var`, precedent `crates/server/tests/log_env_directive.rs:27`)
  and never changes it. Every answer is **exact status + exact S3 code**:
  - **(A) Create.** `create_multipart_upload` (aws-sdk-s3) returns an upload id of 32 lowercase
    hex characters, and an `Open` `mpu:` record exists. Admission refused → `503 SlowDown`.
    A Create whose record cannot reach its later states inside the value ceiling (core's
    `Refusal::SessionTooLarge`, `crates/core/src/multipart/create.rs:342-350`), reached with a
    short key and a 100,000-byte ASCII `Content-Type` (`MAX_VALUE_BYTES`,
    `crates/core/src/metadata.rs:577`) → **`400 MetadataTooLarge`**, `<Message>` naming
    the measured bytes and the limit, with no new `mpu:` record and `mpuctl.count` unchanged.
    **Key length:** a key of 512 × `é` (1,024 bytes) creates a session; 512 × `é` + `a` (1,025
    bytes) → **`400 KeyTooLongError`** before admission, with no new record and the count
    unchanged (`MAX_KEY_BYTES`, `crates/gateway-s3/src/lib.rs:501`; enforced today only in the PUT
    arm, `:1898`). Ten concurrent Creates on an empty store all succeed (v7 answered a false
    `503 SlowDown` at aws-cli's default concurrency); if they do not and the cause is in #894's
    admission, report it in `build-notes.md` rather than changing core.
  - **(B) Abort.** On a live session → `204`. On a session **planted `Aborting`** as canonical
    bytes through the store handle → `204` (idempotent; planted, so no earlier drain can delete
    it under the assertion). After the session's drain and terminal delete have finished (poll
    to a deadline) → **`404 NoSuchUpload`** (`abort_answer`, `crates/core/src/multipart.rs:4868`;
    `0016:977`). An unknown well-formed id and a malformed id (`zz`) → `404 NoSuchUpload`. On a
    session **planted `Completing`** → **`409 OperationAborted`**, and on one **planted
    `Completed`** → **`404 NoSuchUpload`** (`abort_answer`, `crates/core/src/multipart.rs:4868-4873`;
    `0016:977`), each planted as canonical bytes and its record byte-identical afterwards. After
    each, object `k` (written before) still answers HEAD `200`.
  - **(C) Abort's bookkeeping, by deadline, never by sleep.** For a Create + Abort round trip over
    (H)'s store wrapper, the wrapper holds **the first commit after the fence** (with no parts,
    the terminal delete at the latest). Abort must answer `204` **while that commit is held**, with
    the `mpu:` record present and `mpuctl.count` unchanged: teardown is off the request path
    (`AbortOutcome::Fenced`, `crates/core/src/multipart.rs:4701-4704`), and an adapter that awaits
    the drain before answering times out here. Then release it: `mpu:` goes and `mpuctl.count`
    returns to its prior value. Read through `MetadataStore::scan`, polling to a deadline.
  - **(E) An upload id acts only on its own target.** With a live upload `U` on `/b/k` and a
    second existing bucket `b2`: Abort naming `U` on `/b/other` and on `/b2/k` → `404
    NoSuchUpload`, and afterwards `U` is still `Open`. With a live upload on `/b/a/k`, `DELETE
    /b%2Fa/k?uploadId=U` → `400 InvalidBucketName` (#667's classifier), and `U` is still `Open`
    with no second `mpu:` record. The check is the adapter's: core's Abort takes only the store
    and the id (`crates/core/src/multipart/abort.rs:282`), so compare the request's bucket and
    key with `SessionRecord::parent()` / `object()` (`crates/core/src/multipart.rs:2490`,
    `:2495`), spelled as Create spells them (`crates/core/src/multipart/create.rs:50-60`).
  - **(H) A dropped request never drops a commit that may have been sent.** Core's Create and
    Abort are not cancel-safe once a commit is sent (`create.rs:328-335`, which names #668 as
    the owner of the caller's deadline wiring; `abort.rs:277-281`). Required: each adapter call
    into `create` / `abort_session` runs to its end after the request is gone (for example,
    spawned on the role's runtime and awaited through its handle); no timeout wraps a core
    multipart call between the router and core; `CreateError::InDoubt` and `AbortError::InDoubt`
    answer **`500 InternalError`**, never a protocol answer, logged with the upload id when they
    carry one. **Test at the adapter boundary:** build the `Gateway` over a test-local store
    wrapper that logs every store call and can hold a chosen commit. Call
    `MultipartGateway::create_multipart_upload` (`crates/gateway-core/src/lib.rs:742`); once the
    wrapper reports the admission commit held, drop the future; release the commit by
    **applying its batch to the inner store and returning `CommitUnknownResult {
    may_still_commit: false }`** (a plain `Committed` makes core return with no further read,
    `create.rs:462`, so it proves nothing). The batch is applied only at release, inside the
    held commit's own future. Assert within a deadline: (a) a read of `mpu:<id>` after the
    release (core's settling read, `create.rs:448-455`); (b) a drop guard on the held commit
    future shows it ran to its return; (c) an `Open` `mpu:` record exists and `mpuctl.count` is
    one higher. The same for `abort_multipart_upload`, holding its fence commit. The wrapper
    **records the bytes its settling read of `mpu:<id>` returned** and the test asserts they
    decode to `Aborting` (`abort.rs:345-346`). It must not read the state from the store
    afterwards, because `Aborting` is transient once the drain runs (`0016:550`); the store only
    has to show the session not `Open`. Over the wire, with the wrapper answering every commit
    `CommitUnknownResult { may_still_commit: true }` unapplied, Create and Abort each answer
    `500 InternalError`.
  **`crates/server/tests/s3_multipart_durability_gate.rs`** holds legs E and P and nothing else, in **one
  `#[tokio::test]` function, in sequence**, with **two separate destinations, as production has**:
  a log capture installed process-wide before any gateway starts, and a **metrics-only** dispatch
  passed as `serve_s3`'s `metrics` argument, built with `DurabilityTelemetry::metrics_dispatch` as
  `crates/server/src/cli.rs:2392-2393`, `:2431` does (metrics-only on purpose,
  `crates/telemetry/src/lib.rs:153-161`). It is a separate binary because `tracing` caches callsite interest process-wide, and a gateway in
  the same process with no capturing subscriber can cache this leg's callsites disabled (the
  #214 race, `crates/custodian/tests/gc_telemetry.rs:6-13`). It sets and clears the variable
  itself:
  - **(E0) Refused unless declared.** Variable absent, and `false`: Create and Abort each
    answer **`503 ServiceUnavailable`** with code
    `ServiceUnavailable`, no `Retry-After`, and a `<Message>` naming
    `WYRD_S3_MULTIPART_REAPER_DEPLOYED`. Ordinary `PutObject`, GET and DELETE are unaffected.
    `true`: the verbs serve. Any other value (`yes`, `1`, empty) is refused at load: `serve_s3`
    returns an error before serving, and no request is answered.
  - **(E1) Alarmable.** While undeclared, a metric counted by the `DurabilityTelemetry`
    `tracing`→OTel bridge **and** an append-only audit event are emitted, in the shape of the
    workspace's other operator signals (`emit_reclaim` / `emit_malformed`,
    `crates/custodian/src/gc.rs:2195`, `:2264`; the seam, `crates/telemetry/src/lib.rs`). Read
    the metric back in-process through `gather_prometheus`, as
    `crates/custodian/tests/gc_telemetry.rs` does, and the audit event from the log capture. **Each
    destination must receive its own signal:** an audit event emitted under the metrics dispatch
    never reaches the log capture, so it fails here as it would lose the line in production.
  - **(E2) Repeating.** A second emission follows the first without a restart (an interval, not
    once at role entry), at **both** destinations.
  - **(E3) The negative case, without which the oracle is vacuous.** A declared gateway, run for
    more than two intervals, emits **no** such signal at either destination: read the counter and
    the capture before and after.
  - **(P) A profile skew is refused and alarmed** (`0016:348`: a gateway whose local profile
    differs from the ledger's "refuses to admit and alarms"). Core answers
    `Refusal::ProfileSkew { local, ledger }` (`crates/core/src/multipart/create.rs:425-432`) and
    raises no alarm of its own; the seam's arm drops both profiles
    (`crates/gateway-core/src/lib.rs:549-554`, whose doc wrongly says core alarms). So the
    **adapter** alarms, while it still holds both profiles, before mapping to the arm. After E3,
    with the variable `true`: plant `mpuctl` through the store handle as the canonical bytes of
    an admission record whose profile differs from the shipped one; a Create answers **`503
    ServiceUnavailable`**, code `ServiceUnavailable`, no `Retry-After`, with a `<Message>` saying
    this gateway's multipart profile differs from the fleet ledger's (no budgets in it); no new
    `mpu:` record exists and `mpuctl` is byte-identical. Each destination gets one signal per
    refused Create: an audit event in the log capture naming both profiles, and a counter read
    through `gather_prometheus`. Both are distinct from E's, so E3's negative read is unaffected.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** n/a for the verbs (new functionality). On a base with #667, every form above
  answers `501 NotImplemented`.
- **Falsifiability:** assertion-red, in-process, **on a base that carries #667 and every
  external prerequisite** (see `Ordering note`). Every leg asserts an exact status the base does
  not give (`501`), or a store effect the base never produces. (E0)'s declared arm reds because
  the base ignores the variable. (H) reds because the base sends no commit for the wrapper to
  hold, so the wait for it times out. **Neither test file may reference anything this child
  adds:** not the new `MultipartRefusal` arm, not a new setter, not a new dev-dependency. Use
  base-visible symbols (`cli::serve_s3`, the `MultipartGateway` trait, `Gateway::new` /
  `with_chunk_size`, `RedbMetadataStore::in_memory`, `MetadataStore::scan`, `WriteBatch`, `mpu_key`,
  `decode_session_record`), and seed or read raw record bytes through the store handle where
  nothing else reaches. Record in `build-notes.md` the base commit, that it contains each
  prerequisite's code, and how many tests ran and failed on the RED leg.
- **Invariant to restore:** a session verb answers exactly the cell of 0016's decision-3 table
  for the session's state, a commit once sent is never abandoned by a dropped request, and
  multipart is never served on a deployment that has not declared the reaper that is the only
  exit for several of its states.
- **Scope:** replace the Create and Abort bodies of the composition-root impl
  (`crates/server/src/lib.rs:799-890`) with calls into `create` (#894) and `abort_session`
  (#895), spawning the drain after Abort with the functions #1012 and #1013 land; the
  target check (E); the cancellation ownership and in-doubt answer (H). **Create's profile:**
  the adapter passes the shipped profile, the five public constants `mpuctl` stores
  (`W_REF`, `MAX_PART_CHUNKS`, `MAX_PARTS_PER_SESSION`, `MAX_INFLIGHT_PARTS`,
  `MAX_STAGED_CHUNKS`, `crates/core/src/multipart.rs:5792-5972` on f54db83), which are core's
  private `SHIPPED_PROFILE` (`:5981`). Build it through the profile's wire spelling, as
  `crates/core/tests/multipart_create.rs:103-123` does, or make `SHIPPED_PROFILE` public (the one
  core edit allowed here); say which. It maps `ProfileSkew` to `503 ServiceUnavailable` and
  raises its alarm (P). **Who owns the store for a spawned call (H):** `Gateway` holds `meta: M`
  by value (`crates/server/src/lib.rs:131-134`), the trait methods take `&self`
  (`crates/gateway-core/src/lib.rs:742`), and `MetadataStore` has no `Clone` bound
  (`crates/traits/src/lib.rs:1347`), so a task that outlives the request cannot borrow the
  store. `Gateway` therefore holds its metadata store in shared ownership internally (for
  example `meta: Arc<M>`, wrapped inside `Gateway::new`), and a spawned call owns a clone.
  `Gateway::new`, `with_chunk_size`, the type parameters and the trait's `&self` receivers keep
  their signatures; every internal use of `self.meta` is adapted; the impl's existing bounds
  (`M: MetadataStore + Send + Sync + 'static`, `crates/server/src/lib.rs:804-808`) already admit
  the spawned task. #669 and #670 extend the same ownership to the chunk store if their verbs
  need it. In
  `crates/gateway-s3/src/lib.rs`: replace #667's Create and Abort `501` arms with dispatch, the
  `InitiateMultipartUploadResult` body, the status/code mapping, and the Create key-length refusal.
  **The gate (E0)** is evaluated at the one point every routed multipart verb passes through
  after classification and before the seam call, so #669 and #670 put their verbs behind it by
  routing through that point. Ill-formed forms keep #667's `400`s whether or not the gate is
  declared. In `crates/server/src/cli.rs`: parse `WYRD_S3_MULTIPART_REAPER_DEPLOYED` (`true` /
  `false`, absent = `false`, anything else refused) in `cmd_s3` before it binds, beside
  `parse_s3_chunk_size` (`:2612`), and again in `serve_s3` (`:2658`) before it serves, as
  `serve_s3_role` re-checks the chunk size. The composition root owns it (ADR-0010). `serve_s3`,
  `serve_s3_role`, `S3Gateway::new` and `Gateway::new` keep their signatures. It is an
  environment variable, not a flag, so the tests compile on the reverted base. The repeating
  alarm (E1–E3). **Where the gate refuses:** in the S3 layer, before any seam call, and
  refuse-unless-declared holds for every way a gateway is built: through `serve_s3` with the
  variable absent or `false`, and through `S3Gateway::new` directly with no declaration given.
  The migrated assertions below rely on both. In `crates/gateway-core`: **only** a
  `MultipartRefusal::SessionTooLarge { bytes: u64, limit: u64 }` arm mirroring core's refusal
  (`crates/core/src/multipart.rs:4584`), keeping the enum doc's arm-for-arm claim
  (`crates/gateway-core/src/lib.rs:514`) true, and the `ProfileSkew` arm's doc corrected (the
  adapter alarms, not core, P); optionally one seam arm for a gateway-side `503` (#670 may
  reuse it for its restored-image gate), say whether you added one. **Existing assertions this
  change contradicts, migrated here.** Each suite must pass afterwards. Only the expected
  answer of the Create and Abort rows changes: none of these suites declares the reaper, so the
  gate refuses them with `503 ServiceUnavailable` naming the variable. Every protection the old
  rows gave stays: the encoded selectors, all three upload-id spellings, the ill-formed `400`s,
  no fall-through to an object or listing verb, the object left in place. The other four verbs
  keep #667's `501` (they are #669's and #670's):
  - `crates/server/tests/s3_multipart_routing.rs` (through `serve_s3`, variable unset): the
    Create and Abort rows of `percent_encoded_spellings_classify_as_their_decoded_key`
    (`:617-632` on f54db83) and of `well_formed_multipart_shapes_answer_501_naming_the_operation`
    (`:703-720`).
  - `crates/server/tests/multipart_gateway_seam.rs`: leg 1 calls the real adapter directly (no
    gate), so Create on the absent container `b` answers `Refused(NoSuchContainer)` and Abort of
    the malformed id `u` answers `Refused(NoSuchUpload)` (`:109-111`). Leg 1 shares the helper
    `assert_every_verb_not_implemented` (`:141-210`) with the `NoMultipart` trait-default test,
    so give leg 1 its own assertions and leave the helper and that test unchanged. In
    `every_multipart_form_still_answers_501_without_entering_the_seam` (`:389-403`, via
    `S3Gateway::new`), the Create and Abort forms answer `503`, and both counters stay `0`.
  - `crates/gateway-s3/src/lib.rs`, unit test `the_router_answers_each_query_route_and_reaches_no_write`
    (`:5705-5716`): the Create and Abort rows; keep its "a `501` names its selector" check on a
    row that still answers `501`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs` (via `S3Gateway::new`): the
    `CreateMultipartUpload` and `AbortMultipartUpload` probe cases (`:1090-1133`); the probe
    still proves the request reaches the gateway. Docs:
  the two operations, the variable and the refusal in
  `docs/design/architecture/06-runtime-view.md` (and `03-context-and-scope.md` if it lists
  verbs). **Capability matrix:** if `crates/validate/src/matrix.rs` exists on your base, move the
  two rows from `unsupported(#508)` to `supported, not checked (#750)` in the `pre-0.1`
  profile, in place, and update the exact-row assertion in
  `crates/validate/tests/capability_matrix.rs`. Nothing else under `crates/validate/` except
  the two probe cases above; if the matrix file is absent, do nothing there. / out of scope: UploadPart, ListParts and
  ListMultipartUploads (#669); Complete
  and the restored-image gate (#670); the protocol, records, admission and drain themselves
  (#894, #895, #659); the reaper (#625) and the operator exit (#633); the trait's methods and
  bounds; single-PUT behaviour (#671, closed: `crates/server/tests/s3_http_wire.rs`'s lengthless
  test stays green and unmodified); any file under `docs/design/adr/` or `docs/design/specs/`;
  any edit to 0016.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_sessions.rs` (NEW), `crates/server/tests/s3_multipart_durability_gate.rs` (NEW)
- **Difficulty:** high
- **Do model:** opus-max
- **Depends on:** 667, 1030, 1007, 1008, 1009, 1010, 1011, 1013, 1085
- **Conflicts with:** 1016, 1018, 1019
- **Ordering note:** **#927 was split on 2026-11-01** into #1027, #1028, #1029 and #1030, and a split parent counts as met at once, so this field now names #1030, the last of the four. This bundle leads to or is the production caller, so it needs the whole commit (`0016:234-268`). Read #927 in this brief as those four slices. wave 2 of #508's split, on #667 (child-1). **The prerequisites are all resolved, and nothing is left to add to `Depends on`.** Merged to
  `main`: #813 (PR #824), #814 (#826), #808 (#822), #810 (#857), #693 (#799), #894 (#908), #895
  (#909), #932 (#942), #933 (#965), #653 (#930). The split parents map to the field: #927 to
  1030, which brings 1027 to 1029; #658 to 1007 to 1011; #659 to 1013 and 1014, which bring 1012; and #1014 was split on 2026-11-18 into #1083, #1084 and #1085, so this field names #1085, which brings the other two.
  Where this brief says #658 or #659, read those children. **#1007 is COMPLETE with no published
  branch**, so it must be published and carried or merged first (#1008's note says how). A
  prerequisite reaches the base only through the same `pdca flow` batch or by merging to `main`
  first; COMPLETE alone does not fold it. The drain and terminal delete
  are what Abort needs. `Conflicts with` names the children of #625 and #633 that edit
  `crates/server/src/cli.rs`. **Sign-off obligation:** do not mark ready or merge before #625 and #633 have
  merged (`0016:234-268`). If #939's split is ever in a batch with this child while
  `crates/validate/src/matrix.rs` is not on `main`, declare a `Conflicts with` between them
  first.
- **Verification posture:** DEFAULT for (A), (B), (E), (E0)–(E3), (H). (C) is DEFAULT with
  a deadline: poll the store to a deadline, never sleep past a lease TTL.
- **Production reach:** real HTTP through the real router, SigV4 verifier, gateway and commit
  protocol, with only the metadata backend an in-memory double. The deployed system lacks the
  reaper until #625 lands, and that is why the gate defaults to refusing.
- **Citations expected:** cite `path:line` on your base for every change. Mirror:
  `crates/gateway-core/src/lib.rs:710-834` (the landed trait and its contract); the impl at
  `crates/server/src/lib.rs:799-890`; `crates/server/src/cli.rs:2320` (`cmd_s3`), `:2612`,
  `:2658-2700` (`serve_s3` and its metrics dispatch); `crates/server/tests/s3_gateway_cluster.rs:41`
  (an in-process caller of the same public module). Salvage the harness from
  `results/issue_508/s3_multipart_upload.rs:1-389` and the Create/Abort cells of
  `verb_by_state_answers_are_exact` (`:881`); do **not** carry over its lifecycle legs. Size
  budget: about 75–90 KB.
- **Prior-art check (triage cycles):** #508's attempts: v6 §9 (racing second-Abort test),
  v7 §9 (`with_reaper` had no caller; Create's false `503 SlowDown` under ordinary concurrency),
  `review-batch.md` (a `409 OperationAborted` loser). The plan review
  (`plan-advisory-plan-reviewer.md`, 2026-10-22) found the Create key-length bypass and the
  transient-`Aborting` oracle. The reaper-absent posture was settled by Eduard Ralph on
  2026-07-26: refusal on an explicit declaration, plus the repeating alarm. It supersedes v7's
  warn-only reading (`review-rejected.md:8`) and #670's issue text.
- **Disposition hint:** likely-fix

Plan-review response (2026-11-01, revision pass): all four findings hold. The landed claim and the two dependency lists are reconciled, with #659 mapped to its children. Leg B gains the `Completing` and `Completed` cells. Leg C now answers `204` while a post-fence commit is held, so a synchronous drain fails. Leg E separates the log and metrics destinations, so an audit line lost in production fails the test.

Plan-review response (2026-11-18, revision pass): all three findings hold, checked on f54db83. (1) New leg P: a mismatched `mpuctl` profile gets `503 ServiceUnavailable` and leaves records and count unchanged, and the adapter raises the alarm (audit event plus counter), because core raises none and the seam drops both profiles. Scope names the shipped profile the adapter passes and corrects the seam doc. (2) Scope now lists the existing assertions to migrate, and the criterion requires those suites to pass. The list adds two the review missed, a gateway-s3 unit test and the validate smoke probes, and it pins the gate in the S3 layer as refuse-unless-declared, so the migrated answers are exact. (3) Scope names the ownership change (store held in shared ownership inside `Gateway`, `Gateway::new` and the trait unchanged) that lets a spawned call outlive the request.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Re-plan with the gateway-side cleanup after Abort removed; it belongs to the reaper. 0016 lets the reaper do the teardown (0016:575-576), and this slice's gate already requires a deployed reaper. - Drop the inline drain after Abort and the new public `drain_inline` entry point in crates/custodian. Abort answers 204 after the fence, and the reaper does the drain and terminal delete. Leg (B)'s "404 after drain" and leg (C)'s "mpu: goes, count returns" must be restated so they don't depend on a gateway drain (for example, run the custodian's reaper pass in the test, or assert only the fence). - Removing it also removes three round-1 bugs: the drain skipped the mpuctl profile check (0016:348, :2063), each repeated Abort spawned another unbounded store-wide drain, and the drain's JoinHandle was discarded (AGENTS.md:196). If inline cleanup is ever wanted, it goes in #659's line with all three fixed. - Two bugs remain for the verbs and the next brief must name them: (1) served Create/Abort discard the request body and the SigV4 payload context before mutating (dispatch.rs:181). Validate bounded body framing and the payload digest before the seam call (AGENTS.md:176), with negative wire tests showing no metadata change. (2) A carriage return in a key goes out unescaped in the XML <Key> (xml10_text/xml_escape). Emit &#13; and add a parsed round-trip test. - E3's negative alarm test must take its baseline before the declared gateway starts. - Size: round 1 was 233 KB / 23 files (15 production, 2.2x the 55 KB estimate), and mutants timed out. Consider the sizer's seam: the gate and repeating alarm first, in front of the existing 501s, then the verbs behind it.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Re-plan with the gateway-side cleanup after Abort removed; it belongs to the reaper. 0016 lets the reaper do the teardown (0016:575-576), and this slice's gate already requires a deployed reaper.
  - Drop the inline drain after Abort and the new public `drain_inline` entry point in crates/custodian. Abort answers 204 after the fence, and the reaper does the drain and terminal delete. Leg (B)'s "404 after drain" and leg (C)'s "mpu: goes, count returns" must be restated so they don't depend on a gateway drain (for example, run the custodian's reaper pass in the test, or assert only the fence).
  - Removing it also removes three round-1 bugs: the drain skipped the mpuctl profile check (0016:348, :2063), each repeated Abort spawned another unbounded store-wide drain, and the drain's JoinHandle was discarded (AGENTS.md:196). If inline cleanup is ever wanted, it goes in #659's line with all three fixed.
  - Two bugs remain for the verbs and the next brief must name them: (1) served Create/Abort discard the request body and the SigV4 payload context before mutating (dispatch.rs:181). Validate bounded body framing and the payload digest before the seam call (AGENTS.md:176), with negative wire tests showing no metadata change. (2) A carriage return in a key goes out unescaped in the XML <Key> (xml10_text/xml_escape). Emit &#13; and add a parsed round-trip test.
  - E3's negative alarm test must take its baseline before the declared gateway starts.
  - Size: round 1 was 233 KB / 23 files (15 production, 2.2x the 55 KB estimate), and mutants timed out. Consider the sizer's seam: the gate and repeating alarm first, in front of the existing 501s, then the verbs behind it.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_668/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
