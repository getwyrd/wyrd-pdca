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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (38 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 199 mutants tested in 53m: 14 missed, 132 caught, 49 unviable, 4 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.55s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #939: the version-keyed `wyrd-validate smoke` scenario passes independent red→green checks and preserves the stated ownership contract; the added HTTP 301 exception and deployment fitness remain for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The brief defines observable A–E outcomes, explicit exclusions, and accepted prefix/probe-bucket deployment conditions; the remaining 301 policy difference is isolated under T5 (`brief.md:22`, `brief.md:335`). |
| C2 Reproduction (red pre-fix) | PASS | With production stashed and the new test retained, compilation succeeded and all 38 tests failed by assertion against the exit-3 stub, establishing a real behavioral red (`reviewer-red.log:1035`, `reviewer-red.log:1252`; `crates/validate/tests/smoke_loopback.rs:1369`). |
| C3 Change | PASS | The real binary reaches the scenario through the unchanged `run` interface, with no matrix, gateway, dependency-set, or baseline CLI-test edits; the living architecture documents the new public behavior (`crates/validate/src/lib.rs:167`, `crates/validate/src/lib.rs:187`, `docs/design/architecture/05-building-block-view.md:307`). |
| C4 Verification (red→green) | PASS | Restoring the patch made all 38 smoke tests green; all 277 validate tests, clippy, formatting, spelling, and docs checks passed independently; diff coverage remains unmeasured, as explained below (`reviewer-green.log:345`, `reviewer-clippy.log:220`, `reviewer-docs-render.log:3`). |
| C5 Causal adequacy | PASS | The real gateway and fault relays distinguish corruption, false deletion receipts, malformed absence proofs, and fatal listing evidence while checking preservation and the last request; no load-time capability workaround was introduced (`crates/validate/tests/smoke_loopback.rs:1704`, `crates/validate/tests/smoke_loopback.rs:2544`, `crates/validate/tests/smoke_loopback.rs:2672`). |
| T1 Structure | PASS | The executable retains its blackbox dependency boundary, and response observation is separated from the matrix's classification policy; no new shared mutable global or crate root was added (`crates/validate/Cargo.toml:24`, `crates/validate/src/smoke/observe.rs:15`, `crates/validate/src/smoke.rs:909`). |
| T2 Shape | PASS | Changes stay within the authorized smoke/client-observation/CLI/docs surfaces; the explicit decision to keep this slice together is respected, with the narrow 301 policy question reserved for T5 (`brief.md:340`, `crates/validate/src/s3/verbs.rs:333`, `docs/design/architecture/05-building-block-view.md:307`). |
| T3 Runtime | PASS | Request deadlines, bounded GET retention and listing pagination prevent unbounded peer work, while compact witnesses prevent growth across sweeps; the real-binary duration and memory tests pass (`crates/validate/src/smoke/observe.rs:188`, `crates/validate/src/smoke/observe.rs:281`, `crates/validate/src/smoke.rs:858`, `crates/validate/tests/smoke_loopback.rs:3095`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally absent at Check; the substantive audit is owed at publish and must rerun there, so there is no human clearance to request for this deferred row (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Decide whether to extend the usage-error exception to HTTP 301 `PermanentRedirect` — the latest brief authorizes named 4xx errors and keeps other non-200 statuses as FAIL, whereas the patch intentionally returns exit 2 for this 301 too, changing how automation assigns fault (`brief.md:338`, `crates/validate/src/smoke.rs:456`, `crates/validate/tests/smoke_loopback.rs:2467`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that this one-worker, small-object smoke run meets the intended deployment's acceptance needs — loopback exercises the specified behavior, but operational fitness remains a human decision under the already accepted exclusive-prefix and probe-bucket conditions (`brief.md:340`, `crates/validate/src/smoke.rs:11`, `crates/validate/src/smoke.rs:24`, `crates/validate/src/smoke.rs:83`). |

No implementation defect was established in the requested behavior. Source citations above resolve in `$PDCA_TARGET`; evidence citations resolve in this review bundle. The target is the supplied self-contained base with the patch applied. After the red run, `git stash pop` restored the patch, `git apply --reverse --check ../patch.diff` succeeded, and `git diff --check` passed. The matrix and `cli_surface.rs` were independently confirmed unchanged.

The independent verification used `cargo test -p wyrd-validate --test smoke_loopback` with production stashed, followed by `cargo test -p wyrd-validate` after restoration. The latter passed 277 tests, including 38 smoke cases, 21 unchanged CLI cases, and the three short-deadline PUT/DELETE observation tests (`reviewer-green.log:14`, `reviewer-green.log:135`, `reviewer-green.log:345`). `cargo clippy -p wyrd-validate --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `typos`, docs lint, and docs rendering with link audit also passed. Build and renderer output stayed inside the harness review directory.

The frozen gate evidence supports these additional, limited conclusions:

- **PASS, from captured output:** the full workspace `xtask ci` completed, including actual `typos` and docs rendering, dependency audits, conformance tests, and DST checks (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:16`, `gate-logs/C4-ci.log:4143`, `gate-logs/C4-ci.log:4795`). The TiKV crate and server feature compilations both completed (`gate-logs/host-tikv.log:112`, `gate-logs/host-tikv.log:211`). These wider gates were assessed from their logs rather than independently rerun in full; the listed external dependencies were exercised, not shimmed or skipped.
- **N/A for a coverage verdict:** the diff-coverage wrapper stopped because its `origin/main` base rejected the patch (`gate-logs/C4-diff-cov.log:10`). It produced no coverage measurement. This is an ordering/base-state caveat, not evidence of a compilation or application defect in the supplied target, which compiled and ran independently.
- **FAIL as a mutation-score result, not an established patch defect:** the frozen run tested 199 mutants: 132 caught, 14 missed, 49 unviable, and four timeouts (`gate-logs/C5-mutants.log:31`). I inspected every listed survivor at its target location. They cover the interceptor's diagnostic name, alternate empty/cut HEAD representations, the alternate-tag collision branch, and the redundant elapsed-time check (`crates/validate/src/s3.rs:704`, `crates/validate/src/smoke.rs:966`, `crates/validate/src/smoke.rs:992`, `crates/validate/src/smoke.rs:1150`, `crates/validate/src/smoke/observe.rs:43`). The log does not establish complete branch coverage or mutant equivalence. The reachable malformed-HEAD, fatal-status, integrity, paging and duration regressions passed independently; no incorrect unmutated behavior was established from these survivors. The 53-minute mutation campaign was not repeated.
- **PASS, from captured output:** the batched review reports zero blocking findings (`gate-logs/T4-batch-review.log:10`). **N/A:** the contribution-artifact check is deferred to publish (`gate-logs/T4-contribution.log:10`), as reflected in T4.

The prior-art check was refreshed by affected path, not by title. GitHub commit-history queries for `crates/validate/` and `docs/design/architecture/05-building-block-view.md` identify the merged prerequisite work (`reviewer-prior-art.log:1`, `reviewer-prior-art-docs.log:1`), complementing the earlier path-based triage recorded in `brief.md:229`. I enumerated all 19 closed-unmerged PRs and fetched every changed-file list: none touched either affected path (`reviewer-closed-prs.json:1`, `reviewer-closed-pr-paths.json:1`). The rejected smoke attempts are explicitly recorded in the brief's carry-forward sections; their accepted deployment assumptions and size decision are settled and are not reopened here (`brief.md:294`, `brief.md:340`).

The T5 decision is concrete: the tested case `301 Moved Permanently` plus `<Code>PermanentRedirect</Code>` returns exit 2, performs only the initial guard listing, and writes nothing; `301 AccessDenied` and `500 AccessDenied` remain exit 4 (`crates/validate/tests/smoke_loopback.rs:2465`, `crates/validate/tests/smoke_loopback.rs:2529`). Accept that narrow extension to the brief, or retain its literal named-4xx-only boundary. This is a policy/scope choice, so it is not tagged `[impl]`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #939 (743.3, iteration 5): smoke scenario

Scope of attack: this round's narrow fix (a guard-listing 4xx `<Error>` that puts the invocation at fault exits 2, not 4), the red→green evidence, and the surviving mutants. Ownership safety was attacked in earlier rounds and held; I found nothing new against it.

## Findings

- NEEDS-HUMAN [human] — **A wrong `--region` against Wyrd's own gateway still exits 4 (FAIL `protocol`), the exact misclassification this round was meant to remove.** Wyrd checks the credential scope's region *before* the signature (`crates/gateway-s3/src/sigv4.rs:422-426`) and answers a mismatch as `AuthError::Malformed`, i.e. code `AuthorizationHeaderMalformed` (`sigv4.rs:140`) at HTTP 403 (`crates/gateway-s3/src/lib.rs:1937-1941`). `misconfiguration` lists only `AccessDenied`, `InvalidAccessKeyId`, `SignatureDoesNotMatch`, `NoSuchBucket`, `PermanentRedirect` and returns `None` for every other code (`crates/validate/src/smoke.rs:463-485`), so the row judges the 403 and the run ends FAIL (`smoke.rs:316-325`). Reproduced on a scratch copy of the target with one added leg (the real binary through `Relay::free` against `start_gateway`, `--region eu-west-1`, gateway on `us-east-1`): exit 4, `fatal: protocol on ListObjectsV2: the listing of the run prefix before any write: answered 403; the row defines 200`, one request, `ListObjectsV2 -> 403 AuthorizationHeaderMalformed`, no write. `--region` is one of the ten required flags, and `EXIT_USAGE`'s doc promises exit 2 for "credentials the endpoint refuses" (`crates/validate/src/lib.rs:53-58`), while `EXIT_FAIL` is "a run whose answers proved a failure" (`lib.rs:66-68`). The code's own hint makes it worse: the `SignatureDoesNotMatch` cause says the likely cause may be "a `--region` its credential scope does not name" (`smoke.rs:472-475`), but Wyrd never reports a wrong region under that code. AWS S3 also answers a wrong region with `AuthorizationHeaderMalformed` (400). Tagged `[human]` because the sign-off listed the five codes explicitly and said to keep "every other non-200" as FAIL `protocol`; the builder cannot add a sixth without overriding that. The fix is small if approved: add `AuthorizationHeaderMalformed` to `misconfiguration` naming `--region`, move the region hint off `SignatureDoesNotMatch`, update the docs paragraph's code list, and add a real-gateway wrong-region leg next to `d_credentials_the_gateway_refuses_are_a_usage_error_after_the_guard_listing_alone` (`crates/validate/tests/smoke_loopback.rs:2353`).

## Attempted and could not refute

- **Red→green evidence** (`gate-logs/C4-verify.log`): all 38 legs go red on assertions (exit 3 against an expected 0/2/4, or "the relay never saw X", e.g. `smoke_loopback.rs:2850`, `:2934`, `:1283`), none on a compile error. I re-ran the green side on a scratch copy: `smoke_loopback` 38/38 and `cli_surface` 21/21 pass, and `cli_surface.rs` is not in the diff. Every leg drives `CARGO_BIN_EXE_wyrd-validate` (`smoke_loopback.rs:414`) against the real gateway, so the tests use the production path. The red is coarse (the base binary exits 3 for everything), but this round's fix is pinned separately: `d_only_an_error_that_puts_the_invocation_at_fault_refuses_the_guard_listing` (`smoke_loopback.rs:2457-2541`) asserts both sides of the line (403 `AccessDenied` and 301 `PermanentRedirect` → 2; 403 `RequestTimeTooSkewed`, 500 `AccessDenied`, 301 `AccessDenied` → 4), and no mutant in `misconfiguration` (`smoke.rs:446-487`) survived C5.
- **The 14 missed mutants** (`gate-logs/C5-mutants.log`): I could not turn any into a wrong outcome that matters. `absence`'s `bytes.is_empty()` guard and `arrived_none` (`smoke.rs:966-967`, `:984-986`): `of_answer` never yields an empty `Body::Bytes` (`observe.rs:43-44`), and a HEAD's answer is never `Body::Cut` in practice. Either way every mutant keeps the key recorded or turns an unreachable INCONCLUSIVE into FAIL; none forgets a key. `other_tag` `==`→`!=` (`smoke.rs:992`) still returns a tag that differs from the object's. `Ran::shortfall`'s `elapsed < duration` (`smoke.rs:1150`) is unreachable without a halt, because the loop only exits early on a stopped sweep (`smoke.rs:377-383`). `HeadSeen::name` (`s3.rs:704`) is a label only.
- **Misconfiguration refusal overreach:** no case where the refusal hides a real server fault behind exit 2. Wyrd has no authorization layer, and it answers `AccessDenied` only for an unsigned request (`sigv4.rs:139`), which this client never sends. So read-only credentials, which would turn a later PUT into a 403 FAIL, cannot occur on Wyrd. The secret never reaches the output (asserted at `smoke_loopback.rs:2398-2401`). `RequestTimeTooSkewed` → FAIL is the sign-off's explicit #745 deferral, so I did not raise it.
- **C4-diff-cov red** ("patch.diff does not apply on origin/main") is the base mismatch the brief predicts: the base is the integration line carrying #744/#853, not `main` (brief, *Ordering note*). It is the same in all four earlier rounds. It is not a defect in the fix, but the bundle needs rebasing before merge.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:99`: A transport-truncated PUT response is incorrectly promoted to a correctness FAIL. After reading the entire upload, an endpoint can return `200`, a valid strong `ETag`, and `Transfer-Encoding: chunked`, then lose the connection before the empty body's terminal chunk arrives. No received fact proves a protocol violation. However, the SDK's body-read error becomes `S3Error::Unreadable` (`crates/validate/src/s3.rs:464`), and this new adapter maps it unconditionally to `Body::Unreadable`; the matrix consequently reports `protocol on PutObject` instead of INCONCLUSIVE. The adjacent timeout branch correctly preserves this distinction for a stalled connection, but not a closed one. Preserve typed transport/truncation information in the smoke-facing PUT result and map it to `Body::Cut`, retaining fatal treatment for actual malformed framing or received body bytes. Add a relay regression with a fully consumed PUT and this truncated empty chunked response; expect exit 3 and the key retained.

No additional reuse, simplification, or efficiency findings. This finding is based on source tracing; validation evidence was read from the frozen gate logs, without rebuilding or modifying the target.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Decide whether to extend the usage-error exception to HTTP 301 `PermanentRedirect` — the latest brief authorizes named 4xx errors and keeps other non-200 statuses as FAIL, whereas the patch intentionally returns exit 2 for this 301 too, changing how automation assigns fault (`brief.md:338`, `crates/validate/src/smoke.rs:456`, `crates/validate/tests/smoke_loopback.rs:2467`).
- [ ] Validation — fitness-to-purpose — Confirm that this one-worker, small-object smoke run meets the intended deployment's acceptance needs — loopback exercises the specified behavior, but operational fitness remains a human decision under the already accepted exclusive-prefix and probe-bucket conditions (`brief.md:340`, `crates/validate/src/smoke.rs:11`, `crates/validate/src/smoke.rs:24`, `crates/validate/src/smoke.rs:83`).
- [ ] **A wrong `--region` against Wyrd's own gateway still exits 4 (FAIL `protocol`), the exact misclassification this round was meant to remove.** Wyrd checks the credential scope's region *before* the signature (`crates/gateway-s3/src/sigv4.rs:422-426`) and answers a mismatch as `AuthError::Malformed`, i.e. code `AuthorizationHeaderMalformed` (`sigv4.rs:140`) at HTTP 403 (`crates/gateway-s3/src/lib.rs:1937-1941`). `misconfiguration` lists only `AccessDenied`, `InvalidAccessKeyId`, `SignatureDoesNotMatch`, `NoSuchBucket`, `PermanentRedirect` and returns `None` for every other code (`crates/validate/src/smoke.rs:463-485`), so the row judges the 403 and the run ends FAIL (`smoke.rs:316-325`). Reproduced on a scratch copy of the target with one added leg (the real binary through `Relay::free` against `start_gateway`, `--region eu-west-1`, gateway on `us-east-1`): exit 4, `fatal: protocol on ListObjectsV2: the listing of the run prefix before any write: answered 403; the row defines 200`, one request, `ListObjectsV2 -> 403 AuthorizationHeaderMalformed`, no write. `--region` is one of the ten required flags, and `EXIT_USAGE`'s doc promises exit 2 for "credentials the endpoint refuses" (`crates/validate/src/lib.rs:53-58`), while `EXIT_FAIL` is "a run whose answers proved a failure" (`lib.rs:66-68`). The code's own hint makes it worse: the `SignatureDoesNotMatch` cause says the likely cause may be "a `--region` its credential scope does not name" (`smoke.rs:472-475`), but Wyrd never reports a wrong region under that code. AWS S3 also answers a wrong region with `AuthorizationHeaderMalformed` (400). Tagged `[human]` because the sign-off listed the five codes explicitly and said to keep "every other non-200" as FAIL `protocol`; the builder cannot add a sixth without overriding that. The fix is small if approved: add `AuthorizationHeaderMalformed` to `misconfiguration` naming `--region`, move the region hint off `SignatureDoesNotMatch`, update the docs paragraph's code list, and add a real-gateway wrong-region leg next to `d_credentials_the_gateway_refuses_are_a_usage_error_after_the_guard_listing_alone` (`crates/validate/tests/smoke_loopback.rs:2353`).
- [ ] `crates/validate/src/smoke/observe.rs:99`: A transport-truncated PUT response is incorrectly promoted to a correctness FAIL. After reading the entire upload, an endpoint can return `200`, a valid strong `ETag`, and `Transfer-Encoding: chunked`, then lose the connection before the empty body's terminal chunk arrives. No received fact proves a protocol violation. However, the SDK's body-read error becomes `S3Error::Unreadable` (`crates/validate/src/s3.rs:464`), and this new adapter maps it unconditionally to `Body::Unreadable`; the matrix consequently reports `protocol on PutObject` instead of INCONCLUSIVE. The adjacent timeout branch correctly preserves this distinction for a stalled connection, but not a closed one. Preserve typed transport/truncation information in the smoke-facing PUT result and map it to `Body::Cut`, retaining fatal treatment for actual malformed framing or received body bytes. Add a relay regression with a fully consumed PUT and this truncated empty chunked response; expect exit 3 and the key retained.
- [ ] **The unconditional bucket-safety claim lacks its stated proof.** `brief.md:108-109,216-221` says invalid names mean buckets “cannot exist” and therefore need no assumption. On the target, existence is determined by a metadata marker (`crates/server/src/lib.rs:746-758`), whose key accepts an arbitrary name (`crates/core/src/metadata.rs:48-53`); the cited fixture seeds those markers without name validation (`crates/server/tests/s3_list_objects.rs:82-87`). S3 naming rules alone therefore do not establish absence in this target's storage. Current bucket mutations are refused (`crates/gateway-s3/src/lib.rs:1805-1815`), so this is a hole in the promised protection against unexpectedly implemented verbs, not a claim that today's gateway deletes buckets. Revise the invariant to state the endpoint-conformance assumption, or specify an enforceable safety mechanism. The relay's fabricated 2xx in `brief.md:67-73` does not prove safety when a server actually performs the mutation.
- [ ] **The required-operation coverage criterion can pass with operations omitted.** `brief.md:27-30` requires the relay to observe every *unsupported* request, but checks *required* coverage through the summary. For example, an implementation can omit single-object `DeleteObject`, use bulk deletion for cleanup, and still satisfy the listed storage and fault assertions while printing a pass for that row. Ranged GET and v1 listing have the same coverage gap. The cited plan of record explicitly requires these surfaces (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:205-210`), and requires comparing range bytes (`:407`), whereas the byte-corruption leg only targets whole-object GET (`brief.md:44-50`). Require recorded requests for each required row/variant and observable result assertions; add a range-only corruption leg if range integrity is claimed.
- [ ] **The combined bucket-fault leg can leave one destructive probe untested.** `brief.md:67-73` makes both `CreateBucket` and `DeleteBucket` return 2xx in the same described run and checks “every recorded name,” without requiring both requests to be observed. But `unexpected-support` is fatal in the cited taxonomy (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:491`): whichever probe runs first ends the run, leaving the other's safety path unexercised. Split this into independent runs that inject success into one verb at a time, explicitly assert that the targeted verb reached the relay, and verify its name and retained state. This also makes the required bucket-probe red (`brief.md:159-161`) demonstrate both paths.
- [ ] size backstop — this slice is behaving oversized: patch is 264 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/validate/src/smoke/observe.rs:99`: A transport-truncated PUT response is incorrectly promoted to a correctness FAIL. After reading the entire upload, an endpoint can return `200`, a valid strong `ETag`, and `Transfer-Encoding: chunked`, then lose the connection before the empty body's terminal chunk arrives. No received fact proves a protocol violation. However, the SDK's body-read error becomes `S3Error::Unreadable` (`crates/validate/src/s3.rs:464`), and this new adapter maps it unconditionally to `Body::Unreadable`; the matrix consequently reports `protocol on PutObject` instead of INCONCLUSIVE. The adjacent timeout branch correctly preserves this distinction for a stalled connection, but not a closed one. Preserve typed transport/truncation information in the smoke-facing PUT result and map it to `Body::Cut`, retaining fatal treatment for actual malformed framing or received body bytes. Add a relay regression with a fully consumed PUT and this truncated empty chunked response; expect exit 3 and the key retained.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
