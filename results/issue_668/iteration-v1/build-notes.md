# Build notes — issue_668: s3 CreateMultipartUpload and AbortMultipartUpload, behind the reaper gate (508.3)

## Base

- **Target:** getwyrd/wyrd `main` @ `20d793748778290c87711c521906f5e1ce4dae38` ("Merge pull request
  #1179 from getwyrd/enhancement/1085-retirement-routing-unlink-supersede"). It is the worktree's
  `HEAD` and `origin/main`. Every `path:line` below without a note is on this base; "new" lines are
  in the patched tree.
- **Every prerequisite in `Depends on` is in that base,** checked in its history and in its code:
  - #667: `599cfe5` (PR #1033). Its classifier and the six `501` arms are at
    `crates/gateway-s3/src/multipart.rs:55`.
  - #1027–#1030 (the split #927): `e62a746` (PR #1041); `pdca-integrate: issue_1028` `1f6d6a4`;
    `issue_1029` `db1a066`; `issue_1030` `b74afe3`.
  - #1007: `8932adb` (PR #1032). #1008: `5a28b33`. #1009: `6eaf793`. #1010: `0de399f`.
    #1011: `e8e0fba` (PR #1065). Code: `SessionRecord::completed` / `with_segments_written`,
    `crates/core/src/multipart/session.rs:598`, `:651`.
  - #1013 (and #1012, which it brings): `eb65083` (PR #1082). Code: the retirement leg
    `crates/custodian/src/retirement.rs:727` and the session leg
    `crates/custodian/src/retirement/sessions.rs`.
  - #1085 (and #1083, #1084, which it brings): the base commit itself. #1084 is `49651fa`
    (PR #1104). #1083's `crates/custodian/src/orphan_identity.rs` is present.
- Core's Create and Abort, which this slice calls:
  - `create_session`, `crates/core/src/multipart/create.rs:336`;
  - `abort_session`, `crates/core/src/multipart/abort.rs:302`.

## What changed, and why

### Composition root (`crates/server`)

- **`Gateway` holds its store in shared ownership** (`crates/server/src/lib.rs:132`, `meta: M` →
  `meta: Arc<M>`, wrapped inside `Gateway::new`).
  - Brief (H): a spawned Create or Abort must outlive the request, and `MetadataStore` has no
    `Clone` bound.
  - `Gateway::new`, `with_chunk_size`, the type parameters and the trait's `&self` receivers keep
    their signatures.
  - Every `&self.meta` became `&*self.meta`. Method calls auto-deref unchanged.
- **New `crates/server/src/multipart.rs`** (private module, `lib.rs:22` new). The two trait bodies
  that were placeholders (`lib.rs:821`, `:867`) now call:
  - `multipart::create` (new `:75`): spawns `create_session` with the shipped profile
    (`Budget::shipped()`) and awaits the task's handle;
  - `multipart::abort` (new `:111`), in order:
    1. the target check: an id that does not parse, no record, or a record whose
       `parent()`/`object()` is not `ROOT` / `"{bucket}/{key}"` → `NoSuchUpload`; a record that
       will not decode → `Err`;
    2. spawns `abort_session`;
    3. on `Fenced` or `AlreadyAborting`, spawns `drain_after_abort` and does not await it.
  - **Cancellation (H).** A dropped request drops only the `JoinHandle`, which detaches the task.
    No timeout wraps a core call. Each call is bounded by the store's own deadlines, as both core
    functions ask (`create.rs:328-335`, `abort.rs:297-301`).
  - **In doubt.** `CreateError::InDoubt` / `AbortError::InDoubt` are logged at `error` with the
    upload id (and the segment nonce for Create) and returned as `Err`. The wire answers that
    `500 InternalError` (`crates/gateway-s3/src/error.rs:152`, unchanged).
  - **`seam_refusal`** (new `:234`) maps core's `Refusal` to the seam's arm for arm, with no
    wildcard.
  - **ProfileSkew (P).** `alarm_profile_skew` (new `:282`) raises a counter
    (`multipart_profile_skew_refusals`) into the role's metrics sink and an audit event (target
    `wyrd.gateway.multipart.audit`, `action = "profile-skew"`, `local`, `ledger`) on the log. It
    runs while both profiles are still in hand, before the mapping drops them.
  - **Inline drain.** `drain_after_abort` (new `:311`) runs at most `INLINE_DRAIN_PASSES = 4`
    passes of `wyrd_custodian::retirement::drain_inline`. It stops once `mpu:<id>` is gone, and
    leaves any rest to the reaper with an info log. A session with no parts needs two passes: the
    obligation, then the terminal delete.
  - **One clock (ADR-0009).** Create stamps `created_at_millis` from `crate::now_millis` (new
    `multipart.rs:89`) and labels it `WALL_CLOCK_SOURCE` (new `:98`). The drain's marks read the
    same function through `AccessClock` (new `:317`, `:353-358`). `now_millis` (base
    `lib.rs:1035`, new `:1056`) reads `SystemTime::now()`. So does the deployed custodian's loop
    clock: the custodian role passes `wall_clock_millis` as that clock
    (`crates/server/src/cli/custodian_role.rs:255`), and it reads `SystemTime::now()`
    (`:1196-1200`).
- **The metrics sink reaches the adapter** through `Gateway.metrics: OnceLock<tracing::Dispatch>`
  (new `lib.rs:160`, setter `attach_metrics_dispatch` `:190`), which `serve_s3` sets (new
  `s3_role.rs:444`). See *Alternatives* for why.
- **`random_u64`** (new `lib.rs:403`) is the existing `RandomState` entropy of
  `random_chunk_epoch` (`lib.rs:376`), split out. `random_chunk_epoch` keeps its bits. Create's
  `CreateRuntime::mint` and `jitter` draw from it.
- **The declaration (E0)**, in `crates/server/src/cli/s3_role.rs`:
  - `multipart_reaper_deployed()` (new `:356`) reads `WYRD_S3_MULTIPART_REAPER_DEPLOYED`:
    `true` → declared; `false` or absent → undeclared; anything else (`yes`, `1`, empty,
    non-UTF-8) → an error naming the variable.
  - It is called in `cmd_s3` beside `parse_s3_chunk_size` before binding (new `:43`; base `:39`),
    and again first thing in `serve_s3` (new `:427`; base `:349`), before `recover` and before
    serving.
  - `serve_s3` writes it into `S3Config::multipart_reaper_deployed`.
  - No signature changed (`serve_s3`, `serve_s3_role`, `S3Gateway::new`, `Gateway::new`).
- **The repeating alarm (E1–E3).** `alarm_reaper_undeclared` (new `s3_role.rs:382`) uses
  `tokio::time::interval(10 s)`, so it fires at once and then every 10 s. Each tick emits two
  signals, each to its own destination:
  - `monotonic_counter.s3_multipart_reaper_undeclared`, inside the metrics dispatch
    (`emit_metric`, the rule of gateway-s3's `emit_into`);
  - a `warn` audit event, target `wyrd.gateway.multipart.audit`,
    `action = "reaper-undeclared"`, `variable`, `interval_secs`, on the process log.
  - The shape matches `emit_malformed` (`crates/custodian/src/gc.rs:2419`).
  - The task runs only while the serve does: it is held in `AbortOnDrop` (new `s3_role.rs:448`).
    The guard's struct line, `crates/server/src/dserver.rs:589`, is made `pub(crate)`, and its doc
    gains one line naming the new user (2 lines removed, 3 added).

### Gateway seam (`crates/gateway-core/src/lib.rs`)

- New arm `MultipartRefusal::SessionTooLarge { bytes, limit }` (new `:549`). It mirrors core's
  refusal and keeps the enum's arm-for-arm claim (base `:514`) true.
- The `ProfileSkew` doc (base `:550-554`) is corrected: core raises no alarm, the adapter does.
- **No optional seam arm for a gateway-side `503` was added.** The reaper gate lives in the S3
  layer (the brief's "Where the gate refuses"), and ProfileSkew has its own arm, so nothing here
  needed one. #670 can add one for its restored-image gate if it needs to.

### S3 wire (`crates/gateway-s3`)

- **`S3Config.multipart_reaper_deployed`** (new `lib.rs:132`) is `false` in `S3Config::new` (base
  `:183`). So a gateway built through `S3Gateway::new` with no declaration refuses, which the
  migrated seam and validate suites rely on.
- **`MULTIPART_REAPER_ENV`** (new `lib.rs:144`) names the variable. The S3 crate only names it;
  the composition root reads it (ADR-0010).
- **`multipart.rs` rewritten around one dispatch point**, `multipart_response` (new `:141`; base
  `:55` answered `501` for all six verbs). It runs these steps in order:
  1. `served()` (new `:103`) is a total match: the four verbs #669 and #670 own go back as
     `Err(op)` and keep #667's `501` naming the operation.
  2. A Create whose decoded key is over `MAX_KEY_BYTES` → `400 KeyTooLongError`, before admission.
     On the base the limit was enforced only in the object PUT arm (`dispatch.rs:218`); its doc
     (`dispatch.rs:28`, new `:28-29`) now names Create as the second place.
  3. **The gate:** if `!config.multipart_reaper_deployed` → `503 ServiceUnavailable`, code
     `ServiceUnavailable`, no `Retry-After`, a message naming the operation and the variable
     (`reaper_undeclared`, new `:228`).
  4. Dispatch to the seam:
     - Create → `200` with `InitiateMultipartUploadResult` (Bucket, Key, UploadId; length
       declared; a name XML 1.0 cannot carry is omitted, not sent malformed);
     - Abort → `204` on `Fenced` or `AlreadyAborting`;
     - a refusal → `refusal_response` (new `:278`), a total mapping (`SessionTooLarge` →
       `400 MetadataTooLarge` naming both sizes; `ProfileSkew` → `503 ServiceUnavailable` naming
       no budget; `SlowDown` → `503 SlowDown`; …);
     - `Err` → the existing `gateway_error_response` (`500 InternalError`).
  - Both query routes in `dispatch.rs` (base `:135`, `:173`) pass a `MultipartTarget` and the
    headers to the now-`async` `query_route_response` (base `:368`). The alias guard is
    unchanged. Ill-formed forms keep #667's `400`s whether or not the gate is declared: the
    classifier runs first.

### Custodian (`crates/custodian/src/retirement.rs`)

- **`drain_inline`** (new `:735`, `pub`) is the retirement pass the aborting gateway runs. It is
  `run` (base `:727`) with no fleet, `Tombstone::Retain` (it deletes no `Completed` session), and
  `clock_source: None` (it honours no operator expiry authorization).
- Citations, in `docs/design/proposals/draft/0016-multipart-commit-protocol.md` ("0016" below):
  `:575` ("reaper, or the aborting gateway inline"), `:1001-1004` (Abort answers at the fence;
  teardown is the drain's), `:1013-1014` ("the gateway inline, or the reaper").
- It carries `// deferred: #660` (new `:712`) for a gateway and the custodian draining one
  obligation at once, the same deferral the two custodian drainers carry (base `:662`).

### Docs (living architecture)

- `05-building-block-view.md`: three statements this change made false are corrected:
  - "MultipartGateway answers every verb not implemented";
  - "a well-formed multipart request answers 501";
  - "the key limit is enforced in exactly one place".
- `06-runtime-view.md` §6.7: two new paragraphs before the terminal-delete one. They cover:
  - the two verbs and every answer;
  - the target check;
  - the inline drain;
  - cancellation;
  - the variable, the `503`, the alarm and the startup refusal.
- `08-crosscutting-concepts.md` (multipart sessions): one sentence on the gate.
- `m4-first-deployment-blueprint.md`: the `wyrd s3` comment no longer says multipart "answers
  501". It says Create and Abort serve only with the variable set where a custodian runs the
  reaper.
- `03-context-and-scope.md` lists no verbs, so it is unchanged.

## Decisions the brief asked me to state

- **Create's profile:** neither option the brief offered was needed. `Budget::shipped()` is
  already `pub const fn` on the base (`crates/core/src/multipart/admission.rs:57`), returning the
  private `SHIPPED_PROFILE`. **No core edit**, and no round trip through the wire spelling.
- **Optional seam arm for a gateway-side `503`:** not added (above).
- **Ten concurrent Creates on an empty store all succeed**
  (`ten_concurrent_creates_on_an_empty_store_all_succeed`, multi-thread runtime, aws-sdk-s3, every
  green run). There is nothing in #894's admission to report.

## Edits under `crates/validate/` beyond the brief's list, with the evidence that forced them

The brief allows the two probe cases, the matrix rows and the `capability_matrix.rs` exact-row
assertion. Moving the two rows to `supported, not checked (#750)` broke two more tests on this
base. Each had to change to keep "each suite must pass":

1. **`crates/validate/src/smoke/sim.rs`, `the_profile_refuses_every_probe_the_simulation_answers`**
   (base `:1114`). It asserted every probe row is `unsupported`, and failed at `sim.rs:1121`:
   "CreateMultipartUpload is not unsupported in pre-0.1". It now also accepts a
   `SupportedNotChecked` row, whose probe the smoke run never sends
   (`crates/validate/src/smoke.rs:968-976`).
2. **`crates/validate/tests/capability_matrix_required.rs`, `a_full_defined_run_against_pre_0_1_passes`**
   (base `:383`). It asserted `proved == every row` (`:392-393`) and failed because the two
   not-checked rows are not proved. It now compares against the rows that must be proved (every
   row but the `SupportedNotChecked` ones).

**Why the rows had to move,** rather than the probes staying `501`: with the matrix rows left as
`unsupported(#508)`, the loopback smoke suite failed. The undeclared gateway now answers `503`,
which an `unsupported` row does not declare:
`smoke_loopback::a_smoke_run_passes_against_loopback_and_leaves_nothing_but_what_was_there` →
"fatal: protocol on CreateMultipartUpload: answered 503, a 5xx the row does not declare; the row
is unsupported(#508), refused 501 NotImplemented" (scratch log `pdca-builder-668-smoke-unmoved.log`).

## Tests: red → green

### New files (base-visible symbols only; neither references anything this patch adds)

- **`crates/server/tests/s3_multipart_sessions.rs`**: 10 tests covering legs A, B, C, E and H.
- **`crates/server/tests/s3_multipart_durability_gate.rs`**: one `#[tokio::test]` running E0, E1,
  E2, E3 and P in sequence.

### Green

- Sessions: 10 passed, six consecutive runs, 1.0–1.3 s each.
- Gate: 1 passed, three runs, 31.1 s each. E2 waits out one 10 s interval, and E3 waits two
  intervals plus 1 s.
- **(C)'s posture, "poll the store to a deadline, never sleep past a lease TTL"
  (`brief.md:246-247`):** it polls every 10 ms to a 30 s deadline (`eventually`,
  `s3_multipart_sessions.rs:820-831`). The file's other `sleep`s are the arms of a `select!` that
  panic at the deadline (`:1250`, `:1310`), so no passing run sleeps. The one fixed wait in either
  file is the gate test's E3 (`s3_multipart_durability_gate.rs:738`), which proves an absence (no
  alarm once declared), and no poll can do that. With the shipped 10 s interval it lasts 21 s,
  under the 30 s lease TTL (`DEFAULT_LEASE_TTL_MILLIS`, new `crates/server/src/lib.rs:122`).

### Red

The two new files were run on base `20d7937` with every production and migration change reverted.
This was done with a temporary WIP commit and `git checkout <base> -- .`, then restored and checked
byte-identical against a backup. Nothing else was on the tree.

- **11 tests ran, 11 failed, every one by assertion; there was no build error.**
- Every failure is the base answering `501 NotImplemented` where the leg expects its answer:
  - the gate test fails at E0: `(501, NotImplemented)` vs `(503, ServiceUnavailable)`;
  - (H) at the adapter: "Create answered Ok(Refused(NotImplemented)) with no admission commit
    held".
- Log: `pdca-builder-668-redleg.log`.

### Targeted mutants

Each mutant broke one property and was run against the one test that must catch it. All six were
caught, each for its own reason. After each, the sources were restored and checked byte-identical.
(The runner's "BUILD:" label on each line is a grep artifact: it is cargo's `error: test failed`
summary. Every mutant compiled.)

| Mutant | What it breaks | Caught by | Failure |
|---|---|---|---|
| M1 | Create runs core inline in the request future (no spawn) | (H) Create | "the held admission commit was dropped with the request" |
| M2 | Abort awaits the drain before answering | (C) | the Abort gets no response while the post-fence commit is held |
| M4 | Abort skips the target check | (E) | `Abort of /b/k's upload on /b/other`: `(204, None)` vs `(404, NoSuchUpload)` |
| M3 | The reaper alarm's audit event raised inside the metrics-only dispatch | E1 | "the undeclared gateway's first alarm, at both destinations: not within 10s" |
| M5 | The alarm raised once, not on an interval | E2 | "a second alarm without a restart, at both destinations: not within 20s" |
| M6 | No profile-skew alarm | P | "the skew's signals: not within 10s" |

## Refutation (forced)

- **(a) Genuine red? — Yes.**
  - With the fix reverted to base `20d7937` (only the two new test files on the tree), 11 of 11
    tests failed by assertion.
  - The six mutants show the oracles bind the specific properties beyond "Create exists": a
    commit not abandoned (M1); teardown off the request path (M2); the target check (M4); each
    destination getting its own signal (M3); the interval (M5); the skew alarm (M6).
- **(b) Production path? — Yes.**
  - Every leg serves through `wyrd_server::cli::serve_s3` over the real `Gateway` on
    `RedbMetadataStore::in_memory`, with the real router, SigV4 verifier, core Create and Abort
    and the custodian's drain.
  - (H)'s adapter legs call the production `MultipartGateway` impl on that same `Gateway`.
  - The store wrappers (`Watched` in the sessions file, `Shared` in the gate file) forward every
    call to the redb store. They exist because `RedbMetadataStore` is not `Clone` and the test
    must keep a handle.
  - `Watched` also logs calls and can hold one commit. A held batch is still committed by redb
    at release, preconditions and all.
  - The capture layer and `DurabilityTelemetry::metrics_dispatch` are the production destinations
    (`serve_s3`'s `metrics` argument).
- **(c) Fixture includes the fault? — Yes.**
  - (H) drops the real request future while its commit is held, then injects the store seam's own
    `CommitUnknownResult` after applying the batch, with `may_still_commit: false`.
  - The wire leg answers every commit `may_still_commit: true`, unapplied. It asserts both verbs
    actually sent a commit, so the `500`s are core's in-doubt endings, not an earlier refusal.
  - (C) holds the real first commit after the fence. The log shows exactly two commits since the
    Abort: the fence, putting `mpu:<id>`, then the held one.
  - The full ledger is reached by real Creates up to the stored `max_sessions`, not a planted
    count.
  - (P) plants a canonical ledger that `decode_admission_record` accepts, with `w_ref` bumped
    until it decodes. Its profile differs from `Budget::shipped()`.
  - Planted session states are built from a real Create's `Open@0` bytes and checked with
    `decode_session_record` before planting.
  - (E) has a real second bucket.
  - The 100,000-byte Content-Type and the 1,025-byte key go over the wire.

## Alternatives rejected, with their costs

1. **Profile-skew counter in the S3 layer instead of the adapter's `OnceLock` sink.**
   - The S3 layer already carries a metrics dispatch (`AppState.metrics`,
     `crates/gateway-s3/src/lib.rs:216`) and a helper that emits into it (`emit_into`, `:348`).
     Counting the refusal there takes 5 lines in `multipart_response`, where the seam's answer
     comes back:
     ```rust
     if matches!(refusal, MultipartRefusal::ProfileSkew) {
         crate::emit_into(state.metrics.as_ref(), || {
             tracing::warn!(monotonic_counter.multipart_profile_skew_refusals = 1_u64);
         });
     }
     ```
   - This patch spends 20 lines instead, counted in the diff: 15 in `crates/server/src/lib.rs`
     (the field and its comment, 5; its init, 1; the setter and its doc, 8; the read in the
     Create body, 1) and 5 in `serve_s3` (new `s3_role.rs:441-445`).
   - Rejected on correctness, not cost. The seam arm drops both profiles, so the audit event
     naming them has to come from the adapter anyway (brief P: "So the **adapter** alarms").
   - Splitting one alarm's two signals across two crates would leave an in-process `Gateway` user
     counting nothing.
   - Threading the dispatch through the trait's methods instead would change the trait, which is
     out of scope.
   - A `with_metrics_dispatch` builder on `Gateway` does not fit either: `serve_s3` receives an
     already-built `Arc<Gateway>`.
2. **Making `reconcile_record_only` public instead of adding `drain_inline`.**
   - The diff would be one line: `pub(crate)` → `pub` at base `retirement.rs:695`. `Tombstone` is
     already `pub` (base `:443`). `drain_inline` costs 42 lines instead: 12 code, 29 comment, 1
     blank.
   - Rejected on correctness. `reconcile_record_only` takes a reaper's `clock_source: &str` (base
     `:699`) and passes it on as `Some(..)` (`:705`). The gateway ran no reaper, so it would have
     to claim one. With `Some`, the terminal delete honours an operator's expiry authorization on
     any `Completed` session stamped under another clock, even when the tombstone input is
     `Retain`: the session is kept only while the window has not elapsed *and* no authorization
     counts (`crates/custodian/src/retirement/sessions.rs:939-940`), and an authorization counts
     exactly when `clock_source` is `Some` and differs from the session's (`:1013-1017`). That is
     the reaper's judgement, not a gateway's (`Drain::clock_source`, base `retirement.rs:717-723`:
     "`None` for a step that ran no reaper … no authorization is honoured").
   - `drain_inline` passes `None` and `Tombstone::Retain`, so it deletes no `Completed` session.
3. **A second abort-on-drop guard in `s3_role.rs` instead of `AbortOnDrop` made `pub(crate)`.**
   - A second guard is about 8 new lines (a doc line or two, plus):
     ```rust
     struct AlarmGuard(tokio::task::JoinHandle<()>);
     impl Drop for AlarmGuard {
         fn drop(&mut self) {
             self.0.abort();
         }
     }
     ```
     Making the existing one `pub(crate)` costs 2 lines removed and 3 added in `dserver.rs`
     (the struct line, plus one doc line naming the new user). Kept the one guard.
4. **Key-length check after the gate.** It costs the same lines either way. Placed before the gate,
   so an over-long Create key answers `400` whether or not the reaper is declared. This matches
   the brief's rule that ill-formed forms keep their `400`s regardless of the gate.

## For the human at sign-off

- **Sign-off obligation (from the brief):** do not mark ready or merge before #625 and #633 have
  merged (`0016:234-268`). `Conflicts with: 1016, 1018, 1019` (`brief.md:232`).
- **The brief's `cli.rs` citations are stale on this base.** The brief cites
  `crates/server/src/cli.rs:2320` (`cmd_s3`) and `:2612`, `:2658-2700` (`serve_s3`)
  (`brief.md:253-254`), and says the conflicting children edit `cli.rs` (`brief.md:241-242`). On
  `20d7937` both functions live in `crates/server/src/cli/s3_role.rs` (`cmd_s3` `:11`, `serve_s3`
  `:349`), and that is the file this patch edits. The conflict list may need checking against
  `cli/s3_role.rs` at merge time.
- **The brief's #939 condition does not arise:** `crates/validate/src/matrix.rs` is on the base
  (this patch modifies it), so no extra `Conflicts with` is needed (`brief.md:243-245`).
- **Alarm interval 10 s:** one `warn` line per 10 s per undeclared front door. Its counter is
  what an alert should key on. The test reads the interval from the event's `interval_secs`,
  so changing the constant does not break it, up to its 60 s cap.
- **The env var in tests.** `s3_multipart_sessions.rs` sets the variable once per process, behind
  a `std::sync::Once`. A server suite already sets a variable in-process
  (`crates/server/tests/log_env_directive.rs:27`). The gate test sets and clears it itself, in its
  own binary, which holds that one test.
- **Detached tasks, deliberately.** The rubric asks that spawned helpers be aborted on drop. The
  Create/Abort tasks and the inline drain are detached on purpose (brief H: a commit once sent
  must run to its end).
  - Each is bounded: core's own termination bounds, the store's per-operation deadlines, and at
    most 4 drain passes, each with the drain's step budgets.
  - The alarm task is aborted on drop.
- **DST:** the inline drain racing the custodian's drain is the one new concurrent interleaving.
  It is marked `// deferred: #660` at `drain_inline`, beside the existing #660 deferral for two
  custodian drainers.

## Patch size: well over the brief's budget

The brief's budget is "about 75–90 KB" (`brief.md:257-258`). `patch.diff` is **233,650 bytes**,
about 2.6 times the top of that range. It covers 23 files: 20 changed (808 insertions, 154
deletions) and 3 new (2,631 lines). Of the 233,650 bytes, 157,186 are added text; the rest is
unchanged context lines and diff headers.

| Part | Files | Patch bytes | Added text |
|---|---|---|---|
| Production (one new file) | 9 | 69,140 | 45,667 |
| Migrated suites and matrix rows | 8 | 28,878 | 12,115 |
| New tests | 2 | 86,269 | 85,783 |
| Docs | 4 | 49,363 | 13,621 |
| **Total** | 23 | 233,650 | 157,186 |

Where it goes:

- **The new tests are about the whole budget on their own.** Every leg in them is one the brief
  requires: A, B, C, E and H in the sessions file; E0–E3 and P in the gate file.
- **Each new test file carries its own raw HTTP client** (`send`/`send_with`, `parse_response`,
  `decode_chunked`, `Served`): about 8 KB per file. This follows the base. Ten suites under
  `crates/server/tests/` each define their own `parse_response` or `decode_chunked`, and the
  directory has no shared module.
- **Comments in the new tests:** 12.9 KB in the sessions file, 6.8 KB in the gate file.
- **The docs' bytes are mostly context.** The architecture docs keep one paragraph per line, so
  each changed sentence carries its whole paragraph plus three unchanged ones around it. The text
  actually added there is 13.6 KB.
- **`crates/server/src/lib.rs`** includes 19 lines of the `&self.meta` → `&*self.meta` sweep that
  `Arc<M>` forces.

I did not trim tests to fit the budget. The cheapest real cut is one shared HTTP client for the
two new files, in a new `crates/server/tests/common/` module. That saves about 8 KB, but it would
be the first shared module in that directory, against the base's pattern. I left that call to
the human.

## Gates run in the worktree

All through the project's runner, `./engine/xtask.sh` (`pdca.toml:1570-1571`), which runs
`cargo xtask` in the worktree.

1. **First `./engine/xtask.sh ci`** (`pdca-builder-668-xtask-ci.log`): failed at the workspace
   clippy step only, on two lints in the new sessions test: `clippy::unnecessary_map_or` (then
   `:1349`) and `clippy::manual_contains` (then `:1405`). Fixed as `now.is_none_or(..)` and
   `sessions_put.contains(&fenced)`.
2. **Second `./engine/xtask.sh ci`** (`pdca-builder-668-xtask-ci-2.log`): "xtask ci: all checks
   passed", exit 0. 246 `test result: ok` lines, 0 failed. The run covers typos, `lint_docs`, the
   site render and link audit, the repo guards, fmt, clippy and the test suites. The new suites
   passed inside it: `s3_multipart_sessions` 10 passed in 1.16 s, and
   `s3_multipart_durability_gate` 1 passed in 31.10 s.
3. **One edit after the second CI run, comment-only:** the `MAX_KEY_BYTES` doc in
   `crates/gateway-s3/src/dispatch.rs` (new `:28-29`) was rewrapped, and a function name
   (`multipart::multipart_response`) dropped from the added sentence, so its lines stay within
   100 columns. Base line 28 now becomes two lines and base line 29 onward is untouched. The check
   itself still names the limit (new `crates/gateway-s3/src/multipart.rs`, the comment above the
   key-length check in `multipart_response`). No other file changed after that run (checked by
   modification time against the log). For a comment, I re-ran the checks a comment can affect
   instead of the full CI:
   - `cargo fmt --all -- --check`: pass;
   - `cargo clippy -p wyrd-gateway-s3 --all-targets` (workspace lints, warnings denied): exit 0;
   - `typos` on the file: pass.

   The CI log shows no rustdoc step, and the changed lines hold no doc link.
4. **The target's commit hooks** (`.pre-commit-config.yaml`):
   - the machine-local-file check matches none of the 23 paths;
   - gitleaks 8.30.1, run the way the hook runs it (`gitleaks stdin --no-banner --redact
     --ignore-gitleaks-allow`, built-in rules) over all 23 files, flags 0.

   The new tests sign with the AWS documentation example keys (`AKIAIOSFODNN7EXAMPLE`), which
   27 committed files on the base already use.
5. **`patch.diff` reproduces the tree.** `git apply --check` and then `git apply` on a fresh
   `git archive` export of `20d7937` both succeed, and all 23 resulting files are byte-identical
   to the worktree.

No external dependency outside the brief came up: `typos` 1.48.0 and gitleaks are installed, and
the docs renderer ran inside CI.

## Scratch and repository state

- **Worktree:** detached `HEAD` at `20d7937`, with the patch as uncommitted changes and an empty
  index. No branch, commit, push or PR was made. The red leg's temporary WIP commit (`9cc6905`)
  is unreferenced and was never pushed.
- **Scratch:** everything I created is under the harness's per-issue root
  `/var/tmp/pdca/wyrd-pdca-9c587031/issue_668` (43 MB in all), named `pdca-builder-668-*`. It
  holds the logs cited above, the red-leg backup, the mutant runs and two apply-check exports.
  The `wyrd-repo-guard-fixture-*` directories there were made by the CI guard tests. I left them
  for the harness to reclaim with the root, per its rule that no `rm` is mine to run.
