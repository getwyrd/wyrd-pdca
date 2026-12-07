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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (23 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 145 mutants tested in 37m: 12 missed, 91 caught, 38 unviable, 4 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.99s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #939’s version-keyed smoke validator and ownership safeguards: one implementation defect remains despite independently reproduced red→green verification.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required wire forms, fault outcomes, ownership assumptions, and exclusions give this first smoke scenario falsifiable acceptance criteria; `brief.md:23`, `brief.md:126`, `brief.md:172`. |
| C2 Reproduction (red pre-fix) | PASS | Reverting production while retaining the new test compiled successfully and produced 23 assertion failures, including exit 3 versus expected 0/4; `reviewer-red.log:496`, `reviewer-red.log:548`, `target/crates/validate/tests/smoke_loopback.rs:1298`. |
| C3 Change | PASS | The changes stay within the runner, observation mapping, CLI, and documentation scope; the matrix, gateway, existing CLI tests, and dependency entries remain unchanged; `target/crates/validate/src/lib.rs:185`, `target/docs/design/architecture/05-building-block-view.md:299`, `brief.md:172`. |
| C4 Verification (red→green) | PASS | Independent restoration passed all 23 smoke and 21 unchanged CLI tests; frozen CI also passed, while diff coverage remains unmeasured because its origin/main base rejected the patch; `reviewer-restored-green.log:29`, `reviewer-restored-green.log:58`, `gate-logs/C4-ci.log:4781`, `gate-logs/C4-diff-cov.log:10`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Preserve fatal evidence before continuing a listing — a 201 page followed by a truncated 200 page incorrectly produces INCONCLUSIVE instead of protocol FAIL; `target/crates/validate/src/smoke.rs:481`, `target/crates/validate/src/smoke/observe.rs:223`, `reviewer-listing-probe.log:71`, `reviewer-listing-probe.log:197`. |
| T1 Structure | PASS | The scenario uses the existing client and matrix seams without introducing a production dependency on Wyrd internals; response translation is separate from orchestration; `target/crates/validate/src/smoke.rs:62`, `target/crates/validate/src/smoke/observe.rs:13`, `gate-logs/C4-ci.log:26`. |
| T2 Shape | PASS | CLI parsing rejects malformed durations/workers/version selections and exposes the new behavior in living documentation; formatting and clippy passed independently; `target/crates/validate/src/args.rs:314`, `target/crates/validate/tests/smoke_loopback.rs:2384`, `target/docs/design/architecture/05-building-block-view.md:299`. |
| T3 Runtime | PASS | Resource checks support bounded retained sweep state and GET buffering, and the duration lifecycle explicitly uses the client's monotonic clock; the flood and resident-memory regressions passed; `target/crates/validate/src/smoke.rs:315`, `target/crates/validate/src/smoke.rs:734`, `target/crates/validate/src/smoke/observe.rs:163`, `target/crates/validate/tests/smoke_loopback.rs:2356`. |
| T4 Contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish, as the deferred gate states; `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | The one-worker, small-object scope and explicit ownership preconditions match the agreed slice; tracked deferrals are retained, and the concrete remaining defect is routed through C5; `brief.md:181`, `target/crates/validate/src/smoke.rs:11`, `target/crates/validate/src/smoke.rs:72`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept exclusive use of the run prefix and no concurrent creation of the probe bucket as deployment preconditions — startup listings cannot enforce either promise throughout a run; `target/crates/validate/src/smoke.rs:11`, `target/crates/validate/src/smoke.rs:18`, `target/docs/design/architecture/05-building-block-view.md:299`. |

**One actionable finding: a later listing failure erases an earlier fatal status (P2).** Smoke waits for the client's complete paginated listing before judging it (`target/crates/validate/src/smoke.rs:481`). The client accepts a parseable 2xx page and follows its continuation; if a later page fails, it returns only that page's cause (`target/crates/validate/src/s3/verbs.rs:314`). The new observation adapter then forwards only that final cause (`target/crates/validate/src/smoke/observe.rs:223`). Consequently, the protocol violation already established by a 201 page disappears when the next page is cut. This contradicts the matrix's required status 200 and the scenario's stop-at-first-fatal contract (`target/crates/validate/src/matrix.rs:1127`, `target/crates/validate/src/smoke.rs:34`).

The independent reproduction drives the restored real binary against a local fault endpoint. All object operations preceding the listing pass. The first sweep listing returns a complete 201 page with a continuation token; the second returns a 200 head declaring 1,000 bytes, sends only 18, and closes. The observed result is exit 3, no fatal entry, and a continuation request after the 201 (`reviewer-listing-probe.log:1`, `reviewer-listing-probe.log:49`, `reviewer-listing-probe.log:194`). All four written keys remain reported, so this reproduction demonstrates lost failure evidence and an extra request, not foreign-data deletion. A control changing only the second page to a complete response exits 4 with `protocol on ListObjectsV2: answered 201; the row defines 200` (`reviewer-listing-control.log:49`).

From this review directory, reproduce with `python3 reviewer-listing-probe.py`; run the control with `python3 reviewer-listing-probe.py --whole-second`. Both use `target/target/debug/wyrd-validate` built during verification. Judge each page's fatal evidence before following its continuation, preserve earlier evidence across subsequent failures, and add a relay regression asserting protocol FAIL and no next request after the 201. Apply the same discipline to both listing forms; the executable reproduction here covers v2.

**Verification supports the supplied acceptance cases, with the following explicit limits.** The disposable target is readable and matches the patch: reverse application checks successfully after restoring the stash. No production or test source was edited by the reviewer. The independent sequence was green, production-only stash with tests retained, 23 assertion failures, stash restoration, then 23 smoke plus 21 CLI passes. `cargo fmt --all -- --check`, `cargo clippy --locked --offline -p wyrd-validate --all-targets -- -D warnings`, `typos`, docs lint, and docs render/link audit all passed. The named external dependencies were actually exercised; the renderer produced 101 pages (`reviewer-docs-render.log:2`).

- Full workspace CI and TiKV-feature checks are assessed from their frozen logs, not claimed as independent full reruns: `gate-logs/C4-ci.log:4781`, `gate-logs/host-tikv.log:112`, `gate-logs/host-tikv.log:211`. Their instance-scoped wrappers are not target files.
- The frozen red→green gate agrees with the independent result (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:559`).
- Diff coverage was not measured: the gate applied against `origin/main`, whereas this dependent bundle's supplied base builds and passes its tests. This is a base-state caveat, not a verification defect (`gate-logs/C4-diff-cov.log:10`).
- Mutation testing is not green: the log records 12 missed, 91 caught, 38 unviable, and 4 timed-out mutants (`gate-logs/C5-mutants.log:29`). Survivors were inspected against the target; the listing-status survivor at `target/crates/validate/src/smoke/observe.rs:211` prompted the concrete adversarial reproduction above. A surviving mutant alone is not asserted as a production defect.
- The batch-review log reports zero blocking findings but contains no individual review reasoning; it does not override the independently reproduced finding (`gate-logs/T4-batch-review.log:10`). The contribution gate remains N/A until publish.

**Prior art was checked by affected path.** GitHub history queries returned 14 commits affecting `crates/validate/` and 46 affecting `docs/design/architecture/05-building-block-view.md`, including the matrix and client prerequisites (`reviewer-prior-art-validate.tsv:1`, `reviewer-prior-art-docs.tsv:1`). Of 442 closed PRs, 19 were unmerged; their complete changed-file lists were checked, and none touched either affected surface (`reviewer-prior-art-closed.json:1`). The rejected scenario's carry-forward requirements are explicit in `brief.md:294`; the current tests exercise malformed absence replies, fatal-delete stopping, memory limits, and INCONCLUSIVE after the duration. No tracked deferral is reopened. No INTEGRATION.md was present in the supplied target or bundle to supply additional human-only items.

The standing rubric was applied to clocks, dependency direction, protocol evidence, ownership, test fidelity, and documentation currency. The capability probes here are the feature under review, not guards concealing an eager capability-dependent side effect; the C5 symptom-guard trigger adds no separate root-cause question. Fitness sign-off remains a human decision about the stated deployment assumptions and the intentionally limited smoke scope.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #939 (smoke scenario)

I did not rebuild. The frozen gate logs already decide the questions below: `gate-logs/C4-verify.log` for red→green and `gate-logs/C5-mutants.log` for how strong the tests are. Every `path:line` points at `$PDCA_TARGET`. The production fix held up against every attack I tried. What did land are gaps in the tests: code paths the carry-forward asked for that no test can turn red.

## Refutations that landed (test strength)

- NEEDS-HUMAN [impl] — **The probe-key `oracle` path is untested.** At `crates/validate/src/smoke.rs:631`, a probe key whose `HEAD` answers 2xx should FAIL with `oracle`. In `C5-mutants.log` the mutant that replaces this guard with `false` survives. Under that mutant the same answer falls through to `self.stop(..)` at `smoke.rs:643` and the run exits 3 (INCONCLUSIVE) instead of 4 (FAIL), and all 23 legs still pass. Failing case: the gateway refuses `CopyObject` as declared, but `HEAD <run-id>/s1/probe-CopyObject` answers `200`. That is a server that wrote a key it said it refused, and the run would call it INCONCLUSIVE. `d_a_malformed_404_never_proves_a_probe_key_absent` (`crates/validate/tests/smoke_loopback.rs:1966-1999`) covers only the malformed-404 branch. Fix: add a relay leg that forwards everything, answers that `HEAD` with `200`, and asserts exit 4, `fatal: oracle on CopyObject`, the `HEAD` as the last request, and the key listed as left in place.
- NEEDS-HUMAN [impl] — **The GET read cap (carry-forward item 3) is never tested past the first piece of a body.** In `C5-mutants.log`, `crates/validate/src/smoke/observe.rs:168` (`keep - held.len()` → `keep + held.len()`) and `smoke.rs:556` (`last - first + 1` → `last + first + 1`) both survive. The reason is that the flood leg (`smoke_loopback.rs:1698-1701`) triggers on the *first* whole GET, and the first object is always the 0-byte one: the size classes are sorted with `0` first (`crates/validate/src/sizes.rs:359-392`). So `keep = 1`, the very first piece reaches the cap, and the `room` arithmetic for any later piece never runs. Failing case: under the `+` mutant, a correctly framed 64 MiB answer to the **64 KiB** object's whole GET, or to any ranged GET, is read to its end, and no test goes red. The memory bound the module docs promise (`smoke.rs:44-48`, `observe.rs:146-150`) has a test only for the empty object. Fix: trigger the flood on the 64 KiB object's whole GET and on a `206`, so the cap has to hold across several pieces, and keep the `!relay.delivered(..)` assertion.
- NEEDS-HUMAN [impl] — **No test covers a listing answered with a 2xx other than 200.** At `crates/validate/src/smoke/observe.rs:211`, the mutant `!=` → `==` survives, so `observe::listing` could report every parsed listing as `200`. Failing case under the mutant: the relay rewrites one `ListObjectsV2` page's status line to `203` and keeps the body; the run would PASS where the row requires 200 (`matrix.rs:1127`). Low severity, but this is new code in this diff. Fix: one relay leg that expects `fatal: protocol on ListObjectsV2`.

## Claims I think are overstated

- **C4-verify's "23 test(s) ran red" shows the binary changed, not that each leg can catch its own defect.** Every leg fails at its first exit-status assertion because the base binary never sends a request (`C4-verify.log:47`, `left: Some(3) right: Some(4)`). Whether each leg can catch its specific defect rests on the 13 demonstrated reds in `build-notes.md`, which I was not given, and on the C5 log. The C5 log still lists 12 survivors. Three matter (the findings above). The rest are equivalent or cosmetic:
  - `smoke.rs:553`: the range still lies inside the object.
  - `smoke.rs:818`: any other tag works.
  - `smoke.rs:972`: unreachable. The sweep loop at `smoke.rs:323` stops early only on a stopped exercise, and that always records a halt, a fatal or an unproved row first.
  - `observe.rs:41`: no 2xx HEAD or probe answer this run judges depends on that guard.
  - `s3.rs:704`: interceptor name only.
- **C4-diff-cov measured nothing**: the patch does not apply on `origin/main`. The brief's Ordering note expects this, because #744 and #853 are not on `main` yet. It is not a refutation, but no coverage claim stands on it.
- NEEDS-HUMAN [human] — **The same bad `HEAD` answer gets two different verdicts.** After a delete, a follow-up `HEAD` answered `500`, or `404` with bytes after its head, is `protocol` (FAIL) through the matrix (`crates/validate/src/matrix.rs:1430-1433`; the test asserts it at `smoke_loopback.rs:1919`). After a probe, the same answer stops the run INCONCLUSIVE (`smoke.rs:643-647`; the test locks this in at `smoke_loopback.rs:1981`). This is safe: it claims less, and the key stays listed. But proposal 0017 §7 makes `protocol` fatal, and no matrix row covers a probe key's `HEAD`, so this is a classification call. Decide whether exit 3 is the intended answer here.
- Note only, no action: `proves_absent` (`smoke.rs:790-795`) is a hand-written copy of the matrix's follow-up rule (`matrix.rs:1413-1447`), not a call to it. The carry-forward asked for "the matrix's own follow-up judgment". Today the copy is stricter (it accepts only `Body::Empty`), so it cannot forget a key the matrix would not. It will not follow the matrix if that rule changes. The no-edit rule on `matrix.rs` explains why it was written this way.

## Attacks I tried and could not make work

- **Writing outside the run.** Every PUT, probe key and delete targets a key recorded beforehand under `<run-id>/s<n>/` (`smoke.rs:519`, `:608`, `:501-508`). Bucket probes name only the `~` name (`smoke.rs:859-864`), after the absence check (`smoke.rs:298`). A hostile `--run-id` cannot inject `<Key>` entries into the bulk delete, because the SDK builds and escapes that XML (`crates/validate/src/s3/verbs.rs:413-421`).
- **Forgetting a key without proof.** The `<DeleteResult>` never forgets a key. A key is forgotten only on a `HEAD` answered 404 with an empty body (`smoke.rs:694-697`, `:626-628`). A partial delete leaves extra keys listed. That under-reports ownership, which §15 allows.
- **Sending a request after a fatal answer.** A delete's own answer is judged before any `HEAD` (`smoke.rs:686-689`). Follow-up `HEAD`s stop at the first one that does not prove absence (`:699-701`). The sweep loop stops on `Err` (`:323`).
- **The guards.** A truncated prefix page with no continuation token is an error, so the run ends INCONCLUSIVE; `more` means the run is refused (`smoke.rs:277-286`). A 2xx carrying `<Error>NoSuchBucket` lands on `(200, Error)` and is refused (`smoke.rs:401-417`). A repeated or non-UTF-8 `Server` header ends the run INCONCLUSIVE before any write (`smoke.rs:342-358`).
- **The report.** "left in place: nothing" cannot appear after a `CreateBucket` 2xx, because probes run before deletes in every sweep, so the record is never empty at that point. FAIL outranks INCONCLUSIVE (`smoke.rs:1036-1044`).
- **Arguments.** `--duration` rejects `+`, zero and overflow (`crates/validate/src/args.rs:315-338`). `--workers` other than 1 ends INCONCLUSIVE after the echo, with no connection opened (`smoke.rs:119-127`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **[P2] Preserve a recorded response head when PUT/DELETE times out.** `crates/validate/src/smoke/observe.rs:97` converts `S3Error::Timeout` to `NoAnswer` even when its `head` argument is populated. For example, a PUT or single-object DELETE can receive HTTP 500 with `Content-Length: 100`, then stall without sending the body. `HeadSeen` records the 500, but the SDK's operation timeout becomes `S3Error::Timeout` (`crates/validate/src/s3.rs:411`), and this new adapter discards the already-fatal status. Smoke reports INCONCLUSIVE instead of `protocol` FAIL. Preserve the captured head with an incomplete-body observation for post-head timeouts, and add a regression for this response sequence.

- NEEDS-HUMAN [impl] — **[P2] Judge listing-page statuses before following pagination.** `crates/validate/src/smoke.rs:483` awaits the entire paginated listing before judging it, and `crates/validate/src/smoke/observe.rs:223` observes only the failing page when pagination returns an error. A first page with HTTP 201, a valid truncated listing, and a continuation token is accepted by the client; if the next page disconnects before returning a head, the earlier 201 is lost and smoke reports INCONCLUSIVE. The matrix requires HTTP 200, so the first page already proves a protocol failure and should stop further requests. This affects both listing versions. Check each page's status before continuing and preserve earlier evidence on later failures; add a relay regression asserting FAIL and no continuation request after the 201.

No separate reuse, simplification, or efficiency finding. Review used target-source inspection and frozen gate evidence; no builds were rerun.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Preserve fatal evidence before continuing a listing — a 201 page followed by a truncated 200 page incorrectly produces INCONCLUSIVE instead of protocol FAIL; `target/crates/validate/src/smoke.rs:481`, `target/crates/validate/src/smoke/observe.rs:223`, `reviewer-listing-probe.log:71`, `reviewer-listing-probe.log:197`.
- [x] Validation — fitness-to-purpose — Accept exclusive use of the run prefix and no concurrent creation of the probe bucket as deployment preconditions — startup listings cannot enforce either promise throughout a run; `target/crates/validate/src/smoke.rs:11`, `target/crates/validate/src/smoke.rs:18`, `target/docs/design/architecture/05-building-block-view.md:299`.
- [ ] **The probe-key `oracle` path is untested.** At `crates/validate/src/smoke.rs:631`, a probe key whose `HEAD` answers 2xx should FAIL with `oracle`. In `C5-mutants.log` the mutant that replaces this guard with `false` survives. Under that mutant the same answer falls through to `self.stop(..)` at `smoke.rs:643` and the run exits 3 (INCONCLUSIVE) instead of 4 (FAIL), and all 23 legs still pass. Failing case: the gateway refuses `CopyObject` as declared, but `HEAD <run-id>/s1/probe-CopyObject` answers `200`. That is a server that wrote a key it said it refused, and the run would call it INCONCLUSIVE. `d_a_malformed_404_never_proves_a_probe_key_absent` (`crates/validate/tests/smoke_loopback.rs:1966-1999`) covers only the malformed-404 branch. Fix: add a relay leg that forwards everything, answers that `HEAD` with `200`, and asserts exit 4, `fatal: oracle on CopyObject`, the `HEAD` as the last request, and the key listed as left in place.
- [ ] **The GET read cap (carry-forward item 3) is never tested past the first piece of a body.** In `C5-mutants.log`, `crates/validate/src/smoke/observe.rs:168` (`keep - held.len()` → `keep + held.len()`) and `smoke.rs:556` (`last - first + 1` → `last + first + 1`) both survive. The reason is that the flood leg (`smoke_loopback.rs:1698-1701`) triggers on the *first* whole GET, and the first object is always the 0-byte one: the size classes are sorted with `0` first (`crates/validate/src/sizes.rs:359-392`). So `keep = 1`, the very first piece reaches the cap, and the `room` arithmetic for any later piece never runs. Failing case: under the `+` mutant, a correctly framed 64 MiB answer to the **64 KiB** object's whole GET, or to any ranged GET, is read to its end, and no test goes red. The memory bound the module docs promise (`smoke.rs:44-48`, `observe.rs:146-150`) has a test only for the empty object. Fix: trigger the flood on the 64 KiB object's whole GET and on a `206`, so the cap has to hold across several pieces, and keep the `!relay.delivered(..)` assertion.
- [ ] **No test covers a listing answered with a 2xx other than 200.** At `crates/validate/src/smoke/observe.rs:211`, the mutant `!=` → `==` survives, so `observe::listing` could report every parsed listing as `200`. Failing case under the mutant: the relay rewrites one `ListObjectsV2` page's status line to `203` and keeps the body; the run would PASS where the row requires 200 (`matrix.rs:1127`). Low severity, but this is new code in this diff. Fix: one relay leg that expects `fatal: protocol on ListObjectsV2`.
- [ ] **The same bad `HEAD` answer gets two different verdicts.** After a delete, a follow-up `HEAD` answered `500`, or `404` with bytes after its head, is `protocol` (FAIL) through the matrix (`crates/validate/src/matrix.rs:1430-1433`; the test asserts it at `smoke_loopback.rs:1919`). After a probe, the same answer stops the run INCONCLUSIVE (`smoke.rs:643-647`; the test locks this in at `smoke_loopback.rs:1981`). This is safe: it claims less, and the key stays listed. But proposal 0017 §7 makes `protocol` fatal, and no matrix row covers a probe key's `HEAD`, so this is a classification call. Decide whether exit 3 is the intended answer here.
- [ ] **[P2] Preserve a recorded response head when PUT/DELETE times out.** `crates/validate/src/smoke/observe.rs:97` converts `S3Error::Timeout` to `NoAnswer` even when its `head` argument is populated. For example, a PUT or single-object DELETE can receive HTTP 500 with `Content-Length: 100`, then stall without sending the body. `HeadSeen` records the 500, but the SDK's operation timeout becomes `S3Error::Timeout` (`crates/validate/src/s3.rs:411`), and this new adapter discards the already-fatal status. Smoke reports INCONCLUSIVE instead of `protocol` FAIL. Preserve the captured head with an incomplete-body observation for post-head timeouts, and add a regression for this response sequence.
- [ ] **[P2] Judge listing-page statuses before following pagination.** `crates/validate/src/smoke.rs:483` awaits the entire paginated listing before judging it, and `crates/validate/src/smoke/observe.rs:223` observes only the failing page when pagination returns an error. A first page with HTTP 201, a valid truncated listing, and a continuation token is accepted by the client; if the next page disconnects before returning a head, the earlier 201 is lost and smoke reports INCONCLUSIVE. The matrix requires HTTP 200, so the first page already proves a protocol failure and should stop further requests. This affects both listing versions. Check each page's status before continuing and preserve earlier evidence on later failures; add a relay regression asserting FAIL and no continuation request after the 201.
- [x] **The unconditional bucket-safety claim lacks its stated proof.** `brief.md:108-109,216-221` says invalid names mean buckets “cannot exist” and therefore need no assumption. On the target, existence is determined by a metadata marker (`crates/server/src/lib.rs:746-758`), whose key accepts an arbitrary name (`crates/core/src/metadata.rs:48-53`); the cited fixture seeds those markers without name validation (`crates/server/tests/s3_list_objects.rs:82-87`). S3 naming rules alone therefore do not establish absence in this target's storage. Current bucket mutations are refused (`crates/gateway-s3/src/lib.rs:1805-1815`), so this is a hole in the promised protection against unexpectedly implemented verbs, not a claim that today's gateway deletes buckets. Revise the invariant to state the endpoint-conformance assumption, or specify an enforceable safety mechanism. The relay's fabricated 2xx in `brief.md:67-73` does not prove safety when a server actually performs the mutation.
- [x] **The required-operation coverage criterion can pass with operations omitted.** `brief.md:27-30` requires the relay to observe every *unsupported* request, but checks *required* coverage through the summary. For example, an implementation can omit single-object `DeleteObject`, use bulk deletion for cleanup, and still satisfy the listed storage and fault assertions while printing a pass for that row. Ranged GET and v1 listing have the same coverage gap. The cited plan of record explicitly requires these surfaces (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:205-210`), and requires comparing range bytes (`:407`), whereas the byte-corruption leg only targets whole-object GET (`brief.md:44-50`). Require recorded requests for each required row/variant and observable result assertions; add a range-only corruption leg if range integrity is claimed.
- [x] **The combined bucket-fault leg can leave one destructive probe untested.** `brief.md:67-73` makes both `CreateBucket` and `DeleteBucket` return 2xx in the same described run and checks “every recorded name,” without requiring both requests to be observed. But `unexpected-support` is fatal in the cited taxonomy (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:491`): whichever probe runs first ends the run, leaving the other's safety path unexercised. Split this into independent runs that inject success into one verb at a time, explicitly assert that the targeted verb reached the relay, and verify its name and retained state. This also makes the required bucket-probe red (`brief.md:159-161`) demonstrate both paths.
- [x] size backstop — this slice is behaving oversized: patch is 205 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Ownership safety held this round (T4 0 blocking, adversary could not write outside the run); what remains is FAIL evidence lost to INCONCLUSIVE plus test gaps. Fix exactly these, no other scope change; do not edit matrix.rs or capability_matrix.rs: (1) Judge each listing page's status before following its continuation token, and keep earlier fatal evidence when a later page fails (smoke.rs:481/:483, observe.rs:223), for both ListObjectsV2 and v1. Relay leg: page 1 answered 201 with a continuation token, page 2 cut off -> FAIL `protocol on ListObjectsV2`, no continuation request after the 201 (reviewer-listing-probe.py reproduces it). (2) A PUT/DELETE whose head arrived and then timed out keeps that head (observe.rs:97): e.g. 500 + Content-Length 100 then stall -> FAIL `protocol`, not INCONCLUSIVE. Add that relay leg. (3) A probe key's follow-up HEAD answered 500 or 404-with-bytes is FAIL `protocol`, matching the delete follow-up (smoke.rs:643-647); update the leg at smoke_loopback.rs:1981. (4) Test legs to kill the surviving mutants: probe-key HEAD 200 -> exit 4, `oracle on CopyObject`, HEAD is the last request, key listed as left in place (smoke.rs:631); GET read-cap flood on the 64 KiB object's whole GET and on a 206, keeping the !relay.delivered assertion (observe.rs:168, smoke.rs:556); a ListObjectsV2 page rewritten to 203 -> FAIL `protocol` (observe.rs:211). Do NOT re-split: it is converging (8 blocking -> 0); the prefix and probe-bucket assumptions are accepted as stated deployment conditions.
- By / date: Eduard Ralph / 2026-10-30

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
