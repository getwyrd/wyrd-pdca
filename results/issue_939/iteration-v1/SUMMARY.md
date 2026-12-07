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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 139 mutants tested in 29m: 29 missed, 68 caught, 38 unviable, 4 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.48s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #939: implement a version-keyed `wyrd-validate smoke` sweep that exercises the capability matrix against an endpoint while preserving ownership and reporting only proved results.

Advisory conclusion: the implementation needs another iteration for false absence evidence, unbounded memory, and requests sent after fatal results. The requested 16-test red→green is independently confirmed; it does not cover the failures reproduced below. Source citations are relative to `$PDCA_TARGET`; review evidence is relative to this report's directory.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The observable A–E criteria and explicit exclusive-prefix/probe-bucket assumptions define this slice without requiring gateway or matrix changes; `brief.md:20`, `brief.md:123`, `brief.md:164`. |
| C2 Reproduction (red pre-fix) | PASS | Stashing production while retaining the integration test produced 16 assertion failures, including exit 3 instead of the expected success/failure status; `reviewer-red.log:350`, `reviewer-red.log:405`. |
| C3 Change | PASS | The binary reaches smoke through the existing entry point; client additions preserve response evidence, dependencies and the matrix are unchanged, and the living architecture documents the flags and assumptions; `crates/validate/src/lib.rs:185`, `crates/validate/src/s3.rs:278`, `docs/design/architecture/05-building-block-view.md:307`. |
| C4 Verification (red→green) | PASS | Restoring production passed all 16 smoke and 21 unchanged CLI tests; this verifies the asserted regression, with full-CI snapshot limitations and unavailable diff coverage separately recorded below; `reviewer-green.log:31`, `reviewer-green.log:53`, `gate-logs/C4-verify.log:417`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Restore trustworthy absence evidence and immediate stopping — malformed 404s permit PASS or omit a live key, and a fatal bulk-delete answer still triggers requests; `crates/validate/src/smoke.rs:599`, `crates/validate/src/smoke.rs:661`, `crates/validate/src/smoke.rs:648`. |
| T1 Structure | PASS | The runner uses the existing client and pure matrix through a separate observation adapter; the normal dependency boundary and single runtime clock remain intact; `crates/validate/src/smoke.rs:50`, `crates/validate/src/smoke.rs:303`, `crates/validate/src/smoke/observe.rs:13`. |
| T2 Shape | PASS | Changes remain in the validator and its living architecture; the new scenario and integration test implement the agreed scope without editing matrix policy or gateway behavior; `crates/validate/src/smoke.rs:453`, `crates/validate/tests/smoke_loopback.rs:1150`, `docs/design/architecture/05-building-block-view.md:307`. |
| T3 Runtime | FAIL | Supported long runs retain payloads across every sweep, and a single GET can buffer an unbounded peer-declared body; child RSS grew from 19,780 to 41,684 KiB during eight seconds; `crates/validate/src/smoke.rs:680`, `crates/validate/src/smoke/observe.rs:155`, `reviewer-memory.log:3`. |
| T4 Contribution | FAIL | The recorded batch review has unresolved, independently grounded implementation findings, so the project's fixed-or-recorded-rejection protocol is not satisfied; the contribution-artifact subcheck is N/A until publish; `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`, `AGENTS.md:221`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Add fault regressions for malformed absence responses, post-fatal requests, and memory bounds — the current green suite misses three reproduced behavioral failures and sustained retention; `crates/validate/tests/smoke_loopback.rs:1596`, `reviewer-faults.log:3`, `reviewer-faults.log:130`, `reviewer-memory.log:3`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the single-worker, small-object scope and the operator's exclusive-prefix and absent-probe-bucket obligations for the intended deployment — loopback results cannot enforce those environmental assumptions; `brief.md:164`, `docs/design/architecture/05-building-block-view.md:307`. |

**Four implementation concerns are independently grounded.** None is a tracked-issue deferral in the supplied material. The batch review's repeated reports are consolidated here.

1. **FAIL — P1: malformed HEAD replies are treated as proof of absence.** At `crates/validate/src/smoke.rs:599`, probe follow-ups discard the entire outcome and remove the key on status 404. An actual client call to the review relay returned `BodyFailed(Overrun { received: 0, after: 1 })` for a 404 followed by a stray byte, yet smoke returned exit 0 and PASS over seven sweeps (`reviewer-faults.log:130`). The delete path has the same premature ownership update at `crates/validate/src/smoke.rs:661`: after a simulated acknowledged-but-unperformed single delete and malformed 404, the run correctly fails protocol but omits the still-present `s1/0` object from its leftovers (`reviewer-faults.log:11`, `reviewer-faults.log:62`). Require a valid, complete bodyless absence response before forgetting a key, and retain/judge the outcome for probe follow-ups too.

2. **FAIL — P1: successful sweeps retain object bytes for the entire run.** `crates/validate/src/smoke.rs:680` appends every exercise; expected payload clones and fetched bodies from `crates/validate/src/smoke.rs:524` remain reachable until `finish` at line 699. A direct eight-second run against the real gateway completed 52 sweeps with PASS, while child RSS increased steadily from 19,780 KiB at one second to 41,684 KiB at eight seconds (`reviewer-memory.log:3`). Hours and days are accepted durations, so this growth can exhaust memory before the report is produced. Keep bounded verdict/counter state and release successful exercise bodies as they are judged.

3. **FAIL — P2: a faulty endpoint controls the size of the GET accumulator.** `crates/validate/src/smoke/observe.rs:152` grows `held` until the response ends, without receiving the known expected object/range length. A correctly framed oversized 200/206 body therefore allocates in proportion to the endpoint's bytes before the matrix can reject it, even though this scenario writes at most 64 KiB (`crates/validate/src/smoke.rs:64`). Existing transport deadlines and framing checks do not impose an expected-length memory bound. Bound retained bytes from the expected payload and preserve enough evidence to classify excess/mismatched bytes. This finding is source-derived; no deliberate OOM was induced.

4. **FAIL — P2: delete failures are classified after additional requests.** `crates/validate/src/smoke.rs:634` follows a single delete before judging it; lines 645–650 collect every bulk follow-up before judging any result. The review relay returned a complete 500 `InternalError` to bulk delete, and the binary then issued three HEADs (`reviewer-faults.log:3`). A failure on the first follow-up likewise cannot stop the remaining loop. This contradicts the documented no-further-request rule (`docs/design/architecture/05-building-block-view.md:307`). Classify available fatal evidence before starting another request and evaluate each follow-up before continuing.

**Verification separates patch behavior from snapshot limitations.** Production was stashed with the new integration test retained, then restored; `reviewer-red.log` and `reviewer-green.log` capture the commands and outcomes. All ten patched file content hashes still match `patch.diff`, and no stash remains. The additional fault tests live only in `reviewer_faults.rs`, a scratch copy of the supplied relay/gateway harness; all three behavioral regressions fail on assertions against the patched real binary (`reviewer-faults.log:147`). They can be rerun with `TMPDIR="$PWD" ./reviewer_faults reviewer_ --nocapture --test-threads=1` from this review directory.

The independent `cargo xtask ci` rerun passed spelling, documentation lint/render/link audit (101 pages), formatting, clippy, build, the validator tests, conformance, and the statics/deployment guards. It could not reproduce the entire frozen green: the synthetic snapshot's index lacks `.github/advisory-db`, causing the advisory-pin test and dependency audit to fail (`reviewer-ci.log:3507`, `reviewer-ci.log:3525`); the rerun was subsequently interrupted during the unrelated existing DST `drain_ceiling_refusal_is_confirmed_on_the_segment` test after its over-60-second notice (`reviewer-ci.log:4069`). Neither is attributed to this patch. The frozen original CI explicitly fetched and used the pinned advisory database and completed all checks (`gate-logs/C4-ci.log:4123`, `gate-logs/C4-ci.log:4770`). The brief's external `typos` and docs-renderer dependencies were exercised, including independently here.

The remaining frozen evidence was read: TiKV/server feature clippy completed (`gate-logs/host-tikv.log:211`); mutation testing reports 29 missed, 68 caught, 38 unviable and four timeouts, which are not automatically 29 defects (`gate-logs/C5-mutants.log:46`). That 29-minute mutation campaign was not repeated. Diff coverage was **not measured** because the patch did not apply to the gate's `origin/main` (`gate-logs/C4-diff-cov.log:10`), a base-state caveat rather than evidence of a compilation defect. The batch review reports eight entries, including duplicates, assessed above. **T4 contribution artifacts: N/A** — absent by design at Check, with the substantive audit owed at publish (`gate-logs/T4-contribution.log:10`). No gate log is missing.

**Prior art was checked by affected paths.** The brief records its earlier merged/open/closed search (`brief.md:229`). Independent GitHub commit-history queries for `crates/validate/` and `docs/design/architecture/05-building-block-view.md` returned 14 and 46 commits respectively; the client, payload and matrix predecessors were present. All 19 closed-unmerged PRs were enumerated and their changed-file lists checked: none touched either affected path. Results are retained in `reviewer-prior-art.json`, using the repository's [validator history](https://api.github.com/repos/getwyrd/wyrd/commits?path=crates%2Fvalidate%2F&per_page=100) and [architecture history](https://api.github.com/repos/getwyrd/wyrd/commits?path=docs%2Fdesign%2Farchitecture%2F05-building-block-view.md&per_page=100). No `INTEGRATION.md` was supplied or exists in the target snapshot. The C5 capability-probe smell-test does not fire: these endpoint probes are the scenario's specified purpose, with no eager/load-time capability guard introduced.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #939 (validate: the `smoke` scenario)

I re-ran the green leg in a scratch copy of `$PDCA_TARGET`: all 16 legs of
`crates/validate/tests/smoke_loopback.rs` pass. I then added two probe legs of my own (they are
not part of the patch). One breaks a stated invariant in the production code. The other shows
that the suite does not defend the PASS verdict. The other findings come from the frozen
`gate-logs/C5-mutants.log`.

- NEEDS-HUMAN [impl] — **The report says "nothing left" while three keys are still on the gateway.**
  `crates/validate/src/smoke.rs:659-664` (`follow_up`) drops a key from the run's record as soon
  as the follow-up `HEAD` comes back with status 404. It does not check the rest of that answer.
  The matrix judges the same answer and rejects it as `protocol` (`crates/validate/src/matrix.rs:1440`,
  `no_body`). I reproduced this with a relay that fakes the bulk delete (as the (D)
  acknowledged-not-done leg does) and answers each later `HEAD` with
  `HTTP/1.1 404 Not Found` followed by stray bytes after the head. Result: exit 4,
  `fatal: protocol on DeleteObjects: answered 404 with a body`, and then
  `left in place: nothing (every key this run wrote was proved deleted)`
  (`smoke.rs:1031-1034`). Meanwhile `smoke-zz-404/s1/1`, `/4096` and `/65536` are still on the
  gateway, and none is listed. That breaks the brief's (D) rule ("never says nothing was left")
  and the invariant "never reports a result its answers do not prove". T4 flagged the same
  status-only check in `probe_key_absent` (`smoke.rs:597-606`). This is a second instance of
  it, and it actually produces a false report. Fix both the same way: drop a key only when the
  matrix's own follow-up check passes (404, no body). Add this relay case as a leg.

- NEEDS-HUMAN [impl] — **No leg defends the PASS verdict against a run that stopped without
  proof.** No test reaches the sweeps and then ends INCONCLUSIVE. Because of that, the mutants
  at `smoke.rs:861`, `:862` and `:863` (`&&`→`||` in `Ran::verdict`) all survive, and so do
  `why_inconclusive` / `unproved` (`:878-902`). I applied the `:863` mutant, which turns the
  check into "… `|| self.elapsed >= self.duration`". All 16 legs stayed green. My probe leg went
  red: once 1 s has passed, its relay closes the connection on the `HEAD` that follows the
  single `DELETE`. Under the mutant the binary exits **0 (PASS)**, with
  `unproved: DeleteObject`, `DeleteObjects: not exercised`, and four keys left in place. The
  production code correctly exits 3 for this case. Add that leg, or one like it, so a broken
  PASS gate turns the suite red.

- NEEDS-HUMAN [impl] — **Recording of the keys that probes name is never tested.** The mutants
  `probe_key -> None` and `-> Some("xyzzy")` (`smoke.rs:767-781`, used at `:581-584`) survive.
  In (B)(i) (`crates/validate/tests/smoke_loopback.rs:1372-1401`) the relay answers `CopyObject`
  itself, so no copy is written. That leg never checks that `<run-id>/s1/probe-CopyObject` is
  listed as left in place. (A) (`:1176-1207`) never checks the `HEAD`s that prove each probe key
  absent. Concrete case: an endpoint that really implements `CopyObject` writes the copy under
  the run prefix. With the mutant, the FAIL report leaves that key out, which breaks "every key
  the run wrote and did not prove deleted is listed". Add `assert_left_in_place` for the probe
  key to (B)(i), and a 404 `HEAD` of each probe key to (A).

- NEEDS-HUMAN [impl] — **Half of the probe-bucket absence check has no test.** The mutants
  that delete the `400` arm or flip `code == "InvalidBucketName"` to `!=`
  (`smoke.rs:397`, `:403`) survive. The flipped mutant treats any `400` *except*
  `InvalidBucketName` (for example `400 InvalidArgument` or `400 AuthorizationHeaderMalformed`)
  as proof that no such bucket exists, and then goes on to send `CreateBucket`/`DeleteBucket`.
  The only leg here (`smoke_loopback.rs:1722-1756`) answers the listing with `200`. Add
  negative legs: `400` with another code, and `404 NoSuchKey`, must each end INCONCLUSIVE with
  no write. Add one positive leg: `400 InvalidBucketName` lets the run continue.

- **Where the gate evidence is weaker than it reads (not a refutation).** `check-gates.json`
  C4-verify says "red without the fix, green with it (16 test(s) ran red)". Every red in
  `gate-logs/C4-verify.log` is the base binary exiting 3 (or refusing `--server-version`)
  before it sends any request. That shows the feature was missing. It does not show that each
  leg catches the defect it is named for; the surviving mutants above show where legs do not.
  C4-diff-cov measured nothing because the bundle is built on the integration line, not
  `origin/main`, which the brief's *Ordering note* expects. That is an artifact of the base
  branch, not evidence against the fix.

- **Overlap with T4 (already blocking, not re-filed).** T4 already covers memory growth across
  sweeps (`smoke.rs:674-680`), the unbounded GET buffer (`smoke/observe.rs:155`), the
  status-only check in `probe_key_absent`, and follow-up `HEAD`s sent before the bulk delete is
  judged (`smoke.rs:648`). `delete_one` (`smoke.rs:631-640`) does the same thing: it sends its
  `HEAD` before it judges the `DELETE` answer. The docs paragraph says "the first … fatal
  class stops the run with no further request", which `delete_one` does not do. The extra
  request is a read, so nothing is deleted or overwritten. Fix it together with T4's `:648`
  finding.

- **What I tried and could not break:**
  - The bucket probes always use the forbidden `~` name, never `--bucket`, and the run checks
    the name is absent before any write (`smoke.rs:116-126`, `:283-288`, `:371-414`).
  - The occupied-prefix guard refuses on any entry or on "more follow" (`:242-274`).
  - Both malformed ETags (`*` and unquoted) are refused before they could be sent back.
  - The version source works: header, flag wins, and unknown builds are refused.
  - `--duration` parsing: units are right, zero is refused, and overflow is caught by
    `checked_mul` (`crates/validate/src/args.rs:315-338`).
  - `--workers` and `--scenario` are refused before any connection.
  - After a flipped byte the run stops and keeps the objects in place.
  - Cleanup deletes only keys from the run's own record, never from a listing.
  - `cli_surface.rs` is unchanged and CI is green.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke.rs:599` discards the probe HEAD's outcome and accepts any 404 as proof of absence. The client can return `Ok(Answer)` with `Outcome::BodyFailed` for trailing bytes or invalid framing, so these malformed responses clear the record and can still yield PASS. `crates/validate/src/smoke.rs:661` similarly forgets deleted keys before checking the response body; the matrix subsequently fails, but the report has already lost those unproved keys. Share an absence check that validates status and outcome before removing a key, and cover malformed 404s through the relay.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke.rs:645` defers judgment until every bulk-delete follow-up has finished. A fatal delete response, or the first HEAD returning 200 after an acknowledged delete, therefore still triggers further requests. The single-delete path also sends its HEAD before judging the DELETE (`crates/validate/src/smoke.rs:634`). This violates the documented stop-at-first-fatal behavior and delays reporting behind additional network deadlines. Classify the delete response and each follow-up incrementally, stopping before the next request once failure is established; assert that boundary in the relay tests.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke.rs:680` retains every exercise across every sweep, including multiple expected-object vectors and received bodies. Successful sweeps never release them, so supported hour/day runs accumulate memory even against a healthy endpoint and can exhaust memory before producing the ownership report. `crates/validate/src/smoke.rs:701` then classifies all those already-judged exercises again. Fold completed sweeps into compact verdict/count state and release their payloads, retaining the evidence needed for a terminal failure.

- NEEDS-HUMAN [impl] — `crates/validate/src/smoke/observe.rs:155` buffers a streamed GET without any byte limit before the matrix checks its length or contents. `ObjectBody` intentionally has no byte budget (`crates/validate/src/s3/body.rs:388`), so a faulty endpoint can advertise and stream gigabytes, or send a large chunked body, for an object smoke knows is at most 64 KiB. The validator can exhaust memory before reporting the integrity failure. Pass the expected length into this reader and bound retained bytes, preserving enough excess-byte evidence for the matrix to reject the response.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Restore trustworthy absence evidence and immediate stopping — malformed 404s permit PASS or omit a live key, and a fatal bulk-delete answer still triggers requests; `crates/validate/src/smoke.rs:599`, `crates/validate/src/smoke.rs:661`, `crates/validate/src/smoke.rs:648`.
- [ ] T5 Judgment — Add fault regressions for malformed absence responses, post-fatal requests, and memory bounds — the current green suite misses three reproduced behavioral failures and sustained retention; `crates/validate/tests/smoke_loopback.rs:1596`, `reviewer-faults.log:3`, `reviewer-faults.log:130`, `reviewer-memory.log:3`.
- [ ] Validation — fitness-to-purpose — Accept the single-worker, small-object scope and the operator's exclusive-prefix and absent-probe-bucket obligations for the intended deployment — loopback results cannot enforce those environmental assumptions; `brief.md:164`, `docs/design/architecture/05-building-block-view.md:307`.
- [ ] **The report says "nothing left" while three keys are still on the gateway.** `crates/validate/src/smoke.rs:659-664` (`follow_up`) drops a key from the run's record as soon as the follow-up `HEAD` comes back with status 404. It does not check the rest of that answer. The matrix judges the same answer and rejects it as `protocol` (`crates/validate/src/matrix.rs:1440`, `no_body`). I reproduced this with a relay that fakes the bulk delete (as the (D) acknowledged-not-done leg does) and answers each later `HEAD` with `HTTP/1.1 404 Not Found` followed by stray bytes after the head. Result: exit 4, `fatal: protocol on DeleteObjects: answered 404 with a body`, and then `left in place: nothing (every key this run wrote was proved deleted)` (`smoke.rs:1031-1034`). Meanwhile `smoke-zz-404/s1/1`, `/4096` and `/65536` are still on the gateway, and none is listed. That breaks the brief's (D) rule ("never says nothing was left") and the invariant "never reports a result its answers do not prove". T4 flagged the same status-only check in `probe_key_absent` (`smoke.rs:597-606`). This is a second instance of it, and it actually produces a false report. Fix both the same way: drop a key only when the matrix's own follow-up check passes (404, no body). Add this relay case as a leg.
- [ ] **No leg defends the PASS verdict against a run that stopped without proof.** No test reaches the sweeps and then ends INCONCLUSIVE. Because of that, the mutants at `smoke.rs:861`, `:862` and `:863` (`&&`→`||` in `Ran::verdict`) all survive, and so do `why_inconclusive` / `unproved` (`:878-902`). I applied the `:863` mutant, which turns the check into "… `|| self.elapsed >= self.duration`". All 16 legs stayed green. My probe leg went red: once 1 s has passed, its relay closes the connection on the `HEAD` that follows the single `DELETE`. Under the mutant the binary exits **0 (PASS)**, with `unproved: DeleteObject`, `DeleteObjects: not exercised`, and four keys left in place. The production code correctly exits 3 for this case. Add that leg, or one like it, so a broken PASS gate turns the suite red.
- [ ] **Recording of the keys that probes name is never tested.** The mutants `probe_key -> None` and `-> Some("xyzzy")` (`smoke.rs:767-781`, used at `:581-584`) survive. In (B)(i) (`crates/validate/tests/smoke_loopback.rs:1372-1401`) the relay answers `CopyObject` itself, so no copy is written. That leg never checks that `<run-id>/s1/probe-CopyObject` is listed as left in place. (A) (`:1176-1207`) never checks the `HEAD`s that prove each probe key absent. Concrete case: an endpoint that really implements `CopyObject` writes the copy under the run prefix. With the mutant, the FAIL report leaves that key out, which breaks "every key the run wrote and did not prove deleted is listed". Add `assert_left_in_place` for the probe key to (B)(i), and a 404 `HEAD` of each probe key to (A).
- [ ] **Half of the probe-bucket absence check has no test.** The mutants that delete the `400` arm or flip `code == "InvalidBucketName"` to `!=` (`smoke.rs:397`, `:403`) survive. The flipped mutant treats any `400` *except* `InvalidBucketName` (for example `400 InvalidArgument` or `400 AuthorizationHeaderMalformed`) as proof that no such bucket exists, and then goes on to send `CreateBucket`/`DeleteBucket`. The only leg here (`smoke_loopback.rs:1722-1756`) answers the listing with `200`. Add negative legs: `400` with another code, and `404 NoSuchKey`, must each end INCONCLUSIVE with no write. Add one positive leg: `400 InvalidBucketName` lets the run continue.
- [ ] `crates/validate/src/smoke.rs:599` discards the probe HEAD's outcome and accepts any 404 as proof of absence. The client can return `Ok(Answer)` with `Outcome::BodyFailed` for trailing bytes or invalid framing, so these malformed responses clear the record and can still yield PASS. `crates/validate/src/smoke.rs:661` similarly forgets deleted keys before checking the response body; the matrix subsequently fails, but the report has already lost those unproved keys. Share an absence check that validates status and outcome before removing a key, and cover malformed 404s through the relay.
- [ ] `crates/validate/src/smoke.rs:645` defers judgment until every bulk-delete follow-up has finished. A fatal delete response, or the first HEAD returning 200 after an acknowledged delete, therefore still triggers further requests. The single-delete path also sends its HEAD before judging the DELETE (`crates/validate/src/smoke.rs:634`). This violates the documented stop-at-first-fatal behavior and delays reporting behind additional network deadlines. Classify the delete response and each follow-up incrementally, stopping before the next request once failure is established; assert that boundary in the relay tests.
- [ ] `crates/validate/src/smoke.rs:680` retains every exercise across every sweep, including multiple expected-object vectors and received bodies. Successful sweeps never release them, so supported hour/day runs accumulate memory even against a healthy endpoint and can exhaust memory before producing the ownership report. `crates/validate/src/smoke.rs:701` then classifies all those already-judged exercises again. Fold completed sweeps into compact verdict/count state and release their payloads, retaining the evidence needed for a terminal failure.
- [ ] `crates/validate/src/smoke/observe.rs:155` buffers a streamed GET without any byte limit before the matrix checks its length or contents. `ObjectBody` intentionally has no byte budget (`crates/validate/src/s3/body.rs:388`), so a faulty endpoint can advertise and stream gigabytes, or send a large chunked body, for an object smoke knows is at most 64 KiB. The validator can exhaust memory before reporting the integrity failure. Pass the expected length into this reader and bound retained bytes, preserving enough excess-byte evidence for the matrix to reject the response.
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 8 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- [ ] **The unconditional bucket-safety claim lacks its stated proof.** `brief.md:108-109,216-221` says invalid names mean buckets “cannot exist” and therefore need no assumption. On the target, existence is determined by a metadata marker (`crates/server/src/lib.rs:746-758`), whose key accepts an arbitrary name (`crates/core/src/metadata.rs:48-53`); the cited fixture seeds those markers without name validation (`crates/server/tests/s3_list_objects.rs:82-87`). S3 naming rules alone therefore do not establish absence in this target's storage. Current bucket mutations are refused (`crates/gateway-s3/src/lib.rs:1805-1815`), so this is a hole in the promised protection against unexpectedly implemented verbs, not a claim that today's gateway deletes buckets. Revise the invariant to state the endpoint-conformance assumption, or specify an enforceable safety mechanism. The relay's fabricated 2xx in `brief.md:67-73` does not prove safety when a server actually performs the mutation.
- [ ] **The required-operation coverage criterion can pass with operations omitted.** `brief.md:27-30` requires the relay to observe every *unsupported* request, but checks *required* coverage through the summary. For example, an implementation can omit single-object `DeleteObject`, use bulk deletion for cleanup, and still satisfy the listed storage and fault assertions while printing a pass for that row. Ranged GET and v1 listing have the same coverage gap. The cited plan of record explicitly requires these surfaces (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:205-210`), and requires comparing range bytes (`:407`), whereas the byte-corruption leg only targets whole-object GET (`brief.md:44-50`). Require recorded requests for each required row/variant and observable result assertions; add a range-only corruption leg if range integrity is claimed.
- [ ] **The combined bucket-fault leg can leave one destructive probe untested.** `brief.md:67-73` makes both `CreateBucket` and `DeleteBucket` return 2xx in the same described run and checks “every recorded name,” without requiring both requests to be observed. But `unexpected-support` is fatal in the cited taxonomy (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:491`): whichever probe runs first ends the run, leaving the other's safety path unexercised. Split this into independent runs that inject success into one verb at a time, explicitly assert that the targeted verb reached the relay, and verify its name and retained state. This also makes the required bucket-probe red (`brief.md:159-161`) demonstrate both paths.
- [ ] size backstop — this slice is behaving oversized: patch is 175 KB (threshold 100 KB). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): (1) One shared absence check: a key is dropped from the run's record only when the matrix's own follow-up judgment passes (404, no body, clean outcome). Use it in probe_key_absent (smoke.rs:597-606) and in the delete follow-ups (:659-664). Add malformed-404 relay legs, incl. fake bulk delete + 404-with-trailing-bytes -> those keys listed as left in place, never "nothing left". (2) Stop at first fatal: classify each delete answer and each follow-up HEAD before sending the next request (smoke.rs:634, :645); assert that boundary in the relay tests. (3) Bound memory: cap the streamed GET at the expected length plus enough excess-byte evidence for the matrix to reject it (observe.rs:155); fold passed sweeps into compact counts and release their payloads (smoke.rs:680, :701). (4) Kill the surviving mutants that matter: an INCONCLUSIVE-after-sweeps leg (Ran::verdict smoke.rs:861-863, why_inconclusive/unproved :878-902); probe-key recording asserts in (A) (404 HEAD of each probe key) and (B)(i) (assert_left_in_place for <run-id>/s1/probe-CopyObject) (:767-781); probe-bucket legs: 400 other code and 404 NoSuchKey -> INCONCLUSIVE with no write, 400 InvalidBucketName -> run continues (:397, :403). Stay in scope; do not edit matrix.rs or capability_matrix.rs.
- By / date: Eduard Ralph / 2026-10-30

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
