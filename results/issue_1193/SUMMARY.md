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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (11 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 41 mutants tested in 4m: 30 caught, 11 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1193/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.99s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1193: serve paginated S3 ListMultipartUploads behind the reaper gate and prevent empty-key pagination loops; no implementation defect found, with release and deployment sign-off still owed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Exact bucket/state membership, pagination, encoding and refusal outcomes are testable; the latest human direction settles the empty-key remedy and compatibility choices (`brief.md:13`, `brief.md:184`). |
| C2 Reproduction (red pre-fix) | PASS | With production changes stashed and the added test retained, all 11 tests compiled and failed by assertion against the pre-fix 501 responses (`reviewer-evidence/red.log:262`, `reviewer-evidence/red.log:367`). |
| C3 Change | PASS | The change stays within the requested verb, its dependent expectations and living documentation; it introduces no persisted field or gateway-trait expansion (`crates/server/src/lib.rs:916`, `crates/validate/src/matrix.rs:320`, `docs/design/architecture/06-runtime-view.md:100`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently changes 11 assertion failures to 11 passes; the related suites pass too, and frozen CI is green; the local full-CI rerun has an advisory-gitlink target caveat, detailed below (`reviewer-evidence/green-server.log:56`, `gate-logs/C4-ci.log:5652`, `reviewer-evidence/ci.log:4314`). |
| C5 Causal adequacy | PASS | Empty-key uploads can no longer produce an unresumable successful page; regression coverage proves explicit failure, bucket isolation and recovery after operator abort, while earlier timestamp and ordering decisions remain settled (`crates/server/src/multipart.rs:249`, `crates/server/tests/s3_multipart_uploads_listing.rs:1471`, `brief.md:187`). |
| T1 Structure | PASS | Backend ownership remains at the composition root and wire pagination uses the existing complete, sorted seam; no concrete backend dependency enters the protocol crate (`crates/server/src/multipart.rs:215`, `crates/gateway-core/src/lib.rs:835`, `crates/gateway-s3/src/multipart.rs:265`). |
| T2 Shape | PASS | Strict duplicate handling and rendering every selected key before returning XML protect request identity and resumability, including repeated empty delimiters and encoded aliases (`crates/gateway-s3/src/multipart_listing.rs:183`, `crates/gateway-s3/src/multipart_listing.rs:317`, `crates/server/tests/s3_multipart_uploads_listing.rs:1391`). |
| T3 Runtime | PASS | Listing performs no commits or detached work; metadata reads inherit the backend termination contract, and the admitted session bound keeps the complete scan within its cap (`crates/server/src/multipart.rs:219`, `crates/traits/src/lib.rs:1333`, `crates/core/src/multipart/knobs.rs:320`, `crates/server/tests/s3_multipart_uploads_listing.rs:930`). |
| T4 Contribution | PASS | Merged history for all 21 affected paths and actual filenames of all 26 returned closed/unmerged PRs were checked; the sole overlap, rejected PR #647, concerns a broader segmented-map change, not a competing listing; contribution-artifact auditing is separately N/A until publish (`reviewer-evidence/prior-art.json:1776`, `reviewer-evidence/prior-art.json:1872`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm prerequisite integration before readiness/merge — #1187 remains unmerged and #625 remains open despite merged reaper implementation PRs; reconcile that state with the brief's #625/#633 sign-off obligation (`brief.md:112`, `brief.md:122`, `reviewer-evidence/dependencies.json:5`, `reviewer-evidence/prior-art.json:1782`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm suitability for the intended deployment and that the reaper declaration reflects a running custodian on the same metadata store — loopback tests exercise the declaration gate and operator fence, not deployed custody (`crates/server/tests/s3_multipart_uploads_listing.rs:319`, `crates/server/tests/s3_multipart_uploads_listing.rs:1572`, `docs/design/architecture/06-runtime-view.md:102`). |

Source citations resolve in the supplied `$PDCA_TARGET`; input and evidence citations resolve in this review directory. All 21 base and patched file hashes match `patch.diff`, and reverse-apply checking succeeds. The disposable base is `cb7e1ae`, labelled `pre-fix base f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a` (`reviewer-evidence/target-grounding.log:2`). Production changes were restored after the red run; no source fix was made during review.

The independent red→green result covers the actual in-process gateway, SigV4 verifier, adapter and redb store. The listing suite passes 11/11; the seam, routing and durability-gate suites pass 7/7, 11/11 and 1/1 respectively (`reviewer-evidence/green-server.log:15`, `reviewer-evidence/green-server.log:22`, `reviewer-evidence/green-server.log:39`, `reviewer-evidence/green-server.log:56`). The empty-key test exercises Open and Completing failures, Completed/Aborting exclusions, prefixes and resume markers, the unaffected second bucket, and pagination after the real operator fence. Its fixture can exhibit the forbidden failure. The descending metadata scan also makes same-key upload-ID ordering consequential to the paging assertions (`crates/server/tests/s3_multipart_uploads_listing.rs:106`).

The local full-CI result must not be read as a patch failure or a clean independent CI pass. The reconstructed target's base tree and index both omit `.github/advisory-db`, which this patch does not touch. Consequently the existing gitlink test fails and the dependency audit cannot obtain its pin (`reviewer-evidence/ci.log:4314`, `reviewer-evidence/ci.log:4333`, `reviewer-evidence/ci-target-caveat.json:2`). The frozen gate genuinely fetched the pinned database and passed all three dependency-wall invocations (`gate-logs/C4-ci.log:4941`, `gate-logs/C4-ci.log:4948`, `gate-logs/C4-ci.log:4969`, `gate-logs/C4-ci.log:4988`). Spelling and documentation rendering were independently exercised successfully, so the brief's `typos` and `docs-renderer` dependencies are discharged (`reviewer-evidence/ci.log:2`, `reviewer-evidence/ci.log:10`).

The full independent `cargo xtask ci` run finished with exit 1 and exactly two reported checks failing from that same absent gitlink (`reviewer-evidence/ci.log:4996`). Formatting, clippy, build, the affected gateway/validator suites, conformance, statics and deployment scanners, and the DST checks passed; no independent cargo-deny result is claimed. The additional feature checks also passed: `cargo clippy -p wyrd-metadata-tikv --features tikv --tests` and `cargo clippy -p wyrd-server --features tikv,etcd --tests` (`reviewer-evidence/tikv.log:102`, `reviewer-evidence/tikv.log:201`).

Gate-specific dispositions preserve the distinction between absent evidence and deferred work:

- **C4-diff-cov: not measured; target/base caveat.** Its log shows failure to apply the dependent patch to `origin/main`, not a coverage percentage or a failing listing test (`gate-logs/C4-diff-cov.log:10`). This does not overturn the matching supplied target or its independent red→green result.
- **C5-mutants: N/A this round.** The row is pending for the settled round; there is no current mutant result to affirm (`check-gates.json:67`).
- **host-tikv: PASS.** Both feature-check commands passed independently, consistent with the frozen compile log (`gate-logs/host-tikv.log:210`).
- **T4-batch-review: PASS from frozen evidence.** Three review passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution: N/A.** `pr-description.md` is absent by design; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This is not a human-clearance item.

Prior-art checking is complete for the available repository history, rather than inferred from PR text alone. Every affected path was queried through the end of its merged history; every PR returned by the closed/unmerged query had its actual changed-file list compared against the patch. PR #647's recorded closure requests a smaller change; this patch does not repeat that segmented-map scope. The listing-specific search finds the prerequisite [PR #1187](https://github.com/getwyrd/wyrd/pull/1187) and the existing validator probe work, not another implementation (`reviewer-evidence/prior-art.json:1`).

The two human decisions above concern release readiness and deployment fitness. [#625](https://github.com/getwyrd/wyrd/issues/625) remains open, [#633](https://github.com/getwyrd/wyrd/issues/633) is closed, and reaper/operator PRs #1097, #1102 and #1103 are merged; these facts do not justify inventing a missing-code defect (`reviewer-evidence/prior-art.json:1782`). The accepted upload-ID ordering deviation, whole-bucket foreign-clock refusal, uncapped stored initiation times, and request-body deadline follow-up #1191 are not reopened. No additional visual/manual reproduction is needed for this nonvisual change.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1193 ListMultipartUploads (iteration 7: the empty-key fix)

**Verdict: could not refute.** I attacked the red→green evidence, this round's empty-key fix, the
paging round trip, the scan namespace and the gate rows. Every attempt failed to break the patch.
There are no NEEDS-HUMAN items. The toolchain was present, so every result below was re-run in a
scratch copy of `$PDCA_TARGET`, not taken from the gate logs.

## Attempts that failed

- **The red leg does not isolate this round's fix, so I tested the fix directly.** The C4-verify
  red leg (`gate-logs/C4-verify.log`) reverts to the #668 base, where every `?uploads` request
  answers `501`. So all 11 tests go red for the same reason, including
  `an_upload_on_the_empty_key_fails_the_listing_and_never_repeats_a_page`
  (`crates/server/tests/s3_multipart_uploads_listing.rs:1471`). That shows nothing about the
  empty-key guard. I re-ran the green leg (11/11 pass) and then two hand-made mutants of the guard
  at `crates/server/src/multipart.rs:249-251`:
  (a) guard disabled (`&& false`): the empty-key test fails with `left: (200, None)`,
  `right: (500, Some("InternalError"))`;
  (b) guard moved above `list_uploads_answer` (`:244`), so it also fires for `Completed` and
  `Aborting` sessions: the same test fails with `(500, InternalError)` vs `(200, None)`, at the
  "a Completed session on the empty key … fails nothing" leg (`:1482-1488`).
  So the test pins both halves of the rule: refuse a listed empty-key session, and ignore an
  unlisted one. Could not refute.

- **Mutation sweep over the patch's production lines.** The C5 gate is `pending` this round, so I
  ran `cargo mutants --in-diff` on `crates/gateway-s3/src/multipart_listing.rs`,
  `crates/gateway-s3/src/multipart.rs` and `crates/server/src/multipart.rs`. Tests used:
  `wyrd-gateway-s3 --lib`, `wyrd-server --lib`, `s3_multipart_uploads_listing`,
  `multipart_gateway_seam` and `s3_multipart_routing`. Result: 34 mutants, **13 caught, 0
  missed**, 21 unviable. I checked the unviable logs. They fail to compile for real reasons: the
  build runs with `--deny=warnings`, so for example `wants -> true` leaves `upload` unused
  (`multipart_listing.rs:253`), and `BoxError` has no `Default`. Every viable mutant of the marker
  logic was caught: `multipart_listing.rs:207`, `:210` (`&&`→`||`, `!` deleted), and `:266`
  (`>`→`>=`/`==`/`<`). So were both `!=` flips in `crates/server/src/multipart.rs:238` and `:255`.
  This is close to the C5 gate but is not the gate itself.

- **Is the empty key the only key a resume request reads back as "no marker"?** If another key
  failed the `NextKeyMarker` → `key-marker` round trip, the endless loop would come back.
  `percent_decode_utf8` (`crates/gateway-s3/src/routing.rs:343-361`) decodes once and never turns
  `+` into a space. `xml_escape` writes `\r` as `&#xD;` (`crates/gateway-s3/src/error.rs:31`), so
  XML line-end normalisation cannot turn a key holding `\r` into a `\n` marker that sorts before
  it. Under `encoding-type=url`, every byte outside the unreserved set is percent-encoded
  (`crates/gateway-s3/src/listing.rs:388-408`). A non-empty key never renders as an empty marker.
  Only `""` is dropped by `multipart_listing.rs:207`, and the composition root refuses that key
  before any page is cut. Could not refute.

- **Could a sibling record under the scanned prefix fail every listing?**
  `list_uploads` decodes every key under `MPU_PREFIX` and fails the listing on any key it cannot
  parse (`crates/server/src/multipart.rs:226-235`). If #1194's part records shared that prefix,
  every listing would answer `500` once a part was uploaded. They do not: `MPU_PREFIX = b"mpu:"`
  (`crates/core/src/multipart/keys.rs:361`) is disjoint from `mpuctl` (`:346`), `mpufence`
  (`:355`), `slot:` (`:363`) and `part:` (`:365`). Could not refute.

- **Migrated suite rows kept their protections.** `crates/gateway-s3/src/tests/routing.rs` keeps
  a "`501` names its selector" check on a row that still answers `501` (`POST /b/k?uploadId=U`)
  and adds the encoded `upload%73` spelling to the `503` rows. `multipart_gateway_seam.rs` moves
  the row to `Refused::Gated` with the seam counter still at zero. `s3_multipart_durability_gate.rs`
  now checks that the declared gateway lists exactly the upload Create opened. I found no row whose
  protection was dropped.

- **Were gates skipped and reported as passed?** `gate-logs/C4-ci.log:11-19` shows `typos`,
  `lint_docs` and `render_site --check` actually ran. The C4-diff-cov `fail` ("patch.diff does not
  apply on origin/main") comes from the brief's ordering note: #668 is not on `origin/main`. It is
  not evidence against the fix. The mutation sweep above partly covers what diff coverage would
  have shown.

## Notes (no action needed this round)

- The S3 side's "no endless page" guarantee depends on a rule the seam does not state.
  `ListedUpload::key` and `list_multipart_uploads` (`crates/gateway-core/src/lib.rs:607-614`,
  `:835-836`) say nothing about an empty key. Only the composition root refuses one
  (`crates/server/src/multipart.rs:249`), and `multipart_listing.rs:34-43` says so. Today that is
  the only implementation that lists (`crates/server/src/lib.rs:845`; every other impl in the tree
  uses the `NotImplemented` default), so there is no failing case now. The brief puts the trait out
  of scope and the human chose the refusal approach. If a second implementation ever lists uploads,
  a one-line rule on the trait doc would keep the guarantee. That belongs in a follow-up issue, not
  this patch.
- `docs/design/architecture/06-runtime-view.md:100` records the same-key upload-id ordering as an
  accepted deviation, as the human asked. It does not cite the tracking issue the human said would
  be filed separately. If that issue has a number by sign-off, adding it costs nothing. It is not a
  reason to rebuild.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: correctness bugs introduced by this diff, or actionable reuse, simplification, and efficiency improvements.

The empty-key refusal (`crates/server/src/multipart.rs:249`) is covered for Open and Completing sessions, bucket isolation, and resumed paging after operator abort (`crates/server/tests/s3_multipart_uploads_listing.rs:1471`). The documented ordering and timestamp choices match the brief's settled decisions.

Validation used the frozen gate evidence: CI passed; all 11 listing tests passed with the fix and failed by assertion without it. Tests were not rerun. Diff coverage was not measured because the patch did not apply to `origin/main`. All 50 diff hunks match the read-only target source.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace (bucket membership, multipart session IDs, keys and creation times); boundaries: Internet → S3 gateway (L1), gateway → zonal metadata (L4), and bucket namespace isolation.

No security findings. The new read-only listing does not weaken the reviewed defences.

- Authentication still precedes routing (`crates/gateway-s3/src/dispatch.rs:49`); the listing passes the reaper gate and bounded body-integrity check before reaching metadata (`crates/gateway-s3/src/multipart.rs:217`). These preserve §14.2's gateway boundary and §14.5 External-principal impersonation protections.
- The adapter validates session keys and records, filters by root parent and the bucket name followed by `/`, and propagates errors instead of returning partial success (`crates/server/src/multipart.rs:226`). Bucket separation and malformed-record refusal have explicit regression assertions (`crates/server/tests/s3_multipart_uploads_listing.rs:902`, `crates/server/tests/s3_multipart_uploads_listing.rs:1005`), consistent with §14.5 Cross-tenant read / traversal's namespace defence and §14.6–§14.7's abuse-test posture. These assertions establish bucket separation, not full multi-tenant authorization.
- Query cardinality and page sizes are checked, and response values are escaped or refused when XML cannot represent them (`crates/gateway-s3/src/multipart_listing.rs:100`, `crates/gateway-s3/src/multipart_listing.rs:178`, `crates/gateway-s3/src/multipart_listing.rs:317`). Internal failures retain the generic client error mapping (`crates/gateway-s3/src/error.rs:161`), preserving §14.4 Gateway tampering/information-disclosure protections. No dependencies, CI actions, TLS, encryption, GC or fencing mechanisms change.

Reading review only; no builds or tests run. Frozen evidence reports CI passing and all 11 listing tests green, with all 11 failing before the fix. Diff coverage was not measured because the patch did not apply to the gate's `origin/main` base.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Confirm prerequisite integration before readiness/merge — #1187 remains unmerged and #625 remains open despite merged reaper implementation PRs; reconcile that state with the brief's #625/#633 sign-off obligation (`brief.md:112`, `brief.md:122`, `reviewer-evidence/dependencies.json:5`, `reviewer-evidence/prior-art.json:1782`).
- [x] Validation — fitness-to-purpose — Confirm suitability for the intended deployment and that the reaper declaration reflects a running custodian on the same metadata store — loopback tests exercise the declaration gate and operator fence, not deployed custody (`crates/server/tests/s3_multipart_uploads_listing.rs:319`, `crates/server/tests/s3_multipart_uploads_listing.rs:1572`, `docs/design/architecture/06-runtime-view.md:102`).
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] **The acceptance cases do not distinguish correct filtering from an unfiltered session listing.** `brief.md:50` promises sessions “for the bucket it names,” and `brief.md:61` includes `prefix`, but A–E require neither a second populated bucket nor a non-empty prefix. This matters because session keys are global `mpu:<upload-id>` keys (`crates/core/src/multipart/keys.rs:440`), with the parent stored in the record (`crates/core/src/multipart/session.rs:305`); state filtering alone does not establish bucket isolation. Likewise, the cited ListObjects implementation explicitly filters keys by prefix before paging (`crates/gateway-s3/src/listing.rs:100`). An implementation that checks bucket existence but omits parent and prefix filtering could satisfy the stated fixtures. Revise A/B to require sessions in two buckets, matching and nonmatching prefixes, and exact returned key/id sets across pages, including an empty prefix match.
- [x] **The declared conflict contradicts the ordering instruction.** `brief.md:101` leaves `Conflicts with` empty, while `brief.md:105` explicitly says #1194 “conflicts with this one” and must build afterward because it edits the same listing area and suite rows. Populate the conflict field with #1194 and make the required successor ordering explicit in the dependency declarations for that child; do not rely solely on this paragraph. The supplied `dependency-state.json:2` validates only #668 as existing and COMPLETE, so it supplies no evidence that the #1194 relationship is recorded. The repo/branch and #668 themselves resolve: origin is `getwyrd/wyrd`, `origin/main` is the reviewed commit, and `f69e011` is its direct child, consistent with the brief's prerequisite warning.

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
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
