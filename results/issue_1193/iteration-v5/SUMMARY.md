# Result — issue 1193 / multipart-list-uploads

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: after #668 a client can open and abort an upload but cannot list them: `GET
  /b?uploads` answers #667's `501 NotImplemented` (the unserved arm of `served`,
  `crates/gateway-s3/src/multipart.rs:134-142`), and the composition-root body is a placeholder
  (`crates/server/src/lib.rs:914-920`).
- Success criterion: the existing suites Scope lists pass with this verb's rows migrated, and
  the NEW file `crates/server/tests/s3_multipart_uploads_listing.rs` passes, with the gateway served
  in-process through `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`) over
  `RedbMetadataStore::in_memory` (`crates/metadata-redb/src/lib.rs:159`) with a retained store
  handle. Sessions are opened with #668's CreateMultipartUpload; states it cannot reach are planted
  as canonical session-record bytes. Every answer is **exact status + exact S3 code**:
  - **(A) Which sessions.** Lists `Open` **and `Completing`** sessions and never `Completed` or
    `Aborting` ones (`0016:979`; core's `list_uploads_answer`, `crates/core/src/multipart/answers.rs:595`).
    Each entry carries its key and upload id. An aborted upload drops out of the next listing.
    **Only the bucket it names:** with sessions also open in a second bucket `b2` (including one
    on the same key), `b`'s listing is exactly `b`'s `(key, upload id)` set and `b2`'s is exactly
    `b2`'s. Session records are global (`mpu:<upload-id>`, `crates/core/src/multipart/keys.rs:440`;
    the parent lives in the record, `crates/core/src/multipart/session.rs:305`), so the bucket is
    a filter the listing applies, not a key range it reads.
  - **(B) Computed pagination.** With more sessions than `max-uploads`, over several keys with
    several uploads each: `IsTruncated` is true and the `NextKeyMarker` / `NextUploadIdMarker` pair
    resumes without loss or repetition. A constant `IsTruncated=false` fails. A `key-marker`
    **without** `upload-id-marker` resumes after **every** upload of that key (#508's v7 batch found
    `(key, "")` repeating them). **`prefix` filters before paging** (as ListObjects does,
    `crates/gateway-s3/src/listing.rs:100`): over uploads on `logs/a`, `logs/b` (two uploads) and
    `data/c`, `prefix=logs/` lists exactly the three `logs/` uploads, and with `max-uploads=1`
    every page holds one of them and no page names `data/c`; a `prefix` no key starts with →
    `200`, no `<Upload>`, `IsTruncated=false`.
  - **(C) Keys XML cannot carry.** For a key holding a character XML 1.0 cannot carry (e.g.
    U+0001): under `encoding-type=url` the key is listed percent-encoded, and `max-uploads=1` pages
    list it and its neighbours once each, resuming from each `NextKeyMarker`. Without
    `encoding-type=url`, a page that would name it is refused `400 InvalidArgument` asking for
    `encoding-type=url`. Never a page that leaves out a key or its marker while it reports
    `IsTruncated=true` (#669 v1 T4 finding).
  - **(D) Unsupported and absent.** A non-empty `delimiter` → `501 NotImplemented` naming it, never
    silently ignored. An absent bucket → **`404 NoSuchBucket`**, not an empty list (#508 v2 §9 item
    7).
  - **(E) Behind the gate.** ListMultipartUploads answers `503 ServiceUnavailable` (code
    `ServiceUnavailable`, `<Message>` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`) on a gateway served
    with the variable unset, and serves with it `true`. Every gateway start in this file goes
    through one helper that holds a file-local lock across `set_var` and the `serve_s3` start.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: replace the ListMultipartUploads body of the composition-root impl
  (`crates/server/src/lib.rs:914-920`) with a listing of the bucket's sessions from the metadata
  store, each judged by core's `list_uploads_answer`. In `crates/gateway-s3/src/multipart.rs`: move
  ListMultipartUploads into `served` (`:116-143`), so it passes #668's reaper gate (`:183-184`); the
  `ListMultipartUploadsResult` XML, its parameters (`max-uploads`, `key-marker`,
  `upload-id-marker`, `prefix`, `encoding-type`, `delimiter` refused) and its pagination. The seam
  returns the whole set and the wire layer pages it (the seam's contract,
  `crates/gateway-core/src/lib.rs:747`), over one sorted view as ListObjects does
  (`crates/gateway-s3/src/listing.rs:73`). Put the listing XML and paging where a sibling child can
  add ListParts' beside it. Docs: the operation in `docs/design/architecture/06-runtime-view.md`
  (the paragraph at `:98-100`). Capability matrix: move the ListMultipartUploads row
  (`crates/validate/src/matrix.rs:320-324`) to `Row::not_checked(…, 750, …)` as #668 moved its two
  (`:311`, `:318`), and update the exact-row assertions (`crates/validate/tests/capability_matrix.rs:304`,
  `:331`, and any row count in `capability_matrix_required.rs`). **Existing assertions this change
  contradicts, migrated here.** Only this verb's expected answer changes: none of these suites
  declares the reaper, so the gate refuses it `503 ServiceUnavailable` naming the variable. Every
  protection stays: the malformed-query `400`s, the encoded selectors, no fall-through to an object
  or listing verb.
  - `crates/server/tests/s3_multipart_routing.rs`: the ListMultipartUploads row of
    `well_formed_multipart_shapes_answer_501_naming_the_operation` (`:716`). The `uploads&%61cl`
    row (`:811`) and the alias row (`:845`) keep their answers.
  - `crates/server/tests/multipart_gateway_seam.rs`: in
    `the_composition_root_answers_every_multipart_verb_typed`, `list_multipart_uploads` on the
    absent container `b` (`:210-217`) answers `Refused(NoSuchContainer)`; the ListMultipartUploads
    row of `MULTIPART_FORMS` (`:117-118`) is `Refused::Gated`, and both counters of
    `every_multipart_form_still_answers_501_without_entering_the_seam` (`:494-520`) stay `0`.
  - `crates/gateway-s3/src/tests/routing.rs`, `the_router_answers_each_query_route_and_reaches_no_write`
    (`:714`): the `uploads` rows (`:722-723`); keep the "a `501` names its selector" check on a row
    that still answers `501`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs`: the `ListMultipartUploads` probe case
    (`:1151-1154`) and its name in the operation list (`:1213`).
  - `crates/server/tests/s3_multipart_durability_gate.rs`: leg (E0), "ListMultipartUploads answers
    `501`" (`:616-630`, and the module doc at `:25`): it now passes the gate like Create and Abort.
  / out of scope: UploadPart, ListParts and their rows (the sibling child); Complete (#670); the
  trait and `MultipartRefusal` (no new arm); a request-body deadline for the listing verbs (the whole
  front door lacks one, `crates/gateway-s3/src/lib.rs:287` on `main`:
  #1191); single-PUT behaviour.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (9 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.24s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1193: serve paginated S3 ListMultipartUploads behind the reaper gate; one reproducible timestamp defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Bucket/state membership, resumable pages, encoding, refusals and gate behavior are falsifiable and scoped; compatibility ordering needs the separate T5 decision (`brief.md:16`, `brief.md:58`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing tracked changes while retaining the added regression test produced nine assertion failures, including the base's 501 responses, with no build failure (`reviewer-evidence/red-green.log:353`). |
| C3 Change | PASS | The requested verb is wired through the existing seam, its capability row and living architecture are updated, and sibling verbs remain outside scope (`crates/server/src/lib.rs:916`, `crates/validate/src/matrix.rs:320`, `docs/design/architecture/06-runtime-view.md:100`). |
| C4 Verification (red→green) | PASS | Reapplying the identical patch restored nine passing tests; frozen full CI is green and independent feature checks pass, subject to the synthetic-index caveat below (`reviewer-evidence/red-green.log:407`, `gate-logs/C4-ci.log:5649`, `reviewer-evidence/tikv.log:201`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Preserve the stored creation time under clock skew: an unchanged upload's Initiated advanced between responses because the renderer clamps it to now, misleading age-based clients (`crates/gateway-s3/src/multipart_listing.rs:335`, `reviewer-evidence/observations-final.log:9`). |
| T1 Structure | PASS | Metadata interpretation stays in the composition root and wire pagination stays behind the existing narrow gateway seam; no new dependency direction or persisted format is introduced (`crates/server/src/multipart.rs:200`, `crates/gateway-s3/src/multipart_listing.rs:289`). |
| T2 Shape | PASS | Shared decoding, cardinality checks and XML projection cover encoded aliases, repeated empty delimiters and unrepresentable keys without silent omission (`crates/gateway-s3/src/multipart_listing.rs:169`, `crates/gateway-s3/src/multipart_listing.rs:259`, `crates/server/tests/s3_multipart_uploads_listing.rs:1359`). |
| T3 Runtime | PASS | Listing performs bounded store reads, propagates malformed-record errors and sends no commits; the existing body-deadline deferral remains settled under #1191 (`crates/server/src/multipart.rs:204`, `crates/server/src/multipart.rs:219`, `brief.md:99`). |
| T4 Contribution | FAIL | The frozen required review is not settled: its timestamp finding reproduces and its ordering finding needs a contract decision; affected-path prior art is checked and contribution-artifact auditing is separately N/A until publish (`gate-logs/T4-batch-review.log:13`, `reviewer-evidence/prior-art.json:1126`). |
| T5 Judgment | NEEDS-HUMAN | Decide whether to retain the seam's upload-ID order as an explicit S3 deviation or authorize a contract/pagination change: AWS specifies initiation-time order for equal keys, while this slice must preserve the existing seam (`crates/gateway-core/src/lib.rs:835`, `crates/server/src/multipart.rs:251`, `brief.md:99`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the partial S3 surface and clear the release prerequisites before enabling it: #625 and prerequisite PR #1187 remain open, and setting the reaper declaration in tests does not establish a deployed custodian on the same store (`brief.md:112`, `brief.md:122`, `crates/server/tests/s3_multipart_uploads_listing.rs:297`, `reviewer-evidence/prior-art.json:1418`). |

Source paths beginning `crates/`, `docs/` or `xtask/` refer to the supplied `$PDCA_TARGET`. It is a one-commit disposable snapshot, `5636226fdb846f6dea114b319128478fd520a1d1`, labelled as pre-fix base `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`. The patch reverse-applies cleanly; the independent stash/pop run restored the tracked diff byte-for-byte. No implementation was edited.

- **The timestamp finding is an implementation defect, confirmed through the real HTTP entry point.** An isolated probe crate reuses the supplied test harness and links the target crates. It creates an upload, restamps its canonical record one hour ahead under `WALL_CLOCK_SOURCE`, and requests two listings. The stored time stays `2026-12-11T16:49:50.000Z`; the responses show `15:49:50.000Z` and `15:49:51.000Z`. The exact-value assertion fails (`reviewer-evidence/observations-final.log:9`). The seam promises creation time (`crates/gateway-core/src/lib.rs:612`), as does [AWS's Initiated definition](https://docs.aws.amazon.com/AmazonS3/latest/API/API_MultipartUpload.html). Render that stored time without the Last-Modified clamp and add a future-stamp regression; the Date header can retain its response clock. This is the timestamp finding already in the frozen T4 log, counted once. Reproduce from this directory with `CARGO_TARGET_DIR="$PWD/reviewer-evidence/cargo-target" TMPDIR="$PWD/reviewer-evidence" cargo test --offline --manifest-path reviewer-evidence/pdca-reviewer-1193-probe/Cargo.toml --test observations reviewer_future_initiated_preserves_stored_creation -- --nocapture`.

- **Ordering requires a scope decision.** A second HTTP probe assigns the lexicographically smaller upload ID a later creation time and observes it first (`reviewer-evidence/observations-final.log:7`). That follows the target's explicit seam contract and the paging regression (`crates/gateway-core/src/lib.rs:835`, `crates/server/tests/s3_multipart_uploads_listing.rs:1138`), but differs from [AWS's equal-key initiation-time ordering](https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListMultipartUploads.html). A wire-only sort would also conflict with the current ID-based resume predicate (`crates/gateway-s3/src/multipart_listing.rs:250`). This frozen finding therefore belongs to T5's human contract decision, not an instruction to silently widen the implementation scope.

- **Verification supports the requested behavior, with explicit evidence limits.** The independent red/green run agrees with `gate-logs/C4-verify.log:12`. Full CI completed with two failed checks, both caused by the disposable snapshot's missing `.github/advisory-db` gitlink: its index-dependent test fails and the advisory audit cannot run (`reviewer-evidence/ci.log:4313`, `reviewer-evidence/ci.log:4331`; assertion at `xtask/tests/advisory_db.rs:67`). The remaining checks, including simulation, passed. This is a harness-state caveat, not a patch defect; the frozen run actually exercised the pinned advisory checks and finished green (`gate-logs/C4-ci.log:4938`, `gate-logs/C4-ci.log:5649`). The independent TiKV and server tikv/etcd clippy commands both finish successfully (`reviewer-evidence/tikv.log:102`, `reviewer-evidence/tikv.log:201`). The named external dependencies, typos and the docs renderer, ran successfully here (`reviewer-evidence/ci.log:2`, `reviewer-evidence/ci.log:7`).

The frozen diff-coverage wrapper reported that its patch would not apply to `origin/main`, so its result proves no coverage percentage (`gate-logs/C4-diff-cov.log:10`). This is a stacked-base caveat, not a compile failure of the supplied target. Independent LLVM coverage of the nine listing tests measures 56/56 added executable adapter lines and 156/166 added executable listing-module lines; it does not claim branch coverage, validate-crate coverage or mutation adequacy (`reviewer-evidence/coverage-summary.txt:8`, `reviewer-evidence/coverage-summary.txt:11`). The mutant row is pending for the settled round, and supplies no mutation verdict yet (`check-gates.json:66`).

The affected-path prior-art check is complete for the available GitHub history: commit history was queried for all 21 changed paths, and changed filenames were checked for all 26 returned closed/unmerged PRs. Only #647 overlaps, in the server and runtime document; its actual patches concern segmented object reads/publication, and its [closure discussion](https://github.com/getwyrd/wyrd/pull/647) requests smaller changes. It does not contain a rejected ListMultipartUploads implementation (`reviewer-evidence/prior-art.json:1417`). The contribution-artifact gate is **N/A**: the PR description is intentionally drafted after Check and its substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`).

Release status was investigated rather than assumed: [#625](https://github.com/getwyrd/wyrd/issues/625) is open, [#633](https://github.com/getwyrd/wyrd/issues/633) is closed, and [#668's PR #1187](https://github.com/getwyrd/wyrd/pull/1187) is open. An open tracking issue is not proof that its code is absent; the human must discharge the brief's explicit release obligation and confirm the deployment topology.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1193 ListMultipartUploads

Bottom line: the red→green evidence holds up, and paging, bucket filtering, the error-on-bad-record rule and the parameter rules survived every attack I tried. What I could refute is narrower: the listing's handling of creation times. It follows three different rules, and the docs and the test's own check promise something the code does not do. I reproduced one case and showed that two mutants (deliberately broken copies of the code) survive every suite. Both blocking T4 findings are real. Both turn on decisions that sit outside this child's scope.

## Findings

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/multipart_listing.rs:335` (also `docs/design/architecture/06-runtime-view.md:100`, `crates/server/src/multipart.rs:91-92`): **T4 blocking finding #2 is confirmed, with a reproduction.** The runtime doc says "The creation time is the wall-clock time the upload's record was stamped with", and the module doc says the listing "hands a session's stamp on as a wall-clock time". The wire layer does something else: it caps `<Initiated>` at its own clock reading (`shown_modified`). **Concrete case:** I added a probe to a scratch copy of the patched tree. It plants a canonical `WALL_CLOCK_SOURCE` session stamped one day ahead of the gateway's clock, which is what happens when a peer gateway's clock runs ahead. The listing answered `<Initiated>2026-12-11T16:01:39.000Z`, but the stored stamp is `2026-12-12T16:01:39`. The test file's own check, `expect_initiated_as_created` (`crates/server/tests/s3_multipart_uploads_listing.rs:382-398`, "never a time the listing made up"), fails on that answer. The cap follows the ListObjects precedent (#768). The rubric says timestamps are "never fabricated". A human has to choose one: keep the cap and say so in both docs, or show the stamp as stored. As shipped, the docs and the test's own check claim something the code does not do.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:335` and `:342-346`: the cap and the `Date` header the listing sets are not covered by any test. In a scratch copy I applied two mutants: (a) `shown_modified(Some(upload.initiated), None)`, which removes the cap, and (b) `date_header(now_secs).filter(|_| false)`, which drops the `Date` header. Both survived the whole listing suite (9 tests, plus my probe, which passes under (a)), `wyrd-gateway-s3 --lib` (106), `multipart_gateway_seam` (7), `s3_multipart_durability_gate` (1) and `s3_multipart_routing` (11). No test plants a future-stamped wall-clock session: `backdate` (`s3_multipart_uploads_listing.rs:186`) only goes back to 2001. No test reads the listing's `Date` header. The diff-coverage gate did not run (the patch does not apply on `origin/main`), so no gate flags these lines. Whatever the decision above, add one wire leg that uses `restamp` (`:161`) to plant a stamp ahead of now and assert the chosen answer, and, if the cap stays, that `Date` ≥ `<Initiated>`.

- NEEDS-HUMAN [human] — `crates/server/src/multipart.rs:234-240`: one session on a foreign clock fails the **whole bucket's** listing (`500`) on every page and every prefix. The test confirms this at `s3_multipart_uploads_listing.rs:1040-1061`, including `prefix=wall`, which would not name the upload. Clients cannot see any other upload in that bucket until an operator runs `wyrd mpu abort`, and listing is how clients find abandoned uploads to abort. The same response code already has a narrower answer: when no date can be rendered it leaves `<Initiated>` out (`multipart_listing.rs:335`, `.and_then(iso8601)`). The rubric's serialization-identity rule names that answer: "Absent timestamps … are omitted from responses, never fabricated". Round 4's reviewer asked for an explicit error, so the builder did what it was asked. Leaving the field out would neither invent a date nor drop the upload. So the code now has three rules for a creation stamp it cannot show truthfully: fail the bucket (foreign clock), replace it with now (stamp ahead of this gateway), leave it out (no renderable date). Pick one on purpose.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/multipart_listing.rs:294` / `:250-253`, `crates/server/src/multipart.rs:251-255`: **T4 blocking finding #1 is real, but the fix sits outside this child.** S3 orders a key's uploads by initiation time. This listing orders them by random upload id, so for two Creates on key `k`, the newer upload lists first whenever its minted id sorts lower, about half the time. The order is fixed by the existing seam contract (`crates/gateway-core/src/lib.rs:835`, "sorted by key, then upload id"), and the brief puts the trait out of scope. The resume rule (`upload id > upload-id-marker`, the rule the AWS docs give) only avoids loss and repetition over upload-id order. Sorting by time without changing the marker would lose or repeat uploads. The real fixes are time-ordered upload ids (#668's minting) or a seam change. That calls for a recorded rejection or a tracking issue, not another build round. T4 is gating, so this blocks until a human records it.

## Attempted to refute, could not

- **Red→green evidence.** The frozen `C4-verify.log` shows all 9 tests red on the base by assertion (`501 NotImplemented` where `200`/`503`/`404`/`400`/`500` was expected), never by a build error. I re-ran the patched tree and all 9 original tests passed. The tests go through `serve_s3` and a real `Gateway` over redb. Only the metadata store is wrapped, and its `scan` answers in **descending** order (`s3_multipart_uploads_listing.rs:98-102`), so dropping either sort key fails the paging test. The time check reads the stored record back rather than echoing the response (`:382-398`). The tests prove real behaviour, not something they set up themselves.
- **Paging.** Checked: page breaks inside one key's uploads, a `key-marker` alone (resumes after every upload of that key), `prefix` applied before the page is cut, a page that ends exactly on the last matching upload (not truncated), `max-uploads` clamped above 1,000, and `>` against `>=` on the upload-id marker (would repeat, and is caught). No loss or repetition found.
- **Keys holding `\r`.** Written raw, `\r` would read back as `\n` and break resuming. It goes out as `&#xD;` (`crates/gateway-s3/src/error.rs:31`), so `NextKeyMarker` reads back exactly.
- **Bucket filter and key space.** `b/` cannot match `b2/…`. `mpuctl` and `mpufence` cannot match `mpu:` (`crates/core/src/multipart/keys.rs:342-361`). Garbage at an `mpu:` key, and a record at a key that names no upload id, both answer `500` (tested at `:912-949`).
- **Exit for a foreign-clock session in `Completing`.** The client's Abort answers `409` for it, but the operator abort fences `Completing` (`crates/core/src/multipart/abort.rs:370-396`), and `wyrd mpu abort` exists (`crates/server/src/cli/mpu.rs:38`). The error message points to a real exit.
- **Malformed parameter values.** `prefix=%FF` decodes leniently to U+FFFD (`crates/gateway-s3/src/routing.rs:343-360`). ListObjects' `query_param` already does the same, so this is not new to this diff and I did not raise it.

Scratch note: my build copy under `$PDCA_SCRATCH/pdca-adversary-1193-mut` has been removed. Early on I created an empty `.probe` file in the grounding checkout (`target/`). It sits inside this leaf's sandbox and the harness will dispose of it. It changes nothing.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:335`: Preserve the stored initiation time instead of passing it through `shown_modified`. That helper computes `min(stored, response_clock)` (`crates/gateway-s3/src/dates.rs:94`), implementing the cap for `Last-Modified`. With clock skew or rollback, an upload created at 12:00 is reported as initiated at 11:59 and then 11:59:01 on successive requests, although its session never changed. This contradicts the creation-time contract (`crates/gateway-core/src/lib.rs:612`) and can mislead clients comparing upload ages. Render the validated wall-clock initiation timestamp directly with `iso8601`; add a future-stamped wall-clock session case asserting the stored time survives rendering. The current timestamp regression only backdates a session (`crates/server/tests/s3_multipart_uploads_listing.rs:826`). This confirms the frozen T4 timestamp finding, rather than adding a second instance.

No additional reuse, simplification, or efficiency findings. The frozen T4 ordering concern is not counted as an introduced implementation defect: this diff follows the unchanged key-then-upload-ID contract at `crates/gateway-core/src/lib.rs:835`, and the brief excludes changing that trait contract.

Validation used the frozen logs: CI and the nine-test red/green check passed; diff coverage was not measured because the patch did not apply to `origin/main`. No tests were rerun and no target files were modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (upload keys, IDs and creation times), external access credentials, diagnostic logs. Boundaries: Internet → S3 gateway (L1) → zonal metadata (L4), including bucket isolation in the single-owner Alpha namespace.

- No security findings in this diff. The new read-only listing retains SigV4 authentication (`crates/gateway-s3/src/dispatch.rs:51`) and reaper/body checks before entering the metadata seam (`crates/gateway-s3/src/multipart.rs:217`), preserving §14.5 External-principal impersonation and admission protections. Session keys and records are decoded before use, and root-parent plus bucket-prefix filtering prevents another bucket's uploads from appearing (`crates/server/src/multipart.rs:219`; §14.2, §14.5 Cross-tenant read / traversal, interpreted with ADR-0046's Alpha scope). Parameter cardinality, page-size bounds and XML projection remain explicit (`crates/gateway-s3/src/multipart_listing.rs:90`, `:108`, `:260`; §14.4 Gateway tampering / denial of service). No dependency, CI, GC, fencing or lease mitigation is weakened.

The §14.6–§14.7 abuse-case review found regression assertions for bucket separation, malformed records, foreign clocks, XML controls and the reaper gate in `crates/server/tests/s3_multipart_uploads_listing.rs:811`, `:896`, `:990`, `:1278` and `:1397`. No threat-model update is required by this diff.

Reading review only; no builds or tests run. Frozen C4 evidence reports CI passing and all nine listing tests green, with nine assertion failures before the fix. Diff coverage was not measured because the patch did not apply to origin/main. This advisory does not override the recorded gate results.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Preserve the stored creation time under clock skew: an unchanged upload's Initiated advanced between responses because the renderer clamps it to now, misleading age-based clients (`crates/gateway-s3/src/multipart_listing.rs:335`, `reviewer-evidence/observations-final.log:9`).
- [ ] T5 Judgment — Decide whether to retain the seam's upload-ID order as an explicit S3 deviation or authorize a contract/pagination change: AWS specifies initiation-time order for equal keys, while this slice must preserve the existing seam (`crates/gateway-core/src/lib.rs:835`, `crates/server/src/multipart.rs:251`, `brief.md:99`).
- [ ] Validation — fitness-to-purpose — Accept the partial S3 surface and clear the release prerequisites before enabling it: #625 and prerequisite PR #1187 remain open, and setting the reaper declaration in tests does not establish a deployed custodian on the same store (`brief.md:112`, `brief.md:122`, `crates/server/tests/s3_multipart_uploads_listing.rs:297`, `reviewer-evidence/prior-art.json:1418`).
- [ ] `crates/gateway-s3/src/multipart_listing.rs:335` (also `docs/design/architecture/06-runtime-view.md:100`, `crates/server/src/multipart.rs:91-92`): **T4 blocking finding #2 is confirmed, with a reproduction.** The runtime doc says "The creation time is the wall-clock time the upload's record was stamped with", and the module doc says the listing "hands a session's stamp on as a wall-clock time". The wire layer does something else: it caps `<Initiated>` at its own clock reading (`shown_modified`). **Concrete case:** I added a probe to a scratch copy of the patched tree. It plants a canonical `WALL_CLOCK_SOURCE` session stamped one day ahead of the gateway's clock, which is what happens when a peer gateway's clock runs ahead. The listing answered `<Initiated>2026-12-11T16:01:39.000Z`, but the stored stamp is `2026-12-12T16:01:39`. The test file's own check, `expect_initiated_as_created` (`crates/server/tests/s3_multipart_uploads_listing.rs:382-398`, "never a time the listing made up"), fails on that answer. The cap follows the ListObjects precedent (#768). The rubric says timestamps are "never fabricated". A human has to choose one: keep the cap and say so in both docs, or show the stamp as stored. As shipped, the docs and the test's own check claim something the code does not do.
- [ ] `crates/gateway-s3/src/multipart_listing.rs:335` and `:342-346`: the cap and the `Date` header the listing sets are not covered by any test. In a scratch copy I applied two mutants: (a) `shown_modified(Some(upload.initiated), None)`, which removes the cap, and (b) `date_header(now_secs).filter(|_| false)`, which drops the `Date` header. Both survived the whole listing suite (9 tests, plus my probe, which passes under (a)), `wyrd-gateway-s3 --lib` (106), `multipart_gateway_seam` (7), `s3_multipart_durability_gate` (1) and `s3_multipart_routing` (11). No test plants a future-stamped wall-clock session: `backdate` (`s3_multipart_uploads_listing.rs:186`) only goes back to 2001. No test reads the listing's `Date` header. The diff-coverage gate did not run (the patch does not apply on `origin/main`), so no gate flags these lines. Whatever the decision above, add one wire leg that uses `restamp` (`:161`) to plant a stamp ahead of now and assert the chosen answer, and, if the cap stays, that `Date` ≥ `<Initiated>`.
- [ ] `crates/server/src/multipart.rs:234-240`: one session on a foreign clock fails the **whole bucket's** listing (`500`) on every page and every prefix. The test confirms this at `s3_multipart_uploads_listing.rs:1040-1061`, including `prefix=wall`, which would not name the upload. Clients cannot see any other upload in that bucket until an operator runs `wyrd mpu abort`, and listing is how clients find abandoned uploads to abort. The same response code already has a narrower answer: when no date can be rendered it leaves `<Initiated>` out (`multipart_listing.rs:335`, `.and_then(iso8601)`). The rubric's serialization-identity rule names that answer: "Absent timestamps … are omitted from responses, never fabricated". Round 4's reviewer asked for an explicit error, so the builder did what it was asked. Leaving the field out would neither invent a date nor drop the upload. So the code now has three rules for a creation stamp it cannot show truthfully: fail the bucket (foreign clock), replace it with now (stamp ahead of this gateway), leave it out (no renderable date). Pick one on purpose.
- [ ] `crates/gateway-s3/src/multipart_listing.rs:294` / `:250-253`, `crates/server/src/multipart.rs:251-255`: **T4 blocking finding #1 is real, but the fix sits outside this child.** S3 orders a key's uploads by initiation time. This listing orders them by random upload id, so for two Creates on key `k`, the newer upload lists first whenever its minted id sorts lower, about half the time. The order is fixed by the existing seam contract (`crates/gateway-core/src/lib.rs:835`, "sorted by key, then upload id"), and the brief puts the trait out of scope. The resume rule (`upload id > upload-id-marker`, the rule the AWS docs give) only avoids loss and repetition over upload-id order. Sorting by time without changing the marker would lose or repeat uploads. The real fixes are time-ordered upload ids (#668's minting) or a seam change. That calls for a recorded rejection or a tracking issue, not another build round. T4 is gating, so this blocks until a human records it.
- [ ] `crates/gateway-s3/src/multipart_listing.rs:335`: Preserve the stored initiation time instead of passing it through `shown_modified`. That helper computes `min(stored, response_clock)` (`crates/gateway-s3/src/dates.rs:94`), implementing the cap for `Last-Modified`. With clock skew or rollback, an upload created at 12:00 is reported as initiated at 11:59 and then 11:59:01 on successive requests, although its session never changed. This contradicts the creation-time contract (`crates/gateway-core/src/lib.rs:612`) and can mislead clients comparing upload ages. Render the validated wall-clock initiation timestamp directly with `iso8601`; add a future-stamped wall-clock session case asserting the stored time survives rendering. The current timestamp regression only backdates a session (`crates/server/tests/s3_multipart_uploads_listing.rs:826`). This confirms the frozen T4 timestamp finding, rather than adding a second instance.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- [ ] **The acceptance cases do not distinguish correct filtering from an unfiltered session listing.** `brief.md:50` promises sessions “for the bucket it names,” and `brief.md:61` includes `prefix`, but A–E require neither a second populated bucket nor a non-empty prefix. This matters because session keys are global `mpu:<upload-id>` keys (`crates/core/src/multipart/keys.rs:440`), with the parent stored in the record (`crates/core/src/multipart/session.rs:305`); state filtering alone does not establish bucket isolation. Likewise, the cited ListObjects implementation explicitly filters keys by prefix before paging (`crates/gateway-s3/src/listing.rs:100`). An implementation that checks bucket existence but omits parent and prefix filtering could satisfy the stated fixtures. Revise A/B to require sessions in two buckets, matching and nonmatching prefixes, and exact returned key/id sets across pages, including an empty prefix match.
- [ ] **The declared conflict contradicts the ordering instruction.** `brief.md:101` leaves `Conflicts with` empty, while `brief.md:105` explicitly says #1194 “conflicts with this one” and must build afterward because it edits the same listing area and suite rows. Populate the conflict field with #1194 and make the required successor ordering explicit in the dependency declarations for that child; do not rely solely on this paragraph. The supplied `dependency-state.json:2` validates only #668 as existing and COMPLETE, so it supplies no evidence that the #1194 relationship is recorded. The repo/branch and #668 themselves resolve: origin is `getwyrd/wyrd`, `origin/main` is the reviewed commit, and `f69e011` is its direct child, consistent with the brief's prerequisite warning.
- [ ] T5 Judgment — Confirm prerequisite integration and release ordering before ready/merge—#1187 remains unmerged and #625 remains open, so the brief’s release obligation is not discharged; `review-pr-state.jsonl:2`, `review-dependencies.jsonl:1`, `brief.md:122`.
- [ ] T5 Judgment — Confirm prerequisite integration and discharge the #625 release condition before readiness/merge — #1187 remains open and #625 remains open despite merged reaper work, so passing listing tests alone do not settle the brief's release obligations; `brief.md:112`, `brief.md:122`, `reviewer-prior-art.json:2`.
- [ ] `crates/server/src/multipart.rs:222` (rendered at `crates/gateway-s3/src/multipart_listing.rs:332`): `initiated` is `created_at_millis()` whatever the session's `clock_source()`. Core treats a session under another clock name as a real case: the reaper "never judges" it (`crates/core/src/multipart/session.rs:199-208`), and `wyrd mpu expire` exists for it (`session.rs:105-111`). The listing still shows its stamp as wall time, so a session stamped by a logical clock would list `<Initiated>1970-01-01T…`. The rubric's *serialization identity* class says timestamps are never fabricated as epoch-1970 or sent unvalidated. Today the only production writer stamps `WALL_CLOCK_SOURCE` (`multipart.rs:130`), so it is low severity. Tagged [human] because the clean fix is not inside this brief: `ListedUpload::initiated` is a plain `u64` in the seam (`crates/gateway-core/src/lib.rs:613`), so leaving the time out for a foreign clock means making it optional, a seam change the brief keeps out of scope ("the trait … no new arm"). Decide whether to file a follow-up, or accept wall-only stamping as the stated invariant (the module doc already states it, `multipart.rs:71-73`).
- [ ] C5 Causal adequacy — Settle the mutation-evidence obligation before claiming surviving-mutant adequacy — the scheduled C5-mutants row is pending and has no execution log; behavioral red→green and source review do not establish its result; `check-gates.json:66`.
- [ ] T5 Judgment — Resolve the stated release-order prerequisites before readiness/merge — PR #1187 remains unmerged and #625 remains open; the known merged reaper PR covers only its first part, while #633 is closed; `brief.md:112`, `brief.md:122`, `reviewer-dependencies.json:5`, `reviewer-dependencies.json:19`, `reviewer-dependencies.json:38`.
- [ ] T5 Judgment — Decide whether to retain the specified key/upload-ID order or re-enter Plan for S3 initiation-time ordering — the seam explicitly requires ID order and pagination compares IDs, so changing only the sort can lose uploads (`crates/gateway-core/src/lib.rs:835`, `crates/server/src/multipart.rs:231`, `crates/gateway-s3/src/multipart_listing.rs:250`).
- [ ] `crates/server/src/multipart.rs:222` (`initiated: session.created_at_millis()`) shows a session stamped under a non-wall clock as a 1970 date. **Reproduced:** in a scratch copy I took a Create'd session, set `"clock_source":"dst-logical"` and `"created_at_millis":5` (still canonical, `decode_session_record` accepts it), and listed `b`. The answer was `200 … <Upload><Key>foreign</Key>…<Initiated>1970-01-01T00:00:00.000Z</Initiated>`. The rubric's *serialization identity* class forbids exactly this ("never fabricated (epoch-1970)"). The codebase expects foreign-clock records to exist: the reaper never judges them (`crates/core/src/multipart/session.rs:203-208`), and `crates/core/src/multipart/expire.rs:37-40` names restores and hand edits as their source. So the server refuses to age these sessions, but the listing hands S3 clients a made-up age. A client-side "abort uploads older than N days" sweep would then abort a live upload. Three places claim more than the code does: the module doc's "the only production writer" (`crates/server/src/multipart.rs:70-73`), `crates/gateway-s3/src/multipart_listing.rs:281-285`, and `docs/design/architecture/06-runtime-view.md:100` ("with its creation time"). The test helper `crates/server/tests/s3_multipart_uploads_listing.rs:353-355` checks `<Initiated>` against `created_at_millis` without looking at `clock_source`, so it locks the current behaviour in. The clean fix is to make `ListedUpload::initiated` an `Option<u64>` (`crates/gateway-core/src/lib.rs:613`) and leave `<Initiated>` out for non-`WALL_CLOCK_SOURCE` sessions, the same way ListObjects leaves out an unknown `LastModified`. That changes a seam type, and the brief puts the seam out of scope. That is why this is tagged `[human]`: either allow the seam change in this PR or defer it with a tracking issue.
- [ ] `crates/server/src/multipart.rs:228-232` sorts one key's uploads by upload id. T4 blocks on this twice; both entries are the same finding. It cites S3's "ascending initiation time" order. But this sort is exactly the seam contract that existed before this PR (`crates/gateway-core/src/lib.rs:682`, `:835`), and the brief told the builder to follow it. S3's own resume rule only works over upload-id order: `upload-id-marker` resumes after uploads with a "lexicographically greater" id. Sorting by initiation time and resuming by id would lose or repeat uploads whenever a page breaks inside one key. The two S3 rules agree only if upload ids are minted in time order, which would be a core change. The builder cannot clear this gate row by iterating inside scope, so sending it back as `[impl]` would waste a round. The human should either reject the finding with the reason above, or open an issue for time-ordered upload ids. Possible client impact if left as is: a client that treats the last listed upload of a key as the newest gets an arbitrary one.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Preserve the stored creation time under clock skew: an unchanged upload's Initiated advanced between responses because the renderer clamps it to now, misleading age-based clients (`crates/gateway-s3/src/multipart_listing.rs:335`, `reviewer-evidence/observations-final.log:9`).; `crates/gateway-s3/src/multipart_listing.rs:335` and `:342-346`: the cap and the `Date` header the listing sets are not covered by any test. In a scratch copy I applied two mutants: (a) `shown_modified(Some(upload.initiated), None)`, which removes the cap, and (b) `date_header(now_secs).filter(|_| false)`, which drops the `Date` header. Both survived the whole listing suite (9 tests, plus my probe, which passes under (a)), `wyrd-gateway-s3 --lib` (106), `multipart_gateway_seam` (7), `s3_multipart_durability_gate` (1) and `s3_multipart_routing` (11). No test plants a future-stamped wall-clock session: `backdate` (`s3_multipart_uploads_listing.rs:186`) only goes back to 2001. No test reads the listing's `Date` header. The diff-coverage gate did not run (the patch does not apply on `origin/main`), so no gate flags these lines. Whatever the decision above, add one wire leg that uses `restamp` (`:161`) to plant a stamp ahead of now and assert the chosen answer, and, if the cap stays, that `Date` ≥ `<Initiated>`.; `crates/gateway-s3/src/multipart_listing.rs:335`: Preserve the stored initiation time instead of passing it through `shown_modified`. That helper computes `min(stored, response_clock)` (`crates/gateway-s3/src/dates.rs:94`), implementing the cap for `Last-Modified`. With clock skew or rollback, an upload created at 12:00 is reported as initiated at 11:59 and then 11:59:01 on successive requests, although its session never changed. This contradicts the creation-time contract (`crates/gateway-core/src/lib.rs:612`) and can mislead clients comparing upload ages. Render the validated wall-clock initiation timestamp directly with `iso8601`; add a future-stamped wall-clock session case asserting the stored time survives rendering. The current timestamp regression only backdates a session (`crates/server/tests/s3_multipart_uploads_listing.rs:826`). This confirms the frozen T4 timestamp finding, rather than adding a second instance.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
