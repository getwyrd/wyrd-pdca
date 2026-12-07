# Result — issue 939 / validate-smoke-scenario

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `wyrd-validate` resolves its configuration and always exits INCONCLUSIVE
  (`crates/validate/src/lib.rs:132-160`): no scenario runs. The in-tree test
  `crates/server/tests/s3_copy_object_guard.rs:175` already proves this tree's gateway refuses
  `CopyObject`. What is missing is a check an operator runs against a **deployed** endpoint,
  keyed to the version it reports, covering every unsupported operation and every required
  one. That is `smoke`. It is also the first part of the tool that writes and deletes on
  someone else's storage, so it must never delete, overwrite or change anything it did not
  write in this run. The first attempt broke that three ways at Check: it could delete a
  bucket it did not own, it reported PASS and "nothing left" after a bulk delete that was
  acknowledged but not done, and it accepted and reused a malformed `ETag`.
- Success criterion: the NEW file `crates/validate/tests/smoke_loopback.rs` passes. Every
  leg drives the **real binary** (`env!("CARGO_BIN_EXE_wyrd-validate")`) or the existing
  `wyrd_validate::run` (`lib.rs:132`, signature unchanged) against an in-process Wyrd gateway
  with the test's buckets seeded, through a recording relay where a leg must see or change the
  wire; `--workers 1` and a short `--duration` (e.g. `1s`) unless the leg says otherwise.
  - **(A) PASS against loopback.** Gateway `server_version` `0.0.0+git.<sha>`: exit 0; the
    summary names every `required` and `unsupported` row of `pre-0.1` with its passes; the relay
    saw every unsupported operation's request, `CopyObject` included, answered as declared;
    afterwards nothing is under `<run-id>/` and no key outside it was written or changed.
    **The relay also saw every required row's request, in each wire form the row covers,
    answered by the gateway** (added 2026-10-23; the rows are #937's, the forms 0017 §3's,
    `0017:205-210`): a `PUT` of a key under `<run-id>/`; a whole `GET` with no `Range`, 200; a
    `GET` with `Range: bytes=a-b`, 206; a `GET` with `If-None-Match` equal to the object's
    `ETag`, 304, and one with a different strong tag, 200; a `HEAD`, 200; a single-object
    `DELETE /<bucket>/<run-id>/…` with no query, 204, then a `HEAD` of that key, 404; a
    `POST /<bucket>?delete`, 200, then a `HEAD` of each key it named, 404; a `ListObjectsV2`
    (`list-type=2`) and a v1 `ListObjects` (no `list-type`) under `prefix=<run-id>/`, each
    200. The test asserts each form from the relay's own record, not from the summary: a run
    that skips one (for example one that cleans up only by bulk delete) fails (A) even when
    its summary prints a pass for that row.
    **This slice never edits the matrix** (revised 2026-10-22): the six multipart rows are
    whatever #937's `pre-0.1` declares on your base. #937 records the gateway on its base, and
    #508 moves the rows when it routes the verbs (`results/issue_508/brief.md`, *Scope*). If
    your base has #508 (the gateway answers the multipart forms) while those rows still say
    `unsupported`, (A) fails with `unexpected-support`, and that is the matrix doing its job:
    stop and record it in `build-notes.md` as an item for the human. Do not edit `matrix.rs`
    or `capability_matrix.rs`, and never weaken the classifier to make (A) pass.
  - **(B) A wrong success fails the run.** (i) The relay answers `CopyObject` itself with a 200
    and a `<CopyObjectResult>`: exit with the FAIL status (new, distinct from 0–3), naming
    `unexpected-support` for `CopyObject`. (ii) The relay answers `GetBucketLocation` with a
    200 head and cuts the connection mid-body: still FAIL, `unexpected-support`, never
    INCONCLUSIVE. (`GetBucketLocation` is `unsupported (#511)` in `pre-0.1` whether or not #508
    is on the base; a multipart operation here would stop being unsupported when #508 lands.)
    (iii) **Wrong bytes fail the run** (added 2026-10-22). The relay changes one byte of the
    whole-object GET body and keeps the status, `Content-Length` and every header as the
    gateway sent them. FAIL naming `integrity` for `GetObject`. 0017 makes `integrity` "fatal —
    stop, preserve state and the object" (`0017:489`), so after it the run sends no further
    request: the affected object is still on the gateway, byte-identical to what the run PUT,
    and it is listed as left in place with every other recorded key. (The gateway sends no
    response checksum on GET, so nothing but smoke's own comparison can catch this.)
    (iv) **Wrong bytes in a range fail the run** (added 2026-10-23; 0017 checks "every `Range`
    slice", `0017:407`). The relay changes one byte of a 206 body and keeps the status,
    `Content-Range`, `Content-Length` and every other header as the gateway sent them: FAIL
    naming `integrity` for the ranged `GetObject` (`0017:489`, "bytes … differ"), with the
    same stop-and-preserve rule as (iii). If #937's classifier on your base names another
    fatal class for that answer, assert that class and record it in `build-notes.md` as an
    item for the human; do not edit the matrix.
  - **(C) The version source (decided).** A `Server: wyrd/0.0.0+git.<sha>` header is used and
    the echo says `(from Server header)`. `--server-version` wins over it and the echo says
    `(given)`. With `wyrd/unknown`, `wyrd/0.0.0+git.unknown`, `wyrd/0.0.0+git.unknown.dirty`, or
    no `Server` header, and no flag: INCONCLUSIVE (exit 3) naming `--server-version`, no
    mutating request sent. `--server-version banana`: usage status (2) naming the flag, no
    connection opened. `--server-version 9.0.0` (matches no profile): INCONCLUSIVE naming the
    version, no mutating request.
  - **(D) It touches only what it wrote in this run** (0017 §15):
    - **Occupied prefix** (`0017:791-794`): with one object planted under `<run-id>/`, exit 2
      naming the prefix and `--run-id`; no mutating request; the planted object is
      byte-identical and still the only key there.
    - **Acknowledged, not done** (sign-off red): the relay answers `POST ?delete` with a
      well-formed `<DeleteResult>` listing every requested key under `<Deleted>` and does not
      forward it. FAIL naming `oracle` for `DeleteObjects` and the keys still present; the
      report lists them as left in place and never says nothing was left; they are in fact
      still there.
    - **Bucket probes (decided; sign-off red), one verb per run** (revised 2026-10-23:
      `unexpected-support` is fatal, `0017:491`, so with both verbs faked in one run the first
      probe would end it and the second path would go untested). Two runs. In the first the
      relay answers `CreateBucket` with 2xx, as a server implementing it would, and forwards
      everything else to the gateway; in the second it does the same for `DeleteBucket` only.
      In each run: the relay recorded that verb's request (the test fails if the targeted verb
      never reached it); the run FAILs naming `unexpected-support` for that verb; the name the
      request carried breaks S3's bucket-naming rules and is not `--bucket`; and the test's
      buckets (`--bucket` and a second, pre-existing one holding an object) still exist with
      their objects byte-identical. A run whose `--bucket` equals the name its bucket probes
      would use exits 2 before any request.
    - **Probe-bucket absence check (sign-off red; added 2026-10-23):** before any write, the
      run lists the probe name (`ListObjectsV2`, `max-keys=1`, from a client bound to that
      name; the client binds one bucket, `crates/validate/src/s3.rs:122`, `:164`). Only
      `404 NoSuchBucket` or `400 InvalidBucketName` lets it go on. With the relay answering
      that listing `200` with an empty `ListBucketResult`: INCONCLUSIVE (exit 3) naming the
      probe bucket; the relay saw that listing and no `PUT`, `POST` or `DELETE` at all. (The
      base binary sends no request, so the recorded listing keeps this leg red pre-fix even
      though the base also exits 3.)
    - **Malformed ETag (sign-off red):** the relay rewrites the `ETag` on PUT and HEAD answers
      to `*` (one run) and to the unquoted `bare-etag` (another): FAIL naming `protocol` for
      `PutObject`; the relay saw no `If-None-Match` carrying `*` or the malformed value.
    - **Conditional negative control (decided):** the relay answers every `If-None-Match` GET
      with 304: FAIL naming `protocol` for the non-matching conditional GET.
    - On any FAIL, every key the run wrote and did not prove deleted is listed and left in place.
  - **(E) Scale and arguments** (`0017:528-531`, `:555-561`). Smoke repeats its sweep until
    `--duration` has elapsed (at least one full sweep; a sweep running at the deadline
    finishes). `--duration 2s`: PASS, the summary states sweeps and elapsed time, elapsed ≥ 2 s.
    `--workers` other than `1`: INCONCLUSIVE (exit 3) naming `--workers`, after the
    configuration echo and before any request (the relay sees none). `--duration 7x`: usage
    status naming the flag. The units `s`, `m`, `h`, `d` each parse to the right number of
    seconds, shown in the echo, checked with `--workers 7` so nothing is sent (`1d` is 86400,
    `2h` is 7200). `--scenario endurance`: usage status naming the flag and the scenarios that
    exist (`smoke`), no connection. `crates/validate/tests/cli_surface.rs` passes
    **unmodified**: its `--workers 7` (`cli_surface.rs:30`) now ends INCONCLUSIVE before any
    request, keeping those tests off the network.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the `smoke` scenario and its runner; mapping the client's results onto the
  matrix's observations; `--server-version` (optional, joining #744's optional flags) and
  reading the `Server` header; typing `--duration`, `--workers` and `--scenario` for smoke; the
  FAIL exit status; the first-writer ownership minimum (refuse an occupied run prefix; delete
  only what this run wrote and recorded, and forget a key only once its absence is proved;
  bucket probes that cannot touch an existing bucket or `--bucket`, sent only after the
  probe-bucket absence check); `lib.rs` and `main.rs`
  wiring and the module doc's "#743" sentence (`lib.rs:4-11`); the `Cargo.toml` description;
  the docs; the test file. / out of scope:
  - `--allow-non-empty`, forced cleanup-off, orphan sets, delete-time verification beyond this
    run's own record (#754); `--dry-run` (#755); worker pools (#749);
  - authentication vectors and #491's known-open handling (#745), although 0017 turns them on
    for smoke;
  - the cross-sweep oracle, event stream and verdict artifact (#746, #747, #764); MinIO (#751);
    other scenarios;
  - **every size class** (`0017:535` asks for it): smoke sends #744's payloads at a few small
    sizes (at most one chunk), carried from the 2026-10-20 brief. #744's classes reach the
    single-PUT limit (about 158 MiB at default tuning) and large objects are #761's;
  - any gateway change; any `wyrd-*` crate in `[dependencies]`; `deny*.toml`; a
    `[dev-dependencies]` entry the test needs that 743.2 did not add (the red leg reverts
    `Cargo.toml`, so the test would not compile).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (40 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 87.3% — 1043 of 1195 instrumentable changed lines executed (floor 80%); 1195 of 2593 changed lines were in
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 225 mutants tested in 67m: 14 missed, 143 caught, 68 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.80s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #939's ownership-safe, version-keyed smoke scenario: the asserted red→green is reproduced, but four response/lifetime concerns remain; this review is advisory.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required wire forms, fatal-stop behavior, ownership assumptions and bounded scope are falsifiable and explicitly decided; `brief.md:19`, `brief.md:127`, `brief.md:335`; target exit contract: `crates/validate/src/lib.rs:47`. |
| C2 Reproduction (red pre-fix) | PASS | Keeping the supplied test while stashing production yielded 40 assertion failures, not a compile failure; `reviewer-red.log:1263`; restoring production yielded 40 passes, `reviewer-restored-green.log:48`. |
| C3 Change | PASS | The runner and client observation changes reach the binary, preserve the matrix/gateway and existing CLI test, and document the new behavior; `crates/validate/src/lib.rs:160`, `crates/validate/src/s3.rs:282`, `docs/design/architecture/05-building-block-view.md:309`; patch restoration checked at `reviewer-integrity.log:1`. |
| C4 Verification (red→green) | PASS | The asserted 40-test red→green, 14 unit tests and 21 unchanged CLI tests pass independently; full CI and 87.3% diff coverage are supported by frozen logs, not independently rerun; `reviewer-restored-green.log:48`, `reviewer-unit-cli.log:21`, `gate-logs/C4-diff-cov.log:475`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Preserve the distinction between proven bad framing and lost transport, and retain valid length evidence—R1/R2 independently yield false INCONCLUSIVE/FAIL results despite the passing suite; `crates/validate/src/smoke/observe.rs:67`, `crates/validate/src/smoke/observe.rs:235`, `crates/validate/src/smoke/observe.rs:33`. |
| T1 Structure | PASS | The independent client-to-matrix boundary and per-run ownership record respect the blackbox dependency direction; no gateway, global state or new crate root is introduced; `crates/validate/src/smoke.rs:559`, `crates/validate/src/smoke/observe.rs:17`, `gate-logs/C4-ci.log:27`. |
| T2 Shape | PASS | Arguments and exit outcomes remain explicit, the living architecture covers the new CLI, and formatting/spelling/docs checks pass; `crates/validate/src/args.rs:313`, `crates/validate/src/lib.rs:47`, `docs/design/architecture/05-building-block-view.md:309`, `reviewer-scanners.log:1`. |
| T3 Runtime | FAIL | A timed-out lookup can still delay the report while the runtime drops and its thread joins: a controlled 15-second resolver stall held a 10-second connect timeout until 15.006 seconds; R3, `crates/validate/src/smoke.rs:214`, `reviewer-dns.log:2`. |
| T4 Contribution | NEEDS-HUMAN | Confirm that the recorded path-based prior-art disposition remains sufficient—the bundle cannot independently establish merged/closed-unmerged history, and the logged review findings need recorded dispositions; `brief.md:230`, `reviewer-prior-art.log:1`, `gate-logs/T4-batch-review.log:13`; publish-artifact audit is N/A until publish. |
| T5 Judgment | NEEDS-HUMAN [impl] | Require regression evidence for the lost early-ack fact and bounded report return—the current tests miss both; R4 and R3, `crates/validate/src/smoke/observe.rs:173`, `crates/validate/src/smoke.rs:214`, `reviewer-early-ack.log:6`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this one-worker, ≤64 KiB smoke sweep is sufficient for the intended deployment—real-binary loopback evidence does not establish deployed endpoint/proxy behavior; retain the already accepted exclusive-prefix/probe-bucket conditions; `crates/validate/src/smoke.rs:84`, `docs/design/architecture/05-building-block-view.md:309`. |

The main correctness gap is the loss or alteration of facts before the matrix sees them. The lifetime gap can prevent an already-decided outcome from reaching the operator. Existing ownership and byte-integrity regressions pass; the accepted prefix and probe-bucket assumptions are not reopened.

1. **R1 — Malformed chunk framing is downgraded to INCONCLUSIVE.** A `200` listing with `Transfer-Encoding: chunked` followed by `zz\r\n` exits 3. Reframing the gateway's empty-object GET with the same invalid chunk size also exits 3; its diagnostic explicitly carries `InvalidInput` and “missing size digit.” These received bytes establish malformed framing, unlike a connection closing before any terminal chunk. Buffered failures are all mapped from `BodyFailure::Transport` to `Body::Cut` at `crates/validate/src/smoke/observe.rs:67`; streamed GET errors other than overrun take the same route at `crates/validate/src/smoke/observe.rs:235`. The underlying loss of error type is visible at `crates/validate/src/s3/answer.rs:612` and `crates/validate/src/s3/body.rs:494`. Preserve typed framing failures through these paths as the new PUT handling already does. Evidence: `reviewer-probes.log:158`, `reviewer-probes.log:205`, `reviewer-probes.log:311`. Both independent real-binary assertions expected exit 4 and failed.

2. **R2 — A valid identical Content-Length list produces a false oracle failure.** Changing only the zero-byte object's HEAD header to `Content-Length: 0, 0` causes exit 4, `oracle on HeadObject: Content-Length None; the object holds 0 bytes`, leaving that object in place. The client's existing framing parser accepts identical comma-separated lengths (`crates/validate/src/s3/response.rs:154`); the new adapter rejects the comma and substitutes absence (`crates/validate/src/smoke/observe.rs:33`). Share the validated numeric interpretation rather than narrowing it in this second parser. Evidence: `reviewer-probes.log:6`, `reviewer-probes.log:79`; the independent real-binary PASS assertion failed.

3. **R3 — Runtime shutdown defeats the connect deadline.** `on_own_thread` drops its runtime after `block_on`, then joins the thread (`crates/validate/src/smoke.rs:210`). Cancellation of `TcpStream::connect` does not finish a blocking resolver task. A controlled `getaddrinfo` injection sleeping 15 seconds made the actual binary return at 15.006 seconds while reporting that its 10-second connect deadline expired (`reviewer-dns.log:1`, `reviewer-dns.log:28`). This is a fault-injection reproduction, not an observed production DNS outage; it demonstrates dependence on resolver completion rather than an independent shutdown bound. The existing PUT runtime explicitly avoids that wait with `shutdown_background` (`crates/validate/src/s3.rs:653`). Bound the outer runtime's shutdown too. A resolver that never returns would leave this join waiting indefinitely.

4. **R4 — An early PUT success is forgotten when its response body stalls.** A real-client peer test held the source after 4 of 10 bytes, sent a strong-ETag `200` with chunked framing, and never sent its terminal chunk. The client returned an operation timeout with `ended_at_return: false`, rather than the observed early acknowledgement (`reviewer-early-ack.log:6`). The new adapter maps every such error to `request_body_ended = true` (`crates/validate/src/smoke/observe.rs:173`), contradicting the matrix's early-success rule (`crates/validate/src/matrix.rs:1033`). Carry the source state recorded at response-head arrival through timeout outcomes. This reproduction exercises the public client with a three-second deadline and held source; the smoke adapter consequence is source-grounded, not a claimed full-binary reproduction at its 15-minute default deadline. The supplied relay consumes the whole request before answering (`crates/validate/tests/smoke_loopback.rs:758`), so its successful cases cannot establish this early-response property.

The frozen batch review's six entries reduce to these four concerns: three entries overlap on R1. Its red result is not treated as six independent defects. No optional-capability/load-time guard smell was found; the new checks inspect response evidence and the selected matrix's declared operations.

| Gate evidence | Verdict | Re-derived basis |
|---------------|---------|------------------|
| C4-ci | PASS | Frozen log runs spelling, docs lint/render, guards, formatting, clippy, build, tests, dependency checks and DST, ending successfully at `gate-logs/C4-ci.log:5351`. Full workspace CI was not independently repeated. |
| C4-verify | PASS | Frozen evidence at `gate-logs/C4-verify.log:10` agrees with independent stash/restore results: 40 failed pre-fix, 40 passed restored. |
| C4-diff-cov | PASS | Frozen measurement is 1043/1195 instrumentable changed lines, 87.3%; 1398 changed lines unscored (`gate-logs/C4-diff-cov.log:475`). Coverage was not independently remeasured. |
| C5-mutants | FAIL | The frozen run completed: 225 tested, 14 missed, 143 caught, 68 unviable (`gate-logs/C5-mutants.log:27`). Survivors were inspected; their count is not evidence of 14 reachable defects. Interceptor names are diagnostic, several empty-body representations are equivalent or unreachable through current adapters, and tag-collision/duration branches lack direct tests. No additional defect is asserted from this count alone. |
| T4-batch-review | FAIL | The full captured output names six concerns (`gate-logs/T4-batch-review.log:13`); independent probes and source inspection support R1–R4 with the limits stated above. |
| T4-contribution | N/A | Artifacts are intentionally drafted later; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). No human clearance is requested for this deferred row. |
| host-tikv | PASS | Frozen log compiles/clippies both the backend and server feature selection, ending successfully (`gate-logs/host-tikv.log:210`); not independently rerun. |

`typos` and the real docs renderer were available and independently exercised: spelling passed, lint passed, 100 pages rendered, link audit passed (`reviewer-scanners.log:1`). Thus the brief's named external dependencies were discharged. `cargo fmt --all -- --check` and `git diff --check` also passed. All source citations above refer to the supplied `$PDCA_TARGET`; the patch is fully present, and reverse-apply checking succeeded after restoration (`reviewer-integrity.log:1`). No stale-target compilation failure is being attributed to this patch. No additional `INTEGRATION.md` was present in the supplied target.

The prior-art check is recorded by affected paths in `brief.md:230`: `crates/validate/` and the architecture document, including merged work and closed-unmerged work. An independent `git log HEAD -- <every affected path>` found only the harness's synthetic base, and `git remote -v` returned nothing (`reviewer-prior-art.log:1`). That confirms the available history cannot independently settle the disposition; it does not establish that the planner's search was absent or wrong. The unenumerated human deferrals mentioned at `brief.md:348` are not presumed resolved by this report.

For deployment fitness, after implementation concerns are addressed, run from the target with the endpoint's credentials configured and an exclusive run id:

```sh
cargo run --locked -p wyrd-validate -- \
  --endpoint "$WYRD_ENDPOINT" --region "$WYRD_REGION" --bucket "$WYRD_BUCKET" \
  --scenario smoke --duration 2s --workers 1 --seed 939 --out unused \
  --run-id "$UNIQUE_RUN_ID" --driver-placement external
```

Confirm the reported version/profile matches the deployment, every required/unsupported row has passes, elapsed time is at least two seconds, exit is 0, and the run prefix is empty afterward. Supply `--server-version` only when the endpoint's actual version is known and its header does not establish it. This is the remaining deployment judgment, not a substitute for the independently completed loopback tests.

Independent reproduction sources are retained under `reviewer-work/reviewer_cases.rs`, `reviewer-work/reviewer_upload.rs` and `reviewer-work/slow-resolver.c`, with outputs in the cited logs. The added test copies were moved out of the disposable target after execution; production and supplied tests remain exactly as delivered.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #939 smoke scenario, iteration 6

This round's job was narrow: a PUT whose `200` head arrived and whose connection then closed before the last chunk should be INCONCLUSIVE, not `protocol`. Malformed framing and body bytes that actually arrived should stay fatal. The PUT/DELETE half holds. The same rule is not applied to the bodies the client reads itself, and I confirmed that by running it.

## Findings

- NEEDS-HUMAN [impl] — **Malformed chunk framing that arrived is reported as a cut (INCONCLUSIVE) on every verb except PUT and DELETE.** The patch's own PUT leg treats `zz\r\n` after a `200` chunked head as `protocol` (`crates/validate/tests/smoke_loopback.rs:2935-2956`). On every other verb the same bytes come back as a cut. `of_body_failure` maps every `BodyFailure::Transport` to `Body::Cut` (`crates/validate/src/smoke/observe.rs:66-71`), and `fetched` maps every non-`Overrun` streaming error to `Body::Cut` (`observe.rs:235-240`). But `BodyFailure::Transport` (`crates/validate/src/s3/answer.rs:612`) and `BodyError::Transport` (`crates/validate/src/s3/body.rs:494`) wrap any hyper body error that is not an overrun. That includes hyper's `InvalidInput`/`InvalidData` framing errors, which `cut_by_the_connection` (`crates/validate/src/s3/response.rs:269`) correctly treats as "bytes the endpoint sent, so no cut". I added two throwaway tests to `observe.rs`'s test module, in a scratch copy of the patched tree, using its own `answering` endpoint and the real client:
  - Whole GET, `200` chunked, body `5\r\nhelloXX…` (correct object bytes, then a bad chunk CRLF). Result: `Body::Cut { arrived: Bytes("hello") }` → `Unsettled { "cut off after 5 correct bytes of 5: … Invalid chunk body CR (… kind: InvalidInput …)" }`. That is INCONCLUSIVE.
  - `ListObjectsV2` page, `200` chunked, body `zz\r\n`. Result: `BodyFailed(Transport { "Invalid chunk size line: missing size digit" })` → `Body::Cut` → `Unsettled { "the listing was cut off: …" }`. That is INCONCLUSIVE, and the report says "cut off" when hyper said the framing was invalid.

  The same path covers the 206 and conditional GETs, the guard listing (`smoke.rs:310-330` then ends with `not_started`), `<DeleteResult>`, HEAD and the probes. Two things contradict this behaviour. The iteration-5 instruction ("retaining fatal treatment for actual malformed framing", brief.md:348) is followed for PUT/DELETE only. The module doc (`observe.rs:7-9`) and the new docs paragraph (`docs/design/architecture/05-building-block-view.md:309`) both say a cut is "its connection ending", which is not what the code checks. Fix: carry the `io::ErrorKind` split into the two `Transport` variants (or run `cut_by_the_connection` on their source), and mirror the `zz` / past-`u64` legs for a whole GET, a 206 and a listing page. This independently confirms T4's `observe.rs:67` and `:235` findings with run output. It loses FAIL evidence but does not break safety: the run still stops and leaves its keys in place.

- NEEDS-HUMAN [impl] — **The opposite case: a failure the client cannot pin on the server becomes `protocol` on PUT/DELETE.** `cut_by_the_connection` calls any body error with no `io::Error` beneath it "no cut" (`response.rs:263-266`), so `observe.rs:110-115` hands the matrix `Body::Unreadable` and the run FAILs `protocol` on `PutObject`/`DeleteObject`. That includes the connector's `State::Lost`: the socket peek after a well-framed end fails with anything other than `WouldBlock`/`ConnectionReset`/`ConnectionAborted`, e.g. a pending `ETIMEDOUT`/`EHOSTUNREACH` (`crates/validate/src/s3/wire.rs:218-221`, boxed as a plain `String` at `:349`). The same `Lost` on a HEAD or listing is `BodyFailure::Transport` → cut → INCONCLUSIVE. So the split follows who read the body, not what arrived. That breaks the invariant at `observe.rs:4-5` ("every fact handed to the matrix is one the client measured"). It is hard to reach on loopback (I did not stage it), so this is low severity, but it has the same root cause as the finding above and the same fix should cover both.

- NEEDS-HUMAN [impl] — **`Content-Length: 4096, 4096` on a HEAD becomes an `oracle` FAIL.** `of_head` reads `Content-Length` only as pure digits (`observe.rs:33-36`), so a list of identical values, which the client's own framing reader accepts (`response.rs:151-171`) and which RFC 9110 §8.6 says intermediaries produce, becomes `None`. `head_matches_the_object` then reports "the server's account of the object" as wrong (`crates/validate/src/matrix.rs:1227-1231`), even though the size is right. Read it with the same rule as `decimal_length`, or at most call it `protocol`. This agrees with T4's `observe.rs:33` finding. I did not run it.

## Evidence and verdict checks

- The C4-verify red (`gate-logs/C4-verify.log:15-57`, "40 test(s) ran red") is the whole-feature red: the base binary exits 3 for every run, so all 40 legs fail. It says nothing about this round's change. This round's change is pinned elsewhere, and I checked that those pins would fail if it were undone. `observe.rs:671-699` asserts `seen.cut == Some(0)` and `Unsettled`. `smoke_loopback.rs:2910-2931` expects exit 3 and would get 4 if `cut_by_the_connection` returned `false`. Not a refutation, just a limit on what the gate shows.
- I checked the PUT cut classification against hyper 1.12.0 and could not break it. Every kind hyper's decoder returns for a peer that closes early is `UnexpectedEof` (`proto/h1/decode.rs:161`, `:258`, `:494`). Every framing error it returns is `InvalidInput` or `InvalidData`. Read errors reach the body with their `io::Error` (`proto/h1/dispatch.rs:289`). `Overrun` and the guard's own refusals carry no `io::Error`, so they stay `protocol`. An early `2xx` followed by a cut is still caught as `AcknowledgedEarly` before the cut is read (`crates/validate/src/s3.rs:327-336`). That check does not run on a deadline, which is T4's `observe.rs:173` point, and I did not re-argue it.
- I tried to break ownership through the new cut path and could not. A cut PUT keeps its key recorded and stops the run (`smoke.rs:658`, `:861-881`). A key is forgotten only on a `404` HEAD with an empty body (`smoke.rs:967-969`). A `404` cut after its head is `Unproved` and does not forget the key (`smoke.rs:970-974`). I found no path that forgets a key it has not proved gone, or that writes outside `<run-id>/`.
- T4's `smoke.rs:214` point (shutting down the runtime waits on a DNS lookup running on a blocking thread): real, since tokio's runtime drop waits for those threads. But the wait is bounded by the system resolver's own timeouts, not unbounded as T4 states. A minor await-discipline item, not a blocker.

<!-- pdca:leaf-complete -->

### Advisory — code-review

Advisory findings, grounded in `$PDCA_TARGET`. The six entries in the frozen T4 review log reduce to these four distinct defects. Frozen CI and red→green evidence passed; gates were not rerun.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke.rs:214`: **Runtime shutdown can outlive every request deadline.** Returning directly from `runtime.block_on(go(plan))` implicitly drops the runtime before the thread join completes. A hostname lookup started by `TcpStream::connect` can remain in blocking `getaddrinfo` after the connect timeout, making shutdown wait indefinitely and preventing even the INCONCLUSIVE report from returning. Use explicit shutdown that does not wait for blocking DNS, following the existing `shutdown_background()` pattern at `crates/validate/src/s3.rs:653`, and verify a stalled resolver cannot hold up the report.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:67` and `crates/validate/src/smoke/observe.rs:235`: **Malformed chunk framing is downgraded to INCONCLUSIVE.** Both adapters turn transport errors into `Body::Cut`, but the readers at `crates/validate/src/s3/answer.rs:612` and `crates/validate/src/s3/body.rs:494` also use transport errors for malformed chunk framing. Thus a 200 listing or GET followed by a non-hex chunk-size line (`zz\r\n`), with otherwise correct received data, loses a proven protocol violation. Preserve the typed distinction between truncation and malformed framing across these readers, sharing the distinction already implemented at `crates/validate/src/s3/response.rs:269`; add GET and listing regressions expecting FAIL while genuine truncation remains INCONCLUSIVE.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:173`: **A response-body timeout hides an early PUT acknowledgement.** An endpoint can send a 200 with a strong ETag and chunked framing before the upload ends, then stall without the terminal chunk. `Upload::answered` records the unfinished upload, but `put_recording` excludes SDK timeouts from its early-success check (`crates/validate/src/s3.rs:327`), and this fallback invents `request_body_ended = true`. The matrix consequently returns INCONCLUSIVE instead of the established `protocol` failure. Carry the measured upload-completion state alongside the head regardless of how body reading ends, and test an early success followed by a body timeout.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:33`: **The duplicate Content-Length parser rejects values the client accepts.** A HEAD carrying `Content-Length: 4096, 4096` passes the shared framing parser but becomes `None` here, so the matrix reports an `oracle` failure despite the correct length. Reuse the existing all-field-lines parser at `crates/validate/src/s3/response.rs:154` instead of independently requiring one digits-only field. Cover identical comma-separated lengths and repeated identical field lines, retaining rejection of conflicting values.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored object data, bucket/key namespace, and S3 access credentials (§14.1); boundaries: operator/admin surface and external validator ↔ S3 gateway L1 (§14.2).

- No security findings; no adverse security effect identified in this diff. The validator uses the existing gateway boundary without changing authentication, authorization, tenant isolation, internal TLS, or storage/GC mitigations (§14.4 Gateway; §14.5 External-principal impersonation, Cross-tenant read / traversal). Its prefix and probe-bucket guards precede writes (`crates/validate/src/smoke.rs:273`, `crates/validate/src/smoke.rs:354`); delete targets come from locally generated objects, not returned listings (`crates/validate/src/smoke.rs:611`). This assessment retains the brief's accepted exclusive-prefix and probe-bucket assumptions.
- Abuse-case assertions preserve the relevant protections (§14.6–14.7): occupied prefixes receive no mutations (`crates/validate/tests/smoke_loopback.rs:2266`), malformed deletion confirmations retain keys (`crates/validate/tests/smoke_loopback.rs:2627`), and oversized GETs stop reading and preserve objects (`crates/validate/tests/smoke_loopback.rs:1788`). The new PUT truncation observation still propagates an error and retains the response cap (`crates/validate/src/s3/response.rs:420`); its regression requires INCONCLUSIVE with the key retained (`crates/validate/tests/smoke_loopback.rs:2910`). No dependency, feature, build-script, or CI-action changes widen the supply chain (§14.5 Supply-chain compromise; ADR-0030).

Read-only review of the target and frozen evidence; no builds or tests run. C4-ci and C4-verify report passing, including 40 smoke loopback tests. The frozen T4 correctness review reports failures; this advisory does not override them or gate acceptance.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Preserve the distinction between proven bad framing and lost transport, and retain valid length evidence—R1/R2 independently yield false INCONCLUSIVE/FAIL results despite the passing suite; `crates/validate/src/smoke/observe.rs:67`, `crates/validate/src/smoke/observe.rs:235`, `crates/validate/src/smoke/observe.rs:33`.
- [ ] T4 Contribution — Confirm that the recorded path-based prior-art disposition remains sufficient—the bundle cannot independently establish merged/closed-unmerged history, and the logged review findings need recorded dispositions; `brief.md:230`, `reviewer-prior-art.log:1`, `gate-logs/T4-batch-review.log:13`; publish-artifact audit is N/A until publish.
- [ ] T5 Judgment — Require regression evidence for the lost early-ack fact and bounded report return—the current tests miss both; R4 and R3, `crates/validate/src/smoke/observe.rs:173`, `crates/validate/src/smoke.rs:214`, `reviewer-early-ack.log:6`.
- [ ] Validation — fitness-to-purpose — Decide whether this one-worker, ≤64 KiB smoke sweep is sufficient for the intended deployment—real-binary loopback evidence does not establish deployed endpoint/proxy behavior; retain the already accepted exclusive-prefix/probe-bucket conditions; `crates/validate/src/smoke.rs:84`, `docs/design/architecture/05-building-block-view.md:309`.
- [ ] **Malformed chunk framing that arrived is reported as a cut (INCONCLUSIVE) on every verb except PUT and DELETE.** The patch's own PUT leg treats `zz\r\n` after a `200` chunked head as `protocol` (`crates/validate/tests/smoke_loopback.rs:2935-2956`). On every other verb the same bytes come back as a cut. `of_body_failure` maps every `BodyFailure::Transport` to `Body::Cut` (`crates/validate/src/smoke/observe.rs:66-71`), and `fetched` maps every non-`Overrun` streaming error to `Body::Cut` (`observe.rs:235-240`). But `BodyFailure::Transport` (`crates/validate/src/s3/answer.rs:612`) and `BodyError::Transport` (`crates/validate/src/s3/body.rs:494`) wrap any hyper body error that is not an overrun. That includes hyper's `InvalidInput`/`InvalidData` framing errors, which `cut_by_the_connection` (`crates/validate/src/s3/response.rs:269`) correctly treats as "bytes the endpoint sent, so no cut". I added two throwaway tests to `observe.rs`'s test module, in a scratch copy of the patched tree, using its own `answering` endpoint and the real client:
- [ ] **The opposite case: a failure the client cannot pin on the server becomes `protocol` on PUT/DELETE.** `cut_by_the_connection` calls any body error with no `io::Error` beneath it "no cut" (`response.rs:263-266`), so `observe.rs:110-115` hands the matrix `Body::Unreadable` and the run FAILs `protocol` on `PutObject`/`DeleteObject`. That includes the connector's `State::Lost`: the socket peek after a well-framed end fails with anything other than `WouldBlock`/`ConnectionReset`/`ConnectionAborted`, e.g. a pending `ETIMEDOUT`/`EHOSTUNREACH` (`crates/validate/src/s3/wire.rs:218-221`, boxed as a plain `String` at `:349`). The same `Lost` on a HEAD or listing is `BodyFailure::Transport` → cut → INCONCLUSIVE. So the split follows who read the body, not what arrived. That breaks the invariant at `observe.rs:4-5` ("every fact handed to the matrix is one the client measured"). It is hard to reach on loopback (I did not stage it), so this is low severity, but it has the same root cause as the finding above and the same fix should cover both.
- [ ] **`Content-Length: 4096, 4096` on a HEAD becomes an `oracle` FAIL.** `of_head` reads `Content-Length` only as pure digits (`observe.rs:33-36`), so a list of identical values, which the client's own framing reader accepts (`response.rs:151-171`) and which RFC 9110 §8.6 says intermediaries produce, becomes `None`. `head_matches_the_object` then reports "the server's account of the object" as wrong (`crates/validate/src/matrix.rs:1227-1231`), even though the size is right. Read it with the same rule as `decimal_length`, or at most call it `protocol`. This agrees with T4's `observe.rs:33` finding. I did not run it.
- [ ] `crates/validate/src/smoke.rs:214`: **Runtime shutdown can outlive every request deadline.** Returning directly from `runtime.block_on(go(plan))` implicitly drops the runtime before the thread join completes. A hostname lookup started by `TcpStream::connect` can remain in blocking `getaddrinfo` after the connect timeout, making shutdown wait indefinitely and preventing even the INCONCLUSIVE report from returning. Use explicit shutdown that does not wait for blocking DNS, following the existing `shutdown_background()` pattern at `crates/validate/src/s3.rs:653`, and verify a stalled resolver cannot hold up the report.
- [ ] `crates/validate/src/smoke/observe.rs:67` and `crates/validate/src/smoke/observe.rs:235`: **Malformed chunk framing is downgraded to INCONCLUSIVE.** Both adapters turn transport errors into `Body::Cut`, but the readers at `crates/validate/src/s3/answer.rs:612` and `crates/validate/src/s3/body.rs:494` also use transport errors for malformed chunk framing. Thus a 200 listing or GET followed by a non-hex chunk-size line (`zz\r\n`), with otherwise correct received data, loses a proven protocol violation. Preserve the typed distinction between truncation and malformed framing across these readers, sharing the distinction already implemented at `crates/validate/src/s3/response.rs:269`; add GET and listing regressions expecting FAIL while genuine truncation remains INCONCLUSIVE.
- [ ] `crates/validate/src/smoke/observe.rs:173`: **A response-body timeout hides an early PUT acknowledgement.** An endpoint can send a 200 with a strong ETag and chunked framing before the upload ends, then stall without the terminal chunk. `Upload::answered` records the unfinished upload, but `put_recording` excludes SDK timeouts from its early-success check (`crates/validate/src/s3.rs:327`), and this fallback invents `request_body_ended = true`. The matrix consequently returns INCONCLUSIVE instead of the established `protocol` failure. Carry the measured upload-completion state alongside the head regardless of how body reading ends, and test an early success followed by a body timeout.
- [ ] `crates/validate/src/smoke/observe.rs:33`: **The duplicate Content-Length parser rejects values the client accepts.** A HEAD carrying `Content-Length: 4096, 4096` passes the shared framing parser but becomes `None` here, so the matrix reports an `oracle` failure despite the correct length. Reuse the existing all-field-lines parser at `crates/validate/src/s3/response.rs:154` instead of independently requiring one digits-only field. Cover identical comma-separated lengths and repeated identical field lines, retaining rejection of conflicting values.
- [ ] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- [ ] **The unconditional bucket-safety claim lacks its stated proof.** `brief.md:108-109,216-221` says invalid names mean buckets “cannot exist” and therefore need no assumption. On the target, existence is determined by a metadata marker (`crates/server/src/lib.rs:746-758`), whose key accepts an arbitrary name (`crates/core/src/metadata.rs:48-53`); the cited fixture seeds those markers without name validation (`crates/server/tests/s3_list_objects.rs:82-87`). S3 naming rules alone therefore do not establish absence in this target's storage. Current bucket mutations are refused (`crates/gateway-s3/src/lib.rs:1805-1815`), so this is a hole in the promised protection against unexpectedly implemented verbs, not a claim that today's gateway deletes buckets. Revise the invariant to state the endpoint-conformance assumption, or specify an enforceable safety mechanism. The relay's fabricated 2xx in `brief.md:67-73` does not prove safety when a server actually performs the mutation.
- [ ] **The required-operation coverage criterion can pass with operations omitted.** `brief.md:27-30` requires the relay to observe every *unsupported* request, but checks *required* coverage through the summary. For example, an implementation can omit single-object `DeleteObject`, use bulk deletion for cleanup, and still satisfy the listed storage and fault assertions while printing a pass for that row. Ranged GET and v1 listing have the same coverage gap. The cited plan of record explicitly requires these surfaces (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:205-210`), and requires comparing range bytes (`:407`), whereas the byte-corruption leg only targets whole-object GET (`brief.md:44-50`). Require recorded requests for each required row/variant and observable result assertions; add a range-only corruption leg if range integrity is claimed.
- [ ] **The combined bucket-fault leg can leave one destructive probe untested.** `brief.md:67-73` makes both `CreateBucket` and `DeleteBucket` return 2xx in the same described run and checks “every recorded name,” without requiring both requests to be observed. But `unexpected-support` is fatal in the cited taxonomy (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:491`): whichever probe runs first ends the run, leaving the other's safety path unexercised. Split this into independent runs that inject success into one verb at a time, explicitly assert that the targeted verb reached the relay, and verify its name and retained state. This also makes the required bucket-probe red (`brief.md:159-161`) demonstrate both paths.
- [ ] size backstop — this slice is behaving oversized: production logic is 155 KB, tests 134 KB (threshold 150 KB of logic); the mutation gate generated 225 mutants for the bundle diff (threshold 200). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [ ] T5 Judgment — Decide whether to extend the usage-error exception to HTTP 301 `PermanentRedirect` — the latest brief authorizes named 4xx errors and keeps other non-200 statuses as FAIL, whereas the patch intentionally returns exit 2 for this 301 too, changing how automation assigns fault (`brief.md:338`, `crates/validate/src/smoke.rs:456`, `crates/validate/tests/smoke_loopback.rs:2467`).
- [ ] **A wrong `--region` against Wyrd's own gateway still exits 4 (FAIL `protocol`), the exact misclassification this round was meant to remove.** Wyrd checks the credential scope's region *before* the signature (`crates/gateway-s3/src/sigv4.rs:422-426`) and answers a mismatch as `AuthError::Malformed`, i.e. code `AuthorizationHeaderMalformed` (`sigv4.rs:140`) at HTTP 403 (`crates/gateway-s3/src/lib.rs:1937-1941`). `misconfiguration` lists only `AccessDenied`, `InvalidAccessKeyId`, `SignatureDoesNotMatch`, `NoSuchBucket`, `PermanentRedirect` and returns `None` for every other code (`crates/validate/src/smoke.rs:463-485`), so the row judges the 403 and the run ends FAIL (`smoke.rs:316-325`). Reproduced on a scratch copy of the target with one added leg (the real binary through `Relay::free` against `start_gateway`, `--region eu-west-1`, gateway on `us-east-1`): exit 4, `fatal: protocol on ListObjectsV2: the listing of the run prefix before any write: answered 403; the row defines 200`, one request, `ListObjectsV2 -> 403 AuthorizationHeaderMalformed`, no write. `--region` is one of the ten required flags, and `EXIT_USAGE`'s doc promises exit 2 for "credentials the endpoint refuses" (`crates/validate/src/lib.rs:53-58`), while `EXIT_FAIL` is "a run whose answers proved a failure" (`lib.rs:66-68`). The code's own hint makes it worse: the `SignatureDoesNotMatch` cause says the likely cause may be "a `--region` its credential scope does not name" (`smoke.rs:472-475`), but Wyrd never reports a wrong region under that code. AWS S3 also answers a wrong region with `AuthorizationHeaderMalformed` (400). Tagged `[human]` because the sign-off listed the five codes explicitly and said to keep "every other non-200" as FAIL `protocol`; the builder cannot add a sixth without overriding that. The fix is small if approved: add `AuthorizationHeaderMalformed` to `misconfiguration` naming `--region`, move the region hint off `SignatureDoesNotMatch`, update the docs paragraph's code list, and add a real-gateway wrong-region leg next to `d_credentials_the_gateway_refuses_are_a_usage_error_after_the_guard_listing_alone` (`crates/validate/tests/smoke_loopback.rs:2353`).

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Fix exactly R1–R4 from the round-6 review. No other scope change: do not edit matrix.rs or capability_matrix.rs, do not re-split (size warning reviewed and overridden at sign-off a third time), and keep the prefix and probe-bucket assumptions as accepted deployment conditions. Ownership safety held again; keep it that way. (R1) Malformed framing that arrived is a FAIL, not a cut, on every verb. observe.rs:67 (of_body_failure) and observe.rs:235 (fetched) map every BodyFailure::Transport / BodyError::Transport (s3/answer.rs:612, s3/body.rs:494) to Body::Cut. Carry the io::ErrorKind split already used by cut_by_the_connection (s3/response.rs:269) through both paths: InvalidInput/InvalidData framing errors are FAIL protocol, while a real early close (UnexpectedEof) stays a cut and INCONCLUSIVE. Apply the same rule to PUT/DELETE: an error with no io::Error under it (e.g. the connector's State::Lost, wire.rs:218-221, :349) must not become protocol just because the PUT path read it. Add relay legs: whole GET, 206 GET and a listing page each answering `zz\r\n` chunk framing -> exit 4 naming protocol; a truncated listing/GET still -> exit 3. Keys stay in place. (R2) observe.rs:33 (of_head) must read Content-Length with the client's existing rule (s3/response.rs:151-171, decimal_length): identical comma-separated values and repeated identical lines are accepted, conflicting values are rejected. Add a leg: HEAD answering `Content-Length: 0, 0` (and N, N on a non-empty object) -> PASS. (R3) smoke.rs:210-214 (on_own_thread): do not drop the runtime implicitly after block_on; shut it down with shutdown_background() like s3.rs:653, so a stalled getaddrinfo cannot hold up the report past the connect deadline. Add a regression showing the report returns within the deadline while the resolver is stalled (the reviewer's slow-resolver.c approach, reviewer-dns.log). (R4) observe.rs:173 must not invent request_body_ended = true on a timeout. Carry the upload state recorded when the response head arrived (Upload::answered) through every way the body read can end, so an early 2xx with a strong ETag followed by a stalled body is still FAIL protocol per matrix.rs:1033. Add a leg where the relay answers the PUT early, before reading the whole upload, then stalls -> exit 4. The current relay reads the whole request first (smoke_loopback.rs:758), so it needs an early-answer mode. Still deferred for the human, NOT build work this round: the wrong --region (AuthorizationHeaderMalformed) classification and the 301 PermanentRedirect exit-2 question.
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
