# Result — issue 668 / multipart-session-verbs

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: on `main` Create and Abort are classified (#667) but answer `501 NotImplemented`.
  Their composition-root bodies are placeholders (`crates/server/src/lib.rs:821-832`, `:867-878`).
  Nothing refuses multipart on a deployment with no reaper, although 0016 calls such a
  deployment misconfigured and requires the refusal or alarm to be visible (`0016:264-268`).
  `mpuctl.count` counts every `mpu:` record in any state and drops only at the terminal delete
  (`0016:348`). So without a reaper, aborted and abandoned sessions fill admission for good.
  Separately, the shared XML escaper (`crates/gateway-s3/src/error.rs:14-27`) writes a carriage
  return as-is, and XML 1.0 §2.11 makes every parser read that as a line feed. Any key holding
  `\r` therefore comes back wrong in every XML response. That includes bulk delete's rows today, as
  `crates/validate/tests/s3_client_smoke_verbs.rs:614-620` records on purpose.
- Success criterion: the existing suites that Scope lists pass with their Create and Abort rows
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (1 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 84.5% — 419 of 496 instrumentable changed lines executed (floor 80%); 496 of 1003 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 89 mutants tested in 40m: 9 missed, 64 caught, 14 unviable, 2 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 5 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_668/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.90s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #668: multipart Create/Abort support, declared-reaper gating and XML key preservation pass the exercised checks; two implementation findings and one falsification-evidence gap remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted split defines exact protocol answers, fence-only Abort and refusal without a declared reaper; no scope decision needs reopening (brief.md:14, brief.md:67, brief.md:149). |
| C2 Reproduction (red pre-fix) | PASS | Independently compiled both new binaries against the pre-fix production tree: the durability test failed 1/1 and sessions failed 12/12 on assertions, establishing the missing functionality (reviewer-red-s3_multipart_durability_gate.log:271, reviewer-red-s3_multipart_sessions.log:115). |
| C3 Change | PASS | The patch stays within the approved session-verb scope and preserves reaper ownership of teardown; the metadata ownership change supports request-independent settlement without changing public constructor signatures (crates/server/src/multipart.rs:46, crates/server/src/lib.rs:171, brief.md:260). |
| C4 Verification (red→green) | PASS | After restoring identical source bytes, both new binaries passed; 359 affected-suite tests and the scoped lint, docs and feature checks passed independently; full CI and coverage are supported by frozen logs (reviewer-red-restore.log:39, reviewer-green-restored.log:50, reviewer-green-restored.log:85, gate-logs/C4-ci.log:5627). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close the W2/W3 falsification-evidence gap—ordinary pre-fix failure cannot establish those checks' sensitivity, and the supplied mutation run misses removal of the body check; obtain independently attributable results for the required cases (brief.md:208, crates/server/tests/s3_multipart_sessions.rs:1607, gate-logs/C5-mutants.log:15). |
| T1 Structure | PASS | Protocol code retains the narrow multipart trait seam, while store ownership and commit settlement remain in the composition root; the shared-state scanner passes (crates/gateway-s3/src/multipart.rs:165, crates/server/src/multipart.rs:83, reviewer-statics.log:5). |
| T2 Shape | PASS | Exhaustive refusal mappings, explicit unsupported operations and parser-tested XML identity preserve the specified client contract; the living runtime documentation covers the new surface (crates/gateway-s3/src/multipart.rs:365, crates/gateway-s3/src/error.rs:31, crates/gateway-s3/src/tests/responses.rs:33, docs/design/architecture/06-runtime-view.md:99). |
| T3 Runtime | FAIL | Bound the pre-commit body-read phase—its byte cap supplies no time bound, so an incomplete request can retain its handler indefinitely, contrary to the standing await rule (crates/gateway-s3/src/multipart.rs:269, crates/gateway-s3/src/bulk_delete.rs:82, AGENTS.md:196). |
| T4 Contribution | FAIL | Disposition of the two distinct rubric findings remains owed; the frozen batch reports five duplicate entries with no recorded rejection, and both classes ground on this target; contribution-artifact auditing is separately N/A until publish (gate-logs/T4-batch-review.log:13, gate-logs/T4-contribution.log:10). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add seeded Tier-0 coverage through the actual adapter cancellation boundary—existing DST campaigns call core directly, leaving the new detached Create/Abort scheduling outside the required correctness coverage (crates/server/src/multipart.rs:98, crates/server/src/multipart.rs:156, crates/dst/tests/multipart_abort.rs:271, AGENTS.md:203). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm fitness and discharge the reaper readiness/#625 dependency before sign-off, then reconcile the tracker bodies with the accepted split—#625 is still open, and in-process record-only reaping does not establish deployed readiness (brief.md:195, brief.md:197, reviewer-prior-art.json:1619, crates/server/tests/s3_multipart_sessions.rs:1357). |

The actionable findings are the unbounded body read and missing adapter DST coverage. The W2/W3 item is a separate evidence gap. This report is advisory; it does not decide acceptance.

Repository citations above and below resolve against `$PDCA_TARGET`, the supplied disposable `target/` checkout. Its synthetic base commit `126882a` identifies upstream `20d793748778290c87711c521906f5e1ce4dae38`, matching the brief. The patch passes a reverse-apply check. Production changes were stashed with the new tests retained, both red binaries were run separately, and the stash was restored. SHA-256 comparison confirmed every initially changed or untracked source file was restored identically (`reviewer-red-restore.log:39`). There is no stale-target caveat.

1. **The body read needs a deadline before any adapter call.** `intact_body` awaits `buffer_capped` at `crates/gateway-s3/src/multipart.rs:269`; that helper awaits each incoming frame at `crates/gateway-s3/src/bulk_delete.rs:82`. Neither the routing call at `crates/gateway-s3/src/dispatch.rs:426` nor the router/serve setup at `crates/gateway-s3/src/lib.rs:297` supplies a deadline. The 4,096-byte limit bounds accumulated data, not waiting time. Apply the bound to request validation and test that expiry leaves metadata unchanged. Preserve the brief's prohibition on cancelling an already-sent core commit. This finding is grounded by source inspection; no stalled-client reproduction was performed.

2. **The cancellation behavior needs seeded adapter coverage.** The new task boundaries are at `crates/server/src/multipart.rs:98` and `:156`. The passing cancellation tests at `crates/server/tests/s3_multipart_sessions.rs:1669` and `:1724` use Tokio and redb. Searching the server tests and DST tree found no seeded campaign invoking these adapter verbs; the existing multipart admission/abort campaigns invoke core directly (`crates/dst/tests/multipart_admission.rs:309`, `crates/dst/tests/multipart_abort.rs:271`). Exercise the adapter's dropped-request, ambiguous-commit and settling-read behavior under the Tier-0 scheduler, preserving the metadata seam's error semantics. The ordinary tests provide useful evidence, but do not discharge `AGENTS.md:203`.

3. **The required W2/W3 negative controls remain unestablished by the reviewable evidence.** The combined wire test creates a session before entering its cases (`crates/server/tests/s3_multipart_sessions.rs:1601`), so its ordinary pre-fix failure occurs before those checks. Its case loop starts with W1 and stops at the first assertion failure (`:1607`, `:1618`). The brief explicitly requires separate sensitivity evidence for W2/W3 (`brief.md:208`). Make the cases independently exercisable and capture the required per-case negative-control results, with the server integration tests selected. The frozen mutation log lists the body-check deletion and digest-check mutation as missed (`gate-logs/C5-mutants.log:15`), but omits their individual test commands; it cannot establish whether the integration oracle ran. The normal post-fix wire test passed independently.

The causal design otherwise addresses the stated causes. XML carriage returns are fixed in the shared escaper, with parsed round trips and the migrated bulk-delete assertion. Abort leaves one fence and its teardown obligation for the real record-only reaper, which the integration test exercised successfully (`crates/server/tests/s3_multipart_sessions.rs:1343`, `:1378`). Cancellation tests apply the held batch inside the held future, return an ambiguous outcome and observe settlement after request drop (`:242`, `:1693`, `:1763`). The deployment declaration is an explicit admission precondition, not a probe masking an eager/load-time side effect; the C5 symptom-guard trigger does not apply.

The gate evidence adjudicates as follows:

- **C4-ci — PASS, frozen full run; independent scoped checks PASS.** The captured output contains successful typos, docs lint/render, Rust checks, dependency checks, conformance, statics and DST, ending with all checks passed (`gate-logs/C4-ci.log:11`, `:4911`, `:4967`, `:5627`). Independently reran 50 server tests, 99 gateway tests and 210 validator tests, plus formatting, clippy on all changed Rust crates, statics, typos and docs lint/render. Exact commands and results are in `reviewer-green-restored.log`, `reviewer-gateway-s3.log`, `reviewer-validate.log` and the corresponding `reviewer-*.log` files. Both external dependencies named by the brief, typos and docs-renderer, ran successfully.
- **C4-verify — PASS, independently reproduced.** Both new binaries compiled and failed on assertions with production reverted, then passed after restoration. The independent sessions red run supplements the frozen gate, which stopped after the durability binary (`gate-logs/C4-verify.log:20`).
- **C4-diff-cov — PASS on frozen measurement.** The log reports 419/496 instrumentable changed lines executed, 84.5% against an 80% floor; 507 changed lines were unscored (`gate-logs/C4-diff-cov.log:658`). Coverage was not independently remeasured.
- **C5-mutants — FAIL, advisory frozen result.** The log reports 9 missed, 64 caught, 14 unviable and 2 timeouts (`gate-logs/C5-mutants.log:24`). Key-limit, body-integrity and refusal-mapping misses need the integration-oracle reconciliation above. The epoch-bit misses concern a pre-existing expression moved by this patch; constant-jitter misses alone establish no violated functional requirement. No additional production defect is inferred from the aggregate count. The mutation campaign was not independently rerun.
- **T4-batch-review — FAIL, independently grounded.** Its five entries collapse to two distinct findings: three body-deadline reports and two missing-DST reports (`gate-logs/T4-batch-review.log:13`). They are recorded once each above.
- **T4-contribution — N/A.** The gate found `pr-description.md` absent by design; its substantive audit is required at publish (`gate-logs/T4-contribution.log:10`). No human waiver is requested.
- **host-tikv — PASS, independently rerun.** Both the metadata crate with `tikv` and server with `tikv,etcd` passed their feature-enabled clippy/test-target compilation (`reviewer-tikv.log:1`; frozen counterpart `gate-logs/host-tikv.log:2`). This demonstrates compilation, not a live TiKV deployment.

Prior-art checking ran by affected file path. Independent GitHub queries inspected merged history at the stated base for all 26 changed paths and intersected those paths with the actual changed-file lists of all 26 closed-unmerged PRs returned. The only overlap was [PR #647](https://github.com/getwyrd/wyrd/pull/647), concerning segmented chunk maps, not these session verbs. History includes the multipart seam, classifier and module splits; the brief records the rejected #508 and earlier #668 approaches (`brief.md:401`). Query results are retained in `reviewer-prior-art.json`. This check establishes no duplicate session-verb implementation requiring a scope change. The independent [#625 status lookup](https://github.com/getwyrd/wyrd/issues/625) returned open, so the brief's explicit readiness dependency remains for human sign-off.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #668 multipart-session-verbs (iteration 2)

Bottom line: I could not break the fix's behaviour. Every leg I broke on purpose went red.
I found one real test hole (leg C), one inherited decoder gap, and two of the three T4 blocking
findings look like pre-existing debt or architecture calls rather than defects of this diff.
I re-ran everything locally (cargo 1.96) on a scratch copy of `$PDCA_TARGET`, since removed.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_sessions.rs:1343-1348`: leg C checks "the gateway sent exactly one commit, the fence" only at the moment the second Abort returns, and never again after the reaper loop (`:1373-1392`) or the final `404` Abort (`:1398-1402`). **Concrete failing case:** I changed the Abort task in `crates/server/src/multipart.rs:156` so that, after `Fenced`, it spawns a detached task that sleeps 300 ms and then commits through the store. All 12 tests in the file still pass. A spawned, detached post-Abort commit is exactly the shape attempt 1 was sent back for (its drain was spawned and its `JoinHandle` dropped). Fix: re-assert `served.store.commits_since(mark).len() == 1` after the reaper loop and again after the final Abort. `Watched` logs only gateway commits, because the reaper writes to `store.inner` directly, so any gateway commit made during the test's lifetime gets caught. This still can't prove absence past the end of the test without a fixed wait, which the brief allows only in E3.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/streaming.rs:421-430`: for the plain signed `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` framing, the decoder returns at the terminal chunk without checking for leftover bytes. Only the `-TRAILER` branch does (`:563-573`). `intact_body` (`crates/gateway-s3/src/multipart.rs:300-308`) relies on this decoder for leg W's promise that nothing changes until the request "matches its signature". **Concrete case:** a valid signed empty `aws-chunked` body followed by 31 unsigned bytes. I ran it as a unit test against `streaming::decode` and it decoded with no error, so a Create/Abort carrying it is served `200`/`204`. Related: a streaming Create/Abort with no `x-amz-decoded-content-length` is accepted here, while the PUT arm refuses it `411` (`crates/gateway-s3/src/dispatch.rs:261-282`). The harm is nil for these two verbs, which ignore the body, and the same gap exists on PUT today. So this is a decoder issue to track separately (decline with an issue reference), not an in-PR fix.
- NEEDS-HUMAN [human] — T4 blocking finding ×3, "the body read has no deadline" (`crates/gateway-s3/src/multipart.rs:269`). It is true, but it is server-wide and pre-existing: the front door serves via `axum::serve(listener, self.router())` with no header, body or idle timeout (`crates/gateway-s3/src/lib.rs:302-303`). The object PUT body stream (`dispatch.rs:293-296`) and bulk delete's `buffer_capped` read with no deadline either. A slow client can already hold any route, so this read adds no new exposure, and a deadline on these two verbs alone would be inconsistent. I recommend declining it with an issue for a server-wide body-read deadline. A human has to rule because T4 gates.
- NEEDS-HUMAN [human] — T4 blocking finding ×2, "no seeded Tier-0 DST coverage for the detached-task path" (`crates/server/src/multipart.rs:98`, `:156`). `crates/server` is not built under madsim (the deterministic simulator). Only `chunkstore-grpc`, `coordination-etcd`, `custodian`, `dst` and `proto` list it in their `Cargo.toml`. Core's Create and Abort already have DST coverage (`crates/dst/tests/multipart_admission.rs`, `crates/dst/tests/multipart_abort.rs`). The adapter adds no protocol logic, only "run core to its end on its own task", and the H tests do prove that: both go red when core runs inline (below). Requiring seeded DST of the server adapter means bringing `crates/server` under madsim. That is an architecture decision, not something an iteration can fix.
- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:186`, `:213`: the brief's leg H requires an in-doubt Create or Abort to be "logged with the upload id", but no test asserts the log. `s3_multipart_sessions.rs:1800-1840` checks only the `500`, and the file installs no log capture, so deleting both `tracing::error!` calls leaves every test green. That log line is the only place an operator learns which upload is in doubt. Low priority. If it is covered, mind the #214 callsite-interest race that keeps log captures in their own binary.

## Attempted to refute, could not

- **Red→green evidence.** `C4-verify` reports only the durability-gate binary's red ("1 test(s) ran red"), because cargo stops at the first failing binary. I ran `s3_multipart_sessions` alone against the base (production reverted, both new test files kept): 12 of 12 fail. However, 10 of the 12 fail at the shared setup Create (`:473`, `:569`: `501` where `200` was expected) or in H's `select!`, not at their own leg's assertion. To fill that gap I broke the patch one piece at a time:
  - body check removed → W fails; W2, W3, W4 and W5 each fail when run alone (W2 and W3 get `HTTP/1.1 200 OK`);
  - core run inline instead of on a spawned task → both H drop tests fail (`:1687`, `:1758`);
  - Abort target check disabled → E fails (`204` where `404` was expected);
  - `\r` escape removed → D fails (`:1122`);
  - audit event moved inside the metrics dispatch (E1), alarm fired once only (E2), alarm also run when declared (E3), profile-skew alarm removed (P) → the durability-gate test fails each time.
- **Inputs that did not break it.**
  - A second or racing Abort: core's `lost` classification answers `AlreadyAborting`.
  - `/b%2Fa/k`: refused `400` before any read (`dispatch.rs:414-416`).
  - A 1,025-byte key: refused before the gate and before the body read.
  - Keys containing U+0001 or U+FFFE: the `<Key>` element is left out, never altered.
  - Every listing and bulk-delete field that echoes a client string goes through the patched `xml_escape` (`listing.rs:419-549`, `bulk_delete.rs:449-458`).
  - An in-doubt `CreateError` or `AbortError` boxed as an error reaches `classify` as a top-level type and answers `500`, never `409` or `503`.
  - The body cap counts bytes as they are read, not by trusting `Content-Length`.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart.rs:269`: The new Create/Abort body read has a byte cap but no deadline. `buffer_capped` awaits incoming frames indefinitely, and the router supplies no enclosing read timeout, so a stalled body retains the request handler and connection without bound. Apply a deadline to this pre-mutation validation step and check that expiry leaves metadata unchanged; keep the subsequent core commit calls outside that timeout, as required by their cancellation contract.

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:98`: The new detached Create task, and the corresponding Abort task at `crates/server/src/multipart.rs:156`, lack the seeded Tier-0 coverage required for a new concurrent path. The cancellation regressions at `crates/server/tests/s3_multipart_sessions.rs:1670` and `crates/server/tests/s3_multipart_sessions.rs:1725` exercise Tokio/redb only; existing multipart DST tests invoke core directly and bypass this ownership boundary. Add seeded adapter-level coverage that drops the caller during a held commit and verifies settlement after release.

No additional reuse, simplification, or efficiency findings. These two issues also appear in the frozen batch-review evidence; they are consolidated here rather than counted per review pass. Review used the supplied gate logs and read-only target source; no gates were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit and admission state, reclamation obligations, audit log; boundaries: Internet → S3 gateway (L1) → metadata (L4), gateway → custodian cleanup, operator configuration → gateway.

- NEEDS-HUMAN [impl] — **Multipart body reads have no deadline.** `crates/gateway-s3/src/multipart.rs:269` awaits `buffer_capped`, whose next-frame wait at `crates/gateway-s3/src/bulk_delete.rs:82` is unbounded; the request dispatcher supplies no deadline (`crates/gateway-s3/src/lib.rs:455`). The 4 KiB cap bounds accumulated bytes, but a stalled authenticated client can retain a Create/Abort handler and connection indefinitely, before session admission applies. This exposes the new routes to resource exhaustion (§14.4 Gateway denial of service; §14.5 Write-path DoS / resource exhaustion, ADR-0022). Bound the pre-mutation body read and fail closed on expiry, without imposing cancellation on the core commit. Add a stalled-body regression asserting bounded refusal and unchanged session/ledger bytes; the current truncated-body case closes the write half (`crates/server/tests/s3_multipart_sessions.rs:1501`) and cannot prove that property.

- NEEDS-HUMAN [impl] — **The new cancellation boundary lacks seeded abuse-case coverage.** The detached Create/Abort tasks at `crates/server/src/multipart.rs:98` and `crates/server/src/multipart.rs:156` protect commits from request cancellation, but their regressions are Tokio/redb tests (`crates/server/tests/s3_multipart_sessions.rs:1669`, `crates/server/tests/s3_multipart_sessions.rs:1724`). Existing seeded suites invoke core directly (`crates/dst/tests/multipart_admission.rs:309`, `crates/dst/tests/multipart_abort.rs:271`) and bypass this adapter. Add a seeded Tier-0 test exercising the actual adapter with cancellation and ambiguous/delayed commit outcomes, asserting that sent commits still finish settlement/reporting, admission counts remain consistent, and an abort fence retains its teardown obligation. This is the missing attack-fails evidence for §14.5 Torn write / half-commit observable and §14.6–§14.7 Torn write / atomicity, required by ADR-0009 and the standing test-fidelity rubric; it is not evidence that atomicity currently fails.

No additional defence weakening found. Reading review only: frozen gate evidence inspected; no build or tests run.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Close the W2/W3 falsification-evidence gap—ordinary pre-fix failure cannot establish those checks' sensitivity, and the supplied mutation run misses removal of the body check; obtain independently attributable results for the required cases (brief.md:208, crates/server/tests/s3_multipart_sessions.rs:1607, gate-logs/C5-mutants.log:15).
- [x] T5 Judgment — Add seeded Tier-0 coverage through the actual adapter cancellation boundary—existing DST campaigns call core directly, leaving the new detached Create/Abort scheduling outside the required correctness coverage (crates/server/src/multipart.rs:98, crates/server/src/multipart.rs:156, crates/dst/tests/multipart_abort.rs:271, AGENTS.md:203).
- [x] Validation — fitness-to-purpose — Confirm fitness and discharge the reaper readiness/#625 dependency before sign-off, then reconcile the tracker bodies with the accepted split—#625 is still open, and in-process record-only reaping does not establish deployed readiness (brief.md:195, brief.md:197, reviewer-prior-art.json:1619, crates/server/tests/s3_multipart_sessions.rs:1357).
- [x] `crates/server/tests/s3_multipart_sessions.rs:1343-1348`: leg C checks "the gateway sent exactly one commit, the fence" only at the moment the second Abort returns, and never again after the reaper loop (`:1373-1392`) or the final `404` Abort (`:1398-1402`). **Concrete failing case:** I changed the Abort task in `crates/server/src/multipart.rs:156` so that, after `Fenced`, it spawns a detached task that sleeps 300 ms and then commits through the store. All 12 tests in the file still pass. A spawned, detached post-Abort commit is exactly the shape attempt 1 was sent back for (its drain was spawned and its `JoinHandle` dropped). Fix: re-assert `served.store.commits_since(mark).len() == 1` after the reaper loop and again after the final Abort. `Watched` logs only gateway commits, because the reaper writes to `store.inner` directly, so any gateway commit made during the test's lifetime gets caught. This still can't prove absence past the end of the test without a fixed wait, which the brief allows only in E3.
- [x] `crates/gateway-s3/src/streaming.rs:421-430`: for the plain signed `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` framing, the decoder returns at the terminal chunk without checking for leftover bytes. Only the `-TRAILER` branch does (`:563-573`). `intact_body` (`crates/gateway-s3/src/multipart.rs:300-308`) relies on this decoder for leg W's promise that nothing changes until the request "matches its signature". **Concrete case:** a valid signed empty `aws-chunked` body followed by 31 unsigned bytes. I ran it as a unit test against `streaming::decode` and it decoded with no error, so a Create/Abort carrying it is served `200`/`204`. Related: a streaming Create/Abort with no `x-amz-decoded-content-length` is accepted here, while the PUT arm refuses it `411` (`crates/gateway-s3/src/dispatch.rs:261-282`). The harm is nil for these two verbs, which ignore the body, and the same gap exists on PUT today. So this is a decoder issue to track separately (decline with an issue reference), not an in-PR fix.
- [x] T4 blocking finding ×3, "the body read has no deadline" (`crates/gateway-s3/src/multipart.rs:269`). It is true, but it is server-wide and pre-existing: the front door serves via `axum::serve(listener, self.router())` with no header, body or idle timeout (`crates/gateway-s3/src/lib.rs:302-303`). The object PUT body stream (`dispatch.rs:293-296`) and bulk delete's `buffer_capped` read with no deadline either. A slow client can already hold any route, so this read adds no new exposure, and a deadline on these two verbs alone would be inconsistent. I recommend declining it with an issue for a server-wide body-read deadline. A human has to rule because T4 gates.
- [x] T4 blocking finding ×2, "no seeded Tier-0 DST coverage for the detached-task path" (`crates/server/src/multipart.rs:98`, `:156`). `crates/server` is not built under madsim (the deterministic simulator). Only `chunkstore-grpc`, `coordination-etcd`, `custodian`, `dst` and `proto` list it in their `Cargo.toml`. Core's Create and Abort already have DST coverage (`crates/dst/tests/multipart_admission.rs`, `crates/dst/tests/multipart_abort.rs`). The adapter adds no protocol logic, only "run core to its end on its own task", and the H tests do prove that: both go red when core runs inline (below). Requiring seeded DST of the server adapter means bringing `crates/server` under madsim. That is an architecture decision, not something an iteration can fix.
- [x] `crates/server/src/multipart.rs:186`, `:213`: the brief's leg H requires an in-doubt Create or Abort to be "logged with the upload id", but no test asserts the log. `s3_multipart_sessions.rs:1800-1840` checks only the `500`, and the file installs no log capture, so deleting both `tracing::error!` calls leaves every test green. That log line is the only place an operator learns which upload is in doubt. Low priority. If it is covered, mind the #214 callsite-interest race that keeps log captures in their own binary.
- [x] `crates/gateway-s3/src/multipart.rs:269`: The new Create/Abort body read has a byte cap but no deadline. `buffer_capped` awaits incoming frames indefinitely, and the router supplies no enclosing read timeout, so a stalled body retains the request handler and connection without bound. Apply a deadline to this pre-mutation validation step and check that expiry leaves metadata unchanged; keep the subsequent core commit calls outside that timeout, as required by their cancellation contract.
- [x] `crates/server/src/multipart.rs:98`: The new detached Create task, and the corresponding Abort task at `crates/server/src/multipart.rs:156`, lack the seeded Tier-0 coverage required for a new concurrent path. The cancellation regressions at `crates/server/tests/s3_multipart_sessions.rs:1670` and `crates/server/tests/s3_multipart_sessions.rs:1725` exercise Tokio/redb only; existing multipart DST tests invoke core directly and bypass this ownership boundary. Add seeded adapter-level coverage that drops the caller during a held commit and verifies settlement after release.
- [x] **Multipart body reads have no deadline.** `crates/gateway-s3/src/multipart.rs:269` awaits `buffer_capped`, whose next-frame wait at `crates/gateway-s3/src/bulk_delete.rs:82` is unbounded; the request dispatcher supplies no deadline (`crates/gateway-s3/src/lib.rs:455`). The 4 KiB cap bounds accumulated bytes, but a stalled authenticated client can retain a Create/Abort handler and connection indefinitely, before session admission applies. This exposes the new routes to resource exhaustion (§14.4 Gateway denial of service; §14.5 Write-path DoS / resource exhaustion, ADR-0022). Bound the pre-mutation body read and fail closed on expiry, without imposing cancellation on the core commit. Add a stalled-body regression asserting bounded refusal and unchanged session/ledger bytes; the current truncated-body case closes the write half (`crates/server/tests/s3_multipart_sessions.rs:1501`) and cannot prove that property.
- [x] **The new cancellation boundary lacks seeded abuse-case coverage.** The detached Create/Abort tasks at `crates/server/src/multipart.rs:98` and `crates/server/src/multipart.rs:156` protect commits from request cancellation, but their regressions are Tokio/redb tests (`crates/server/tests/s3_multipart_sessions.rs:1669`, `crates/server/tests/s3_multipart_sessions.rs:1724`). Existing seeded suites invoke core directly (`crates/dst/tests/multipart_admission.rs:309`, `crates/dst/tests/multipart_abort.rs:271`) and bypass this adapter. Add a seeded Tier-0 test exercising the actual adapter with cancellation and ambiguous/delayed commit outcomes, asserting that sent commits still finish settlement/reporting, admission counts remain consistent, and an abort fence retains its teardown obligation. This is the missing attack-fails evidence for §14.5 Torn write / half-commit observable and §14.6–§14.7 Torn write / atomicity, required by ADR-0009 and the standing test-fidelity rubric; it is not evidence that atomicity currently fails.
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 5 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_668/review-b
- [x] **The brief does not deliver the supplied issue's acceptance scope.** `notes.json` says “The four control verbs” include `ListParts` and `ListMultipartUploads`, and requires “Real pagination on both List verbs; an unknown bucket answers NoSuchBucket.” `brief.md:238-239` instead leaves both placeholders and `brief.md:335` reassigns them to #669. The target still explicitly assigns both bodies to #668 (`$PDCA_TARGET/crates/server/src/lib.rs:880-898`). The supplied thread contains no maintainer re-slicing decision, and no `sources/` record is present. Identify the superseding scope decision and explicitly carry the pagination, unknown-bucket and state-table obligations to the successor; otherwise completing this brief cannot establish completion of #668.
- [x] **The common gate and required regression results need one consistent response contract.** `brief.md:264-270` puts the refusal gate at the point every routed multipart verb passes, including directly constructed gateways. But `brief.md:290-294` requires undeclared gateways to change only Create/Abort to `503` while the other four verbs retain `501`. The target's common dispatch reaches all six arms (`$PDCA_TARGET/crates/gateway-s3/src/dispatch.rs:389`, `crates/gateway-s3/src/multipart.rs:55-62`), and the required existing test explicitly expects `501` for the four remaining verbs (`crates/server/tests/s3_multipart_routing.rs:707-710`). An unconditional refusal at that shared point contradicts those assertions. Specify whether unimplemented verbs bypass the refusal until implemented, or migrate their expected responses too; give the six-verb truth table for declared/undeclared deployments so Do does not have to choose which requirement to violate.
- [x] **The XML success promise exceeds both the scope and its oracle.** `brief.md:221-222` promises that every emitted XML key/name parses back as itself, yet `brief.md:271-275` requires unchanged output for every string without CR and `brief.md:339` excludes XML-illegal characters in listing/bulk-delete responses. The target escaper passes U+0001 through unchanged (`$PDCA_TARGET/crates/gateway-s3/src/error.rs:14-24`); non-URL-encoded listings and bulk-delete rows use it directly (`crates/gateway-s3/src/listing.rs:417-422`, `crates/gateway-s3/src/bulk_delete.rs:443-447`). Those paths therefore remain outside the promised invariant. Furthermore, the illegal-key Create oracle (`brief.md:57-58`) checks only parseability and upload id, so dropping or replacing the key would pass. Narrow the invariant to the supported character domain and specify/assert the intended Create response for an unrepresentable key; otherwise green tests do not prove the stated outcome.
- [x] size backstop — this slice is behaving oversized: patch touches 16 production file(s), 10 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- #668 follow-up: file a server-wide request-body read deadline issue (S3 front door has no header/body/idle timeout; PUT, bulk delete and multipart all affected).
- #668 follow-up: file an architecture issue to bring `crates/server` under madsim so the multipart adapter's detached Create/Abort task gets seeded Tier-0 DST coverage (AGENTS.md:203).
- #668 follow-up: file a streaming-decoder issue — plain `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` accepts trailing bytes after the terminal chunk (`streaming.rs:421-430`, pre-existing, PUT too).
- #668 follow-up: leg C should re-assert "one gateway commit" after the reaper loop and final Abort; the in-doubt `tracing::error!` with upload id is untested.
- #668 merge hold: do not mark ready/merge before #625 lands; edit #668's tracker body to the post-split scope before the PR closes it.
