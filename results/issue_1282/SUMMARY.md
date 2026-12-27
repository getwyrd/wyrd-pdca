# Result — issue 1282 / metadata-read-value-ceiling

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a `MetadataStore` read hands its caller a value of any size. FoundationDB refuses
  values over 100,000 bytes on write, but redb has no limit and TiKV's is far higher, so one corrupt
  or hostile row is copied whole into every reader's heap. No caller can prevent it: a length check
  can only run after the copy.
- Success criterion: (a) on redb, a value of 100,001 bytes is refused by `get`, by `scan` over
  its prefix and by `scan_page` over its prefix, each with the typed error naming the key, while a
  value of exactly 100,000 bytes round-trips byte-identically. RED on this child's base, GREEN with
  the change. (b) The two new conformance clauses (Design §3), one in `run_all` and one in
  `run_all_cap_scoped`, pass on every implementation those drive in `cargo xtask ci`: redb plain, and
  redb, sim-TiKV and sim-FDB under madsim. sim-TiKV passes by refusing on **read**. (c) The
  plain-redb legs of `crates/core/tests/oversized_value_readers.rs` and
  `crates/custodian/tests/oversized_value_readers.rs` (from child-1 and child-2) still pass, now that
  redb really refuses. (d) `cargo xtask ci` is green. (e) The real TiKV and FDB stores compile and
  lint with their features on. `cargo xtask ci` skips those bodies, so run these four and quote each
  result in `build-notes.md`: `cargo clippy --tests` with `-p wyrd-metadata-tikv --features tikv`,
  `-p wyrd-server --features tikv,etcd`, `-p wyrd-metadata-fdb --features fdb` and
  `-p wyrd-server --features fdb,etcd` (`xtask/src/lib.rs:81-137`).
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the contract clause, its implementation in every backend and simulated store, and the
  shared conformance clause (Design §1-§4). / out of scope: reader changes (child-1 and child-2; a
  reader they missed is a finding to report, not to patch quietly); a byte budget on `scan_page`
  (follow-up issue); any write-side change to a shipped store (the simulated FDB store gains the
  write limit the real one has, Design §2); changing return types; redb's own transient page read;
  the coordination stores.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.6% — 507 of 514 instrumentable changed lines executed (floor 80%); 514 of 1140 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.77s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1282's 100,000-byte metadata read ceiling: no implementation defect found; live TiKV coverage and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The inclusive boundary, healthy-neighbour preservation, cap precedence and backend obligations are falsifiable and consistent with the stated scope (`brief.md:7`, `brief.md:67`, `crates/traits/src/lib.rs:1502`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the patch while retaining its regression test produced five assertion failures, including all three read surfaces and unreadable-object publication; both boundary controls passed (`reviewer-red-green.log:75`, `reviewer-red-green.log:119`). |
| C3 Change | PASS | The backend changes and publication/backfill checks address the read ceiling and the explicitly carried-forward publication defect; the living architecture describes the resulting guarantee (`brief.md:186`, `crates/core/src/metadata/inode.rs:227`, `crates/custodian/src/backfill.rs:255`, `docs/design/architecture/05-building-block-view.md:268`). |
| C4 Verification (red→green) | PASS | Independent red→green, targeted suites, four native feature builds and live FDB pass; frozen CI is green, while fresh CI encounters the disposable target's absent advisory gitlink (`reviewer-red-green.log:185`, `reviewer-fdb-live.log:48`, `gate-logs/C4-ci.log:6532`, `reviewer-ci.log:4969`). |
| C5 Causal adequacy | PASS | Oversized bytes are rejected before the retained copy, and publication cannot create a record the new reads reject; boundary and adversarial-store tests exercise both causes (`crates/traits/src/lib.rs:667`, `crates/metadata-redb/src/lib.rs:213`, `crates/core/src/metadata/inode_ceiling.rs:127`, `reviewer-targeted.log:49`). |
| T1 Structure | PASS | A shared trait-level admission/row accumulator keeps all five implementations on the same size, counting and cursor rules without adding backend-to-backend dependencies (`crates/traits/src/lib.rs:686`, `crates/traits/src/lib.rs:712`, `crates/dst/tests/support/mod.rs:838`). |
| T2 Shape | PASS | Healthy encodings retain byte identity, and conformance accepts legal short pages and unordered successful scans while checking ordered refusal payloads (`reviewer-targeted.log:671`, `crates/metadata-conformance/tests/demonstrated_red.rs:849`, `crates/metadata-conformance/tests/demonstrated_red.rs:856`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether simulation plus native compilation sufficiently covers the stood-down TiKV fallback — no live PD endpoint was configured, so actual receipt and internal-chunk refusal remain unexercised; live FDB passed (`reviewer-environment.log:2`, `crates/metadata-tikv/tests/scan.rs:283`, `reviewer-fdb-live.log:33`). |
| T4 Contribution | PASS | Prior art was checked by all 32 affected paths and across 568 closed PRs, including every unmerged PR's filenames; the two matching rejected works have recorded dispositions, and the frozen three-pass review is clean (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:34`, `gate-logs/T4-batch-review.log:10`). |
| T5 Judgment | PASS | The guarantee remains explicitly per returned value, with transient backend allocation and aggregate page bytes outside it; the patch preserves settled deferrals and addresses the prior publication finding (`crates/traits/src/lib.rs:1526`, `brief.md:38`, `brief.md:186`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the per-value ceiling and publication-refusal behavior for Alpha, and assign the page-byte-budget follow-up and skipped-drain reporting decision — these operational choices are not established by passing tests (`brief.md:160`, `brief.md:167`, `crates/server/tests/s3_object_metadata.rs:384`). |

Source citations resolve within `$PDCA_TARGET`; evidence-log citations resolve in this review directory. The disposable target matched the patch, and reverse-apply validation succeeded after the stash was restored (`reviewer-target-state.log:11`). Its synthetic Git history omits the RustSec submodule gitlink; this affects repository checks, not the patched source. No implementation files were edited for this review.

Independent verification supports the behavior under review:

- The original seven-test regression compiled against the pre-fix base: five failed for the expected assertions, then all seven passed after restoration (`reviewer-red-green.log:4`, `reviewer-red-green.log:167`).
- The reruns passed 34 demonstrated-red/conformance tests, three inode-boundary tests, 72 core reader tests, 123 custodian reader tests and two redb compatibility tests (`reviewer-targeted.log:49`, `reviewer-targeted.log:193`, `reviewer-targeted.log:472`, `reviewer-targeted.log:659`, `reviewer-targeted.log:671`). Six backfill tests and all three S3 metadata tests also passed. The S3 case observed refused create/overwrite requests, preserved readable content, a working bucket listing and successful deletion (`reviewer-backfill.log:14`, `reviewer-s3.log:1`).
- Both FDB and both TiKV feature-enabled clippy commands passed, including their server selection arms. The real FDB conformance, connection and calibration tests ran against the configured cluster and passed; this was not an endpoint-gated skip (`reviewer-targeted.log:762`, `reviewer-targeted.log:1004`, `reviewer-tikv-build.log:1`, `reviewer-tikv-server-build.log:1`, `reviewer-fdb-live.log:28`).
- Formatting, spelling, documentation lint, rendering/link audit and whitespace checks passed (`reviewer-scanners.log:1`).

Frozen evidence was read with its limits preserved:

- `C4-ci` records a complete successful run, including DST and repository guards (`gate-logs/C4-ci.log:6532`). The independent rerun found a target-copy caveat: both `git ls-tree HEAD .github/advisory-db` and `git ls-files --stage .github/advisory-db` returned no entry although `.gitmodules` declares it (`reviewer-target-state.log:4`). Consequently, the existing advisory-index test fails and dependency-wall setup stops (`reviewer-ci.log:4969`, `reviewer-ci.log:4987`). The original gate demonstrably used the pinned database and passed its audits (`gate-logs/C4-ci.log:5772`, `gate-logs/C4-ci.log:5795`, `gate-logs/C4-ci.log:5814`, `gate-logs/C4-ci.log:5817`). This is a target-state caveat, not a C4 patch defect. The fresh run finished with exactly two failed checks caused by that same absent gitlink (`reviewer-ci.log:5702`); DST clippy and tests completed successfully, including all 72 non-ignored custodian tests (`reviewer-ci.log:5618`).
- `C4-verify` matches the independently reproduced five-red/seven-green result (`gate-logs/C4-verify.log:64`).
- `C4-diff-cov` records 507/514 instrumentable changed lines executed, or 98.6%; 626 changed lines were unscored. This does not establish coverage of every feature-gated branch (`gate-logs/C4-diff-cov.log:4211`, `gate-logs/C4-diff-cov.log:4231`). The instance-scoped coverage wrapper was adjudicated from its frozen log.
- `host-tikv` records both native compilation successes, independently reproduced here (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). `T4-batch-review` records three clean passes (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution: N/A.** The PR description is absent by design; the substantive artifact audit reruns at publish (`gate-logs/T4-contribution.log:10`).
- `C5-mutants` is pending for the settled round and has no captured run; no mutation result is claimed (`check-gates.json:69`). The adversarial-store tests above are separate evidence.

The prior-art investigation found no unresolved conflicting implementation. Every affected path's merged history was queried. Of 568 closed PRs, all 27 unmerged PRs were inspected by changed filename: #647 overlaps four paths and was closed for requiring a smaller split; #336 overlaps the DST test and was withdrawn as a duplicate of ADR-0035. Their recorded dispositions remain settled (`reviewer-prior-art.log:34`). All six ordering dependencies are closed (`reviewer-prior-art.log:39`).

For T3, the human can accept the documented TiKV evidence limit or supply live coverage. With a disposable TiKV cluster's comma-separated PD endpoints in `WYRD_TIKV_PD_ENDPOINTS`, run from the target:

```sh
cargo test -p wyrd-metadata-tikv --features tikv --test conformance --test scan -- --nocapture
```

Require actual execution without a skip, especially `an_oversized_row_counts_across_internal_chunks`: it must retain healthy rows exactly once, count refused rows across chunks, resume after the merged last key, and prefer `ScanCapExceeded` beyond the cap (`crates/metadata-tikv/tests/scan.rs:282`). This is the remaining external-runtime evidence decision, not an implementation iteration request.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1282, metadata read value ceiling

**Bottom line:** I could not refute the core fix. No read I tried returned an oversized value, and red→green reproduces on the production path. I refuted one claim of the publish guard, found a hole in the shared conformance suite, and found one wrong client answer. Paths are relative to `$PDCA_TARGET`; the experiments ran in a scratch copy.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/inode.rs:227`: **the publish guard still admits objects that can never be deleted or overwritten.**
  - **Why:** the guard admits a record of up to 100,000 bytes. Once the orphan-identity marker is valid, removing a flat map that is too large for inline marks needs a `retire:bytes:g:` obligation of at most `RETIRE_VALUE_CEILING` (99,931 bytes, `crates/core/src/metadata/retirement.rs:421`). That obligation carries the same chunk list and is only about 10 bytes shorter than a record with no ETag or timestamp. So such records from about 99,942 to 100,000 bytes are published and then stuck.
  - **Failing case, run:** `write::write_new_object` (the core of `wyrd put`), RS(6,3), chunk size 6, 793 chunks, on redb holding a valid marker. It answers `Committed` with a 99,977-byte record. `unlink` then answers `refused to retire inode 7 version 1: its retirement obligation would be 99967 bytes, past the 99931-byte ceiling`. A 99,994-byte record written through `metadata::create` also refuses `commit_chunk_map_superseding`.
  - **Unwarranted claim:** `inode.rs:223-224` says the guard prevents objects no "overwrite or DELETE could reach again", and `crates/core/src/metadata.rs:707` says one of exactly the ceiling is "published, read and deleted".
  - **Why the tests miss it:** `crates/core/src/metadata/inode_ceiling.rs:152` and `crates/metadata-redb/tests/value_ceiling.rs:190` use a store with no marker, and pad with `content_type`, which the obligation does not carry.
  - **Reach:** the refusal itself predates this patch; the guard and the claim are new. Gateway PUTs do not reach it: they cap the chunk count, and in my run records with an ETag and timestamp deleted normally.
  - **Fix:** have the guard also weigh a flat map's obligation, or narrow the claim. Either way, test a chunk-dominated record under a valid marker.

- NEEDS-HUMAN [impl] — `crates/metadata-conformance/src/lib.rs:1752` (and `:1837`): **a store that silently hides oversized rows passes the whole shared suite.**
  - **Why:** clause 6 says a refusal "names every oversized row it met" and calls itself pinned by these two clauses (`crates/traits/src/lib.rs:1503`, `:1529`). Both clauses only ever plant one oversized row.
  - **Failing case, run:** a store that truncates `oversized` to its first entry passes `run_all` and `run_all_cap_scoped`. With oversized values at `p:a` and `p:b`, its `scan` names only `p:a`, so `p:b` vanishes without a word. Readers would take that answer as complete.
  - **Reach:** this is a gap in the suite, not in a shipped store. redb, TiKV, FDB and the simulated stores share `ReadRows`, and `redb_v4_compat.rs` checks several oversized rows on redb.
  - **Fix:** plant a second oversized row in the first clause, and add the matching broken store to `demonstrated_red.rs`.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_object_metadata.rs:402`: **the new test pins `500 InternalError` for a request only the client can fix.**
  - **Why:** `InodeOverCeiling` has no arm in the S3 error mapping and falls to the default (`crates/gateway-s3/src/error.rs:335`). The refusal's own doc says no retry can succeed, but S3 SDKs normally retry a 500. The check also runs only at commit (`crates/server/src/lib.rs:720`), after the whole body is staged (`:684`).
  - **Failing case, run:** a 32-byte PUT with a 100,105-byte `Content-Type` answered 500 and left 36 fragment files behind. Every retry stages the body again.
  - **Precedent:** `CreateMultipartUpload` answers the same header `400 MetadataTooLarge` before writing anything (`crates/gateway-s3/src/multipart.rs:725`, pinned by `crates/server/tests/s3_multipart_sessions.rs:990`).
  - **Fix:** map the refusal to the same 400. Ideally, refuse a `Content-Type` that alone passes the ceiling before the body is read.

## Attempted and could not refute

- **Red→green evidence.** Reproduced: 7 of 7 pass with the patch and 5 of 7 fail on the base. The two that pass on both are the exactly-at-the-ceiling cases. The tests drive the real `RedbMetadataStore`.
- **FoundationDB build, which no Check row compiles.** I ran `cargo clippy --tests` for `-p wyrd-metadata-fdb --features fdb` and `-p wyrd-server --features fdb,etcd`. Both finish clean. This shows only that the code compiles.
- **An unweighed inode write.** I traced every production `put` of an inode record: create, repair, overwrite, segmented flip, placement move and backfill. All are weighed.
- **Page, cursor and cap rules.** By reading, the redb, TiKV, FDB and simulated stores all count oversized rows toward `limit` and the cap, check the cap first, and take the cursor from the merged keys.
- **Simulated FDB write refusal.** It returns before the nemesis and draws no randomness, and an already failed precondition still answers `Conflict`, as the real driver does.

## Limits of this review

- I ran nothing against a live FDB or TiKV cluster, and this round's gate logs contain no live run. The new `an_oversized_row_counts_across_internal_chunks` (`crates/metadata-tikv/tests/scan.rs`) has therefore only been compiled here. The brief already accepts that for TiKV.
- `C5-mutants` is still `pending` in `check-gates.json`, so there is no mutation evidence for this diff yet. I did not run a sweep.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed against the read-only `$PDCA_TARGET` source and supplied frozen gate evidence. Builds and tests were not rerun; this advisory does not establish additional live-backend validation.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, fragment retention, audit events; boundaries: external client → gateway (L1) → metadata (L2/L4), and metadata → custodian (L4).

No security findings. This diff strengthens the oversized-metadata defence; no weakening of an existing mitigation was identified.

- The shared admission check rejects oversized values before copying, and scan/page accounting includes refused rows while preserving healthy rows and continuation (`crates/traits/src/lib.rs:667`, `crates/traits/src/lib.rs:729`, `crates/traits/src/lib.rs:749`). Error formatting omits stored values (`crates/traits/src/lib.rs:375`). This supports §14.5 “One oversized metadata value” and §14.4 Information disclosure.
- Publication refuses unreadable inode records before committing; named overwrites retain their binding check, and backfill reports blocked work instead of certifying it (`crates/core/src/metadata/inode.rs:227`, `crates/core/src/metadata/ops.rs:603`, `crates/custodian/src/backfill.rs:255`, `crates/custodian/src/backfill.rs:296`). These preserve §14.5 Torn write / half-commit, name-id reuse, and Premature GC protections (ADR-0015, ADR-0011).
- The S3 regression asserts refused publication leaves the existing object readable and the bucket listable (`crates/server/tests/s3_object_metadata.rs:384`). Changed GC fixtures still verify exact stored bytes through conditional comparisons (`crates/custodian/tests/vacated_mark_settlement.rs:659`). The threat model records the new mitigation and coverage (`docs/design/architecture/14-threat-model.md:114`, `docs/design/architecture/14-threat-model.md:153`), consistent with §14.6–§14.7.

Reading review only: target source and frozen gate evidence were inspected; no builds or tests were run. The supplied logs report passing conformance, oversized-reader, publication and GC-grace regressions. Endpoint-gated live backend tests are not treated as executed merely because their gate is green.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The patch adds size checks to inode-record writers in \`core\` and to custodian backfill, about 120 lines that the brief's scope does not list; the human must decide whether to keep them here or split them into a PR that merges first. | crates/core/src/metadata/ops.rs:63 | build-notes.md / open-items \(T5 Judgment, deferred\) |
| HUMAN | P1 | The size backstop fired: the patch touches 17 production and 15 test files, past the 15-production-file threshold, after three auto-iterations, and recommends iterate-plan plus \`pdca split\`. | — | size backstop \(open-items\) |
| IMPL | P2 | The new publish guard admits chunk-dominated flat-map records of about 99,942–100,000 bytes that then cannot be deleted or overwritten, because their retirement obligation exceeds RETIRE\_VALUE\_CEILING \(99,931 bytes\). | crates/core/src/metadata/inode.rs:227 | check-advisory-adversary |
| IMPL | P2 | S3 PUT refused by \`InodeOverCeiling\` answers \`500 InternalError\`, pinned by the new test, instead of \`400 MetadataTooLarge\`, so SDKs retry a request only the client can fix. | crates/server/tests/s3\_object\_metadata.rs:402 | check-advisory-adversary |
| IMPL | P3 | Both new shared conformance clauses plant only one oversized row, so a store that names only the first oversized key passes \`run\_all\` and \`run\_all\_cap\_scoped\`. | crates/metadata-conformance/src/lib.rs:1752 | check-advisory-adversary |
| HUMAN | P3 | The TiKV read refusal, including \`an\_oversized\_row\_counts\_across\_internal\_chunks\`, has no live PD-endpoint run this round; only simulation and native compilation cover it. | crates/metadata-tikv/tests/scan.rs:283 | check-review T3 Runtime |

Proposed follow-up issues (IMPL P3):

* Conformance: plant a second oversized row in the value-ceiling clauses and add a first-key-only broken store to demonstrated\_red.rs

Notes: All gating gates pass. C5-mutants is pending for the settled round, T4-contribution is deferred to publish, and the frozen T4 three-pass review is clean. Criteria \(a\)–\(e\) are evidenced, including all four feature clippy commands and independent red→green. The four \[human\] brief-revision items in §6 \(commit-unknown evidence, feature-compile evidence, cap-precedence falsifier, simulator refusal side\) appear already resolved by the current brief text \(§3 step 4, criterion \(e\), the run\_all\_cap\_scoped clause, and §2's sim-TiKV read and sim-FDB write split\) and can likely be ticked. The deferred HUMAN items about unreadable acknowledged writes \(wyrd put, redb, S3 Content-Type\) are addressed by this round's publication guard, apart from the adversary's narrow undeletable-record gap above; what remains open is the scope question listed as a HUMAN finding. Two further points for the human: the builder kept a TiKV test \(\`an\_oversized\_row\_counts\_across\_internal\_chunks\`\) beyond the brief's 'add nothing more there', and it can be dropped; at sign-off, also file the scan\_page byte-budget follow-up and settle draining\_servers skip reporting, as the brief requests.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T3 Runtime — Decide whether simulation plus native compilation sufficiently covers the stood-down TiKV fallback — no live PD endpoint was configured, so actual receipt and internal-chunk refusal remain unexercised; live FDB passed (`reviewer-environment.log:2`, `crates/metadata-tikv/tests/scan.rs:283`, `reviewer-fdb-live.log:33`).
- [x] Validation — fitness-to-purpose — Accept the per-value ceiling and publication-refusal behavior for Alpha, and assign the page-byte-budget follow-up and skipped-drain reporting decision — these operational choices are not established by passing tests (`brief.md:160`, `brief.md:167`, `crates/server/tests/s3_object_metadata.rs:384`).
- [x] `crates/core/src/metadata/inode.rs:227`: **the publish guard still admits objects that can never be deleted or overwritten.**
- [x] `crates/metadata-conformance/src/lib.rs:1752` (and `:1837`): **a store that silently hides oversized rows passes the whole shared suite.**
- [x] `crates/server/tests/s3_object_metadata.rs:402`: **the new test pins `500 InternalError` for a request only the client can fix.**
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **Repeated commit errors do not establish the promised definite refusal.** `brief.md:90-92` permits two `Err` results plus reads showing K absent to satisfy the write-refusal branch. But `crates/traits/src/lib.rs:240-246` explicitly says absence cannot settle `CommitUnknownResult { may_still_commit: true }`; the simulated FDB model actually retains such in-flight batches (`crates/dst/tests/support/mod.rs:861-868`). Both attempts can remain unresolved while those reads pass. Revise §3 to reject unresolved commit outcomes as evidence of write refusal and require an identifiable definite size rejection for that branch; include this distinction in the demonstrated-red case.
- [x] **The named gate does not ensure the real adapters compile.** `brief.md:18-20` says FDB/TiKV code is built here, but success only requires `cargo xtask ci` (`brief.md:14`). The default command skips their implementation bodies: `xtask/src/main.rs:1698-1708` enables feature checks only through separate `WYRD_TIKV_TOOLCHAIN` and `WYRD_FDB_TOOLCHAIN` flags, and `xtask/src/lib.rs:43-47` explicitly warns that type errors in those bodies pass the default gate. Specify the feature-enabled checks and their execution environment as acceptance evidence, or explicitly leave their compilation unverified; cluster-gated runtime tests and simulator runs do not establish this.
- [x] **The new scan-cap precedence rule lacks a planned falsifier.** `brief.md:59` requires oversized rows to count toward the cap and `ScanCapExceeded` to outrank the value error, but §3 (`brief.md:81-93`) uses four keys through ordinary `run_all`, without lowering the cap. A store that counts only admissible rows can pass that scenario. Existing cap coverage uses small values (`crates/metadata-conformance/src/lib.rs:1273-1276`); lowered-cap cases have their own runner (`:1548-1569`). Add a mixed-size, lowered-cap acceptance case that distinguishes exactly-at-cap from over-cap and asserts the error precedence, using the existing cap-scoped runner where applicable.
- [x] **The simulator option introduces an excluded write change and can evade TiKV read coverage.** Scope excludes “any write-side change” (`brief.md:31`), yet §2 allows either simulator to refuse on write (`brief.md:78-79`). Both currently apply values without a size check (`crates/dst/tests/support/mod.rs:214-221`, `:351`, `:836-838`). Choosing write refusal for sim-TiKV also bypasses the mixed-read assertions in §3, although the brief expressly says real TiKV accepts these values (`brief.md:71-74`); that conflicts with the model-fidelity requirement (`AGENTS.md:203`). Require sim-TiKV to exercise read refusal, and explicitly decide whether a new sim-FDB write limit belongs in this scope.
- [x] size backstop — this slice is behaving oversized: patch touches 17 production file(s), 15 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [x] **`wyrd put` can now acknowledge an object that can never be read back.** The change is at `crates/metadata-redb/src/lib.rs:211`; the unbounded writer is at `crates/server/src/cli/put_get.rs:44-49`.
- [x] C5 Causal adequacy — Decide whether to accept this round before the settled-round mutation assessment — `C5-mutants` is pending with no log, so surviving mutants remain unassessed; direct red→green and the copy-before-admission regression support the causal fix (`check-gates.json:69`; `crates/traits/src/lib.rs:667`; `crates/traits/src/lib.rs:2530`).
- [x] C5-mutants — Pending for the settled round; no `log` key or captured mutation result supplied, and no absence-of-survivors claim is made (`check-gates.json:69`).
- [x] **Acknowledged writes on redb can become permanently unreadable.** redb now refuses values over 100,000 bytes on read (`crates/metadata-redb/src/lib.rs:213`, `:241`, `:305`), but nothing stops core from writing one. `create_leased` puts `encode(record)` without weighing it (`crates/core/src/metadata/ops.rs:65`), and so does the overwrite commit (`ops.rs:646`). I ran both cases below on the patched tree and again with only `crates/metadata-redb/src/lib.rs` reverted. Every call that fails here succeeds on the reverted build.
- [x] C5 Causal adequacy — Review the pending settled-round mutation assessment before treating mutation resistance as established — C5-mutants has no supplied log and its instance wrapper is unavailable here; direct boundary and counter-store tests establish the read fix, not a surviving-mutant verdict (`check-gates.json:69`, `target/crates/traits/src/lib.rs:2533`, `reviewer-ci.log:3027`).
- [x] T5 Judgment — Choose whether publication-size enforcement must precede this slice — existing writers can acknowledge an object that the new read ceiling makes unreadable and undeletable; changing publication requires a scope/ordering decision beyond the agreed store-read/conformance slice (`brief.md:36`, `target/crates/core/src/metadata/ops.rs:58`, `reviewer-publication.log:10`).
- [x] **One S3 PUT with a 100 KB `Content-Type` header now stops a bucket's listing and all garbage collection, on redb.** The gateway stores the header without a length check (`crates/gateway-s3/src/object.rs:701`). No inode publication weighs its record before committing (`crates/core/src/metadata/ops.rs:20`, `:65`, `:317`, `:646`). redb accepts the record and then refuses every read of it (`crates/metadata-redb/src/lib.rs:213`).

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
- By / date: Eduard Ralph / 2026-12-26

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: a plain S3 PUT whose `Content-Type` takes the object's record past the value ceiling answers `500 InternalError`; answer `400 MetadataTooLarge`, as CreateMultipartUpload does (#1282).
- Follow-up issue: the shared conformance clauses plant only one oversized row; plant a second and add a broken store that names only the first (#1282).
- Follow-up issue: a byte budget on `scan_page`, so a page is bounded in bytes as well as rows (#674, #1282).
- Note on #1180: the #1282 publish guard still admits flat records of about 99,942-100,000 bytes that cannot be deleted or overwritten under a valid marker; correct the comments at `crates/core/src/metadata/inode.rs:223` and `crates/core/src/metadata.rs:707`.
