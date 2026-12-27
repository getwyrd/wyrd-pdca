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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.4% — 372 of 378 instrumentable changed lines executed (floor 80%); 378 of 832 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.75s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1282: enforce a 100,000-byte metadata read ceiling while preserving healthy neighboring rows; no confirmed patch defect found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The boundary, typed refusals, complete scans, merged-page cursors and explicit memory-limit exclusions are falsifiable and consistent with the brief (`brief.md:7`; `crates/traits/src/lib.rs:1502`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the new regression test retained, four oversized-read assertions fail at runtime; the exact-ceiling control passes (`reviewer-red.log:70`, `reviewer-red.log:107`; `crates/metadata-redb/tests/value_ceiling.rs:68`). |
| C3 Change | PASS | The change addresses store-level copying and preserves scan-cap precedence; reader edits are documentation/test adaptations within the planned fallout (`crates/traits/src/lib.rs:667`; `crates/metadata-redb/src/lib.rs:213`; `crates/metadata-redb/src/lib.rs:233`; `brief.md:146`). |
| C4 Verification (red→green) | PASS | Restoring the patch makes all five regression tests pass; the additional backend/conformance tests, four native feature builds and live FDB conformance pass. Full CI is supported by its frozen original-worktree log, subject to the independent checkout caveat below (`reviewer-green.log:16`; `reviewer-feature-status.log:1`; `reviewer-fdb-live.log:31`; `gate-logs/C4-ci.log:6524`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether to accept this round before the settled-round mutation assessment — `C5-mutants` is pending with no log, so surviving mutants remain unassessed; direct red→green and the copy-before-admission regression support the causal fix (`check-gates.json:69`; `crates/traits/src/lib.rs:667`; `crates/traits/src/lib.rs:2530`). |
| T1 Structure | PASS | Shared admission and merged-row accounting keep backend decisions aligned without dependencies between concrete stores; existing transaction and deadline boundaries remain intact (`crates/traits/src/lib.rs:686`; `crates/traits/src/lib.rs:729`; `crates/metadata-tikv/src/lib.rs:1241`; `crates/metadata-fdb/src/lib.rs:1859`). |
| T2 Shape | PASS | Conformance preserves permitted unordered successful scans and short nonterminal pages; the previous round's two overconstraints are covered by passing whole-suite cases (`crates/metadata-conformance/src/lib.rs:1645`; `crates/metadata-conformance/src/lib.rs:1817`; `crates/metadata-conformance/tests/demonstrated_red.rs:849`; `reviewer-conformance.log:53`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether simulation plus native compilation sufficiently covers the retained TiKV fallback — no live TiKV endpoint was configured, so actual receipt and chunked-read refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:4`; `crates/metadata-tikv/tests/conformance.rs:27`; `reviewer-fdb-live.log:31`). |
| T4 Contribution | PASS | Prior art was checked by all 23 affected paths and actual file lists for all 28 closed/unmerged PRs; neither overlapping withdrawn approach conflicts with this scope. Contribution-artifact auditing is N/A until publish (`reviewer-prior-art.md:1`, `reviewer-prior-art.md:31`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | No builder-fixable concern was found: the fault doubles reject silent omissions, ambiguous write refusals and incorrect cap/cursor behavior, while compatibility tests still verify oversized stored bytes (`crates/metadata-conformance/tests/demonstrated_red.rs:603`; `reviewer-conformance.log:58`; `crates/metadata-redb/tests/redb_v4_compat.rs:272`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Ratify the Alpha ceiling and simulation fidelity, accepting that transient backend reads and total page bytes remain outside this bound; decide the byte-budget follow-up and whether `draining_servers` must report skipped rows (`crates/traits/src/lib.rs:1527`; `crates/dst/tests/support/mod.rs:834`; `brief.md:160`, `brief.md:167`). |

The previous implementation-level findings are resolved. The shared clause now judges pagination through complete walks and sorts successful scan results before comparison. Independent execution passed all 34 demonstrated-red tests, including the legal short-page and unordered-scan stores (`reviewer-conformance.log:53`). The added size checks are input-validation boundaries that remove the premature-copy cause; the capability-probe/load-time-guard smell-test does not fire (`crates/traits/src/lib.rs:667`).

Independent evidence establishes the intended boundaries:

- The identical five-test redb regression suite produced four failures before the fix and five passes afterward. The patched tree was restored, and reverse-applicability of the complete supplied patch was checked (`reviewer-red.log:107`; `reviewer-green.log:16`; `reviewer-target-state.log:13`).
- `cargo test --offline -p wyrd-metadata-conformance -p wyrd-metadata-redb -p wyrd-traits` passed 145 tests, including redb conformance, cap-scoped conformance and both redb-v4 compatibility cases (`reviewer-conformance.log:119`). The core and custodian `oversized_value_readers` suites passed 72 and 123 cases respectively (`reviewer-reader-tests.log:241`, `reviewer-reader-tests.log:370`).
- All four required `cargo clippy --tests` feature selections passed independently: metadata-TiKV with `tikv`, server with `tikv,etcd`, metadata-FDB with `fdb`, and server with `fdb,etcd` (`reviewer-feature-status.log:1`). The configured FDB cluster answered available, and `cargo test --offline -p wyrd-metadata-fdb --features fdb --test conformance trait_contract_against_fdb -- --exact --nocapture` executed and passed the shared contract without a skip (`reviewer-environment.log:10`; `reviewer-fdb-live.log:31`).

- DST shared conformance passed on redb, simulated TiKV and simulated FDB; the custodian campaign passed 72 tests, and the remaining DST checks completed successfully (`reviewer-ci.log:5741`, `reviewer-ci.log:5852`).

The independent full-CI rerun completed with two failures caused by the disposable checkout (`reviewer-ci.log:5936`). Its unchanged advisory-db test fails because `.github/advisory-db` has no gitlink in either the synthetic base or index; the dependency-audit pin step cannot run for the same reason (`xtask/tests/advisory_db.rs:65`; `reviewer-ci.log:5203`, `reviewer-ci.log:5221`; `reviewer-target-state.log:1`). The patch changes none of those inputs. The original-worktree frozen log shows the index test passing, all three cargo-deny invocations executing, and the complete gate passing (`gate-logs/C4-ci.log:5323`, `gate-logs/C4-ci.log:5768`, `gate-logs/C4-ci.log:6524`). This is a target-state limitation, not a C4 patch defect. Source citations in this report refer to the supplied `$PDCA_TARGET`; no other checkout was used for grounding.

Frozen gate adjudication:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Original-worktree full gate passed; independent rerun has the documented missing-gitlink caveat (`gate-logs/C4-ci.log:6524`). |
| C4-verify | PASS | Frozen four-red/five-green result independently reproduced (`gate-logs/C4-verify.log:56`; `reviewer-red.log:107`; `reviewer-green.log:16`). |
| C4-diff-cov | PASS | Log reports 372/378 instrumentable changed lines executed, 98.4%; 454 other changed production lines were unscored. This is frozen coverage evidence, not an independent coverage rerun (`gate-logs/C4-diff-cov.log:2918`, `gate-logs/C4-diff-cov.log:2937`). |
| C5-mutants | NEEDS-HUMAN | Pending for the settled round; no `log` key or captured mutation result supplied, and no absence-of-survivors claim is made (`check-gates.json:69`). |
| T4-batch-review | PASS | Frozen output records three clean passes and zero blocking findings; this review independently inspected the patch (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both native feature builds completed in the frozen log and were independently reproduced (`gate-logs/host-tikv.log:7`; `reviewer-feature-status.log:3`). |

Prior-art investigation found the relevant paging and containment changes in merged history. Actual changed-file comparisons identified only two overlapping unmerged PRs: [#647 was closed for excessive scope](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), and [#336 was withdrawn because ADR-0035 already settled its subject](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816). Neither is a rejected value-ceiling implementation; the per-path results are recorded in `reviewer-prior-art.md:7`.

To supply the outstanding live TiKV evidence, run `cargo xtask tikv-conformance` from the real target checkout with its deployment prerequisites, and confirm `trait_contract_against_tikv` executes with the feature and endpoint enabled, passes both shared runners, and emits no skip message (`crates/metadata-tikv/tests/conformance.rs:6`, `crates/metadata-tikv/tests/conformance.rs:53`). Publishing remains subject to human fitness sign-off and the deferred contribution audit.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue #1282

**Result:** the read-side change holds, and I could not refute it. The change as a whole has one serious defect. On redb, the writers still store records the store now refuses to return, so a write can succeed and never be readable again.

## Finding

- NEEDS-HUMAN [human] — **Acknowledged writes on redb can become permanently unreadable.** redb now refuses values over 100,000 bytes on read (`crates/metadata-redb/src/lib.rs:213`, `:241`, `:305`), but nothing stops core from writing one. `create_leased` puts `encode(record)` without weighing it (`crates/core/src/metadata/ops.rs:65`), and so does the overwrite commit (`ops.rs:646`). I ran both cases below on the patched tree and again with only `crates/metadata-redb/src/lib.rs` reverted. Every call that fails here succeeds on the reverted build.
  - **CLI, all defaults.** `wyrd put` of a 900 MiB file prints `put ok … chunks=900`. `wyrd get` then fails: `metadata read met 1 value(s) over the 100000-byte value ceiling … (first: inode:1, 118864 bytes)`. The reverted build returns identical bytes. 700 MiB still works, so the limit lies between 700 and 900 chunks. A 20 KB file with `--chunk-size 16` fails the same way. This path (`crates/server/src/cli/put_get.rs:109`) has no chunk-count limit, unlike the gateway's `admit_single_put`.
  - **S3, one signed request.** A 4-byte `PutObject` with a 100,500-byte `Content-Type` header answers 200, because the header is stored verbatim (`crates/gateway-s3/src/object.rs:701`).
    - GET and HEAD of that key then answer 500.
    - `ListObjects` of the **whole bucket** answers 500 (`crates/server/src/lib.rs:1310`).
    - Overwriting or deleting the key also answers 500, so an S3 client cannot repair it.
    - By the repo's own test, GC reclaims nothing in the fleet while such a root exists (`crates/custodian/tests/oversized_value_readers.rs:1195-1204`). I did not run GC on this object.
  - **Why it matters.** `crates/core/src/metadata/inode.rs:181-191` sets the rule "never persist what cannot be read back". The patch names the gap and leaves it open: "keeping a record under it is its **writer's** part" (`crates/traits/src/lib.rs:1570-1571`). The text at `crates/core/src/metadata.rs:612-616`, that an over-wide record is "a clean create failure" and "not a durability hazard", is now false on redb.
  - **Reach.** redb is confirmed. TiKV should behave the same, since it accepts the write and refuses the read, but I did not run it. FoundationDB, the production store, refuses the write, so there the PUT should fail cleanly.
  - **Decision needed.** The brief's scope covers neither core's writers nor the gateway. Either widen this PR, or land a writer bound first, as was done with #1326. The check already exists: `flat_value_ceiling_crossed` (`crates/core/src/metadata.rs:649`), used today only by placement moves and repairs. I advise against merging this without that bound.

## Claims I think are unwarranted

- The brief's "Stores in the field: none" covers old rows only. The finding above needs no old data: a new store reaches it with its first large `put`.
- No gate row can show this. `C4-verify` and the conformance clauses plant the oversized value directly through `commit`, and no test writes one through a real writer and reads it back.

## Attempted to refute, could not

- **Red to green.** Re-run in a scratch clone. With redb reverted, 4 of the 5 tests in `crates/metadata-redb/tests/value_ceiling.rs` fail and the exact-ceiling test passes. With the patch, all 5 pass. They call the shipped `RedbMetadataStore`, not a copy.
- **redb reads.** By reading: the length is checked on the borrowed bytes before any copy, an oversized row uses a page slot and counts towards the cap, and `ScanCapExceeded` is raised first.
- **Conformance clauses.** The two defects from iteration 1 are fixed. Short pages and unordered scans now pass the whole suite (`ShortPages`, `UnorderedScans` in `crates/metadata-conformance/tests/demonstrated_red.rs`), and the brief's four required broken stores each have a failing test.
- **Simulated FoundationDB.** By reading: the refusal is definite, comes before the resolver and the nemesis, and draws no randomness (`crates/dst/tests/support/mod.rs:834-850`).
- **Missed readers.** I read the direct `get`, `scan` and `scan_page` callers in the server and spot-checked core's. Those I read treat a refused row as they treat an undecodable one, so I have no missed reader to report.
- **FoundationDB builds.** No gate row compiles them, so I ran both clippy commands from criterion (e): `wyrd-metadata-fdb --features fdb` and `wyrd-server --features fdb,etcd`. Both exit 0.

## Not verified

- The live TiKV and FoundationDB read checks: no cluster here. The brief already records this.
- Surviving mutants: `C5-mutants` is still pending, and I ran no sweep of my own.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. Reviewed the inclusive ceiling and pre-copy check (`crates/traits/src/lib.rs:667`), merged page cursor (`crates/traits/src/lib.rs:749`), backend error handling, cap precedence, and fixture changes. The conformance regressions explicitly accept legal short pages and unordered successful scans (`crates/metadata-conformance/tests/demonstrated_red.rs:849`, `crates/metadata-conformance/tests/demonstrated_red.rs:856`).
- No actionable reuse, simplification, or efficiency findings. `admit_value` and `ReadRows` centralize value admission, row counting, and refusal construction across the backends (`crates/traits/src/lib.rs:686`, `crates/traits/src/lib.rs:717`).

Reviewed the supplied diff against the read-only target and consulted the frozen gate evidence. No builds, tests, or live-cluster checks were rerun by this leaf.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and fragment durability (§14.1); boundaries: zonal metadata-store reads into core readers and the custodian/GC maintenance plane (§14.2).

No security findings or NEEDS-HUMAN items. The diff strengthens the oversized-metadata defence; no weakening of an existing defence was identified.

- **Oversized-value containment holds** (§14.5 “One oversized metadata value…”): `crates/traits/src/lib.rs:667` checks length before retaining/copying a value; `crates/traits/src/lib.rs:729` counts refused rows, and `crates/traits/src/lib.rs:749` preserves the merged page cursor. The backend paths retain scan-cap precedence and consistent transactions (`crates/metadata-redb/src/lib.rs:233`, `crates/metadata-tikv/src/lib.rs:1219`, `crates/metadata-fdb/src/lib.rs:1423`). Error formatting omits stored values (`crates/traits/src/lib.rs:375`).
- **GC remains fail-closed and abuse coverage is present** (§14.5 Premature GC; §14.7 Oversized metadata value): refused inode rows enter the incomplete reference set, which protects every fragment (`crates/custodian/src/gc.rs:1536`, `crates/custodian/src/gc.rs:1482`). The new shared clauses assert refusal, healthy-row preservation, cursor progress and cap precedence (`crates/metadata-conformance/src/lib.rs:1752`, `crates/metadata-conformance/src/lib.rs:1837`). The threat model records the mitigation, tests and remaining transient-read/page-byte limitations (`docs/design/architecture/14-threat-model.md:114`, `docs/design/architecture/14-threat-model.md:153`).

Reading-only review. Frozen evidence reports the redb regression failing before the fix and passing afterwards, plus passing reader, shared conformance and seeded GC cases (`gate-logs/C4-verify.log`, `gate-logs/C4-ci.log`). `gate-logs/host-tikv.log` establishes feature compilation/linting, not live TiKV behaviour; the supplied evidence does not establish live FDB/TiKV conformance or FDB-feature compilation. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P0 | On redb \(and likely TiKV\), writers can store records over the 100,000-byte ceiling that every read now refuses: a \`wyrd put\` with enough chunks or an S3 PutObject with a 100,500-byte Content-Type is acknowledged, then cannot be read back. | crates/core/src/metadata/ops.rs:65 | check-advisory-adversary \(also build-notes 'What needs your decision' #1 and the deferred HUMAN item on \`wyrd put\`, crates/server/src/cli/put\_get.rs:44-49\) |
| IMPL | P3 | The TiKV read-side refusal, including on-receipt and chunked \`scan\_page\` counting, has no live-cluster run; only simulation and native compilation cover it. | crates/metadata-tikv/tests/conformance.rs:27 | check-review T3 Runtime |

Proposed follow-up issues (IMPL P3):

* Run live \`cargo xtask tikv-conformance\` to exercise the value-ceiling clauses on real TiKV

Notes: Criteria \(a\) to \(e\) are all shown: verify is 4 red to 5 green, both new clauses pass on redb, sim-TiKV and sim-FDB, the reader suites pass, xtask ci is green, all four feature clippy runs pass, and the reviewer saw a live FDB conformance pass. The writer-side gap is not a failure of the criterion. It is a consequence the brief's scope excludes, and it needs your decision before merge; the adversary advises against merging without a writer bound \(for example \`flat\_value\_ceiling\_crossed\`\). If you defer it, the stale text at \`crates/core/src/metadata.rs:612-616\` \('not a durability hazard'\) should be corrected. Four §6 rows are Plan-review objections that the current brief already resolves, so they are not listed here: definite write refusal, feature-compile evidence, the cap-precedence falsifier, and sim-TiKV read refusal versus the sim-FDB write limit. C5-mutants is pending for the settled round, so it is not a finding; the builder's own sweep left 3 survivors and explains each. The patch departs from brief §3 step 3: a cursor walk replaces the 'one page with limit ≥ 4' assertion, which is the previous round's fix and which reviewers accepted. It is also stricter than the brief: a refusal on write must classify as Terminal. The reviewer's independent CI rerun failed only on the advisory-db gitlink, an artifact of its disposable checkout. Sign-off tasks from the brief remain: file the \`scan\_page\` byte-budget issue, decide on \`draining\_servers\` reporting skipped rows, and keep the merge order behind the other #674 children.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Decide whether to accept this round before the settled-round mutation assessment — `C5-mutants` is pending with no log, so surviving mutants remain unassessed; direct red→green and the copy-before-admission regression support the causal fix (`check-gates.json:69`; `crates/traits/src/lib.rs:667`; `crates/traits/src/lib.rs:2530`).
- [ ] T3 Runtime — Decide whether simulation plus native compilation sufficiently covers the retained TiKV fallback — no live TiKV endpoint was configured, so actual receipt and chunked-read refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:4`; `crates/metadata-tikv/tests/conformance.rs:27`; `reviewer-fdb-live.log:31`).
- [ ] Validation — fitness-to-purpose — Ratify the Alpha ceiling and simulation fidelity, accepting that transient backend reads and total page bytes remain outside this bound; decide the byte-budget follow-up and whether `draining_servers` must report skipped rows (`crates/traits/src/lib.rs:1527`; `crates/dst/tests/support/mod.rs:834`; `brief.md:160`, `brief.md:167`).
- [ ] C5-mutants — Pending for the settled round; no `log` key or captured mutation result supplied, and no absence-of-survivors claim is made (`check-gates.json:69`).
- [ ] **Acknowledged writes on redb can become permanently unreadable.** redb now refuses values over 100,000 bytes on read (`crates/metadata-redb/src/lib.rs:213`, `:241`, `:305`), but nothing stops core from writing one. `create_leased` puts `encode(record)` without weighing it (`crates/core/src/metadata/ops.rs:65`), and so does the overwrite commit (`ops.rs:646`). I ran both cases below on the patched tree and again with only `crates/metadata-redb/src/lib.rs` reverted. Every call that fails here succeeds on the reverted build.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **Repeated commit errors do not establish the promised definite refusal.** `brief.md:90-92` permits two `Err` results plus reads showing K absent to satisfy the write-refusal branch. But `crates/traits/src/lib.rs:240-246` explicitly says absence cannot settle `CommitUnknownResult { may_still_commit: true }`; the simulated FDB model actually retains such in-flight batches (`crates/dst/tests/support/mod.rs:861-868`). Both attempts can remain unresolved while those reads pass. Revise §3 to reject unresolved commit outcomes as evidence of write refusal and require an identifiable definite size rejection for that branch; include this distinction in the demonstrated-red case.
- [ ] **The named gate does not ensure the real adapters compile.** `brief.md:18-20` says FDB/TiKV code is built here, but success only requires `cargo xtask ci` (`brief.md:14`). The default command skips their implementation bodies: `xtask/src/main.rs:1698-1708` enables feature checks only through separate `WYRD_TIKV_TOOLCHAIN` and `WYRD_FDB_TOOLCHAIN` flags, and `xtask/src/lib.rs:43-47` explicitly warns that type errors in those bodies pass the default gate. Specify the feature-enabled checks and their execution environment as acceptance evidence, or explicitly leave their compilation unverified; cluster-gated runtime tests and simulator runs do not establish this.
- [ ] **The new scan-cap precedence rule lacks a planned falsifier.** `brief.md:59` requires oversized rows to count toward the cap and `ScanCapExceeded` to outrank the value error, but §3 (`brief.md:81-93`) uses four keys through ordinary `run_all`, without lowering the cap. A store that counts only admissible rows can pass that scenario. Existing cap coverage uses small values (`crates/metadata-conformance/src/lib.rs:1273-1276`); lowered-cap cases have their own runner (`:1548-1569`). Add a mixed-size, lowered-cap acceptance case that distinguishes exactly-at-cap from over-cap and asserts the error precedence, using the existing cap-scoped runner where applicable.
- [ ] **The simulator option introduces an excluded write change and can evade TiKV read coverage.** Scope excludes “any write-side change” (`brief.md:31`), yet §2 allows either simulator to refuse on write (`brief.md:78-79`). Both currently apply values without a size check (`crates/dst/tests/support/mod.rs:214-221`, `:351`, `:836-838`). Choosing write refusal for sim-TiKV also bypasses the mixed-read assertions in §3, although the brief expressly says real TiKV accepts these values (`brief.md:71-74`); that conflicts with the model-fidelity requirement (`AGENTS.md:203`). Require sim-TiKV to exercise read refusal, and explicitly decide whether a new sim-FDB write limit belongs in this scope.
- [ ] **`wyrd put` can now acknowledge an object that can never be read back.** The change is at `crates/metadata-redb/src/lib.rs:211`; the unbounded writer is at `crates/server/src/cli/put_get.rs:44-49`.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T3 Runtime — Decide whether simulation plus native compilation sufficiently covers the retained TiKV fallback — no live TiKV endpoint was configured, so actual receipt and chunked-read refusal remain unexercised; live FDB conformance passed (`reviewer-environment.log:4`; `crates/metadata-tikv/tests/conformance.rs:27`; `reviewer-fdb-live.log:31`).. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-26

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
