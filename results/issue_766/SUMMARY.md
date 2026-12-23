# Result — issue 766 / s3-copy-object

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the S3 gateway cannot copy an object. A `PUT /bucket/key` carrying `x-amz-copy-source` is
  refused `501 NotImplemented` (`crates/gateway-s3/src/dispatch.rs:272-279`). S3 has no rename, so
  `aws s3 mv` between keys is a copy then a delete, and it fails; so does `aws s3 cp s3://… s3://…`.
  #504 added the refusal because the header used to be ignored and the destination was overwritten
  with an empty body. The feature itself was never built.
- Success criterion: `crates/server/tests/s3_copy_object.rs` passes over the real HTTP path, RED on
  the base by assertion (every copy answers 501 there):
  (a) a copy to another key, and to another bucket, answers 200 with a `<CopyObjectResult>`, and a
  GET of the destination returns the source's bytes, for an empty object, one of several chunks, and
  one published by CompleteMultipartUpload; the source is unchanged;
  (b) `ETag` and `LastModified` in the answer are those a HEAD of the destination then shows, and the
  time is the one the commit stored, also when an overwrite moved it past the prior's (§3; pinned
  below the wire, see Test file);
  (c) with no directive or `COPY` the destination keeps the source's `Content-Type`, even when the
  request carries another; with `REPLACE` it takes the request's; any other directive is
  `400 InvalidArgument`;
  (d) a copy onto itself is `400 InvalidRequest`, however the source is spelled, and succeeds with
  `REPLACE`, bytes unchanged;
  (e) a missing source key is `404 NoSuchKey`; a missing source or destination bucket is
  `404 NoSuchBucket`; a source with `?versionId=` is refused `501`; a malformed source is `400`;
  (f) each of the four `x-amz-copy-source-if-*` headers is honoured, a failed one answering
  `412 PreconditionFailed`, never 304;
  (g) a source over the single-PUT ceiling is `400 EntityTooLarge`;
  (h) **every refusal, and a copy whose source bytes fail partway, leaves the destination's earlier
  content and metadata exactly as they were**, or absent if it was absent. The partial failure
  answers `500 InternalError`, asserted before the destination is checked.
  Recorded in `build-notes.md`, with the commands: real `aws s3 mv` and `aws s3 cp` between two keys
  and two buckets against a running gateway, for an object under 8 MiB.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: serve CopyObject by reading the source and writing the destination through the ordinary
  write path, then move its capability-matrix row.

  **§1. The copy rewrites the bytes; it never shares chunks (decided at Plan).** GC and every delete
  path assume one owner per chunk, so two objects naming one chunk would let deleting either destroy
  both. The comment at `dispatch.rs:269-271` still suggests sharing the chunk map: replace it. Going
  through the ordinary PUT path also brings the leases, the size ceiling, the bucket-deletion fence
  and the compare-and-set commit with it, so proposal 0016's staging machinery is not needed: no
  staged state outlives the request.

  **§2. One generation of the source.** Bytes, size, `ETag`, content type and conditionals all come from
  the single resolve that `get_object_streaming` does (`crates/server/src/lib.rs:703`), never from a
  HEAD followed by a read. `serve_get` gives the reason (`object.rs:41-48`). Pin it in the S3 crate's
  unit tests with a gateway double whose `head_object` fails the test.

  **§3. The answer describes what this copy committed.** `put_object_streaming` returns only the ETag.
  The time it stamps (`crates/server/src/lib.rs:687-692`) is only a proposal: on an overwrite the
  commit stores `max(proposed, prior.modified + 1 ms)` (`overwrite_modified`,
  `crates/core/src/metadata/ops.rs:425`, applied at `:611`), and neither `CommitOutcome` nor
  `commit_written` (`lib.rs:393`) hands that back. So the answer must carry the **stored** time: for
  an overwrite, the rule applied to the exact prior record the winning commit required; for a
  create, the proposed time. Returning the proposed time is wrong, and so is reading it back after
  the commit, which could show another writer's object. Do chooses between carrying the time out of
  the commit and deriving it in `commit_written` from the `prior` it passed. If it derives, mind
  that `overwrite_modified` logs a warning for a prior over a day ahead, which must not appear
  twice. The stored rule itself does not change. If the seam grows a method, give it a
  default body, as `delete_objects` has (`gateway-core/src/lib.rs:486`), so the test gateways
  need no edits. Render times with `shown_modified` and `iso8601`, and quote the ETag as PUT does.
  The ETag of a copy is that of a single PUT, so it differs from a multipart source's.

  **§4. Only signed copy headers count.** `sigv4::verify` does not require every `x-amz-*` header to be
  signed, which was harmless while this header only led to a refusal. Once it is served, someone on
  the path could add it to a signed PUT and change what the request does. So a request whose
  `x-amz-copy-source`, `x-amz-copy-source-if-*` or `x-amz-metadata-directive` is not in
  `SignedHeaders` is refused `403 AccessDenied`, as S3 does, with nothing written.
  `s3_copy_object_guard.rs:191` sends exactly that request: keep the test, change its expected answer
  from 501 to 403, and keep its check that the destination survives.

  **§5. The destination is held to the PUT rules**, in the PUT's order: bucket name (`:295`), key length
  (`:301`). The request body must be empty and must match its signature; a non-empty one is refused
  `400 InvalidRequest`, never stored and never silently dropped. An absent `Content-Length` is fine.
  Reading that body waits on the client: put `// deferred: #1191` there, as CreateBucket does
  (`bucket.rs:352-355`).

  **§6. The source header.** `/bucket/key` or `bucket/key`, percent-encoded. Take off a `?versionId=`
  suffix before decoding, decode once, then split on the first `/`. "Onto itself" compares the
  decoded names. An encoded `?` is part of the key. `+` is a literal plus, as in the request path.

  **§7. Conditionals.** Reuse `evaluate_conditionals` (`object.rs:530`) over the source headers. Its
  `NotModified` verdict becomes 412 here. Its precedence rules are the ones S3 documents for copy.

  **§8. The capability matrix.** Move `CopyObject` to `supported, not checked (#735)`
  (`crates/validate/src/matrix.rs:302`), as every newly served verb did; `218dd48`, `07e20ca` and
  `263dbf0` are the precedents. The issue asks for `required`; that needs a check inside the tool
  that performs a copy and reads it back, which is #735's work. Say so in the PR.
  **This was the last `unsupported` row**, so tests that loop over the shipped profile's refusals
  would now loop over nothing and pass. Move them to a test-local profile, and keep one simulated
  smoke run (`smoke/sim.rs`) that probes a test-local unsupported row and sees `unexpected-support`.
  The `smoke_loopback.rs` legs that need the real binary to probe a refused CopyObject cannot survive;
  remove them, as `218dd48` did for DeleteBucket, and fix the `probed >= 1` assertion (`:1849`).
  Files: `src/smoke/sim.rs`, `tests/capability_matrix.rs`, `tests/capability_matrix_required.rs`,
  `tests/smoke_loopback.rs`, `tests/s3_client_smoke_verbs.rs`.

  **§9. Docs, same PR.** `docs/design/architecture/05-building-block-view.md`: a short CopyObject
  paragraph beside the S3 gateway text (`:137`), stating the rewrite, the ceiling and the 8 MiB limit
  below. Proposal 0017 `:215`, `:231`, `:236`: CopyObject is served, `mv` is no longer blocked.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: fail —                build, or it ran and failed).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — the -p wyrd-gateway-s3 --test copy target executed 0 tests, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_766/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.77s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #766: enable S3 CopyObject and small-object `aws s3 cp`/`mv` without damaging destinations on refusal or source-read failure — no new in-scope patch defect found; fitness remains a human decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The agreed outcome is falsifiable over HTTP, including atomic destination preservation, stored publication time and the six carry-forward corrections; multipart copying remains expressly outside scope (`brief.md:13`, `brief.md:169`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the production changes while retaining the new wire test compiled successfully and produced 14 assertion failures against the old 501 response; only the response-parser test passed (`review-red-wire.log:9`, `review-red-wire.log:38`). |
| C3 Change | PASS | Successful copies preserve source bytes and publish independent destination data; refusals preserve existing or absent destinations, as exercised by the restored HTTP suite (`crates/server/tests/s3_copy_object.rs:534`, `crates/server/tests/s3_copy_object.rs:1208`; `review-green-restored.log:26`). |
| C4 Verification (red→green) | PASS | Independently observed 14 red assertions → all 15 wire tests green, plus two guard tests, 12 copy unit tests and the stored-time test; the frozen selector errors are harness faults, with diff coverage still unmeasured (`review-green-restored.log:26`, `review-stored-time.log:8`, `gate-logs/C4-diff-cov.log:16`). |
| C5 Causal adequacy | PASS | The missing operation is supplied through one source resolve and the ordinary atomic write; chunk ownership and the winning commit's timestamp are preserved, with no capability probe masking a load-time cause (`crates/gateway-s3/src/copy.rs:145`, `crates/server/src/lib.rs:413`, `crates/server/tests/s3_copy_object.rs:636`). |
| T1 Structure | PASS | The S3 layer stays behind the object trait, and the compatible default avoids unrelated backend changes; the independent dependency and shared-global scanners pass (`crates/gateway-core/src/lib.rs:416`, `review-blackbox.log:3`, `review-statics.log:3`). |
| T2 Shape | PASS | Shared parsing/formatting and omission of unrepresentable response fields preserve wire conventions; the living architecture explains the new operation and limits, and formatting, spelling and docs lint passed (`crates/gateway-s3/src/copy.rs:398`, `docs/design/architecture/05-building-block-view.md:139`). |
| T3 Runtime | PASS | Real HTTP tests establish ceiling rejection, partial-source failure without publication, and survival after source-chunk reclamation; real AWS CLI copies and moves retain the correct bytes (`crates/server/tests/s3_copy_object.rs:1181`, `crates/server/tests/s3_copy_object.rs:1208`, `review-aws-cli.log:43`). |
| T4 Contribution | PASS | All 23 affected paths and all 28 closed/unmerged PR file lists were checked for prior art; no earlier CopyObject implementation or rejected equivalent was found, and API docs are current; publish-only contribution artifacts are N/A for this round (`review-prior-art.json:1`, `docs/design/architecture/05-building-block-view.md:139`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | All six carry-forward corrections are covered, and unsupported-operation tests remain substantive after the shipped profile loses its final refusal; the 307-test validator rerun passes (`crates/server/tests/s3_copy_object.rs:469`, `crates/gateway-s3/src/tests/copy.rs:286`, `review-validator.log:57`, `review-validator.log:412`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the agreed CopyObject limits for this release — real CLI cp/mv passed at 128 KiB, but default multipart copies from 8 MiB remain outside support (#1284), the single-PUT ceiling still applies, and the validator does not yet certify copies (#735) (`docs/design/architecture/05-building-block-view.md:139`, `crates/validate/src/matrix.rs:293`, `review-aws-cli.log:43`). |

Source citations are relative to `$PDCA_TARGET` (`./target`); brief and evidence citations are relative to this review directory. The disposable target matched the patch, the stash was restored successfully, and `git apply --reverse --check ../patch.diff` passed afterward. No source changes were retained.

The independent execution supports the implementation verdict. With `TMPDIR` inside the review sandbox, I ran:

- `cargo test --locked --offline -p wyrd-server --test s3_copy_object` before and after stashing/restoring the production changes: base compiled and failed on assertions; restored patch passed all 15 tests. The final green run also included `--test s3_copy_object_guard`, with both tests passing (`review-red-wire.log:6`, `review-green-restored.log:26`, `review-green-restored.log:34`).
- `cargo test --locked --offline -p wyrd-gateway-s3 --lib tests::copy`: 12 passed. `cargo test --locked --offline -p wyrd-server --lib a_published_object_answers_the_time_its_own_commit_stored`: one passed, including an overwrite ordered after a future-stamped prior and a rival overtaking publication (`review-stored-time.log:6`; `crates/server/src/lib.rs:1731`).
- `cargo test --locked --offline -p wyrd-validate`: 307 passed, including the test-local unsupported profile's unexpected-support case and seeded smoke campaign (`review-validator.log:57`, `review-validator.log:72`). `cargo fmt --all -- --check`, `typos`, `python3 docs/publishing/tools/lint_docs.py`, `cargo xtask statics`, `cargo xtask blackbox-guard` and `git diff --check` passed.
- Stock `aws-cli/2.31.35` against the patched `wyrd s3` binary with redb and filesystem storage: copied a 131,072-byte object within and across buckets, then moved copies within and across buckets. Downloaded all retained destinations and compared every byte; the original remained, and both moved-from keys answered 404. Exact commands and outcomes are in `review-aws-cli.log:1`. This discharges the brief's AWS CLI dependency for its requested small-object runs.

The frozen gate failures do not establish an unresolved patch defect:

- **C4-verify:** its command asks for `--test copy`, but `crates/gateway-s3/src/tests/copy.rs` is a library unit-test module. The log stops at “no test target named `copy`” (`gate-logs/C4-verify.log:10`). The independent commands above exercise the correct targets and establish red→green.
- **C4-diff-cov:** the same erroneous selector executed no tests; no changed-line coverage percentage was measured or inferred (`gate-logs/C4-diff-cov.log:14`). This remains a harness limitation, as already recorded in `brief.md:181`.
- **T4-batch-review:** all three entries repeat the absence of gateway-copy seeded DST coverage (`gate-logs/T4-batch-review.log:13`). The explicit carry-forward instruction excludes that work from this round (`brief.md:181`). These findings are settled by that scope decision and are not re-raised.
- **T4-contribution: N/A.** The artifacts are drafted after Check and the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). **C5-mutants: pending for the settled round**, as `check-gates.json` states; no mutation result is claimed here.
- **C4-ci and host-tikv:** the frozen logs show completed workspace CI and successful TiKV/server feature compilation (`gate-logs/C4-ci.log:6055`, `gate-logs/host-tikv.log:213`). These broader host runs were assessed from their logs; they are distinct from the independent local reruns listed above.

The carry-forward corrections address the requested cases: malformed/respaced dates refuse without changing destinations (`crates/server/tests/s3_copy_object.rs:869`); missing source timestamps preserve conditional precedence (`crates/gateway-s3/src/tests/copy.rs:305`); source reclamation is exercised physically (`crates/server/tests/s3_copy_object.rs:636`); both chunk terminators have negative tests (`crates/server/tests/s3_copy_object.rs:469`); future source timestamps distinguish shown time from raw time (`crates/gateway-s3/src/tests/copy.rs:286`); and XML-incompatible ETags are omitted (`crates/gateway-s3/src/tests/copy.rs:433`). The body-read deadline deferral remains settled under #1191 (`crates/gateway-s3/src/copy.rs:140`).

The path-based prior-art audit found the merged refusal in [PR #597](https://github.com/getwyrd/wyrd/pull/597), commit `542db275`, and the capability-transition precedent `218dd480`. Of all 28 closed, unmerged PRs, only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps an affected path (`crates/server/src/lib.rs`); its subject is segmented chunk maps, not an earlier CopyObject implementation. The query scope, counts and file intersections are retained in `review-prior-art.json`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Advisory review — adversary — NOT COMPLETED

<!-- pdca:leaf-status human-empty -->

Failure class: **substantive — needs a human.** The leaf ran but did not yield a usable verdict; do not assume an infra blip. See `check-advisory-adversary.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — advisory leaf 'adversary' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'claude', '-p', '--agent', 'adversary', '--permission-mode', 'auto', '--allowedTools', 'Read,Bash,Grep,Glob', '--model', 'opus', '--effort', 'xhigh', '--setting-sources', 'project', '--output-format', 'stream-json', '--verbose']' died with <Signals.SIGKILL: 9>.); re-run it or adjudicate by hand.

### Advisory — code-review

- No actionable findings in either lens: introduced correctness bugs, or reuse/simplification/efficiency. The copy uses one source resolution and the existing publication path (`crates/gateway-s3/src/copy.rs:145`, `crates/gateway-s3/src/copy.rs:185`); the returned timestamp derives from the prior required by the commit (`crates/server/src/lib.rs:424`). The strengthened tests check source-chunk independence and preservation after partial read failure (`crates/server/tests/s3_copy_object.rs:636`, `crates/server/tests/s3_copy_object.rs:1251`).

Validation: reviewed the target source and frozen gate evidence; no tests were rerun. `C4-ci` records the copy unit tests and all 15 wire tests passing. Separate red/green verification and diff coverage remain unverified: both commands select `--test copy`, but the copy tests are a unit-test module (`crates/gateway-s3/src/tests.rs:30`). The frozen T4 findings concern seeded DST coverage explicitly deferred by the brief; they are not re-raised here.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: object bytes/fragments, metadata/namespace, commit point and write leases; boundaries: Internet → S3 gateway (L1), gateway → storage and metadata/coordination (L4/L5).

No security findings: the diff adds CopyObject without an identified weakening of the existing defences.

- Request checks remain fail-closed: `crates/gateway-s3/src/dispatch.rs:268` rejects unsigned or repeated copy headers; `crates/gateway-s3/src/copy.rs:119` rejects unreadable date conditions, and `crates/gateway-s3/src/copy.rs:324` bounds and verifies the empty request body. Regression assertions preserve the destination on refusal (`crates/server/tests/s3_copy_object.rs:869`, `crates/server/tests/s3_copy_object.rs:1120`). Rubric: §14.2 Internet/gateway boundary, §14.4 Gateway tampering, §14.5 External-principal impersonation and resource exhaustion.
- Source metadata and bytes come from one resolve (`crates/gateway-s3/src/copy.rs:145`); publication retains the ordinary PUT ceiling, bucket pin, leases and atomic commit (`crates/server/src/lib.rs:693`). Tests assert destination preservation after a partial source failure and copy survival after source-chunk reclamation (`crates/server/tests/s3_copy_object.rs:1208`, `crates/server/tests/s3_copy_object.rs:611`). Rubric: §14.5 Torn write, Premature GC, name-id reuse and bucket-deletion race; §14.6–§14.7 abuse-case coverage. The brief's explicit CopyObject DST deferral is respected.

Reading review only; no builds or tests run. Frozen C4-ci evidence records all 15 CopyObject integration tests and both existing guard tests passing. Targeted red/green and diff coverage remain unverified: their commands selected the nonexistent gateway-s3 integration target `--test copy`.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The advisory adversary review was killed by SIGKILL \(likely the 8G memory cap\) and produced no verdict. | check-advisory-adversary.md | advisory reviewer: adversary |
| HUMAN | P2 | The slice exceeds the size backstop: 15 production files and 8 test files, at the 15-file threshold. | size-signal.json | size backstop |
| IMPL | P3 | T4 batched review is red on three duplicate TEST-GAP findings that the copy path lacks seeded Tier-0 DST coverage. | crates/gateway-s3/src/copy.rs:185 | T4 batched multi-pass rubric review \(gating\) |
| IMPL | P3 | C4 diff coverage is unverifiable because the harness selected the nonexistent \`--test copy\` target and ran 0 tests. | engine/scripts/run-diff-cov.sh | C4 diff coverage \(C4-diff-cov\) |
| IMPL | P3 | C4 per-fix red-&gt;green fails because run-verify.sh asks cargo for \`--test copy\`, which does not exist. | engine/scripts/run-verify.sh:144 | C4 per-fix red-&gt;green \(C4-verify, advisory\) |
| IMPL | P3 | aws-cli reads GetObjectTagging \(answered 501\) before UploadPartCopy, so \`aws s3 mv\` at 8 MiB and above will still fail after #1284, and no issue tracks this. | build-notes.md \(For the human first, item 3\) | build-notes \(builder\) |
| IMPL | P3 | The deferred items \(destination If-Match/If-None-Match, SSE copy headers\) have no issue numbers, so the code carries no \`deferred:\` markers. | build-notes.md \(For the human first, item 2\) | build-notes \(builder\) |
| IMPL | P3 | The shared conditional evaluator treats a comma-separated ETag list as one value, so \`x-amz-copy-source-if-none-match: "a", "b"\` matches neither and the copy is served. | crates/gateway-s3/src/object.rs \(evaluate\_conditionals\) | build-notes \(builder\) |

Proposed follow-up issues (IMPL P3):

* Seeded Tier-0 DST coverage for the S3 CopyObject path \(source mutation, competing destination writes, bucket deletion\)
* Teach run-verify.sh / run-diff-cov.sh to treat src/tests/\*.rs as unit-test modules, not integration targets
* Fix C4-verify target selection for added unit-test modules under src/tests/
* Serve GetObjectTagging so aws-cli mv/cp of 8 MiB+ objects can proceed once UploadPartCopy \(#1284\) lands
* CopyObject: destination If-Match/If-None-Match and server-side-encryption header handling
* Support comma-separated ETag lists in evaluate\_conditionals \(GET/HEAD/CopyObject\)

Notes: The reviewer independently showed the criterion met: 14 assertion failures on the base and 15/15 wire tests green with the patch, plus 12 copy unit tests, the stored-time unit test and 307 validator tests. Real aws-cli cp/mv runs within and across buckets also passed, and all six carry-forward items are covered. The two \[human\] plan-review items in §6 \(fault injection, overwrite timestamp\) are already addressed in the brief and confirmed implemented, so they are not open. T4 stays red, which routing treats as a rebuild trigger, only because the out-of-scope DST findings were not recorded-rejected in review-rejected.md; recording them would clear it without code changes. The builder asks the human to confirm one reading: a malformed date is 400 even when a matching ETag condition would outrank it. That reading is defensible under the human's wording and is tested.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the agreed CopyObject limits for this release — real CLI cp/mv passed at 128 KiB, but default multipart copies from 8 MiB remain outside support (#1284), the single-PUT ceiling still applies, and the validator does not yet certify copies (#735) (`docs/design/architecture/05-building-block-view.md:139`, `crates/validate/src/matrix.rs:293`, `review-aws-cli.log:43`).
- [x] leaf produced no usable verdict (needs a human) — advisory leaf 'adversary' did not produce findings (leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=8G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'claude', '-p', '--agent', 'adversary', '--permission-mode', 'auto', '--allowedTools', 'Read,Bash,Grep,Glob', '--model', 'opus', '--effort', 'xhigh', '--setting-sources', 'project', '--output-format', 'stream-json', '--verbose']' died with <Signals.SIGKILL: 9>.); re-run it or adjudicate by hand.
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — the -p wyrd-gateway-s3 --test copy target executed 0 tests, so diff coverage was not measured
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_766/review-b
- [x] **The proposed fault injection does not exercise the promised mid-copy failure.** `brief.md:125-126` says to “damage or remove one of the source's fragment files” to verify criterion (h), destination preservation after a partial source read (`brief.md:29-30`). The referenced harness keeps the default durability (`crates/server/tests/s3_copy_object_guard.rs:49-56`), which is RS(6,3) (`crates/server/src/lib.rs:57-58`). The reader skips missing/corrupt fragments and reconstructs whenever six survive (`crates/core/src/read.rs:431-447`, `:487-509`); losing one leaves eight. The existing regression explicitly needs four missing fragments to fail (`crates/server/tests/erasure_path.rs:297-318`). Revise the fixture to make a later source chunk unreconstructable while keeping earlier chunks readable, and assert that the copy actually fails before checking the destination's bytes and metadata. Otherwise the specified fixture produces a successful copy rather than testing (h).
- [x] **The timestamp design overlooks the overwrite adjustment at the actual commit boundary.** `brief.md:65-69` locates the timestamp inside `put_object_streaming` and leaves getting it out to Do. That method sets only the proposed stamp (`crates/server/src/lib.rs:687-692`): the overwrite batch replaces it with `max(proposed, prior.modified + 1)` (`crates/core/src/metadata/ops.rs:425-453`, `:611-625`). The commit helper returns only `CommitOutcome` (`:551-577`), and `commit_written` returns `Result<()>` (`crates/server/src/lib.rs:393-398`). Simply returning the write plan's timestamp therefore does not return what the copy committed, despite §3's promise; an ordinary sequential HTTP copy/HEAD check need not expose the difference, especially with whole-second rendering. Revise §3 to require carrying or deriving the effective timestamp from the exact prior used by the winning commit, without a post-commit HEAD, and add deterministic coverage of an overwrite that forces this adjustment. This is an omitted requirement in the proposed metadata-return change, not merely a response-formatting detail.
- [x] size backstop — this slice is behaving oversized: patch touches 15 production file(s), 8 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: destination `If-Match` / `If-None-Match` are silently ignored on PUT and CopyObject, so `If-None-Match: *` overwrites an existing object. Honour or refuse them.
- Follow-up issue: `x-amz-server-side-encryption*` headers are silently ignored on PUT and CopyObject. Refuse what is not served.
- Follow-up issue: `crates/dst` drives no gateway path (PUT, GET, copy). Add seeded coverage, or decide whether the "seeded Tier-0 DST" rule covers a verb that reuses an existing commit path.
- Gate fault: `engine/scripts/run-verify.sh:144` takes an added `src/tests/*.rs` unit module for an integration target, so C4-verify and C4-diff-cov test nothing.
- Follow-up issue or addition to #1284: aws-cli `mv` / `cp` of 8 MiB or more first calls `GetObjectTagging`, which the gateway answers 501, before it reaches UploadPartCopy.
- Follow-up issue: `evaluate_conditionals` treats a comma-separated ETag list as one value (GET, HEAD and CopyObject), so `x-amz-copy-source-if-none-match: "a", "b"` matches neither and the copy is served.
