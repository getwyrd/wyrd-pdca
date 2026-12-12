# Result — issue 668 / multipart-session-verbs

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: after #667 Create and Abort are classified but answer `501 NotImplemented`, and
  their composition-root bodies are placeholders (`crates/server/src/lib.rs:816`, `:862`). Nothing refuses multipart on a deployment
  without a reaper, although such a deployment is misconfigured by 0016's rule (`0016:264-268`).
  `mpuctl.count` counts every `mpu:` record in any state and is decremented only in the
  terminal delete (`0016:348`, `:966-968`, `:2029-2031`), and `MAX_SESSIONS` is small (about
  19–79, `0016:2836-2860`), so without the reaper, sessions fill admission for good.
- Success criterion: the four existing suites Scope lists pass with their Create and Abort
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: replace the Create and Abort bodies of the composition-root impl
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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 83.0% — 401 of 483 instrumentable changed lines executed (floor 80%); 483 of 971 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): unverifiable — gate exceeded its 7200s timeout

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_668/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #668’s S3 CreateMultipartUpload, AbortMultipartUpload and declared-reaper gate: red→green holds, but three implementation findings remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Exact protocol answers, durable effects, cancellation ownership and separate alarm destinations make the requested behavior falsifiable; `brief.md:26`, `brief.md:64`, `brief.md:89`. |
| C2 Reproduction (red pre-fix) | PASS | With production changes stashed and both new tests retained, all 11 tests compiled and failed on assertions; the pre-fix gate returned 501 instead of 503; `reviewer-verification.log:20`, `reviewer-verification.log:124`. |
| C3 Change | NEEDS-HUMAN | Accept the added custodian entry point and extra validate-test migrations as necessary scope, or amend the plan — the brief excludes drain changes and restricts validate edits; `brief.md:219`, `brief.md:222`, `target/crates/custodian/src/retirement.rs:735`, `target/crates/validate/src/smoke/sim.rs:1114`, `target/crates/validate/tests/capability_matrix_required.rs:394`. |
| C4 Verification (red→green) | PASS | Independent restoration gives 11/11 green and both TiKV feature checks pass; frozen full CI is green, while local full CI encounters the snapshot’s missing advisory-db gitlink, not a patch defect; `reviewer-verification.log:178`, `reviewer-verification.log:194`, `reviewer-tikv.log:205`, `gate-logs/C4-ci.log:5623`, `reviewer-ci.log:4287`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Repair request-body validation before mutation and preserve XML key identity — current success tests leave both defects undetected; `target/crates/gateway-s3/src/dispatch.rs:181`, `target/crates/gateway-s3/src/multipart.rs:273`. |
| T1 Structure | PASS | Shared store ownership preserves the existing trait contract while allowing core commits to settle after request cancellation; the independent cancellation tests pass; `target/crates/server/src/lib.rs:136`, `target/crates/server/src/multipart.rs:90`, `reviewer-verification.log:185`. |
| T2 Shape | PASS | Exhaustive typed refusals and updated living documentation make the new operation/configuration contract reviewable; `target/crates/gateway-s3/src/multipart.rs:279`, `target/docs/design/architecture/06-runtime-view.md:98`, `target/docs/design/architecture/06-runtime-view.md:100`. |
| T3 Runtime | FAIL | The detached drain has no serving-role lifetime owner, so it can keep mutating metadata after that role is dropped while the runtime remains alive; `target/crates/server/src/multipart.rs:156`, `target/AGENTS.md:196`. |
| T4 Contribution | FAIL | The batch’s eight entries reduce to three independently grounded, unresolved findings; its log records no rejected findings, so the review disposition requirement is unmet; `gate-logs/T4-batch-review.log:13`, `target/AGENTS.md:221`. |
| T5 Judgment | NEEDS-HUMAN | Supply the affected-file prior-art review across merged and closed/rejected work — all 23 paths were queried, but the supplied history contains only one synthetic base commit and no remote, so prior rejected approaches cannot be ruled out; `reviewer-inspection.log:1`, `brief.md:259`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm same-store reaper operation and the required #625/#633 merges before operational sign-off — in-process tests exercise the declaration, not a deployed reaper, and snapshot history cannot establish merge status; `brief.md:242`, `target/docs/design/architecture/m4-first-deployment-blueprint.md:1155`, `reviewer-inspection.log:2`. |

The three implementation findings need correction or a recorded disposition:

1. **FAIL — request integrity is not a precondition of mutation.** Dispatch obtains the body and SigV4 payload-verification context, but the new multipart route passes neither onward. The served Create and Abort arms then call the mutating seam without consuming or validating the body. Framing and payload-integrity failures therefore cannot prevent those calls. Preserve bounded body validation before entering either mutation, and add regressions asserting refusal and unchanged metadata. This is grounded by the complete call chain, not a new wire exploit reproduction: `target/crates/gateway-s3/src/dispatch.rs:43`, `target/crates/gateway-s3/src/dispatch.rs:50`, `target/crates/gateway-s3/src/dispatch.rs:181`, `target/crates/gateway-s3/src/multipart.rs:178`, `target/crates/gateway-s3/src/multipart.rs:196`; the applicable protocol-input convention is `target/AGENTS.md:176`.

2. **FAIL — the returned key can differ from the admitted key.** `xml10_text` permits carriage returns and delegates to `xml_escape`, whose fallback emits them literally. XML parsing normalizes literal carriage returns to line feeds. The local parser check confirms `a\rb` becomes `a\nb`; a CRLF pair likewise loses the carriage return. Encode carriage returns as character references and test parsed response identity. This is a source review plus an XML normalization check, not a claim that a new HTTP case was run: `target/crates/gateway-s3/src/multipart.rs:254`, `target/crates/gateway-s3/src/multipart.rs:271`, `target/crates/gateway-s3/src/error.rs:23`, `reviewer-inspection.log:9`.

3. **FAIL — teardown outlives its serving owner.** The drain’s JoinHandle is immediately discarded and its future owns an `Arc` to the metadata store. Four passes bound its work count but do not tie it to the serving role’s lifetime. The alarm has an abort-on-drop owner; the drain has none. Give cleanup role-level ownership while preserving the explicit requirement that already-sent Create/Abort commits settle after request cancellation. This finding concerns the additional cleanup task, not the intentionally detached core-call tasks: `target/crates/server/src/multipart.rs:146`, `target/crates/server/src/multipart.rs:156`, `target/crates/server/src/multipart.rs:311`, `target/crates/server/src/cli/s3_role.rs:448`.

Verification supports the requested behavior, with these precise limits:

- **Independent red→green:** `cargo test --locked --offline --no-fail-fast -p wyrd-server --test s3_multipart_durability_gate --test s3_multipart_sessions` ran both binaries against the stashed production tree: 1 + 10 assertion failures, exit 101. After `git stash pop`, both binaries passed: 1 + 10 tests, exit 0. All 23 patch-file hashes matched after restoration, and reverse-apply checking still succeeds (`reviewer-verification.log:166`, `reviewer-inspection.log:18`). No production or test changes were authored.
- **Independent validators:** `cargo xtask ci` ran typos, docs lint/render, formatting, clippy, builds, workspace tests, conformance and DST checks. It finished with two failures arising from the same absent advisory-db gitlink: the index assertion and the advisory-pin check (`reviewer-ci.log:4287`, `reviewer-ci.log:4968`). Both `git ls-files --stage` and `git ls-tree HEAD` return no entry (`reviewer-inspection.log:14`). This is incomplete target metadata; the frozen full CI log records success (`gate-logs/C4-ci.log:5623`). The brief’s external tools, typos and docs-renderer, actually ran successfully here (`reviewer-ci.log:3`, `reviewer-ci.log:11`). Both independent TiKV clippy commands passed (`reviewer-tikv.log:104`, `reviewer-tikv.log:205`).
- **Frozen coverage and mutation evidence:** the instance-scoped coverage wrapper reports 401/483 instrumentable changed lines executed, 83.0%, with 488 changed lines unscored (`gate-logs/C4-diff-cov.log:1619`). The mutation campaign timed out after 7,200 seconds; it reports 13 MISSED scenarios and one TIMEOUT, not a completed result (`gate-logs/C5-mutants.log:7`, `gate-logs/C5-mutants.log:13`). Boundary and successful-response tests do exist in the downstream server suite (`target/crates/server/tests/s3_multipart_sessions.rs:863`, `target/crates/server/tests/s3_multipart_sessions.rs:892`), so the partial mutation log alone does not establish that those assertions are missing. The XML gap above is independently grounded. Every supplied gate log was readable; absent instance wrappers are not findings.
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive contribution audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferred row creates no human-clearance item.

The remaining human decisions are scope, prior-art provenance and deployment fitness. The additional validate edits migrate expectations for the two newly supported operations; the new custodian entry point exposes existing drain machinery with restricted tombstone policy. Their necessity is plausible, but they exceed the brief’s explicit file/surface exclusions. The reaper and operator CLI implementations are present (`target/crates/server/src/cli/custodian_role.rs:132`, `target/crates/server/src/cli/mpu.rs:13`); their presence does not establish the required merge status. No `INTEGRATION.md` exists in the supplied target, so its referenced §4 checklist could not be enumerated (`reviewer-inspection.log:8`).

Operational sign-off should use the existing gateway/custodian launch recipe with both roles on the same metadata store (`target/docs/design/architecture/m4-first-deployment-blueprint.md:1163`, `target/docs/design/architecture/m4-first-deployment-blueprint.md:1173`), confirm the custodian’s reaper is active, then enable `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`. The in-process declaration, alarm and refusal checks were already exercised successfully; they can be repeated with `cargo test -p wyrd-server --test s3_multipart_durability_gate` from the target root.

The #660 interleaving deferral is settled and is not re-raised (`target/crates/custodian/src/retirement.rs:712`). The declaration gate enforces an explicit deployment policy; it is not the C5 capability-probe symptom-guard pattern. All source citations above refer to the supplied `$PDCA_TARGET` under `target/`; no other checkout or builder rationale was consulted.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #668 (multipart Create/Abort + reaper gate)

Verdict: the red→green evidence holds, and the tests catch the specific mistakes I planted. I found one real gap in the fix: the inline drain Abort starts skips the profile check that every reaper-wired custodian path runs first. I reproduced it.

- NEEDS-HUMAN [impl] — **The inline drain after Abort runs under a skewed `mpuctl` profile.** `crates/server/src/multipart.rs:157` and `:317` call `drain_inline` (`crates/custodian/src/retirement.rs:735-746`), which runs the session leg and the `retire:bytes:` steps with no profile check. Every custodian path that has a reaper wired runs those steps only after `reap()` passes the profile check (`crates/custodian/src/reconciliation.rs:209-214`, `:250-261`; `crates/custodian/src/reaper.rs:16-29`). 0016 makes that check mandatory before building the reference set (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:348`, `:2063-2072`). The new doc claims it "is `reconcile_record_only`'s pass … everything else is the leg as the operator one-shot runs it" (`retirement.rs:722`, `:729`). That claim is wrong: the one-shot only runs after `reap()` returns `Ran` (`reconciliation.rs:250`). **Concrete case, run in scratch against the patched tree:** create upload U on `b/k`, then plant `mpuctl` with `w_ref + 1` (leg P's own setup). Create of `b/k2` answers `Refused(ProfileSkew)`, but Abort of U answers `Fenced`, and within milliseconds the inline drain terminal-deleted `mpu:U` and released a slot on the skewed ledger (count went to 0). So on the same gateway, Create refuses the skew while Abort's teardown acts on it. Fix: in `drain_after_abort`, call `wyrd_custodian::check_admission_profile(&*meta, &Budget::shipped())` and drain only on `Matches`. Otherwise leave the work to the custodian, since the 204 has already been sent. Also add an Abort-under-skew row to leg P. (The custodian with *no* reaper wired also runs the leg unchecked, `reconciliation.rs:318-320`, but that composition cannot coexist with the reaper declaration the gate requires.)

- NEEDS-HUMAN [impl] — **Every Abort, including an idempotent retry, starts another store-wide drain, with no limit.** `crates/server/src/multipart.rs:148-160` spawns a fresh `drain_after_abort` for both `Fenced` and `AlreadyAborting`, with no single-flight (one drain at a time, with later requests joining it) and no cap. Each drain is up to `INLINE_DRAIN_PASSES = 4` (`:69`) full passes. Each pass lists all of `mpu:`, makes up to 16 session-leg commits (`retirement/sessions.rs:181`), and visits up to 64 ledger entries with up to 17 commits (`retirement.rs:259-272`, `:330`). **Concrete case:** an `Aborting` session that the record-only pass cannot finish stays `Aborting` (an untrusted `sidx:` entry is held as `PartialFleet`, `retirement.rs:546-562`). Every retry of `DELETE /b/k?uploadId=U` writes nothing on the request path, answers 204, and leaves one more detached task running 4 passes. N retries means N concurrent drains racing each other's preconditions on the shared metadata store. This is separate from T4's discarded-handle finding at the same line (no abort on drop); that one is about lifetime, this one is about count. Fix: one inline drain per gateway at a time, with later requests joining it, or no spawn on `AlreadyAborting`.

- NEEDS-HUMAN [human] — **Scope: a new public drain entry point in `wyrd-custodian`.** `pub async fn drain_inline` (`crates/custodian/src/retirement.rs:735`) adds a gateway-run drain with its own settings (`Tombstone::Retain`, `clock_source: None`, no fleet, and no profile check, per the first finding). The brief's Scope does not list `crates/custodian`. Its out-of-scope list names "the protocol, records, admission and drain themselves (#894, #895, #659)", and it asks for the drain to be spawned "with the functions #1012 and #1013 land". Someone should decide whether this variant belongs in this PR or in #659's line, where its DST coverage (#660) lives.

- **Evidence: the red leg was incomplete, but the result holds.** `gate-logs/C4-verify.log` reports "1 test(s) ran red". Only the durability-gate binary ran: cargo stopped at the first failing binary, so `s3_multipart_sessions` never ran on the red leg. I re-ran it on the reverted base with `--no-fail-fast`: **all 10 fail**. But 7 of the 10 fail at their first Create (`crates/server/tests/s3_multipart_sessions.rs:472`), before their own check runs. So I mutated the fix (changed it on purpose) and re-ran:
  - M1: await the drain before answering. Only (C) fails (`:1173`, the timeout).
  - M2: run Create in the request future instead of a task. Only (H) `a_dropped_create_still_settles_its_admission_commit` fails.
  - M2b: the same for Abort. Only `a_dropped_abort_still_settles_its_fence` fails (`:1318`).
  - M3: drop the target check. Only (E) `an_upload_id_acts_only_on_its_own_target` fails (`:568`).
  - Restored: 10/10 pass.

  The tests go through the production path (`serve_s3` over a real `Gateway` plus core), and each of those checks catches its specific wrong implementation. I could not refute the evidence. The harness's verify step should pass `--no-fail-fast` so a second binary's red is recorded.

- **Attempted to refute and could not:**
  - Ill-formed forms keep their 400 whatever the declaration, because they are answered before `multipart_response` (`crates/gateway-s3/src/dispatch.rs:405-409`), and a bucket-route Create classifies as ill-formed (`crates/gateway-s3/src/routing.rs:222-236`).
  - Env parsing refuses `""`, `yes`, `1` and non-UTF-8 (`crates/server/src/cli/s3_role.rs:356`).
  - The E1 destinations are really split: the counter goes through the carried dispatch and the audit event through the global subscriber (`s3_role.rs:382`).
  - The E3 negative check is not vacuous: it covers two intervals plus 1 s at both destinations.
  - The target check compares `bucket/key` with `parent == ROOT`.
  - `InDoubt` becomes `Err`, which answers 500.
  - The 1,024/1,025-byte key boundary is checked on the decoded key, as the PUT arm does it.

- **T4's open findings still stand and are not repeated here:** a raw `\r` passes `xml10_text` (`crates/gateway-s3/src/multipart.rs:271`), and served Create/Abort never read or verify the request body (`dispatch.rs:181`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/dispatch.rs:181`: The newly served Create/Abort route passes only headers, discarding the request body and SigV4 payload-verification context. It can commit a session or abort fence before detecting an incomplete declared body, broken chunk framing, or a signed-payload digest mismatch. Validate the bounded body and its authentication/framing before calling the multipart seam; add negative wire tests asserting no metadata mutation.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart.rs:273`: `xml10_text` accepts carriage returns, but `xml_escape` emits them literally. XML parsing normalizes these to line feeds, so Create's returned `<Key>` differs from the admitted object key. Preserve carriage returns with character references and add a parsed-response round-trip assertion for such a key.

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:156`: The inline drain's `JoinHandle` is discarded, leaving no owner to cancel the helper when the serving role ends. A pending drain retains the metadata store and can continue its scans and commits after `serve_s3` is dropped. Give background teardown a role-owned shutdown lifecycle while preserving the required request-independent settlement of Create/Abort commits; test shutdown with a drain held pending.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_durability_gate.rs:725`: The negative alarm test snapshots both destinations after `Served::start` has started the gateway and awaited a probe response. An erroneous one-shot undeclared-reaper alarm during declared startup would already be included in `quiet`, so the test would pass. Capture the baseline before starting the declared gateway, then compare after the existing observation interval.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, session fencing/admission state, orphan evidence, and audit log. Boundaries: Internet → S3 gateway (L1) → metadata, and gateway → retirement maintenance.

- NEEDS-HUMAN [impl] — **Multipart mutations bypass body-integrity validation.** `crates/gateway-s3/src/dispatch.rs:181` dispatches the newly served Create/Abort operations without passing either `body` or the verified `PayloadHash`. Header verification authenticates only the claimed digest (`crates/gateway-s3/src/sigv4.rs:395`); these handlers can commit and answer success without detecting incomplete framing or a delivered body that disagrees with that digest. This weakens **§14.4 Gateway/Tampering** at the **§14.2 Internet → L1** boundary. Validate the request under a bounded body policy before entering the seam. Missing abuse cases: truncated declared bodies, malformed chunked framing, and signed-payload mismatches must refuse without creating/fencing a session or changing admission state. The frozen T4 log independently reports this gap.

- NEEDS-HUMAN [impl] — **The inline retirement entry bypasses the profile refusal.** `crates/custodian/src/retirement.rs:745` invokes the session leg and whole retirement ledger without checking the gateway's profile against `mpuctl`. The deployed custodian explicitly suppresses session/byte retirement when that check refuses (`crates/custodian/src/reconciliation.rs:197`); the new S3-triggered path can instead mark orphan positions, delete session records, and decrement a mismatched ledger. Preserve that fail-closed guard before running the background drain and alarm a refusal. This concerns **§14.5 Write-path DoS / resource exhaustion** and **§14.5 Premature GC**. Extend the existing refusal invariant (`crates/custodian/tests/gc.rs:1627`) to this entry point: mismatched, unreadable, or missing admission evidence must cause no retirement mutations. The new gateway profile test covers Create only (`crates/server/tests/s3_multipart_durability_gate.rs:745`).

- NEEDS-HUMAN [impl] — **Idempotent Abort can multiply background maintenance without a bound.** `crates/server/src/multipart.rs:156` starts another detached drain for every `AlreadyAborting` answer as well as a fresh fence. Each worker performs up to four store-wide passes (`crates/server/src/multipart.rs:317`), with no coalescing or shared concurrency limit. A slow or held teardown therefore permits client-driven accumulation of workers and metadata work independently of the session admission cap; the four-pass limit bounds each worker, not their aggregate. This is a new amplification path under **§14.4 Gateway/Denial of service** and **§14.5 Write-path DoS / resource exhaustion** (ADR-0022). Coalesce drains behind a bounded role-owned worker/queue while preserving sent-commit settlement. Add an abuse-case test with delayed retirement I/O asserting repeated Abort calls cannot exceed the worker bound.

- **Threat-model currency:** `crates/custodian/src/retirement.rs:735` adds gateway-driven retirement without a leadership lease, including a walk beyond the requested upload. **§14.2 Custodian** and **§14.5 Split-brain custodian / two active maintainers** currently describe single-active, fenced maintenance (`docs/design/architecture/14-threat-model.md:54`, `docs/design/architecture/14-threat-model.md:105`). Document this concurrent, exact-bytes-CAS retirement authority and its limits separately from fenced fragment GC, and connect the new admission safeguards/tests to **§14.5–§14.7**.

Read-only review; no builds or tests run. Frozen C4 CI and verification evidence passed. No dependency, unsafe-code, or TLS changes found. The recorded #660 interleaving-test deferral is not reopened here.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C3 Change — Accept the added custodian entry point and extra validate-test migrations as necessary scope, or amend the plan — the brief excludes drain changes and restricts validate edits; `brief.md:219`, `brief.md:222`, `target/crates/custodian/src/retirement.rs:735`, `target/crates/validate/src/smoke/sim.rs:1114`, `target/crates/validate/tests/capability_matrix_required.rs:394`.
- [ ] C5 Causal adequacy — Repair request-body validation before mutation and preserve XML key identity — current success tests leave both defects undetected; `target/crates/gateway-s3/src/dispatch.rs:181`, `target/crates/gateway-s3/src/multipart.rs:273`.
- [ ] T5 Judgment — Supply the affected-file prior-art review across merged and closed/rejected work — all 23 paths were queried, but the supplied history contains only one synthetic base commit and no remote, so prior rejected approaches cannot be ruled out; `reviewer-inspection.log:1`, `brief.md:259`.
- [ ] Validation — fitness-to-purpose — Confirm same-store reaper operation and the required #625/#633 merges before operational sign-off — in-process tests exercise the declaration, not a deployed reaper, and snapshot history cannot establish merge status; `brief.md:242`, `target/docs/design/architecture/m4-first-deployment-blueprint.md:1155`, `reviewer-inspection.log:2`.
- [ ] **The inline drain after Abort runs under a skewed `mpuctl` profile.** `crates/server/src/multipart.rs:157` and `:317` call `drain_inline` (`crates/custodian/src/retirement.rs:735-746`), which runs the session leg and the `retire:bytes:` steps with no profile check. Every custodian path that has a reaper wired runs those steps only after `reap()` passes the profile check (`crates/custodian/src/reconciliation.rs:209-214`, `:250-261`; `crates/custodian/src/reaper.rs:16-29`). 0016 makes that check mandatory before building the reference set (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:348`, `:2063-2072`). The new doc claims it "is `reconcile_record_only`'s pass … everything else is the leg as the operator one-shot runs it" (`retirement.rs:722`, `:729`). That claim is wrong: the one-shot only runs after `reap()` returns `Ran` (`reconciliation.rs:250`). **Concrete case, run in scratch against the patched tree:** create upload U on `b/k`, then plant `mpuctl` with `w_ref + 1` (leg P's own setup). Create of `b/k2` answers `Refused(ProfileSkew)`, but Abort of U answers `Fenced`, and within milliseconds the inline drain terminal-deleted `mpu:U` and released a slot on the skewed ledger (count went to 0). So on the same gateway, Create refuses the skew while Abort's teardown acts on it. Fix: in `drain_after_abort`, call `wyrd_custodian::check_admission_profile(&*meta, &Budget::shipped())` and drain only on `Matches`. Otherwise leave the work to the custodian, since the 204 has already been sent. Also add an Abort-under-skew row to leg P. (The custodian with *no* reaper wired also runs the leg unchecked, `reconciliation.rs:318-320`, but that composition cannot coexist with the reaper declaration the gate requires.)
- [ ] **Every Abort, including an idempotent retry, starts another store-wide drain, with no limit.** `crates/server/src/multipart.rs:148-160` spawns a fresh `drain_after_abort` for both `Fenced` and `AlreadyAborting`, with no single-flight (one drain at a time, with later requests joining it) and no cap. Each drain is up to `INLINE_DRAIN_PASSES = 4` (`:69`) full passes. Each pass lists all of `mpu:`, makes up to 16 session-leg commits (`retirement/sessions.rs:181`), and visits up to 64 ledger entries with up to 17 commits (`retirement.rs:259-272`, `:330`). **Concrete case:** an `Aborting` session that the record-only pass cannot finish stays `Aborting` (an untrusted `sidx:` entry is held as `PartialFleet`, `retirement.rs:546-562`). Every retry of `DELETE /b/k?uploadId=U` writes nothing on the request path, answers 204, and leaves one more detached task running 4 passes. N retries means N concurrent drains racing each other's preconditions on the shared metadata store. This is separate from T4's discarded-handle finding at the same line (no abort on drop); that one is about lifetime, this one is about count. Fix: one inline drain per gateway at a time, with later requests joining it, or no spawn on `AlreadyAborting`.
- [ ] **Scope: a new public drain entry point in `wyrd-custodian`.** `pub async fn drain_inline` (`crates/custodian/src/retirement.rs:735`) adds a gateway-run drain with its own settings (`Tombstone::Retain`, `clock_source: None`, no fleet, and no profile check, per the first finding). The brief's Scope does not list `crates/custodian`. Its out-of-scope list names "the protocol, records, admission and drain themselves (#894, #895, #659)", and it asks for the drain to be spawned "with the functions #1012 and #1013 land". Someone should decide whether this variant belongs in this PR or in #659's line, where its DST coverage (#660) lives.
- [ ] `crates/gateway-s3/src/dispatch.rs:181`: The newly served Create/Abort route passes only headers, discarding the request body and SigV4 payload-verification context. It can commit a session or abort fence before detecting an incomplete declared body, broken chunk framing, or a signed-payload digest mismatch. Validate the bounded body and its authentication/framing before calling the multipart seam; add negative wire tests asserting no metadata mutation.
- [ ] `crates/gateway-s3/src/multipart.rs:273`: `xml10_text` accepts carriage returns, but `xml_escape` emits them literally. XML parsing normalizes these to line feeds, so Create's returned `<Key>` differs from the admitted object key. Preserve carriage returns with character references and add a parsed-response round-trip assertion for such a key.
- [ ] `crates/server/src/multipart.rs:156`: The inline drain's `JoinHandle` is discarded, leaving no owner to cancel the helper when the serving role ends. A pending drain retains the metadata store and can continue its scans and commits after `serve_s3` is dropped. Give background teardown a role-owned shutdown lifecycle while preserving the required request-independent settlement of Create/Abort commits; test shutdown with a drain held pending.
- [ ] `crates/server/tests/s3_multipart_durability_gate.rs:725`: The negative alarm test snapshots both destinations after `Served::start` has started the gateway and awaited a probe response. An erroneous one-shot undeclared-reaper alarm during declared startup would already be included in `quiet`, so the test would pass. Capture the baseline before starting the declared gateway, then compare after the existing observation interval.
- [ ] **Multipart mutations bypass body-integrity validation.** `crates/gateway-s3/src/dispatch.rs:181` dispatches the newly served Create/Abort operations without passing either `body` or the verified `PayloadHash`. Header verification authenticates only the claimed digest (`crates/gateway-s3/src/sigv4.rs:395`); these handlers can commit and answer success without detecting incomplete framing or a delivered body that disagrees with that digest. This weakens **§14.4 Gateway/Tampering** at the **§14.2 Internet → L1** boundary. Validate the request under a bounded body policy before entering the seam. Missing abuse cases: truncated declared bodies, malformed chunked framing, and signed-payload mismatches must refuse without creating/fencing a session or changing admission state. The frozen T4 log independently reports this gap.
- [ ] **The inline retirement entry bypasses the profile refusal.** `crates/custodian/src/retirement.rs:745` invokes the session leg and whole retirement ledger without checking the gateway's profile against `mpuctl`. The deployed custodian explicitly suppresses session/byte retirement when that check refuses (`crates/custodian/src/reconciliation.rs:197`); the new S3-triggered path can instead mark orphan positions, delete session records, and decrement a mismatched ledger. Preserve that fail-closed guard before running the background drain and alarm a refusal. This concerns **§14.5 Write-path DoS / resource exhaustion** and **§14.5 Premature GC**. Extend the existing refusal invariant (`crates/custodian/tests/gc.rs:1627`) to this entry point: mismatched, unreadable, or missing admission evidence must cause no retirement mutations. The new gateway profile test covers Create only (`crates/server/tests/s3_multipart_durability_gate.rs:745`).
- [ ] **Idempotent Abort can multiply background maintenance without a bound.** `crates/server/src/multipart.rs:156` starts another detached drain for every `AlreadyAborting` answer as well as a fresh fence. Each worker performs up to four store-wide passes (`crates/server/src/multipart.rs:317`), with no coalescing or shared concurrency limit. A slow or held teardown therefore permits client-driven accumulation of workers and metadata work independently of the session admission cap; the four-pass limit bounds each worker, not their aggregate. This is a new amplification path under **§14.4 Gateway/Denial of service** and **§14.5 Write-path DoS / resource exhaustion** (ADR-0022). Coalesce drains behind a bounded role-owned worker/queue while preserving sent-commit settlement. Add an abuse-case test with delayed retirement I/O asserting repeated Abort calls cannot exceed the worker bound.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) unverifiable — gate exceeded its 7200s timeout
- [ ] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_668/review-b
- [ ] **Create's profile-skew refusal and required alarm have no acceptance contract.** `brief.md:28-41` specifies admission backpressure, while its alarm criteria (`:105-117`) cover only an undeclared reaper. Core also returns `Refusal::ProfileSkew { local, ledger }` when the stored admission profile differs (`crates/core/src/multipart/create.rs:425-432`). Proposal 0016 explicitly requires this gateway to “refuse[] to admit and alarm[]” (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:348`). The core path returns that refusal; the seam's `ProfileSkew` arm discards both diagnostic budgets (`crates/gateway-core/src/lib.rs:550-554`). The planned tests can all pass while this condition produces no operator diagnosis. Specify the adapter's profile selection, exact S3 status/code and alarm ownership before discarding the budgets; add a mismatched-ledger case asserting refusal, unchanged records/count, and the diagnostic signal.
- [ ] **The success criterion omits existing tests that the change necessarily invalidates.** `brief.md:23-25` and `:169` identify only two new test files. Yet `crates/server/tests/s3_multipart_routing.rs:617-632` and `:703-720` demand `501 NotImplemented` for Create/Abort, including encoded selectors, through `serve_s3`. `crates/server/tests/multipart_gateway_seam.rs:109-111` demands the real adapter still return `NotImplemented`, and `:389-402` requires multipart never enter the seam. These contradict the new dispatch and default `503` gate (`brief.md:99-104`, `:136-145`); the new files passing cannot establish a green existing suite. Explicitly scope migration of those assertions and require the affected suites to pass, preserving their malformed-input, encoded-selector and object-preservation protections and the trait-default checks.
- [ ] **Cancellation ownership hides a necessary structural change outside the stated body replacements.** `brief.md:66-76` requires adapter calls to survive their caller being dropped, but `:136-139` describes replacing the Create/Abort bodies, with signatures and trait bounds preserved (`:148-149`, `:164-165`). The target `Gateway` owns `meta: M` directly (`crates/server/src/lib.rs:131-134`); these methods receive only `&self` (`:810-815`, `:856-861`), and `MetadataStore` supplies no `Clone` bound (`crates/traits/src/lib.rs:1347`). A detached task cannot retain that borrowed store after the caller releases the gateway. Revise the scope to name the required owned store/task-lifetime design, such as internal shared ownership, and its constructor/existing-call-site changes. Keep the public bounds intact rather than leaving Do to discover this additional review surface.
- [ ] size backstop — this slice is behaving oversized: patch touches 15 production file(s), 8 test file(s) (threshold 15 production files); the mutation gate ran out its timeout on the bundle diff. Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): Re-plan with the gateway-side cleanup after Abort removed; it belongs to the reaper. 0016 lets the reaper do the teardown (0016:575-576), and this slice's gate already requires a deployed reaper. - Drop the inline drain after Abort and the new public `drain_inline` entry point in crates/custodian. Abort answers 204 after the fence, and the reaper does the drain and terminal delete. Leg (B)'s "404 after drain" and leg (C)'s "mpu: goes, count returns" must be restated so they don't depend on a gateway drain (for example, run the custodian's reaper pass in the test, or assert only the fence). - Removing it also removes three round-1 bugs: the drain skipped the mpuctl profile check (0016:348, :2063), each repeated Abort spawned another unbounded store-wide drain, and the drain's JoinHandle was discarded (AGENTS.md:196). If inline cleanup is ever wanted, it goes in #659's line with all three fixed. - Two bugs remain for the verbs and the next brief must name them: (1) served Create/Abort discard the request body and the SigV4 payload context before mutating (dispatch.rs:181). Validate bounded body framing and the payload digest before the seam call (AGENTS.md:176), with negative wire tests showing no metadata change. (2) A carriage return in a key goes out unescaped in the XML <Key> (xml10_text/xml_escape). Emit &#13; and add a parsed round-trip test. - E3's negative alarm test must take its baseline before the declared gateway starts. - Size: round 1 was 233 KB / 23 files (15 production, 2.2x the 55 KB estimate), and mutants timed out. Consider the sizer's seam: the gate and repeating alarm first, in front of the existing 501s, then the verbs behind it.
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
