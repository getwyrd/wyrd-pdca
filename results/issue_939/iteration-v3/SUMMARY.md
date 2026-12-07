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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (29 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 165 mutants tested in 47m: 14 missed, 104 caught, 41 unviable, 6 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.37s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #939 version-keyed smoke validator needs two correctness fixes: a non-200 preflight can lead to PASS, and pagination can discard proven listing corruption.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The brief defines executable success and failure outcomes, and explicitly accepts the prefix and probe-bucket deployment assumptions; no scope decision needs reopening (`brief.md:20`, `brief.md:309`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing production changes while retaining the integration test produced 29 assertion failures, not compilation failures (`reviewer-red.log:730`; `crates/validate/tests/smoke_loopback.rs:330`). |
| C3 Change | PASS | The change reaches the real binary within the agreed smoke/client-observation scope, leaves the matrix and existing CLI tests unchanged, and documents the new contract (`crates/validate/src/lib.rs:185`; `docs/design/architecture/05-building-block-view.md:307`). |
| C4 Verification (red→green) | PASS | Restoring production changes produced 29/29 passing smoke tests; the frozen full-CI log also passes, while diff coverage remains unmeasured because of its remote base (`reviewer-restored-green.log:39`; `gate-logs/C4-ci.log:4787`; `gate-logs/C4-diff-cov.log:10`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Preserve conclusive listing failures before proceeding — independently reproduced false PASS after preflight 201 and lost oracle failures after a later cut mean the validator still misreports observed defects (`crates/validate/src/smoke.rs:258`; `crates/validate/src/smoke/observe.rs:253`, `:267`). |
| T1 Structure | PASS | The blackbox dependency boundary remains intact, and scenario judgment stays separate from transport capture; the changes introduce no backend coupling (`crates/validate/Cargo.toml:26`; `crates/validate/src/smoke/observe.rs:13`; `gate-logs/C4-ci.log:28`). |
| T2 Shape | PASS | Existing CLI behavior remains covered by 21 unchanged tests, strict parsing names invalid inputs, and the living architecture documents version selection, ownership, and statuses (`reviewer-supplemental.log:44`; `crates/validate/src/args.rs:313`; `docs/design/architecture/05-building-block-view.md:307`). |
| T3 Runtime | PASS | Request waits use client deadlines, sweep duration uses the same runtime clock, and GET retention stops one byte beyond the expected body; boundedness and memory tests pass (`crates/validate/src/smoke.rs:318`; `crates/validate/src/smoke/observe.rs:186`; `reviewer-restored-green.log:37`). |
| T4 Contribution | FAIL | The required multi-pass review still has unresolved findings: its three entries reduce to the two independently reproduced defects below; contribution artifacts themselves are deferred until publish (`gate-logs/T4-batch-review.log:10`; `gate-logs/T4-contribution.log:10`; `AGENTS.md:221`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add regressions for preflight status and corrupted entries before pagination failure — the current green suite excludes the preflight from listing-status tests and misses all five reviewer counterexamples (`crates/validate/tests/smoke_loopback.rs:1778`; `reviewer-probes.log:398`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm operational fitness of the agreed version-keyed smoke coverage after the two defects are fixed — loopback correctness evidence does not itself establish suitability for the intended deployed endpoint (`brief.md:20`; `docs/design/architecture/05-building-block-view.md:307`). |

Source paths above and below resolve under `$PDCA_TARGET`; evidence paths resolve in this review directory. The supplied target matches `patch.diff`: reverse-application checks succeeded before and after the independent stash/restore run. No production or submitted test changes were made by this review.

1. **Preflight accepts a protocol violation and can report PASS.** `crates/validate/src/smoke.rs:257` takes a successfully parsed page, checks entries and continuation, then selects the version and proceeds to writes at `:298`. It never judges the page's status. The client's page reader permits a parsed listing on a 2xx response, so parser success does not prove the matrix-required 200. A recording relay changed only the real gateway's initial empty listing status to 201. The real binary subsequently issued **52 mutating requests and exited 0**, reporting four successful sweeps (`reviewer-probes.log:327`). Require the selected profile's listing-status contract before any subsequent request or write, and retain its fatal result. Add a preflight-status regression; the existing status tests intentionally match only `max-keys=2`, excluding this `max-keys=1` request (`crates/validate/tests/smoke_loopback.rs:1780`).

2. **Pagination loses already conclusive oracle failures.** `crates/validate/src/smoke/observe.rs:261` accumulates entries and `:267` follows a 200 page's continuation without checking those entries against what was written. If the next page fails, `:253` returns only that later failure. `Smoke::listing` has no expected-entry input (`crates/validate/src/smoke.rs:518`), so the matrix only sees the combined listing if pagination finishes. A first page containing an unexpected key, a duplicate key, or a wrong size already contradicts the oracle; later pages cannot repair those facts (`crates/validate/src/matrix.rs:1340`). Four real-binary relay cases exercised all three corruptions on v2 and an unexpected key on v1, followed by a cut second page. **Each requested two pages and exited 3/INCONCLUSIVE**, losing the earlier oracle failure (`reviewer-probes.log:3`, `:84`, `:166`, `:245`). Check conclusive entry contradictions before following a continuation and preserve fatal evidence. Missing expected keys alone must remain undecided until the listing ends.

The counterexamples use a scratch copy of the submitted gateway/recording-relay harness with five appended tests, driving the unchanged patched binary. All five fail assertions requiring FAIL/exit 4. Reproduce them, after building the binary, with `TMPDIR="$PWD/pdca-reviewer-939-tmp" ./pdca-reviewer-939-probes/reviewer_cases reviewer_ --nocapture`; their source is `pdca-reviewer-939-probes/reviewer_cases.rs:2684`. These are fault injections against the real in-process Wyrd gateway, not code-read claims.

The independent verification supports the submitted regression but does not discharge these counterexamples:

- **Red→green reproduced:** `cargo +stable test --offline --locked --manifest-path "$PDCA_TARGET/Cargo.toml" -p wyrd-validate --test smoke_loopback`, with build output and temporary files confined to this review directory. The local compiler was Rust 1.96.1; the repository pins 1.96.0. Production was stashed, the new integration test retained, and production restored in a `finally` block. Results were 29 assertion failures, then 29 passes (`reviewer-red.log:730`; `reviewer-restored-green.log:39`). The target's stash is empty and its original patch remains intact.
- **Additional checks passed:** 10 library tests, including the PUT/DELETE deadline-head cases, and 21 unchanged CLI tests (`reviewer-supplemental.log:17`, `:44`); pinned-toolchain formatting; `git diff --check`; the actual `typos` executable; documentation lint; and rendering all 101 pages with a successful link audit (`reviewer-docs-lint.log:1`; `reviewer-docs-render.log:2`). The brief's `typos` and docs-renderer dependencies were exercised, not shimmed or deferred.
- **Frozen full CI: PASS on its recorded evidence.** Its captured commands include clippy, build, tests, dependency audits, conformance, statics, and DST; all 229 test-result summaries are successful, ending in `xtask ci: all checks passed` (`gate-logs/C4-ci.log:4787`). The TiKV/server feature check also contains actual compilation output and successful completion (`gate-logs/host-tikv.log:211`). These instance-scoped full gates were adjudicated from their logs, not claimed as independently rerun.
- **Diff coverage: unmeasured, with a remote-base caveat.** The log stops because the patch does not apply to `origin/main` (`gate-logs/C4-diff-cov.log:10`). It provides no coverage percentage or evidence of a patch compilation defect. The supplied disposable target builds and passes the submitted tests.
- **Mutation testing: recorded FAIL, not a new blanket defect.** The log reports 165 mutants: 14 missed, 104 caught, 41 unviable, and six timeouts (`gate-logs/C5-mutants.log:33`). Diagnostic interceptor-name changes and equivalent observation representations are not independently proven bugs. The two actionable defects above rest on executed counterexamples, not the mutant count. The 47-minute campaign was not repeated.
- **Contribution artifact audit: N/A.** The gate explicitly defers `pr-description.md` auditing to publish because that artifact is not drafted at Check (`gate-logs/T4-contribution.log:10`). No human clearance is requested for this normal deferral. The batch review's duplicate preflight entries count as one defect; neither distinct finding has a tracked-issue deferral in the supplied evidence.

The prior-art check covered affected paths and rejected work. The brief records the earlier search of `crates/validate/` and `docs/design/architecture/05-building-block-view.md` across merged and closed-unmerged PRs (`brief.md:229`), and its iteration carry-forwards record the rejected approaches. I refreshed merged history for both paths since that search: it shows the response reader, matrix, and client-read prerequisites, with no competing smoke implementation. The connected GitHub search for closed-unmerged PRs since 2026-10-22 returned none; query and path-history results are saved in `reviewer-prior-art.json`. The accepted deployment assumptions and tracked scope exclusions remain settled. The new guards are ownership/version checks required by the brief, not capability probes hiding an eager load-time cause; the C5 symptom-guard trigger does not apply.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #939 `smoke` (iteration 3)

Inputs: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. Grounded on `$PDCA_TARGET`
(patch applied). I re-ran two attacks for real: I copied the target into a scratch dir and added
two relay legs to a copy of `smoke_loopback.rs`, using its own `Relay`, gateway fixture and
`smoke()` helper. Each leg drives the real `wyrd-validate` binary. Both of the T4 review's
blocking findings reproduce. I found no way to make the run write, overwrite or delete anything
outside `<run-id>/` or outside the test's buckets.

## Refutations that landed

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:253`, `:261-273`, with
  `crates/validate/src/smoke.rs:518-539`: **proven listing corruption is lost to a later page's
  failure, so FAIL turns into INCONCLUSIVE.** The iteration-2 sign-off item (1)
  (`brief.md:309`) asked to "keep earlier fatal evidence when a later page fails". The patch
  keeps a page's *status*, but not the *entries* of earlier pages. `Pages::add` follows a 200
  page's token without comparing its entries with `expected` (`:267`). On a later page's
  `Err(cause)` it returns `no_result(cause)` and throws away `self.entries` (`:253`). The
  100-page cap does the same (`:268-273`). **Reproduced:** page 1 of the sweep's
  `ListObjectsV2` is answered 200 with `<IsTruncated>true</IsTruncated>`, a token, and one
  `<Contents>` for `adv-foreign-then-cut/aa-not-written-by-this-run` (size 3), a key the run
  never wrote. Page 2 is cut after 18 of 1000 bytes. Result: `exit=Some(3)`, 2 listing
  requests sent, `smoke INCONCLUSIVE — ListObjectsV2 not proved: the listing was cut off …`.
  No `oracle` is reported for the foreign key that page 1 already proved. The v1 listing goes
  through the same `Pages`, and so does an endless series of empty 200 pages after page 1
  (99 more requests, then INCONCLUSIVE). Fix without touching `matrix.rs`: give `Pages` the
  `expected` list. Once the entries so far contain a key that is not expected, a duplicate, or
  a wrong size, stop paging and hand the matrix those entries as the listing (its `listing()`
  check then reports `oracle`). Do the same on a later `Err`.
- NEEDS-HUMAN [impl] — `crates/validate/src/smoke.rs:257-258` (also `:292`, `:35`): **the
  occupied-prefix guard accepts any 2xx, and the run can then PASS.**
  `list_objects_v2_page` returns `Ok` for any 2xx that holds a listing. The guard looks only at
  `entries.first()` and `more`, never at the status, and then picks the profile from that
  page's `Server` header (`:292`). **Reproduced:** the relay forwards the guard listing
  (`max-keys=1`, `--bucket`) with its status rewritten to `201 Created` and passes everything
  else through. Result: `exit=Some(0)`, 65 mutating requests, `smoke PASS — every row proved
  over 5 sweeps in 1.015 s`. The `ListObjectsV2` row defines 200, and the module doc claims
  "Every answer is judged before the next request is sent" (`smoke.rs:35`; the docs paragraph
  makes the same claim). This answer was never judged. It does not break ownership: the
  listing was empty and the writes stayed under the prefix. But it is a PASS that the run's
  own answers contradict. Fix: stop the run unless the guard page's status is 200. The
  simplest form is to classify it as a `ListObjectsV2` exercise and stop on `Fatal`. The
  absence check (`smoke.rs:387-395`) already refuses every 2xx, so that path is fine.

## Attempted, could not refute

- **Ownership (§15).** I traced every mutating request:
  - Keys are recorded before the request that could create them (`smoke.rs:548`, `:637`).
  - A key is forgotten only on a `HEAD` 404 with no body (`smoke.rs:657-661`, `:719-722`).
  - Deletes name only recorded keys (`smoke.rs:503-510`).
  - Bucket probes name only the `~` name (`smoke.rs:919-924`), after the absence check.

  `absence()` (`smoke.rs:830-866`) agrees with `matrix.rs:1413-1447` (`follow_up`) on every
  body/status pair the client can produce. I found no input that makes the run forget a key it
  has not proved absent, or touch a key outside `<run-id>/`.
- **Stop at first fatal / preserve.**
  - A fatal delete answer gets no follow-up (`smoke.rs:711-714`).
  - Follow-ups stop at the first key not proved absent (`:724-726`).
  - Integrity stops the run before the next request (`judge` → `?`).

  The tests check the stopping point from the relay's own record (`assert_last`,
  `assert_stopped_and_preserved`, `smoke_loopback.rs:1226-1318`).
- **Evidence.** `smoke_loopback.rs:396` drives `env!("CARGO_BIN_EXE_wyrd-validate")`. The exit
  codes are local constants (`:110-113`), so the red leg compiles. (A) checks each wire form
  against the relay's record and the gateway's own answers (`:1390-1508`), not against the
  summary. C4-verify's 29 reds are all "the base exits 3". That proves the file is not vacuous
  against the base, but not which leg guards which defect. The brief puts that in
  `build-notes.md`'s list of demonstrated reds, which was withheld from me.
- **C5 survivors (14).** All are equivalent mutants or cannot be reached through the real
  client:
  - `smoke.rs:852-853`, `:870-872`: a HEAD's stray bytes arrive as `Body::Unreadable`, never
    `Bytes` or `Cut`. `d_a_probe_key_head_answered_a_malformed_404_is_protocol` confirms the
    `Unreadable` arm.
  - `smoke.rs:1032`: the sweep loop only ends at `elapsed >= duration`, or on a stop that has
    already set a fatal, a halt or an unproved row.
  - `smoke.rs:878`: needs an `ETag` equal to `OTHER_TAG`.
  - `observe.rs:41`: `Body::Empty` and `Bytes([])` are read the same everywhere.
  - `s3.rs:704`: the interceptor's name only.

  I would not route any of these back to Do.
- **Arguments.** `args.rs:195-219` checks the duration's units, overflow (`checked_mul`), zero,
  sign and multi-byte last characters. `--workers` refuses `+` and zero. `--server-version` is
  checked by the matrix's grammar before any connection. The `--bucket` equal to the probe
  name exits 2 with no connection (`smoke.rs:132-141`).

## Notes (not refutations)

- `crates/validate/tests/smoke_loopback.rs:2608-2632`: how strong the memory leg is depends on
  the sweep rate. It needs more than about 10 sweeps between its two samples (4 MiB threshold,
  about 0.4 MiB a sweep, 4.5 s window), so at least about 2.2 sweeps/s. Nothing asserts the
  sweep count in that window. I measured about 5 sweeps/s with two tests running at once. On a
  loaded runner, a build that keeps every sweep could pass this leg. One fix is to assert a
  minimum number of sweeps, or growth per sweep. Low priority.
- C4-diff-cov's red ("patch.diff does not apply on origin/main") comes from the setup, not the
  patch: the brief's base is the integration line, not `main` (`brief.md:164-171`). It is not
  evidence against the patch.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke.rs:258`: The occupied-prefix guard accepts an empty listing without checking its response status. The page reader accepts any 2xx with a valid listing document, so changing only the initial `max-keys=1` response to `201 Created` (keeping its empty listing and valid Server header) allows writes and an eventual PASS, despite the matrix requiring 200. Validate this response against the selected profile before proceeding, and preserve a protocol failure in the report. Add a relay case asserting FAIL and no subsequent request; the existing 201 tests target only sweep listings (`crates/validate/tests/smoke_loopback.rs:1783`), excluding this guard.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:267`: Pagination checks status before continuing, but defers checking entries until the entire listing finishes. A complete 200 page marked `IsTruncated=true` can already contain an unexpected key, duplicate, or wrong size; the runner nevertheless requests another page. If that request fails or pagination reaches its limit, the accumulated entries are discarded (`crates/validate/src/smoke/observe.rs:253`), replacing proven oracle failure with INCONCLUSIVE. Check each page against the expected keys and sizes, including duplicates across pages, before following its continuation; defer only missing-key checks until the final page. Cover both listing forms with an invalid first page followed by a cut response, asserting oracle FAIL, no continuation request, and preserved objects.

No additional reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no build or test rerun was performed.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Preserve conclusive listing failures before proceeding — independently reproduced false PASS after preflight 201 and lost oracle failures after a later cut mean the validator still misreports observed defects (`crates/validate/src/smoke.rs:258`; `crates/validate/src/smoke/observe.rs:253`, `:267`).
- [ ] T5 Judgment — Add regressions for preflight status and corrupted entries before pagination failure — the current green suite excludes the preflight from listing-status tests and misses all five reviewer counterexamples (`crates/validate/tests/smoke_loopback.rs:1778`; `reviewer-probes.log:398`).
- [ ] Validation — fitness-to-purpose — Confirm operational fitness of the agreed version-keyed smoke coverage after the two defects are fixed — loopback correctness evidence does not itself establish suitability for the intended deployed endpoint (`brief.md:20`; `docs/design/architecture/05-building-block-view.md:307`).
- [ ] `crates/validate/src/smoke/observe.rs:253`, `:261-273`, with `crates/validate/src/smoke.rs:518-539`: **proven listing corruption is lost to a later page's failure, so FAIL turns into INCONCLUSIVE.** The iteration-2 sign-off item (1) (`brief.md:309`) asked to "keep earlier fatal evidence when a later page fails". The patch keeps a page's *status*, but not the *entries* of earlier pages. `Pages::add` follows a 200 page's token without comparing its entries with `expected` (`:267`). On a later page's `Err(cause)` it returns `no_result(cause)` and throws away `self.entries` (`:253`). The 100-page cap does the same (`:268-273`). **Reproduced:** page 1 of the sweep's `ListObjectsV2` is answered 200 with `<IsTruncated>true</IsTruncated>`, a token, and one `<Contents>` for `adv-foreign-then-cut/aa-not-written-by-this-run` (size 3), a key the run never wrote. Page 2 is cut after 18 of 1000 bytes. Result: `exit=Some(3)`, 2 listing requests sent, `smoke INCONCLUSIVE — ListObjectsV2 not proved: the listing was cut off …`. No `oracle` is reported for the foreign key that page 1 already proved. The v1 listing goes through the same `Pages`, and so does an endless series of empty 200 pages after page 1 (99 more requests, then INCONCLUSIVE). Fix without touching `matrix.rs`: give `Pages` the `expected` list. Once the entries so far contain a key that is not expected, a duplicate, or a wrong size, stop paging and hand the matrix those entries as the listing (its `listing()` check then reports `oracle`). Do the same on a later `Err`.
- [ ] `crates/validate/src/smoke.rs:257-258` (also `:292`, `:35`): **the occupied-prefix guard accepts any 2xx, and the run can then PASS.** `list_objects_v2_page` returns `Ok` for any 2xx that holds a listing. The guard looks only at `entries.first()` and `more`, never at the status, and then picks the profile from that page's `Server` header (`:292`). **Reproduced:** the relay forwards the guard listing (`max-keys=1`, `--bucket`) with its status rewritten to `201 Created` and passes everything else through. Result: `exit=Some(0)`, 65 mutating requests, `smoke PASS — every row proved over 5 sweeps in 1.015 s`. The `ListObjectsV2` row defines 200, and the module doc claims "Every answer is judged before the next request is sent" (`smoke.rs:35`; the docs paragraph makes the same claim). This answer was never judged. It does not break ownership: the listing was empty and the writes stayed under the prefix. But it is a PASS that the run's own answers contradict. Fix: stop the run unless the guard page's status is 200. The simplest form is to classify it as a `ListObjectsV2` exercise and stop on `Fatal`. The absence check (`smoke.rs:387-395`) already refuses every 2xx, so that path is fine.
- [ ] `crates/validate/src/smoke.rs:258`: The occupied-prefix guard accepts an empty listing without checking its response status. The page reader accepts any 2xx with a valid listing document, so changing only the initial `max-keys=1` response to `201 Created` (keeping its empty listing and valid Server header) allows writes and an eventual PASS, despite the matrix requiring 200. Validate this response against the selected profile before proceeding, and preserve a protocol failure in the report. Add a relay case asserting FAIL and no subsequent request; the existing 201 tests target only sweep listings (`crates/validate/tests/smoke_loopback.rs:1783`), excluding this guard.
- [ ] `crates/validate/src/smoke/observe.rs:267`: Pagination checks status before continuing, but defers checking entries until the entire listing finishes. A complete 200 page marked `IsTruncated=true` can already contain an unexpected key, duplicate, or wrong size; the runner nevertheless requests another page. If that request fails or pagination reaches its limit, the accumulated entries are discarded (`crates/validate/src/smoke/observe.rs:253`), replacing proven oracle failure with INCONCLUSIVE. Check each page against the expected keys and sizes, including duplicates across pages, before following its continuation; defer only missing-key checks until the final page. Cover both listing forms with an invalid first page followed by a cut response, asserting oracle FAIL, no continuation request, and preserved objects.
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- [x] **The unconditional bucket-safety claim lacks its stated proof.** `brief.md:108-109,216-221` says invalid names mean buckets “cannot exist” and therefore need no assumption. On the target, existence is determined by a metadata marker (`crates/server/src/lib.rs:746-758`), whose key accepts an arbitrary name (`crates/core/src/metadata.rs:48-53`); the cited fixture seeds those markers without name validation (`crates/server/tests/s3_list_objects.rs:82-87`). S3 naming rules alone therefore do not establish absence in this target's storage. Current bucket mutations are refused (`crates/gateway-s3/src/lib.rs:1805-1815`), so this is a hole in the promised protection against unexpectedly implemented verbs, not a claim that today's gateway deletes buckets. Revise the invariant to state the endpoint-conformance assumption, or specify an enforceable safety mechanism. The relay's fabricated 2xx in `brief.md:67-73` does not prove safety when a server actually performs the mutation.
- [x] **The required-operation coverage criterion can pass with operations omitted.** `brief.md:27-30` requires the relay to observe every *unsupported* request, but checks *required* coverage through the summary. For example, an implementation can omit single-object `DeleteObject`, use bulk deletion for cleanup, and still satisfy the listed storage and fault assertions while printing a pass for that row. Ranged GET and v1 listing have the same coverage gap. The cited plan of record explicitly requires these surfaces (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:205-210`), and requires comparing range bytes (`:407`), whereas the byte-corruption leg only targets whole-object GET (`brief.md:44-50`). Require recorded requests for each required row/variant and observable result assertions; add a range-only corruption leg if range integrity is claimed.
- [x] **The combined bucket-fault leg can leave one destructive probe untested.** `brief.md:67-73` makes both `CreateBucket` and `DeleteBucket` return 2xx in the same described run and checks “every recorded name,” without requiring both requests to be observed. But `unexpected-support` is fatal in the cited taxonomy (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:491`): whichever probe runs first ends the run, leaving the other's safety path unexercised. Split this into independent runs that inject success into one verb at a time, explicitly assert that the targeted verb reached the relay, and verify its name and retained state. This also makes the required bucket-probe red (`brief.md:159-161`) demonstrate both paths.
- [ ] size backstop — this slice is behaving oversized: patch is 231 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Ownership safety held again (adversary could not write outside the run); converging (8 -> 0 -> 3 blocking, the 3 reduce to 2 defects). Fix exactly these two, no other scope change; do not edit matrix.rs or capability_matrix.rs. Do NOT re-split. (1) The occupied-prefix guard listing (smoke.rs:257-258) must have its status judged as a ListObjectsV2 exercise before any further request: a 201 (or any non-200) there is FAIL `protocol`, no subsequent request, never PASS. Add a relay leg rewriting only the max-keys=1 guard listing to 201 -> exit 4, no request after it. (2) Give Pages (observe.rs:253, :261-273) the expected list. Before following a continuation token, and on a later page's Err or at the page cap, an unexpected key, a duplicate (across pages too) or a wrong size already seen ends paging and goes to the matrix as the listing -> FAIL `oracle`. Missing expected keys alone stay undecided until the last page. Add relay legs for v2 (unexpected key, duplicate, wrong size) and v1 (unexpected key), each with a cut page 2: exit 4 naming `oracle`, no continuation request, objects left in place (reviewer-probes.log / pdca-reviewer-939-probes/reviewer_cases.rs:2684 reproduce them).
- By / date: Eduard Ralph / 2026-10-30

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
