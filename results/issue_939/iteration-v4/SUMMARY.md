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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (35 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 186 mutants tested in 49m: 14 missed, 119 caught, 49 unviable, 4 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.42s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No confirmed patch defect found in #939’s smoke scenario: exercise the versioned S3 capability matrix against an endpoint while preserving data outside the run’s accepted ownership boundary.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Required wire forms, refusal classes, ownership conditions and stopping behavior are explicit and falsifiable; the current carry-forward cases have observable wire assertions (`brief.md:21`; `crates/validate/tests/smoke_loopback.rs:1349`, `:1933`, `:2260`). |
| C2 Reproduction (red pre-fix) | PASS | Keeping the new integration test while stashing production changes independently produces 35 assertion failures, including exit 3 where FAIL is required; compilation succeeds (`reviewer-red.log:48`, `:908`). |
| C3 Change | PASS | The scenario and observation changes stay within the brief’s surface; neither matrix nor existing CLI regression changes, and the new behavior is documented in the living architecture (`crates/validate/src/lib.rs:185`; `docs/design/architecture/05-building-block-view.md:307`). |
| C4 Verification (red→green) | PASS | Restoring production independently passes all 35 smoke tests and all 274 validator tests; frozen full CI passes, while the local full-CI rerun has the snapshot caveat below (`reviewer-green-restored.log:342`; `gate-logs/C4-ci.log:4792`; `reviewer-ci.log:4173`). |
| C5 Causal adequacy | PASS | The previously lost fatal evidence now ends processing before another request, and ownership is retained until absence is proved; adverse relay cases pass, with no new symptom-guard workaround identified (`crates/validate/src/smoke.rs:285`, `:743`, `:870`; `crates/validate/src/smoke/observe.rs:268`). |
| T1 Structure | PASS | Production stays outside Wyrd backend dependencies, preserves the existing run interface and separates response observation from scenario orchestration; the actual blackbox and statics guards pass (`crates/validate/src/lib.rs:164`; `crates/validate/src/smoke/observe.rs:1`; `reviewer-ci.log:17`, `:3549`). |
| T2 Shape | PASS | Invocation and ETag handling reuse strict existing grammars; malformed inputs cannot silently select a scenario or contaminate conditional requests (`crates/validate/src/args.rs:253`; `crates/validate/src/smoke.rs:596`; `crates/validate/tests/smoke_loopback.rs:2764`). |
| T3 Runtime | PASS | Requests retain bounded client deadlines, the sweep uses one monotonic clock, and retained evidence and GET bodies stay bounded; duration, memory and flood regressions pass (`crates/validate/src/smoke.rs:352`, `:787`; `crates/validate/src/smoke/observe.rs:188`; `crates/validate/tests/smoke_loopback.rs:1741`, `:2862`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit is owed at publish, not a missing-input finding; affected-path prior art was independently checked (`gate-logs/T4-contribution.log:10`; `reviewer-prior-art-summary.log:1`). |
| T5 Judgment | PASS | No scope expansion or unsettled implementation concern was found; the latest guard-listing and paginated-listing defects are covered without changing the matrix or reopening accepted deployment conditions (`brief.md:328`; `crates/validate/tests/smoke_loopback.rs:1933`, `:2260`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept this single-worker, small-object smoke check as sufficient for the intended deployed-endpoint use — loopback fault coverage is demonstrated, while operational fitness under the already-accepted prefix/probe-bucket isolation conditions remains a sign-off decision (`crates/validate/src/smoke.rs:11`, `:21`, `:85`; `docs/design/architecture/05-building-block-view.md:307`). |

The independent regression evidence supports the implementation. In the supplied disposable target I stashed production changes, retained `smoke_loopback.rs`, ran `cargo test --offline -p wyrd-validate --test smoke_loopback`, and observed 0 passed / 35 failed by assertion, not a build failure. After `git stash pop`, `cargo test --offline -p wyrd-validate` passed 274 tests, including all 35 smoke legs, the unchanged CLI tests and the short-deadline PUT/DELETE tests (`reviewer-red.log:908`; `reviewer-green-restored.log:14`, `:135`, `:342`). The tracked diff and status match their pre-review copies, and reverse-application checking of the complete supplied patch succeeds. All source citations above refer to `$PDCA_TARGET`; no other checkout was used for grounding.

The full-CI limitation is the disposable snapshot’s missing gitlink, not a patch defect. I ran `cargo xtask ci`: formatting, workspace clippy/build, conformance, dependency-usage, statics, orchestration guards and DST completed successfully. The unchanged advisory-index test failed because `git ls-files -s -- .github/advisory-db` returns nothing, and the advisory-pin preparation failed for the same reason (`xtask/tests/advisory_db.rs:65`; `reviewer-ci.log:3528`, `:4173`). Thus this independent full-CI run is not green. The frozen original-worktree log actually shows the pinned database and all three dependency-wall checks passing, followed by full CI success (`gate-logs/C4-ci.log:4148`, `:4159`, `:4162`, `:4165`, `:4792`). Separately rerunning both feature-clippy commands from `host-tikv` succeeded (`reviewer-tikv.log`).

The declared external tools were exercised. Independent `typos`, `cargo fmt --all -- --check`, docs lint and docs rendering all succeeded; rendering produced 101 pages and passed the link audit (`reviewer-docs-lint.log:1`; `reviewer-docs-render.log:2`). These conclusions do not depend on a replacement tool or a code-read standing in for compilation.

Diff coverage remains unmeasured. The frozen coverage gate stopped because the patch did not apply to its `origin/main` base; it did not run an instrumented test (`gate-logs/C4-diff-cov.log:10`). The supplied stacked target compiles and passes the patch’s tests. The base mismatch is a target-state caveat, and this review does not turn it into a C4 patch failure or claim measured coverage.

The mutation campaign is advisory evidence, not a green result. Its frozen log records 186 mutants: 119 caught, 14 missed, 49 unviable and 4 timeouts (`gate-logs/C5-mutants.log:31`); the instance-scoped campaign was not rerun here. I inspected every listed survivor against the target: interceptor names are diagnostic; empty-body representation and HEAD absence arms include cases the adapter canonicalizes or does not exercise; elapsed-time fallback is redundant with the sweep/stop decisions; the alternate ETag branch is correctly implemented but not reached by the gateway’s ordinary tags (`crates/validate/src/s3.rs:703`; `crates/validate/src/smoke.rs:895`, `:913`, `:920`, `:1065`; `crates/validate/src/smoke/observe.rs:40`). These survivors do not establish a defect in the submitted code, and I do not claim those branches are all regression-tested. The new probes enforce explicit storage-safety preconditions; they do not mask an eager capability-loading cause.

Prior art was checked by all ten affected paths through the repository API. Merged history contains the precursor client/matrix work and no history for the three new smoke files; all 19 closed, unmerged PRs were inspected by changed filename and none touches an affected path (`reviewer-prior-art-summary.log:1`, `:7`, `:11`; full responses in `reviewer-prior-art-evidence.json`). All three open PRs were also checked: #1040, #1041 and #1042 overlap precursor files, with #1042 carrying the client verbs used by this stack (`reviewer-open-prs.json`). The brief’s rejected-attempt lessons are explicitly exercised by the relay tests. The frozen batch-review log reports zero blocking findings (`gate-logs/T4-batch-review.log:10`); this report supplies an independent source and runtime review. The deferred contribution check remains N/A until its mandatory publish rerun.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #939 smoke scenario (iteration 4)

**Bottom line:** I could not break either iteration-3 fix (the prefix-guard status check, and paging that stops at the first page that already disagrees) or the ownership invariant. I did find one new false FAIL that the guard check introduced: operator misconfiguration (wrong credentials, a missing `--bucket`) now exits 4 and blames the server, while the new docs say exit 2.

**Evidence re-run.** I re-ran the green half in a scratch copy of `$PDCA_TARGET`: `smoke_loopback` 35/35 and `cli_surface` 21/21 pass, with `cli_surface` unmodified. The red half comes from `gate-logs/C4-verify.log`: all 35 legs fail on an assertion (exit 3 where 0 or 4 is expected, with the base binary's "no scenario drives the S3 client yet" message), not on a compile error. The red is real but coarse. The base binary exits 3 on every leg, so the red alone does not show that each iteration-3 leg would catch a regression of its own fix. The C5 mutant run (deliberately broken copies of the code, run against the tests) covers that gap: the mutants of `Pages::add`, `disagrees` and the guard's `Fatal` arm are all caught.

## Findings

- NEEDS-HUMAN [human] — **Misconfiguration is reported as a server `protocol` FAIL (exit 4), and the new docs say exit 2.** `crates/validate/src/smoke.rs:289-306` now judges the prefix-guard listing by the `ListObjectsV2` row, so any non-200 status there is fatal `protocol`. I reproduced this with the real binary against the in-process gateway, using the test's relay:
  - a wrong `AWS_SECRET_ACCESS_KEY` → exit 4, `fatal: protocol on ListObjectsV2: the listing of the run prefix before any write: answered 403; the row defines 200`;
  - an unknown access key id → the same, 403;
  - `--bucket no-such-bucket` → exit 4, `... answered 404; the row defines 200`.

  In each case the gateway gave the correct S3 answer for the request. That answer proves an operator mistake, not a server defect. So this breaks the brief's invariant ("never reports a result its answers do not prove") and `EXIT_FAIL`'s own doc, "a run whose answers proved a failure" (`crates/validate/src/lib.rs:64-67`). The new docs paragraph (`docs/design/architecture/05-building-block-view.md:307`) lists "bad arguments or credentials" under exit 2, and the binary does not do that.

  Per the iteration-3 carry-forward, the guard's status was not judged before this round, so this behaviour comes from that fix. The builder followed the sign-off's literal words ("a 201 (or any non-200) there is FAIL `protocol`"). A human needs to decide whether "any non-200" was meant to cover 403, 404 and 301 (auth, missing bucket, wrong region). The options:
  - keep FAIL and correct the docs' exit-2 wording; or
  - narrowly carve out a guard 4xx `<Error>` whose code is `AccessDenied`, `InvalidAccessKeyId`, `SignatureDoesNotMatch`, `NoSuchBucket` or `PermanentRedirect` as refused (exit 2) or INCONCLUSIVE, keeping 201/203 and 5xx as FAIL. Auth vectors are #745 and out of scope, which favours the narrow carve-out or the docs fix over new auth handling.

  Either way, add a leg. None of the 35 legs checks the exit status for misconfiguration, which is why the gap between docs and behaviour went unnoticed.

- Note (not blocking, no rebuild asked): **after `CreateBucket` is answered 2xx, the FAIL report never names the probe bucket the endpoint may now hold.** `smoke.rs:962-964` sends the probe, and the report at `smoke.rs:1223-1236` lists keys only. I reproduced it: the run printed `fatal: unexpected-support on CreateBucket` and ten "left in place" keys, and nothing after the echo names `wyrd-validate~probe~8d2aca9422d7d124`. Safety still holds: a rerun with the same `--run-id` stops INCONCLUSIVE at the absence check. The brief also asks for keys only. So this is only about report clarity: one line naming the probe bucket as possibly created would tell the operator why the next run stops.

## Refutation attempts that failed

- **Fix (1), guard listing.** A 201 guard is FAIL, and the guard is the run's first and last request (`crates/validate/tests/smoke_loopback.rs:2260-2308`; logic at `smoke.rs:289-306`). A guard whose body is cut, or that has no listing, still writes nothing (`smoke.rs:307-310`). The guard is given its own entries as `expected`, so a correct 200 can never turn into a false `oracle`. An empty listing is only unsettled, so the run goes on (`crates/validate/src/matrix.rs:1121-1129`).
- **Fix (2), paging.** I tried each of these against the code:
  - an unexpected key;
  - a wrong size;
  - the same key twice on one page;
  - the same key on two pages;
  - a v1 `NextMarker` that points backwards (it re-lists earlier keys, so it shows up as a duplicate);
  - a later page that is cut off or errors.

  `disagrees` (`crates/validate/src/smoke/observe.rs:308-322`) counts each expected entry, the same rule as the matrix's `listing` (`matrix.rs:1342-1355`). It runs before any continuation request (`observe.rs:280`). A later page that fails loses only entries already shown to agree. No case asked for another page after one that disagreed.
- **Ownership.** Delete targets come only from `written` (`smoke.rs:538-545`). A key leaves the record only on `Absence::Proved` (`smoke.rs:694-698`, `:756-759`), and for requested keys that check matches the matrix's `follow_up` step for step (`matrix.rs:1413-1446`). I could not get a key dropped without a clean 404.
- **The 14 surviving mutants** (`gate-logs/C5-mutants.log`). I checked each one; none hides a false PASS or a lost key:
  - The `absence()` guards (`smoke.rs:895-896`) and `arrived_none` (`:913-915`) are dead code for a HEAD: the client never yields `Body::Bytes` or `Body::Cut` for a HEAD answer, and the malformed-404 legs reach `Body::Unreadable`.
  - `Ran::shortfall`'s `<` (`:1078`) is only reachable on paths that are already fatal, unproved or halted.
  - `observe.rs:43` swaps `Empty` for an empty `Bytes`, which every matrix check treats the same.
  - `other_tag` (`smoke.rs:921`) and `HeadSeen::name` (`crates/validate/src/s3.rs:704`) are cosmetic.
- **The C4 diff-coverage red** comes from the patch's base: it sits on the integration line named in the brief's ordering note, not on `origin/main`. It says nothing against the fix.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no concrete correctness bug introduced by this diff, and no worthwhile reuse, simplification, or efficiency change identified.

Reviewed against the read-only target source and frozen gate evidence. CI passed, including the response-timeout tests; all 35 smoke integration tests passed and failed by assertion with production reverted. The surviving mutants did not establish an additional defect. Diff coverage was not measured because the patch did not apply to `origin/main`; tests were not rerun in this review.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept this single-worker, small-object smoke check as sufficient for the intended deployed-endpoint use — loopback fault coverage is demonstrated, while operational fitness under the already-accepted prefix/probe-bucket isolation conditions remains a sign-off decision (`crates/validate/src/smoke.rs:11`, `:21`, `:85`; `docs/design/architecture/05-building-block-view.md:307`).
- [ ] **Misconfiguration is reported as a server `protocol` FAIL (exit 4), and the new docs say exit 2.** `crates/validate/src/smoke.rs:289-306` now judges the prefix-guard listing by the `ListObjectsV2` row, so any non-200 status there is fatal `protocol`. I reproduced this with the real binary against the in-process gateway, using the test's relay:
- [x] **The unconditional bucket-safety claim lacks its stated proof.** `brief.md:108-109,216-221` says invalid names mean buckets “cannot exist” and therefore need no assumption. On the target, existence is determined by a metadata marker (`crates/server/src/lib.rs:746-758`), whose key accepts an arbitrary name (`crates/core/src/metadata.rs:48-53`); the cited fixture seeds those markers without name validation (`crates/server/tests/s3_list_objects.rs:82-87`). S3 naming rules alone therefore do not establish absence in this target's storage. Current bucket mutations are refused (`crates/gateway-s3/src/lib.rs:1805-1815`), so this is a hole in the promised protection against unexpectedly implemented verbs, not a claim that today's gateway deletes buckets. Revise the invariant to state the endpoint-conformance assumption, or specify an enforceable safety mechanism. The relay's fabricated 2xx in `brief.md:67-73` does not prove safety when a server actually performs the mutation.
- [x] **The required-operation coverage criterion can pass with operations omitted.** `brief.md:27-30` requires the relay to observe every *unsupported* request, but checks *required* coverage through the summary. For example, an implementation can omit single-object `DeleteObject`, use bulk deletion for cleanup, and still satisfy the listed storage and fault assertions while printing a pass for that row. Ranged GET and v1 listing have the same coverage gap. The cited plan of record explicitly requires these surfaces (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:205-210`), and requires comparing range bytes (`:407`), whereas the byte-corruption leg only targets whole-object GET (`brief.md:44-50`). Require recorded requests for each required row/variant and observable result assertions; add a range-only corruption leg if range integrity is claimed.
- [x] **The combined bucket-fault leg can leave one destructive probe untested.** `brief.md:67-73` makes both `CreateBucket` and `DeleteBucket` return 2xx in the same described run and checks “every recorded name,” without requiring both requests to be observed. But `unexpected-support` is fatal in the cited taxonomy (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:491`): whichever probe runs first ends the run, leaving the other's safety path unexercised. Split this into independent runs that inject success into one verb at a time, explicitly assert that the targeted verb reached the relay, and verify its name and retained state. This also makes the required bucket-probe red (`brief.md:159-161`) demonstrate both paths.
- [x] size backstop — this slice is behaving oversized: patch is 249 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Item 2 only (adversary finding): operator misconfiguration is reported as a server FAIL. The prefix-guard ListObjectsV2 (smoke.rs:289-306) treats any non-200 as fatal `protocol` (exit 4), so a wrong secret key / unknown access key (403) or a missing --bucket (404) exits 4, contradicting EXIT_FAIL's doc (lib.rs:64-67) and the docs paragraph (05-building-block-view.md:307), which put bad arguments/credentials under exit 2. Fix narrowly: a guard-listing 4xx <Error> whose code is AccessDenied, InvalidAccessKeyId, SignatureDoesNotMatch, NoSuchBucket or PermanentRedirect is refused (exit 2) naming the likely cause, before any write. Keep 201/203 and 5xx (and every other non-200) as FAIL `protocol`. Do not add auth-vector handling (#745 stays out of scope). Add relay/real-binary legs: wrong secret key -> exit 2, unknown access key -> exit 2, --bucket no-such-bucket -> exit 2, each with no mutating request sent; keep the existing 201-guard FAIL leg green. No other scope change: do not edit matrix.rs or capability_matrix.rs; do not re-split (size warning reviewed and overridden at sign-off); the prefix and probe-bucket assumptions remain accepted deployment conditions.
- By / date: Eduard Ralph / 2026-10-30

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
