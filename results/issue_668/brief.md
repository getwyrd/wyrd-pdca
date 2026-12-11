# Brief — issue 668 / multipart-session-verbs

> Do reads ONLY this file. **Iteration 2** of #668 (tracker #668, second of four children of
> #508). Serve `CreateMultipartUpload` and `AbortMultipartUpload` over core's Create and Abort,
> behind a gate that refuses multipart unless the deployment declares a reaper. **The reaper, not
> the gateway, tears down an aborted session:** Abort answers `204` once its fence lands and
> starts no drain. Attempt 1 (`iteration-v1/`) was sent back to Plan at sign-off for three
> things this brief changes: (1) it ran an inline drain after Abort, which is now forbidden;
> (2) it mutated before checking the request body; (3) it sent a carriage return in a key raw
> in the XML. **Read first:** 0016's verb × state table (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:973-979`,
> the Abort row `:977`), the reaper requirement `:234-268`, and the `Aborting` row of the
> teardown table `:575`, which names the reaper as a driver. Every `path:line` here is on
> getwyrd/wyrd `origin/main` @ `20d7937`. Re-locate it if your base differs.
> **Scope differs from #668's tracker text, by #508's accepted split** (Eduard Ralph, 2026-12-07;
> `results/issue_508/split-proposal.md`, child 3 and "For the human" item 2). ListParts and
> ListMultipartUploads moved to #669, and with them their real pagination, the unknown-bucket
> `404 NoSuchBucket` and their verb × state rows. #669's brief asserts all three (its legs D and
> D2). The reaper gate and alarm came here from #670. This bundle serves Create and Abort only.

- **Slug:** multipart-session-verbs
- **Track:** alpha
- **Kind:** enhancement
- **Defect:** on `main` Create and Abort are classified (#667) but answer `501 NotImplemented`.
  Their composition-root bodies are placeholders (`crates/server/src/lib.rs:821-832`, `:867-878`).
  Nothing refuses multipart on a deployment with no reaper, although 0016 calls such a
  deployment misconfigured and requires the refusal or alarm to be visible (`0016:264-268`).
  `mpuctl.count` counts every `mpu:` record in any state and drops only at the terminal delete
  (`0016:348`). So without a reaper, aborted and abandoned sessions fill admission for good.
  Separately, the shared XML escaper (`crates/gateway-s3/src/error.rs:14-27`) writes a carriage
  return as-is, and XML 1.0 §2.11 makes every parser read that as a line feed. Any key holding
  `\r` therefore comes back wrong in every XML response. That includes bulk delete's rows today, as
  `crates/validate/tests/s3_client_smoke_verbs.rs:614-620` records on purpose.
- **Success criterion:** the existing suites that Scope lists pass with their Create and Abort rows
  migrated, and two NEW test files pass. Each new file serves the gateway in-process through
  `wyrd_server::cli::serve_s3` over a `wyrd_server::Gateway` that the test builds over
  `RedbMetadataStore::in_memory`. The test keeps its own handle to that store through a
  test-local wrapper type over `Arc<RedbMetadataStore>` that implements `MetadataStore` by
  delegation. Nothing else is stubbed. Every answer is asserted as **exact status + exact S3 code**.
  **`crates/server/tests/s3_multipart_sessions.rs`** sets `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`
  once per process (`std::env::set_var`, precedent `crates/server/tests/log_env_directive.rs:27`)
  and never changes it:
  - **(A) Create.**
    - `create_multipart_upload` (aws-sdk-s3) returns an upload id of 32 lowercase hex
      characters. An `Open` `mpu:` record then exists whose `clock_source()` is
      `WALL_CLOCK_SOURCE` (`crates/core/src/multipart/session.rs:209`), with `created_at_millis()`
      inside the test's wall-clock window. Any other clock identity is foreign to the deployed
      reaper (`crates/server/src/custodian.rs:520-525`), which would never judge the session.
    - With `mpuctl` planted at its cap (`count == max_sessions`, the shipped profile) as canonical
      bytes through the store handle → `503 SlowDown`.
    - A short key with a 100,000-byte ASCII `Content-Type` makes the record unable to reach its
      later states inside the value ceiling (`MAX_VALUE_BYTES`, `crates/core/src/metadata.rs:191`;
      core's `Refusal::SessionTooLarge`, `crates/core/src/multipart/create.rs:345-351`) →
      **`400 MetadataTooLarge`**, with a `<Message>` naming the measured bytes and the limit.
    - A key of 512 × `é` (1,024 bytes) creates a session. 512 × `é` + `a` (1,025 bytes) →
      **`400 KeyTooLongError`**, refused before admission (`MAX_KEY_BYTES`,
      `crates/gateway-s3/src/dispatch.rs:36`, today enforced only in the PUT arm, `:218`).
    - In every refused case above: no new `mpu:` record, and `mpuctl` is byte-identical.
    - Ten concurrent Creates on an empty store all succeed. If they do not and the cause is in
      core's admission, report it in `build-notes.md` rather than changing core.
    - **Key identity in the XML (D).** Creates of `cr\rkey` and `crlf\r\nkey` each answer `200`.
      The raw body holds no carriage-return byte, and the SDK's parsed `key()` equals the key
      sent. A key `ctl\u{1}key` (U+0001, outside XML 1.0's `Char` production, §2.2, so no escape
      can carry it) also answers `200`. Its raw body parses with roxmltree, carries the upload id,
      holds **no `<Key>` element** and no U+0001 byte, and the SDK's `key()` is `None`. The new
      `mpu:` record's `object()` (`session.rs:446`) is exactly `b/ctl\u{1}key`, so the session
      targets the key as sent: the response leaves the name out rather than alter it.
  - **(B) Abort.**
    - On a live session → `204`.
    - On a session **planted `Aborting`** as canonical bytes → `204` (idempotent).
    - On a session **planted `Completing`** → **`409 OperationAborted`**.
    - On a session **planted `Completed`** → **`404 NoSuchUpload`** (`abort_answer`,
      `crates/core/src/multipart/answers.rs:572-579`; `0016:977`).
    - Each planted record is byte-identical afterwards.
    - An unknown well-formed id, and the malformed id `zz` → `404 NoSuchUpload`.
    - After each case, object `k` (written before) still answers HEAD `200`.
  - **(C) Abort's teardown is the reaper's, not the gateway's.** Run a Create, then an Abort, over
    a store wrapper that logs every commit.
    - The Abort answers `204`. The `mpu:` record is then `Aborting`, with its
      `retire:bytes:` teardown obligation present, and `mpuctl.count` is unchanged.
    - A second Abort of the same id answers `204`. Across both Aborts the wrapper has logged
      **exactly one** commit after the Create: the fence. The gateway sends no teardown commit.
      Core's `AlreadyAborting` writes nothing (`crates/core/src/multipart/abort.rs:11`).
    - Then run the **deployed reaper's record-only pass** over the same store: `wyrd_custodian::reconcile_step`
      with only the `reaper` input (the arm at `crates/custodian/src/reconciliation.rs:244-262`
      that the operator one-shot and the no-fleet role take). Use `ReaperPolicy::default()`, the
      `clock_source` `WALL_CLOCK_SOURCE` and a `wyrd_testkit::ManualClock` at the wall time.
      Repeat until the `mpu:` record is gone, at most 8 passes, none `Blocked`.
    - Afterwards `mpuctl.count` is back to its value before the Create, and an Abort of the id
      answers **`404 NoSuchUpload`**.
  - **(E) An upload id acts only on its own target.** Take a live upload `U` on `/b/k` and a
    second existing bucket `b2`.
    - Abort naming `U` on `/b/other` and on `/b2/k` → `404 NoSuchUpload`, and `U` is still
      `Open` afterwards.
    - With a live upload on `/b/a/k`, `DELETE /b%2Fa/k?uploadId=U` → `400 InvalidBucketName`
      (#667's guard, `crates/gateway-s3/src/dispatch.rs:383-385`). `U` is still `Open` and no
      second `mpu:` record exists.
  - **(W) Nothing changes until the request has arrived whole and as signed.** Send requests raw
    over TCP, signed with `wyrd_gateway_s3::sigv4::sign` as `crates/server/tests/s3_multipart_routing.rs:345`
    does. Each case runs against Create on `/b/k2` and against Abort of a live `U`:
    - (W1) The signed `x-amz-content-sha256` is the digest of the empty body, and the body is `x`
      with `Content-Length: 1` → **`400 XAmzContentSHA256Mismatch`**.
    - (W2) `Content-Length: 10`, three bytes sent, then the write half shut → no `2xx` answer.
    - (W3) `Transfer-Encoding: chunked` with a malformed chunk-size line → no `2xx` answer.
    - (W4) `x-amz-content-sha256: STREAMING-AWS4-HMAC-SHA256-PAYLOAD` (with
      `x-amz-decoded-content-length: 0`) and a body that is not aws-chunked framing →
      **`400 InvalidRequest`**.
    - (W5) A body one byte over the cap Do picks (named in the module doc) →
      **`400 MaxMessageLengthExceeded`**, refused before the whole body is held.
    - After every W case: no new `mpu:` record, `mpuctl` byte-identical, and `U` still `Open`,
      byte-identical.
    - Positive control: Create and Abort with an intact empty body under `UNSIGNED-PAYLOAD` are
      served (`200` / `204`) exactly as a signed one is.
  - **(H) A dropped request never drops a commit that may have been sent.** Core's Create and Abort
    are not cancel-safe once a commit is sent (`create.rs:328-335`, which names #668 as owner of
    the caller's deadline wiring; `abort.rs:297-301`).
    - **Required:** each adapter call into `create_session` / `abort_session` runs to its end
      after the request is gone.
    - No timeout wraps a core multipart call between the router and core. The bound is the
      store's own deadlines (`crates/traits/src/lib.rs`, "Operational envelope").
    - `CreateError::InDoubt` and `AbortError::InDoubt` answer **`500 InternalError`**, never a
      protocol answer, logged with the upload id.
    - **Test at the adapter boundary:** build the `Gateway` over a test-local store wrapper that
      logs every store call and can hold a chosen commit.
    - Call `MultipartGateway::create_multipart_upload` (`crates/gateway-core/src/lib.rs:747`).
      Once the wrapper reports the admission commit held, drop the future.
    - Release the commit by **applying its batch to the inner store and returning
      `CommitUnknownResult { may_still_commit: false }`**. A plain `Committed` makes core return
      with no further read (`create.rs:462`), so it proves nothing. The batch is applied only at
      release, inside the held commit's own future.
    - Assert within a deadline: (a) a read of `mpu:<id>` after the release (core settles before
      it returns, `create.rs:275-282`); (b) a drop guard on the held commit future shows it ran
      to its return; (c) an `Open` `mpu:` record exists and `mpuctl.count` is one higher.
    - The same for `abort_multipart_upload`, holding its fence commit. The wrapper **records the
      bytes its next read of `mpu:<id>` returned**, and the test asserts they decode to
      `Aborting`.
    - Over the wire, with the wrapper answering every commit with an unapplied
      `CommitUnknownResult { may_still_commit: true }`, Create and Abort each answer
      `500 InternalError`.
  **`crates/server/tests/s3_multipart_durability_gate.rs`** holds legs E0–E3 and P and nothing
  else, in **one `#[tokio::test]` function, in sequence**. It sets and clears the variable itself.
  It uses **two separate destinations, as production does**:
  - a log capture installed process-wide before any gateway starts;
  - a **metrics-only** dispatch passed as `serve_s3`'s `metrics` argument, built with
    `DurabilityTelemetry::metrics_dispatch` as `crates/server/src/cli/s3_role.rs:83-84` does
    (metrics-only on purpose, `crates/telemetry/src/lib.rs:148-158`).

  It is a separate binary because `tracing` caches callsite interest process-wide (the #214 race,
  `crates/custodian/tests/gc_telemetry.rs:6-13`).
  - **(E0) Refused unless declared.**
    - Variable absent, and `false`: Create and Abort each answer **`503 ServiceUnavailable`**
      with code `ServiceUnavailable`, no `Retry-After`, and a `<Message>` naming
      `WYRD_S3_MULTIPART_REAPER_DEPLOYED`. Ordinary `PutObject`, GET and DELETE are unaffected.
    - `true`: the verbs serve.
    - With the variable absent, `false` and `true`, a ListMultipartUploads (`GET /b?uploads`) still answers
      `501 NotImplemented` naming the operation: the gate passes no verb that is not served.
    - Any other value (`yes`, `1`, empty): `serve_s3` returns an error before serving, and no
      request is answered.
  - **(E1) Alarmable.** While undeclared, two signals are emitted, in the shape of the workspace's
    other operator signals (`emit_reclaim`, `crates/custodian/src/gc.rs:2350`; `emit_malformed`,
    `:2419`):
    - a metric counted by the `DurabilityTelemetry` `tracing`→OTel bridge, read back in-process
      through `gather_prometheus` (`crates/telemetry/src/lib.rs:174`);
    - an append-only audit event, read from the log capture.

    **Each destination must receive its own signal.** An audit event emitted under the metrics
    dispatch never reaches the log capture, so it fails here as it would lose the line in
    production.
  - **(E2) Repeating.** A second emission follows the first without a restart (an interval, not
    once at role entry), at **both** destinations.
  - **(E3) The negative case.** **Take the baseline (counter value and capture length) before
    the declared gateway is started.** Then start it and run it for more than two intervals:
    neither destination shows a new signal. Without this case the E1 oracle is vacuous.
  - **(P) A profile skew is refused and alarmed** (`0016:348`: such a gateway "refuses to admit
    and alarms"). Core answers `Refusal::ProfileSkew { local, ledger }` (`create.rs:427-432`) and
    raises no alarm. The seam's arm drops both profiles, and its doc wrongly says core alarms
    (`crates/gateway-core/src/lib.rs:550-554`). So the **adapter** raises the alarm while it
    still holds both profiles.
    - After E3, with the variable `true`, plant `mpuctl` through the store handle as the canonical
      bytes of an admission record whose profile differs from `Budget::shipped()`.
    - A Create then answers **`503 ServiceUnavailable`**, code `ServiceUnavailable`, no
      `Retry-After`, with a `<Message>` saying this gateway's multipart profile differs from the
      fleet ledger's. No budgets appear in the message.
    - No new `mpu:` record exists, and `mpuctl` is byte-identical.
    - Each refused Create sends one signal to each destination: an audit event in the log capture
      naming both profiles, and a counter read through `gather_prometheus`. Both are distinct
      from E's signals, so E3's negative read is unaffected.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:**
- **Conflicts with:**
- **Ordering note:** every prerequisite is merged on `main` @ `20d7937`, so `Depends on` is
  empty. Attempt 1 checked each in that base: #667 (PR #1033), #1027–#1030, #1007–#1011, #1012
  and #1013 (PR #1082), and #1083–#1085 (PR #1179). #669 depends on this bundle and #670 on
  #669, so the batch's order comes from their fields. No bundle in the batch shares a file with
  this one. With no gateway drain, nothing here touches `crates/custodian` (#1098's crate).
  **Sign-off obligation (`0016:234-268`):** do not mark ready or merge before #625 has merged.
  #633 closed on 2026-12-07; #625 is open, and its last child #1098 is in this batch.
  **Tracker obligation (the human's):** #668's and #669's issue bodies still carry the pre-split
  scope (checked 2026-12-11). Edit them to match the split before this PR closes #668, so that
  closing it does not claim ListParts, ListMultipartUploads or their pagination.
- **Difficulty:** high
- **Do model:** opus-max
- **Falsifiability:** assertion-red, in-process, on `main` @ `20d7937` (the gate's base: no
  `Onto branch`, not a wave > 0 dependent).
  - Every leg except W2/W3 asserts an exact status the base does not give (it answers `501`), or
    a store effect the base never produces. E0's declared arm reds because the base ignores the
    variable. H reds because the base sends no commit for the wrapper to hold, so the wait times
    out. C reds at its first `204`.
  - **W2 and W3 are green on the base by construction:** it mutates nothing and answers `501`.
    Demonstrate their red the other way: build the patch with the body check temporarily
    removed, and record in `build-notes.md` that W2 and W3 (and W1, W4, W5) then fail.
  - **Neither test file may reference anything this slice adds:** no new `MultipartRefusal` arm,
    no new setter, no new dev-dependency.
    - Use base-visible symbols: `cli::serve_s3`, `Gateway::new`, the `MultipartGateway` trait,
      `RedbMetadataStore::in_memory`, `MetadataStore`, `WriteBatch`, `mpu_key`, `MPUCTL_KEY`,
      `decode_session_record`, `decode_admission_record`, `WALL_CLOCK_SOURCE`, `Budget::shipped`,
      `wyrd_gateway_s3::sigv4::sign`.
    - For C, also `wyrd_custodian::{reconcile_step, ReaperContext, ReaperPolicy, Custodian, FencedZone}`,
      `wyrd_coordination_mem::MemCoordination` and `wyrd_testkit::ManualClock`. All three crates
      are regular dependencies of `wyrd-server` already.
  - **The C4 verify gate stops at the first failing test binary on its RED leg.** Attempt 1's
    log showed only the gate file's red (`iteration-v1/gate-logs/C4-verify.log:20-42`). So run
    each new file alone against the reverted base, and record its own red (how many tests ran
    and failed) in `build-notes.md`, with the base commit.
- **Invariant to restore:** six properties, each with its source.
  - Each session verb answers exactly the decision-3 cell for the session's state (`0016:973-979`).
  - Neither verb changes metadata until the request it acts on has arrived whole and matches its
    signature. Torn, truncated or oversize input is an error, never silently accepted (AGENTS.md:176-179).
  - A commit once sent is never abandoned by a dropped request (`create.rs:328-335`,
    `abort.rs:297-301`).
  - An aborted session's teardown is left to the reaper, which 0016 names as a driver of that
    exit (`0016:575`).
  - Multipart is never served on a deployment that has not declared the reaper, the only exit
    for several states (`0016:234-268`).
  - Every key and name the gateway writes into an XML response, when each of its characters is
    one XML 1.0 can carry (the `Char` production, §2.2), reads back through a conforming XML 1.0
    parser as itself (§2.11 for `\r`; AGENTS.md "Serialization identity"). A name holding any
    other character is never sent altered in a response this slice builds: Create leaves its
    element out (A). Listing and bulk-delete keep today's output for such names (out of scope).
- **Scope:**
  - **Composition root (`crates/server`).**
    - Replace the Create and Abort bodies of the multipart impl (`crates/server/src/lib.rs:815-878`)
      with calls into `create_session` (`crates/core/src/multipart/create.rs:336`) and
      `abort_session` (`abort.rs:302`). A new adapter module under `crates/server/src/` is fine.
    - Create spells the target as a `PutObject` to the same key does (`create.rs:49-60`: the
      bucket, `ROOT` as parent, `<bucket>/<key>` as name). It stamps the session from the
      access layer's wall clock (`crates/server/src/lib.rs:1035`) under `WALL_CLOCK_SOURCE`, and
      passes `Budget::shipped()` (`crates/core/src/multipart/admission.rs:57`). No core edit.
    - Map `ProfileSkew` to `503 ServiceUnavailable` and raise its alarm (P).
    - Do the target check (E). Core's Abort takes only the store and the id, so compare the
      request with `SessionRecord::parent()` / `object()` (`session.rs:441`, `:446`).
    - Handle cancellation and the in-doubt answer (H).
    - **No drain, teardown or second commit after Abort's fence:** Abort's answer is the fence
      (`AbortOutcome::Fenced`, `answers.rs:404-414`), and the reaper does the rest.
    - The `ListParts` / `ListMultipartUploads` placeholder bodies stay (#669 serves them, by the
      split named in the header). Only their "#668 replaces this body" comments
      (`crates/server/src/lib.rs:886`, `:894`) may change, to #669.
  - **Who owns the store for a call that outlives its request (H).**
    - Why a change is needed: `Gateway` holds `meta: M` by value (`lib.rs:131-132`), the trait
      methods take `&self`, and `MetadataStore` has no `Clone` bound
      (`crates/traits/src/lib.rs:1347`).
    - So `Gateway` holds its metadata store in shared ownership internally, wrapped inside
      `Gateway::new` (`lib.rs:163`), and every internal use of `self.meta` is adapted.
    - `Gateway::new`, `with_chunk_size`, the type parameters and the trait's receivers keep their
      signatures. The impl's bounds (`lib.rs:815-820`) already admit a task that outlives the
      request.
    - That call is the request's own commit, not a helper task. AGENTS.md:196's abort-on-drop
      rule is satisfied by the core call ending at the store's deadlines, never by aborting it.
      Say so in the module doc, citing `create.rs:328-335`.
  - **S3 layer (`crates/gateway-s3`).**
    - In `multipart.rs` (`:55-79`): replace #667's Create and Abort `501` arms with dispatch.
      Add the `InitiateMultipartUploadResult` body, the status/code mapping and the Create
      key-length refusal.
    - **The body check (W)** runs before any seam call, on both multipart query routes
      (`dispatch.rs:134-135`, `:172-173`). Today those routes carry neither the body nor the
      verified `PayloadHash` (`dispatch.rs:42`, `:49`).
      - It reads the body bounded, as bulk delete does (`bulk_delete.rs:77-91`, `:166-210`), and
        verifies it per payload mode.
      - The match over `PayloadHash` is exhaustive. `UNSIGNED-PAYLOAD` is accepted with its
        framing checked.
      - Reuse the existing codes (`error.rs:225-275`).
    - **The gate (E0)** is evaluated at the one point every **served** multipart verb passes
      after classification and before the seam call. A verb whose arm still answers #667's `501`
      returns before that point and never meets the gate. #669 and #670 put their verbs behind it
      when they replace their `501` arms. The answers, for both postures:

      | Request | Declared (`true`) | Undeclared (absent, `false`, or `S3Gateway::new` direct) |
      |---|---|---|
      | Any ill-formed multipart form | #667's `400` | #667's `400` |
      | Create, well-formed | served (A) | `503 ServiceUnavailable` naming the variable |
      | Abort, well-formed (any id spelling) | served (B, C, E) | `503 ServiceUnavailable` naming the variable |
      | UploadPart, Complete, ListParts, ListMultipartUploads | `501 NotImplemented` naming the operation, unchanged | the same `501`, unchanged |

      - The order inside a served arm, between the gate, Create's key-length refusal and the body
        check, is Do's: every leg that exercises the last two runs declared, and every undeclared
        row sends a short key and an intact empty body.
      - Ill-formed forms keep #667's `400`s whether or not the reaper is declared.
      - Refuse-unless-declared holds for every way a gateway is built: through `serve_s3` with
        the variable absent or `false`, and through `S3Gateway::new` (`crates/gateway-s3/src/lib.rs:240`)
        directly, with no declaration given. The migrations below rely on both.
    - **The escaper:** fix the shared `xml_escape` (`error.rs:14-27`) so a carriage return goes
      out as a character reference. Output for every string without a `\r` must not change.
      Cover it with a parsed round-trip unit test (roxmltree, already a gateway-s3 dependency)
      beside `crates/gateway-s3/src/tests/responses.rs:17`. The escaper does not change for
      characters XML 1.0 cannot carry (it passes them through today, `error.rs:14-24`).
    - **Create's response and an unrepresentable name:** a `<Bucket>` or `<Key>` whose value holds
      a character outside XML 1.0's `Char` production is left out of `InitiateMultipartUploadResult`,
      whole. It is never sent raw, and no character in it is replaced or dropped. `<UploadId>` is
      always present. This is required only in Create's response (A).
  - **`crates/gateway-core`.** **Only** two changes:
    - a `MultipartRefusal::SessionTooLarge { bytes: u64, limit: u64 }` arm mirroring core's
      (`answers.rs:286`), which keeps the enum doc's arm-for-arm claim (`crates/gateway-core/src/lib.rs:514`)
      true;
    - the `ProfileSkew` doc corrected (`:550-554`): the adapter alarms, not core.

    No gateway-side `503` seam arm.
  - **`crates/server/src/cli/s3_role.rs`.**
    - Parse `WYRD_S3_MULTIPART_REAPER_DEPLOYED` (`true` / `false`; absent means `false`; anything
      else is refused) in `cmd_s3` before it binds, beside `parse_s3_chunk_size` (`:39`, `:303`).
    - Parse it again in `serve_s3` (`:349-382`) before it serves, as `serve_s3_role` re-checks
      the chunk size (`:168-170`).
    - The repeating alarm (E1–E3). `serve_s3`, `serve_s3_role`, `S3Gateway::new` and
      `Gateway::new` keep their signatures.
  - **Existing assertions this change contradicts, migrated here.** Each suite must pass
    afterwards. None of them declares the reaper, so by the gate's table only the Create and
    Abort rows change, to `503 ServiceUnavailable` naming the variable. Every protection the old rows gave stays: the
    encoded selectors, all three upload-id spellings, the ill-formed `400`s, no fall-through to
    an object or listing verb, the object left in place. The other four verbs keep `501`.
    - `crates/server/tests/s3_multipart_routing.rs`: the Create and Abort rows of
      `percent_encoded_spellings_classify_as_their_decoded_key` (`:616-640`, rows `:631-632`)
      and `well_formed_multipart_shapes_answer_501_naming_the_operation` (`:702-727`, rows
      `:706`, `:716`).
    - `crates/server/tests/multipart_gateway_seam.rs`, leg 1 (`:108-112`): it calls the real
      adapter with no gate, so Create on the absent container `b` answers
      `Refused(NoSuchContainer)` and Abort of the malformed id `u` answers `Refused(NoSuchUpload)`.
      Give leg 1 its own assertions, and leave the helper `assert_every_verb_not_implemented`
      (`:141`) and the trait-defaults test unchanged.
    - In the same file, `every_multipart_form_still_answers_501_without_entering_the_seam`
      (`:388-413`): the Create and Abort forms answer `503`, and both counters stay `0`.
    - `crates/gateway-s3/src/tests/routing.rs`,
      `the_router_answers_each_query_route_and_reaches_no_write` (`:713`, rows `:722-723`): keep
      its "a `501` names its selector" check on a row that still answers `501`.
    - `crates/validate/tests/s3_client_smoke_verbs.rs`: the Create and Abort probe cases in
      `probe_cases` (`:1063`; the Create case at `:1103`, the Abort case at `:1137-1141`). Also rename and re-assert
      `a_key_holding_a_carriage_return_is_deleted_but_its_row_comes_back_with_a_line_feed`
      (`:614-666`): every row now names its key exactly, and no key lacks a row. Its doc
      predicted this change.
  - **Capability matrix (`crates/validate`), all four edits forced in attempt 1:**
    - `src/matrix.rs`: move the Create and Abort rows (`:309`, `:316`) from `unsupported(#508)`
      to `supported, not checked (#750)` in `PRE_0_1_ROWS`, and update the doc (`:284`).
      Otherwise the loopback smoke run (`tests/smoke_loopback.rs:1561`) fails on the `503`.
    - `tests/capability_matrix.rs`, `pre_0_1_declares_exactly_todays_rows` (`:278`): the exact
      rows.
    - `src/smoke/sim.rs`, `the_profile_refuses_every_probe_the_simulation_answers` (`:1114`):
      also accept a `SupportedNotChecked` row.
    - `tests/capability_matrix_required.rs`, `a_full_defined_run_against_pre_0_1_passes`
      (`:383-393`): compare against the rows that must be proved.

    Nothing else under `crates/validate/`.
  - **Docs:** under `docs/design/architecture/` only. Describe the two operations, the variable,
    the refusal and the alarm in `06-runtime-view.md`. Correct any other file there that would
    otherwise be wrong (attempt 1 found `m4-first-deployment-blueprint.md`'s `wyrd s3` comment).
    Keep the doc count small: production-file count is the size signal that tripped in attempt 1.

  / out of scope:
  - **any gateway-side drain, teardown, retry or spawn after Abort, and any edit under
    `crates/custodian`** (the reaper owns teardown: `0016:575`; Eduard Ralph, sign-off 2026-12-10);
  - any edit under `crates/core`;
  - UploadPart, ListParts and ListMultipartUploads (#669); Complete and the restored-image gate (#670);
  - the reaper itself (#625, #1098);
  - the trait's methods and bounds;
  - single-PUT behaviour (`crates/server/tests/s3_http_wire.rs` stays green and unmodified);
  - XML-1.0-illegal characters in listing and bulk-delete responses;
  - the stale `gw!` line citations in `matrix.rs` (#1146);
  - any file under `docs/design/adr/` or `docs/design/specs/`, and any edit to 0016.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/s3_multipart_sessions.rs` (NEW), `crates/server/tests/s3_multipart_durability_gate.rs` (NEW)
- **Verification posture:** DEFAULT for every leg. C, H and the E legs poll to a deadline and
  never sleep past a lease TTL. The one fixed wait allowed is E3's observation window, which
  proves an absence. W2/W3's red is demonstrated against a patch with the check removed (see
  Falsifiability).
- **Production reach:** real HTTP through the real router, SigV4 verifier, gateway, commit
  protocol and, in C, the custodian's real record-only reaper pass. Only the metadata backend is
  an in-memory double. A deployed system runs the reaper as the `wyrd custodian` role
  (`crates/server/tests/multipart_reaper_deployed.rs`), and the gate defaults to refusing until
  the operator declares it.
- **Citations expected:** cite `path:line` on your base for every change. Peers to mirror:
  - the body check: bulk delete's capped read and exhaustive `PayloadHash` match
    (`crates/gateway-s3/src/bulk_delete.rs:77-91`, `:166-210`);
  - the reaper pass in C: the deployed composition (`crates/server/src/custodian.rs:520-535`),
    leader election in a test (`crates/custodian/tests/multipart_session_terminal.rs:810-818`)
    and its `ReaperContext` (`:909-921`);
  - the signals: `crates/custodian/src/gc.rs:2350`, `:2419`;
  - the in-process HTTP harness and raw signed sends: `crates/server/tests/s3_multipart_routing.rs:137-175`,
    `:345`;
  - the landed trait: `crates/gateway-core/src/lib.rs:742-834`.

  Copy helpers between the two new files rather than sharing a `tests/support/` module: it would
  be classified as a test target of its own. Attempt 1's harness (`iteration-v1/patch.diff`, the
  two test files) is a starting point for legs A, B, E, H and E0–E3 and P. Do **not** carry over
  its drain, its C leg, or its E3 baseline.
- **Prior-art check (triage cycles):** searched by path (`crates/gateway-s3/src/multipart.rs`,
  `dispatch.rs`, `error.rs`, `crates/server/src/lib.rs`, `cli/s3_role.rs`) and by "multipart" in
  PR titles (all states).
  - No open or closed-unmerged PR serves these verbs. Merged history is the protocol (#908, #909,
    #1032 to #1082), the reaper (#1097, #1102, #1174), #667's classifier (#1033) and the module
    splits (#1144, #1145, #1149).
  - Rejected work: #508's attempts (v6 §9, the racing second Abort; v7 §9, `with_reaper` had no
    caller and Create answered a false `503 SlowDown` under ordinary concurrency); `review-batch.md`
    there (a `409 OperationAborted` loser).
  - **#668 attempt 1** (`iteration-v1/`, iterated to Plan 2026-12-10) is the source of this
    brief's changes. Every gating build gate passed: `cargo xtask ci`, red→green and diff
    coverage 83%. T4 (the batch rubric review) failed on 8 findings. The mutation gate timed
    out. Its size was 233 KB over 23 files (122 KB logic over 15 production files, 4 of them
    docs).
  - The reaper-absent posture was settled by Eduard Ralph on 2026-07-26: refusal unless
    declared, plus the repeating alarm.
- **Disposition hint:** likely-fix

## Iteration 2 — what changed from attempt 1, and why

The sign-off (Eduard Ralph, 2026-12-10, `iteration-v1/SUMMARY.md` §9) is addressed item by item.

- **The inline drain is gone.** It was the gateway-side `drain_after_abort` and the new public
  `drain_inline` in `crates/custodian`. Abort answers `204` on its fence, and the reaper does the
  drain and terminal delete (`0016:575`). This removes three findings at once: the drain skipped
  the `mpuctl` profile check (`0016:348`, `:2063`), every repeated Abort spawned another unbounded
  store-wide drain, and its `JoinHandle` was discarded (AGENTS.md:196).
  - Leg B's "404 after drain" moves into leg C, through the deployed reaper's own pass.
  - Leg C now asserts that the gateway sends no teardown commit, and that the reaper finishes the
    teardown.
  - Out of scope now names `crates/custodian`.
- **The body is checked before any change** (new leg W): `dispatch.rs:181`'s finding in attempt 1.
- **A carriage return in a key** is fixed in the shared escaper, which is the cause, not only in
  Create's response. Leg A's (D) check asserts it on the wire, and the bulk-delete test that
  pinned the bug flips.
- **E3's baseline** is taken before the declared gateway starts.
- **Size:** the sizer's gate-first split was weighed with the human on 2026-12-11. It was
  declined: track alpha's intake cap is full (6/6), and two in-order slices over the same
  dispatch cost more than they save once the custodian edit and its test surface are gone.
- **Line references** are refreshed for the core, server-cli and gateway-s3 module splits, and
  for these facts: `Budget::shipped()` is public, every dependency is merged, and the old
  `Conflicts with` ids (#1016, #1018, #1019) are closed.

Plan-review response: (1) List-verb scope — revised: the header now cites the accepted #508 split
(2026-12-07) that moved ListParts/ListMultipartUploads, their pagination, the unknown-bucket
`NoSuchBucket` and their state rows to #669 (whose brief asserts them, legs D/D2); the Ordering
note adds the human's tracker-body edit before #668 closes. (2) Gate contract — revised: Scope
gives the per-verb truth table for both postures; the gate sits on served verbs only, so the four
unserved verbs keep `501` everywhere, matching `s3_multipart_routing.rs:707-710`, and E0 asserts
one. (3) XML promise — revised: the invariant is narrowed to characters XML 1.0's `Char`
production allows; Create's response for an unrepresentable name is specified (element left out
whole, never altered), and leg A asserts no `<Key>`, no U+0001 byte, and the stored `object()`
equal to the key sent.
