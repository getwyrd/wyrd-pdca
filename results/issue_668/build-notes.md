# Build notes — issue 668 / multipart-session-verbs (iteration 2)

Base: getwyrd/wyrd `main` @ `20d7937` (`20d793748778290c87711c521906f5e1ce4dae38`), the brief's
base. Every "base `:N`" below is on that commit; every "new `:N`" is on the patched tree.

## How I got here

- Attempt 1's `patch.diff` (`iteration-v1/patch.diff`, which the brief names as the starting point)
  applied cleanly to `20d7937`. I applied it **without** its `crates/custodian/src/retirement.rs`
  hunk (the public `drain_inline`), then reworked it item by item against the brief's
  "Iteration 2" list. I did not read attempt 1's reviews or build notes; the brief's summary of
  them was my only input on why it was sent back.
- Order of work: drop the drain → add the body check (W) → fix the shared escaper (D) → rewrite
  the sessions test (new legs D, W, the new C; B without the drain) → fix the gate test (E3
  baseline, E0's `501` row, P's planted ledger) → flip the bulk-delete CR test → docs → red runs
  → targeted reverts → `cargo xtask ci`.

## What changed, and where

### Composition root (`crates/server`)

- **The drain is gone.** `drain_after_abort`, `INLINE_DRAIN_PASSES` and the `AccessClock` shim
  are deleted; nothing in the patch touches `crates/custodian`. `abort` (new
  `crates/server/src/multipart.rs:120`) does the target check (new `:148`, against
  `SessionRecord::parent()`/`object()`, base `crates/core/src/multipart/session.rs:441`, `:446`),
  then runs `abort_session` (base `crates/core/src/multipart/abort.rs:302`) on a spawned task
  (new `:156`) and answers. `Fenced` and `AlreadyAborting` both map to the seam's arms and the
  S3 layer answers `204`; nothing is started after the fence.
- `create` (new `:83`) stamps `created_at_millis` from the access layer's wall clock
  (`crate::now_millis`, base `crates/server/src/lib.rs:1035`) at new `:97`, under
  `WALL_CLOCK_SOURCE` (new `:106`), with `Budget::shipped()` (new `:109`), the target spelled as
  a PutObject spells it (`ROOT`, `<bucket>/<key>`; base `crates/core/src/multipart/create.rs:49-60`).
- **Cancellation (H):** both core calls run on `tokio::spawn`; the request awaits the
  `JoinHandle`, so a dropped request detaches, never aborts. No timeout anywhere between the
  router and core. The module doc (new `:6-26`) says, as the brief asks, that this task is the
  request's own commit rather than a helper task, that aborting it is the drop
  `create.rs:328-335` forbids, and that the store's deadlines are the bound.
- `CreateError::InDoubt` / `AbortError::InDoubt` are logged with the upload id (new `:185`,
  `:212`) and returned as `Err`, which the wire answers `500 InternalError`.
- **ProfileSkew alarm (P):** `alarm_profile_skew` (new `:277`) — a counter
  (`multipart_profile_skew_refusals`) into the role's metrics sink, and an audit event
  (`wyrd.gateway.multipart.audit`, `action = "profile-skew"`, both profiles as `Debug`) on the
  process log. The sink reaches the gateway through a `OnceLock<tracing::Dispatch>` field set
  by `serve_s3` (new `crates/server/src/lib.rs:160`, `:190`; new `s3_role.rs:445`). Kept from
  attempt 1.
- `Gateway.meta` is now `Arc<M>` (new `lib.rs:136`, wrapped in `new`, new `:174`); every internal
  `&self.meta` became `&*self.meta`. `Gateway::new`, `with_chunk_size`, type params and trait
  receivers are unchanged.
- The list-verb placeholder comments say #669 (new `lib.rs:907`, `:915`); upload_part (#669) and
  complete (#670) placeholders untouched.
- `cli/s3_role.rs`: `multipart_reaper_deployed()` (new `:356`) parses the variable (`true` /
  `false` / absent → false / anything else → error); called in `cmd_s3` before bind (new `:43`)
  and again first thing in `serve_s3` (new `:428`). The repeating alarm (new `:374`, `:383`)
  runs on a task held by `dserver::AbortOnDrop` (made `pub(crate)`, new `dserver.rs:590`) for
  as long as the serve runs; it fires at once and then every 10 s. Kept from attempt 1.

### S3 layer (`crates/gateway-s3`)

- **Body check (W)**, `intact_body` (new `crates/gateway-s3/src/multipart.rs:264`), called at
  new `:187`, after the key-length refusal and the gate and before any seam call. It reuses bulk
  delete's capped reader (`buffer_capped` / `BufferError`, base `bulk_delete.rs:77-91`, made
  `pub(crate)`, new `:65`, `:79`). The match over `PayloadHash` has no default arm:
  - `Signed`: SHA-256 of the bytes vs the signed digest → `GatewayError::PayloadMismatch` →
    `400 XAmzContentSHA256Mismatch` (the existing mapping, base `error.rs:256-260`);
  - `Unsigned`: the HTTP framing, checked by hyper during the read, is the whole check;
  - `Streaming`: de-framed and verified through `streaming::decode`, the PUT path's decoder;
    its errors go through `gateway_error_response`, so bad framing is `400 InvalidRequest`
    (base `error.rs:231-235`).
  - A read error (torn body) is `400 IncompleteBody` (the code at base `error.rs:272`); over the
    cap is `400 MaxMessageLengthExceeded` (S3's code; no existing code fits, so this is the one
    new code string).
- **Cap: 4,096 bytes on the wire** (`MAX_SESSION_BODY_BYTES`, new `:26`). Neither verb has a
  body in S3, so any small number works; 4 KiB fits an empty body in every payload mode
  (signed aws-chunked empty body ≈ 90 bytes) and keeps the per-request hold small. Named in the
  sessions test's module doc, as the brief asks.
- **Order inside a served arm** (Do's call): key length → reaper gate → body check → seam. Cheap
  header checks first; an undeclared front door never reads the body.
- `dispatch.rs`: both multipart query routes now pass the head, the verified `PayloadHash` and
  the unread body to `query_route_response` (new `:140`, `:187`, through a small
  `RoutedRequest`, new `:433`, which carries the three request parts the route may need). No
  other answer there reads the body.
- **Escaper**: `xml_escape` writes `\r` as `&#xD;` (new `error.rs:31`); every other character is
  unchanged, including C0 controls XML 1.0 cannot carry. Unit test
  `xml_escape_round_trips_through_a_parser_carriage_returns_included` (roxmltree) beside
  `responses.rs:17`, which also pins "no `\r` → same output as before".
- **Create's response**: `initiate_response` (new `:333`) leaves `<Bucket>`/`<Key>` out whole
  when the value holds a non-`Char` character (`xml10_text`, new `:356`); `<UploadId>` always
  present. Made `pub(crate)` for the unit test
  `initiate_response_names_what_xml_can_carry_and_leaves_out_what_it_cannot` (roxmltree).
- `S3Config.multipart_reaper_deployed` (new `lib.rs:132`, `false` in `new`, new `:205`) and
  `MULTIPART_REAPER_ENV` (new `:144`): the gate's input, so `S3Gateway::new` with no
  declaration refuses. Kept from attempt 1.

### `crates/gateway-core` (two changes only)

- `MultipartRefusal::SessionTooLarge { bytes, limit }` (new `:549`); `ProfileSkew` doc corrected
  (new `:560-565`): the adapter alarms, not core.

### Migrations and validate

- Attempt 1's migrations of `s3_multipart_routing.rs`, `multipart_gateway_seam.rs`,
  `gateway-s3/src/tests/routing.rs` and the four capability-matrix edits are kept unchanged.
- `crates/validate/tests/s3_client_smoke_verbs.rs`: the CR test is renamed
  `a_key_holding_a_carriage_return_is_deleted_and_its_row_names_it_exactly` and now asserts
  every row names its key exactly, no key lacks a row, no row is unrequested; the module doc's
  leg-(A) sentence is updated to match.

### Docs (4 files under `docs/design/architecture/`)

- `06-runtime-view.md`: the Create/Abort paragraph rewritten — no drain; the reaper tears down an
  aborted upload; the body check and its 4,096-byte cap; Create's response naming rule. The gate
  paragraph now also cites `0016:575`.
- `05-building-block-view.md`, `08-crosscutting-concepts.md`, `m4-first-deployment-blueprint.md`:
  attempt 1's corrections kept (each was a statement the change makes false).

## Deviations from the brief — please look at these

1. **Leg D's "raw body parses with roxmltree" is not literally done in the integration test.**
   `roxmltree` is not a dependency of `wyrd-server` (only of `gateway-s3` and `validate`,
   `Cargo.toml:179`), and the brief also forbids a new dev-dependency so the test still compiles
   on the base for the red leg. The two rules conflict. What I did instead:
   - the integration test (`a_create_names_its_key_exactly_or_leaves_it_out`) compares the raw
     body **byte for byte** against the exact well-formed document with the `<Key>` left out,
     asserts no `0x01` byte and no `<Key>`, that the SDK's `key()` is `None`, and that the
     session's `object()` is `b/ctl\u{1}key`;
   - the roxmltree parse of the same production builder's output (`initiate_response`) is in the
     gateway-s3 unit test named above, which also checks the CR keys read back exactly.
   An exact byte match is at least as strong as a parse here, but it is not what the brief
   says, so the human should confirm it.
2. **Stale comment outside scope:** `crates/validate/src/s3/document.rs:76-80` still says a key
   with a carriage return "is written into the document raw, as the Wyrd gateway writes it".
   That is no longer true. The brief says "Nothing else under `crates/validate/`", so I left it.
   It needs a one-line follow-up.
3. **Seam doc:** `MultipartAbortAnswer::Fenced` (base `crates/gateway-core/src/lib.rs:661-662`)
   says reclaiming happens "afterwards, in the background". Still true (the reaper does it), and
   gateway-core edits are limited to two, so unchanged.

## Things I noticed but did not change

- **No time bound on reading a request body.** `intact_body` bounds bytes, not time; a client
  trickling 4 KiB holds the request open. This is the same posture as object PUT and bulk
  delete (the S3 server sets no body or header-read timeout, `crates/gateway-s3/src/lib.rs`). A
  front-door read timeout would be a separate, crate-wide change.
- **Alarm cadence**: 10 s, kept from attempt 1. A longer interval means fewer log lines but a
  slower gate test (E3 waits more than two intervals: ~21 s now, ~2 min at 60 s).
- **Upload-id randomness**: `random_u64` draws from `std`'s `RandomState` (kept from attempt 1);
  unique and unpredictable enough for an id, not a CSPRNG.
- **Ten concurrent Creates** pass on an empty store; nothing to report on core's admission.
- **DST:** the adapter adds no new store protocol; core's Create and Abort already have seeded
  DST suites (`crates/dst/tests/multipart_admission.rs`, `multipart_abort.rs`).

## Red → green

### Each new file alone against the unpatched base (`20d7937` + only the two test files)

Run in a scratch export of `20d7937` (`git archive`), with only the two new test files copied in:

- `s3_multipart_sessions.rs`: **12 tests ran, 12 failed.** Every failure is an assertion on the
  base's `501 NotImplemented` (`left: (501, Some("NotImplemented"))`) or, for the two H tests,
  "Create/Abort answered … with no commit held" (the base sends no commit).
- `s3_multipart_durability_gate.rs`: **1 test ran, 1 failed**, at E0: `left: (501,
  Some("NotImplemented"))`, `right: (503, Some("ServiceUnavailable"))`.

Both compile on the base: neither file names anything this patch adds.

### W2/W3 (green on base by construction) — red with the body check removed

Scratch copy of the patched tree with the `intact_body` call replaced by a no-op, each W case
run alone through an env filter added only to that scratch copy of the test:

| Case | Create on `/b/k2` | Abort of `U` |
|---|---|---|
| W1 digest mismatch | red: `200` where `400 XAmzContentSHA256Mismatch` expected | red: `204` |
| W2 truncated | red: `HTTP/1.1 200 OK` (must be no 2xx) | red: `204 No Content` |
| W3 bad chunk size | red: `HTTP/1.1 200 OK` | red: `204 No Content` |
| W4 not aws-chunked | red: `200` where `400 InvalidRequest` expected | red: `204` |
| W5 over the cap | red: `200` where `400 MaxMessageLengthExceeded` expected | red: `204` |

With the check in place, all ten get `HTTP/1.1 400 Bad Request` (W2/W3: `IncompleteBody`).

### Targeted reverts (each in the scratch copy, each red)

- Escaper's `\r` arm removed → `a_create_names_its_key_exactly_or_leaves_it_out` red ("no
  carriage-return byte in the answer").
- Abort's target check disabled → `an_upload_id_acts_only_on_its_own_target` red (`204` on
  `/b/other`).
- Abort's core call awaited on the request future instead of a spawned task →
  `a_dropped_abort_still_settles_its_fence` red ("the held fence was dropped with the request").
- Skew counter emitted on the ambient subscriber instead of the metrics sink → the gate test red
  at P ("the skew's signals: not within 10s").

### Green on the patch

- `cargo test -p wyrd-server --test s3_multipart_sessions`: 12 passed.
- `cargo test -p wyrd-server --test s3_multipart_durability_gate`: 1 passed (~31 s).
- Migrated suites: `s3_multipart_routing` 11, `multipart_gateway_seam` 7, `s3_http_wire` 19
  (unmodified), `wyrd-gateway-s3` lib 99, all of `wyrd-validate` (incl. `smoke_loopback` 53,
  `s3_client_smoke_verbs` 58, `capability_matrix` 30, `capability_matrix_required` 42).
- `cargo fmt --all`, `cargo clippy --all-targets` on the four touched crates: clean.
- `cargo xtask ci` (via `./engine/xtask.sh ci`, in this worktree): **`xtask ci: all checks
  passed`, exit 0.** The prose gates ran rather than skipped: `typos` clean, `lint_docs: OK`,
  `render_site: ... link audit OK`. Two comment-only edits came after that run (the Abort arm's
  comment, new `crates/gateway-s3/src/multipart.rs:221-222`, and the alarm's clock note, new
  `crates/server/src/cli/s3_role.rs:381-382`); after them `cargo fmt --all -- --check`, clippy
  `--all-targets` on `wyrd-server` and `wyrd-gateway-s3`, the gateway-s3 lib tests (99) and the
  sessions file (12) were re-run, all clean.
- The target's commit hooks (`.pre-commit-config.yaml`: a machine-local-file guard and
  gitleaks): no machine-local file is in the patch, and `gitleaks stdin` over each new file finds
  no leaks (the test keys are AWS's documentation example keys, already used by the existing
  suites).
- `patch.diff` applied to a fresh `git archive 20d7937` export reproduces this worktree file for
  file.

## Refuting my own tests

- **(a) Genuine red?** Yes. Against the base: 12/12 and 1/1 fail by assertion (above). W2/W3,
  green on the base by construction, go red when only the body check is removed, on both verbs.
  Four further single-point reverts each turn a named test red.
- **(b) Production path?** Yes. Both files serve through `wyrd_server::cli::serve_s3` over a real
  `wyrd_server::Gateway` on `RedbMetadataStore::in_memory`; requests go over TCP through the real
  router and SigV4 verifier. The store wrapper delegates every call to the real redb store and
  only logs (and, in H, holds one commit and applies it at release). C runs the custodian's real
  `reconcile_step` with only the reaper input — the record-only arm the operator one-shot and the
  no-fleet custodian run. H calls the real `MultipartGateway` impl. The gate test reads the real
  `DurabilityTelemetry` metrics dispatch through `gather_prometheus` and a process-wide log
  capture.
- **(c) Fixture includes the fault?** Yes. W sends real torn, mis-signed, mis-framed and oversize
  bodies on the wire. H drops the request future while the store holds the very commit, and the
  release returns `CommitUnknownResult` after applying, so core must read back. B plants the
  `Aborting`, `Completing` and `Completed` states as canonical bytes core decodes. A plants a full
  `mpuctl` and P a skewed one, both built and checked through `decode_admission_record`. E0's
  undeclared runs use the variable absent and `false`, and three invalid values.

## Sign-off obligations carried from the brief

- Do not mark ready or merge before #625 has merged (`0016:234-268`).
- The human edits #668's and #669's issue bodies to the split scope before this PR closes #668.
