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
