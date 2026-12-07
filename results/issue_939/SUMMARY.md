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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (45 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 88.8% — 1105 of 1245 instrumentable changed lines executed (floor 80%); 1245 of 3105 changed lines were in
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 241 mutants tested in 86m: 14 missed, 156 caught, 70 unviable, 1 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_939/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.81s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #939: run the version-keyed S3 smoke matrix against an endpoint, preserve failure evidence, and touch only this run's recorded objects under the accepted ownership assumptions.

No new builder-fixable defect was established. Independent red→green verification and the validator suite pass; the carried-forward exit-code policy and deployment fitness remain human decisions. This review is advisory.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Success and refusal are falsifiable on the wire, and ownership assumptions and excluded scenarios are explicit; the real-binary assertions cover the required forms (`brief.md:24`, `crates/validate/tests/smoke_loopback.rs:1524`). |
| C2 Reproduction (red pre-fix) | PASS | With production stashed and the new test retained, all 45 tests compiled and failed by assertion against the configuration-only binary, including exit 3 versus expected 0/4 (`reviewer-red.log:143`, `reviewer-red.log:1091`). |
| C3 Change | PASS | The production entry point reaches smoke, while the gateway, matrix and dependency set remain unchanged; client evidence capture supports the specified classification rather than changing the expected answers (`crates/validate/src/lib.rs:187`, `crates/validate/src/s3.rs:284`). |
| C4 Verification (red→green) | PASS | Restoring production made all 45 smoke tests pass again; all 294 validator tests and the independent source/docs checks passed, corroborating the frozen gate evidence (`reviewer-restored-tests.log:362`, `reviewer-clippy-pinned.log:253`, `gate-logs/C4-ci.log:5362`). |
| C5 Causal adequacy | PASS | The repaired adapter distinguishes received malformed framing from an interrupted transport, preserves upload state at response arrival, and avoids waiting for stalled DNS during shutdown; these address the observed causes directly (`crates/validate/src/s3/response.rs:294`, `crates/validate/src/smoke/observe.rs:169`, `crates/validate/src/smoke.rs:226`). |
| T1 Structure | PASS | The blackbox dependency boundary remains intact, mutable observation state is per call/run, and duration/deadline correctness uses the documented runtime clock (`crates/validate/Cargo.toml:23`, `crates/validate/src/s3.rs:728`, `crates/validate/src/smoke.rs:388`). |
| T2 Shape | PASS | Scenario orchestration and observation translation have separate responsibilities, the established parser/classifier rules are reused, and the living architecture documents the new CLI behavior; accepted size decisions are not reopened (`crates/validate/src/smoke/observe.rs:34`, `docs/design/architecture/05-building-block-view.md:309`, `brief.md:357`). |
| T3 Runtime | PASS | Ownership checks precede writes, absence proof controls forgetting keys, and bounded reads/paging plus nonwaiting runtime shutdown prevent the reviewed hangs and unbounded retention; fault and memory regressions pass (`crates/validate/src/smoke.rs:368`, `crates/validate/src/smoke.rs:843`, `crates/validate/src/smoke/observe.rs:219`, `reviewer-restored-tests.log:359`). |
| T4 Contribution | N/A | Commit/PR artifacts are absent by design; their substantive audit is owed to the mandatory publish-time rerun, not this review (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Settle the brief's carried-forward policy for 400 AuthorizationHeaderMalformed (currently exit 4) and 301 PermanentRedirect (currently exit 2) — it determines whether an invocation error is attributed to the endpoint; this is a retained scope/policy decision, not a new implementation finding (`brief.md:362`, `crates/validate/src/smoke.rs:472`, `reviewer-policy-probe.log:1`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this one-worker, at-most-64-KiB smoke sweep is sufficient for the intended deployment sign-off — loopback proves the exercised contract, while operational fitness remains outside automated proof; the accepted exclusive-prefix and probe-bucket assumptions remain in force (`crates/validate/src/smoke.rs:85`, `docs/design/architecture/05-building-block-view.md:309`). |

**Independent evidence supports the implementation verdict.** All source citations above resolve beneath `$PDCA_TARGET`, the supplied disposable checkout. Its patch matches: `git apply --reverse --check ../patch.diff` succeeded. Production was stashed with the test retained, then restored; the tracked diff before and after is byte-identical. No target-state caveat arose.

- `cargo test --offline --manifest-path target/Cargo.toml -p wyrd-validate --test smoke_loopback`: initially 45/45 green, then 0/45 with production stashed. The red leg compiled and failed on assertions, not a build error (`reviewer-green.log:303`, `reviewer-red.log:3`, `reviewer-red.log:1091`).
- After restoration, `cargo test --offline --manifest-path target/Cargo.toml -p wyrd-validate`: 294 passed, none failed or ignored, including the unchanged CLI suite, all 45 loopback tests and the early-upload/timeout adapter tests (`reviewer-restored-tests.log:23`, `reviewer-restored-tests.log:145`, `reviewer-restored-tests.log:362`). Tests used Rust 1.96.1.
- From the target directory, `cargo clippy --offline -p wyrd-validate --all-targets -- -D warnings` passed with the repository's pinned 1.96.0 toolchain (`reviewer-clippy-pinned.log:253`). An initial invocation from the scratch root selected a default toolchain without Clippy; using the repository toolchain resolved that local invocation issue.
- `typos`, `cargo fmt --all -- --check`, docs lint, and docs rendering with link audit passed. Both named external dependencies were actually exercised; the renderer produced 100 pages (`reviewer-docs-lint.log:1`, `reviewer-docs-render.log:2`). Build, temporary and render outputs stayed inside this review's cwd.

**The frozen gates provide evidence for checks not independently repeated in full.** Their instance-root wrappers are outside the supplied target, as expected; every named log is present. No missing-wrapper finding or missing-evidence escalation is warranted.

- C4-ci — PASS from its captured execution: formatting, Clippy, workspace build/tests, dependency scans, conformance and DST/statics checks completed; the named external tools were not skipped (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:4682`, `gate-logs/C4-ci.log:4705`, `gate-logs/C4-ci.log:5362`).
- C4-verify — PASS, independently corroborated: its log records 45 green tests and 45 assertion failures with production reverted (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:1105`).
- C4-diff-cov — PASS from the frozen measurement, not a fresh coverage run: 1,105/1,245 instrumentable changed lines, 88.8%, over the 80% floor; 1,860 changed lines were unscored (`gate-logs/C4-diff-cov.log:231`).
- C5-mutants — FAIL remains the scanner's advisory result: 14 missed, 156 caught, 70 unviable and one timeout among 241 mutants. The 86-minute campaign was not repeated, and no claim is made that every survivor was killed (`gate-logs/C5-mutants.log:28`).
- T4-batch-review — PASS from the captured three completed passes, with zero findings (`gate-logs/T4-batch-review.log:10`). The current review also examined the implementation independently.
- host-tikv — PASS from the logged crate/server feature compilation, not a live TiKV service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:210`).
- T4-contribution — N/A at Check; the publish-time artifact audit remains mandatory (`gate-logs/T4-contribution.log:10`).

**The surviving mutants do not establish a defect in the submitted implementation.** Two alter only the interceptor's diagnostic name. Empty-body normalization variants preserve the matrix's equivalent empty representations on the reachable paths. The absence-check survivors concern alternate body representations and cut branches; the implementation agrees with the matrix's follow-up rules, and malformed-404 tests prove that received trailing bytes do not erase ownership (`crates/validate/src/smoke.rs:981`, `crates/validate/src/matrix.rs:1413`, `crates/validate/tests/smoke_loopback.rs:2922`). The alternate-tag collision branch lacks a collision-specific loopback case but correctly chooses a different tag; elapsed-time comparison survivors are behind the actual sweep deadline and earlier shortfall checks (`crates/validate/src/smoke.rs:1009`, `crates/validate/src/smoke.rs:396`, `crates/validate/src/smoke.rs:1154`). These are residual coverage limits, not evidence that the actual code misclassifies a tested answer. The timed-out mutant is not counted as a pass. The C5 capability-probe smell-test does not fire: these changes preserve measured response facts and remove the shutdown wait; the specified ownership checks are not guards around an assumed-present load-time capability.

**Prior art was checked by affected path, including closed work.** The brief records its earlier path-based check and rejected smoke attempt (`brief.md:230`). I refreshed GitHub history for `crates/validate/` (17 commits) and `docs/design/architecture/05-building-block-view.md` (63 commits), then enumerated all 25 closed/unmerged PRs and checked every PR's changed filenames. None overlaps either affected path; the merged validator history contains the prerequisite client/matrix work, with no earlier merged smoke implementation. Query URLs, commit summaries and all closed-PR filenames are preserved in `reviewer-prior-art.json:1`; the empty overlap result is at `reviewer-prior-art.json:675`. This history check did not substitute remote source for target citation grounding.

**The remaining human policy decision has concrete observed outcomes.** A separate loopback responder drove the built binary through each deferred response. A complete `400 AuthorizationHeaderMalformed` produced exit 4, `protocol on ListObjectsV2`; a complete `301 PermanentRedirect` produced exit 2 and a refusal naming endpoint/region. Each case sent exactly one prefix-listing GET and no mutation (`reviewer-policy-probe.log:1`, `reviewer-policy-probe.log:5`). These reproduce the current policy, without reopening it as builder work or claiming to have tested a real wrong-region deployment.

For deployment fitness, with the intended endpoint, existing bucket, configured credentials and an exclusively reserved run ID, the human can exercise the built binary as follows:

```sh
./pdca-reviewer-939-build/debug/wyrd-validate \
  --endpoint "$ENDPOINT" --region "$REGION" --bucket "$BUCKET" \
  --scenario smoke --duration 2s --workers 1 --seed 939 \
  --out unused --run-id "$RUN_ID" --driver-placement external
```

Check that the reported version/profile matches the deployment, every required/unsupported row passes, elapsed time is at least two seconds, and all recorded keys are proved absent. An unknown version should stop before writing; supply `--server-version` only with the deployment's known version. A FAIL must retain and name the evidence objects. This operational decision is additional to the independently passing automated loopback evidence.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #939 smoke (round 7: R1–R4)

I rebuilt the target in scratch and re-ran the proof: `smoke_loopback` 45/45 green, the
`wyrd-validate` lib tests 20/20, and `cli_surface` 21/21 unmodified. The C4-verify log shows all 45
legs failing by assertion before the fix (exit 3 where 0 or 4 was expected), not by a compile error.
I then reverted each of R1–R4 on its own. R1, R2 and R3 each turn a test red. R4 is pinned only by
unit tests. One new ownership hole holds up on the wire.

- NEEDS-HUMAN [impl] — **A `--run-id` with an empty, `.` or `..` path segment writes outside the prefix the guard checked.**
  The prefix is `format!("{}/", run_id)` (`crates/validate/src/smoke.rs:278`). The guard lists it as a
  query value (`:287`), but the keys go into the request path (`:601`, `:668`), and nothing refuses
  such a run id. I ran the built binary against a fake endpoint and recorded these requests:
  - `--run-id ..` → guard `GET /validate/?list-type=2&max-keys=1&prefix=..%2F`, then `PUT /validate/../s1/0`
  - `--run-id 123/` → guard `prefix=123%2F%2F`, then `PUT /validate/123//s1/0`
  - `--run-id /123` → guard `prefix=%2F123%2F`, then `PUT /validate//123/s1/0`

  Wyrd's gateway reads the raw path (`crates/gateway-s3/src/lib.rs:281`, an axum fallback with no
  path cleanup), so a direct connection is safe. Proposal 0017 §10, though, puts a TLS terminator in
  front, and a hop that removes dot segments or merges slashes changes where these writes land
  (Traefik v3 path sanitising, Istio's default path normalisation, or nginx `proxy_pass` with a URI
  part; those proxy behaviours are from memory, the wire paths above are measured):
  - `..` → `/s1/0`, an object in another bucket.
  - `123/` → `/validate/123/s1/0`, the key space of run `123`, which the guard never checked. If run
    `123` had FAILed, it left `123/s1/65536` in place as `integrity` evidence, and this run's PUT
    overwrites it.

  The report then lists `left in place: "123//s1/0"`, a key that was never stored.
  Neither stated assumption (`smoke.rs:11-30`) covers this. Fix: before any connection, refuse with
  exit 2, naming `--run-id`, any run id with an empty, `.` or `..` segment (leading or trailing `/`,
  `//`, `.`, `..`). Add one leg per form showing that no request is sent.

- NEEDS-HUMAN [human] — **The R4 relay leg does not pin R4.** The R4 sign-off asked for a relay that
  "answers the PUT early … then stalls -> exit 4". `d_a_put_answered_before_its_upload_was_read_never_passes`
  (`crates/validate/tests/smoke_loopback.rs:3255`) does not stall. It also accepts either outcome
  (`:3311-3326`): `protocol on PutObject` or `oracle on GetObject`. I forced smoke's PUT wiring to
  claim the upload had ended (`crates/validate/src/smoke.rs:686`, `request_body_ended: ended || true`,
  and separately `crates/validate/src/smoke/observe.rs:170` always true). All 45 relay legs stayed
  green both times. Only the unit tests `observe.rs:659` and `:712` went red, and they call
  `observe::put` directly, not `Smoke::object`. The builder's reason holds up: a 64 KiB upload is in
  the socket before any answer, and the binary's operation deadline is 15 min. You decide: accept the
  unit-level substitute, or ask for a test that drives `Smoke::object` against observe.rs's
  `answering_early`/`stalling` stubs with a 1 s client deadline.

- Note (no action required): `docs/design/architecture/05-building-block-view.md:307` is rewritten
  although the brief said not to rewrite that line. The diff replaces the whole line (15,748 →
  15,811 bytes) to insert one phrase, "carries bytes that are not chunk framing where framing is
  due", at byte 10,633. The phrase is accurate, since R1 changed the behaviour it describes, but the
  replaced line costs about 31 KB of diff. Diff size was already overridden at sign-off.

- **Attacks that failed:**
  - **R1:** Mapping `InvalidInput` to cut at `crates/validate/src/s3/response.rs:299` turns
    `b_bytes_that_are_not_chunk_framing_are_protocol_however_the_body_is_read` and
    `d_a_put_answer_with_bytes_that_are_wrong_stays_protocol` red. Mapping `InvalidData` to cut turns
    the second red. Making `Budgeted` (`:458`) record a cut only when an `io::Error` is present turns
    its unit test red. I looked for an `InvalidInput`/`InvalidData` error that is not a byte the
    endpoint sent:
    - hyper 1.12 `decode.rs` raises those kinds only for bytes it received.
    - The connector (`s3/wire.rs`) raises neither kind.
    - There is no TLS.
    - The SDK's `ContentLengthError` has no I/O error under it, so it reads as a cut, and
      `refused_by_the_sdks_length_check` still sees it.
  - **R2:** A single-line `Content-Length` read at `observe.rs:38` turns
    `a_a_head_stating_its_length_in_copies_of_one_value_still_passes` red.
  - **R3:** Replacing `shutdown_background()` with a plain drop of the runtime (`smoke.rs:227`)
    turns the stalled-lookup leg red: the binary exited at 60.02 s.
  - **R4 core:** Treating a timed-out PUT as "upload ended" (`observe.rs:170`) turns
    `a_put_answered_200_early_whose_body_never_comes_is_still_early` red. `ResponseArrival`
    (`s3.rs:694`) and `HeadSeen` record on the same hook (`read_after_transmit`), so a head can't be
    recorded without the upload state beside it, and an on-time 200 can't be misread as early.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. No introduced correctness bugs or actionable reuse, simplification, or efficiency issues were found in this diff.

Reviewed the changed code and regression tests against the read-only target and the supplied brief. Frozen gate evidence records passing CI, all 45 smoke integration tests green and red without the fix, and 88.8% diff coverage. No builds or tests were rerun, and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: stored object data, bucket/object namespace and S3 access credentials (§14.1); external validator ↔ L1 gateway and operator-selected run scope (§14.2).

No security findings: no weakening of the target threat model's defences identified in this diff.

- Ownership remains bounded under the brief's accepted exclusive-prefix and probe-bucket assumptions: guards precede writes, delete targets come from the run's own writes, and keys are forgotten only after a checked absence response (`crates/validate/src/smoke.rs:287`, `:368`, `:625`, `:961`; §14.1 data/namespace integrity, §14.2 gateway boundary).
- Untrusted responses remain bounded and cannot turn an incomplete or malformed answer into PASS; ETags are judged before reuse (`crates/validate/src/smoke/observe.rs:65`, `:207`, `:312`; `crates/validate/src/smoke.rs:683`). Regression assertions cover oversized bodies, malformed framing, false deletion acknowledgements and malformed ETags (`crates/validate/tests/smoke_loopback.rs:1969`, `:2093`, `:2872`, `:2922`, `:3506`; §14.2 external boundary, §14.6–§14.7 abuse-case verification).

No dependency, feature, build-script or CI-action changes widen the supply chain (§14.5 Supply-chain compromise; ADR-0008/ADR-0030). No threat-model wording update identified.

Reading review only. Frozen `gate-logs/C4-verify.log` records 45 loopback tests passing with the fix and failing with production reverted; no builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Settle the brief's carried-forward policy for 400 AuthorizationHeaderMalformed (currently exit 4) and 301 PermanentRedirect (currently exit 2) — it determines whether an invocation error is attributed to the endpoint; this is a retained scope/policy decision, not a new implementation finding (`brief.md:362`, `crates/validate/src/smoke.rs:472`, `reviewer-policy-probe.log:1`).
- [x] Validation — fitness-to-purpose — Decide whether this one-worker, at-most-64-KiB smoke sweep is sufficient for the intended deployment sign-off — loopback proves the exercised contract, while operational fitness remains outside automated proof; the accepted exclusive-prefix and probe-bucket assumptions remain in force (`crates/validate/src/smoke.rs:85`, `docs/design/architecture/05-building-block-view.md:309`).
- [x] **A `--run-id` with an empty, `.` or `..` path segment writes outside the prefix the guard checked.** The prefix is `format!("{}/", run_id)` (`crates/validate/src/smoke.rs:278`). The guard lists it as a query value (`:287`), but the keys go into the request path (`:601`, `:668`), and nothing refuses such a run id. I ran the built binary against a fake endpoint and recorded these requests:
- [x] **The R4 relay leg does not pin R4.** The R4 sign-off asked for a relay that "answers the PUT early … then stalls -> exit 4". `d_a_put_answered_before_its_upload_was_read_never_passes` (`crates/validate/tests/smoke_loopback.rs:3255`) does not stall. It also accepts either outcome (`:3311-3326`): `protocol on PutObject` or `oracle on GetObject`. I forced smoke's PUT wiring to claim the upload had ended (`crates/validate/src/smoke.rs:686`, `request_body_ended: ended || true`, and separately `crates/validate/src/smoke/observe.rs:170` always true). All 45 relay legs stayed green both times. Only the unit tests `observe.rs:659` and `:712` went red, and they call `observe::put` directly, not `Smoke::object`. The builder's reason holds up: a 64 KiB upload is in the socket before any answer, and the binary's operation deadline is 15 min. You decide: accept the unit-level substitute, or ask for a test that drives `Smoke::object` against observe.rs's `answering_early`/`stalling` stubs with a 1 s client deadline.
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] **The unconditional bucket-safety claim lacks its stated proof.** `brief.md:108-109,216-221` says invalid names mean buckets “cannot exist” and therefore need no assumption. On the target, existence is determined by a metadata marker (`crates/server/src/lib.rs:746-758`), whose key accepts an arbitrary name (`crates/core/src/metadata.rs:48-53`); the cited fixture seeds those markers without name validation (`crates/server/tests/s3_list_objects.rs:82-87`). S3 naming rules alone therefore do not establish absence in this target's storage. Current bucket mutations are refused (`crates/gateway-s3/src/lib.rs:1805-1815`), so this is a hole in the promised protection against unexpectedly implemented verbs, not a claim that today's gateway deletes buckets. Revise the invariant to state the endpoint-conformance assumption, or specify an enforceable safety mechanism. The relay's fabricated 2xx in `brief.md:67-73` does not prove safety when a server actually performs the mutation.
- [x] **The required-operation coverage criterion can pass with operations omitted.** `brief.md:27-30` requires the relay to observe every *unsupported* request, but checks *required* coverage through the summary. For example, an implementation can omit single-object `DeleteObject`, use bulk deletion for cleanup, and still satisfy the listed storage and fault assertions while printing a pass for that row. Ranged GET and v1 listing have the same coverage gap. The cited plan of record explicitly requires these surfaces (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:205-210`), and requires comparing range bytes (`:407`), whereas the byte-corruption leg only targets whole-object GET (`brief.md:44-50`). Require recorded requests for each required row/variant and observable result assertions; add a range-only corruption leg if range integrity is claimed.
- [x] **The combined bucket-fault leg can leave one destructive probe untested.** `brief.md:67-73` makes both `CreateBucket` and `DeleteBucket` return 2xx in the same described run and checks “every recorded name,” without requiring both requests to be observed. But `unexpected-support` is fatal in the cited taxonomy (`docs/design/proposals/draft/0017-blackbox-validation-tool.md:491`): whichever probe runs first ends the run, leaving the other's safety path unexercised. Split this into independent runs that inject success into one verb at a time, explicitly assert that the targeted verb reached the relay, and verify its name and retained state. This also makes the required bucket-probe red (`brief.md:159-161`) demonstrate both paths.
- [x] size backstop — this slice is behaving oversized: production logic is 203 KB, tests 156 KB (threshold 150 KB of logic); the mutation gate generated 241 mutants for the bundle diff (threshold 200). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [x] T5 Judgment — Decide whether to extend the usage-error exception to HTTP 301 `PermanentRedirect` — the latest brief authorizes named 4xx errors and keeps other non-200 statuses as FAIL, whereas the patch intentionally returns exit 2 for this 301 too, changing how automation assigns fault (`brief.md:338`, `crates/validate/src/smoke.rs:456`, `crates/validate/tests/smoke_loopback.rs:2467`).
- [x] **A wrong `--region` against Wyrd's own gateway still exits 4 (FAIL `protocol`), the exact misclassification this round was meant to remove.** Wyrd checks the credential scope's region *before* the signature (`crates/gateway-s3/src/sigv4.rs:422-426`) and answers a mismatch as `AuthError::Malformed`, i.e. code `AuthorizationHeaderMalformed` (`sigv4.rs:140`) at HTTP 403 (`crates/gateway-s3/src/lib.rs:1937-1941`). `misconfiguration` lists only `AccessDenied`, `InvalidAccessKeyId`, `SignatureDoesNotMatch`, `NoSuchBucket`, `PermanentRedirect` and returns `None` for every other code (`crates/validate/src/smoke.rs:463-485`), so the row judges the 403 and the run ends FAIL (`smoke.rs:316-325`). Reproduced on a scratch copy of the target with one added leg (the real binary through `Relay::free` against `start_gateway`, `--region eu-west-1`, gateway on `us-east-1`): exit 4, `fatal: protocol on ListObjectsV2: the listing of the run prefix before any write: answered 403; the row defines 200`, one request, `ListObjectsV2 -> 403 AuthorizationHeaderMalformed`, no write. `--region` is one of the ten required flags, and `EXIT_USAGE`'s doc promises exit 2 for "credentials the endpoint refuses" (`crates/validate/src/lib.rs:53-58`), while `EXIT_FAIL` is "a run whose answers proved a failure" (`lib.rs:66-68`). The code's own hint makes it worse: the `SignatureDoesNotMatch` cause says the likely cause may be "a `--region` its credential scope does not name" (`smoke.rs:472-475`), but Wyrd never reports a wrong region under that code. AWS S3 also answers a wrong region with `AuthorizationHeaderMalformed` (400). Tagged `[human]` because the sign-off listed the five codes explicitly and said to keep "every other non-200" as FAIL `protocol`; the builder cannot add a sixth without overriding that. The fix is small if approved: add `AuthorizationHeaderMalformed` to `misconfiguration` naming `--region`, move the region hint off `SignatureDoesNotMatch`, update the docs paragraph's code list, and add a real-gateway wrong-region leg next to `d_credentials_the_gateway_refuses_are_a_usage_error_after_the_guard_listing_alone` (`crates/validate/tests/smoke_loopback.rs:2353`).

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-06

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up (accepted open at sign-off, issue_939): wrong `--region` → Wyrd answers `AuthorizationHeaderMalformed`, smoke exits 4 not 2; add the code to `misconfiguration` naming `--region`, move the region hint off `SignatureDoesNotMatch`, add a real-gateway leg — file as an issue.
- Follow-up (accepted open at sign-off, issue_939): `--run-id` with an empty, `.` or `..` segment (`..`, `123/`, `/123`) writes outside the guarded prefix behind a path-normalizing proxy; refuse with exit 2 before any connection, one leg per form — file as an issue.
