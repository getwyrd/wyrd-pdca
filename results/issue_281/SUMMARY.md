# Result — issue 281 / reject-trailing-fragment-bytes

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the v1 fragment decoder accepts a valid fragment with any bytes added after it.
  `decode` (`crates/chunk-format/src/codec.rs:71`) computes where the payload checksum ends and
  rejects only a buffer that is **shorter** (`if checksum_end > buf.len()`, `codec.rs:129`). The
  header checksum covers the header and the payload checksum covers the payload, so nothing covers
  bytes past the end. The filesystem store verifies a fragment by decoding it before it stores or
  returns it (`crates/chunkstore-fs/src/lib.rs:164-172`), so such a fragment is stored and served
  as valid.
- Success criterion: `wyrd_chunk_format::decode` rejects an otherwise valid fragment followed by one
  or more extra bytes, with an error whose `variant_name()` is `TrailingBytes`. This holds for an
  empty payload, a non-empty payload, and a fragment with a header extension
  (`header_length > 44`). The same fragments without the extra bytes still decode. RED on
  `origin/main` (`decode` returns `Ok`), GREEN with the fix.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: make the v1 decoder accept a fragment only when it ends where its payload checksum ends.
  Included:
  - A new `FragmentError` variant named `TrailingBytes` (`crates/chunk-format/src/error.rs`: enum,
    `Display`, `variant_name`).
  - One new invalid vector, `trailing-bytes`, added to `invalid_vectors()`
    (`xtask/src/vectors.rs:173`) and written by `cargo xtask gen-vectors` into
    `docs/design/specs/conformance/invalid/v1/`. The existing vectors stay byte-identical.
  - One reader rule in `docs/design/specs/chunk-format/v1.md`, *Field rules*: a reader MUST reject a
    fragment that has bytes after its payload checksum. Both specs are `status: draft`, so
    `docs-immutability` allows the edit. `format_version` stays 1: no field changes, and no conforming
    writer ever wrote such bytes.
    **The conflict this meets.** `conformance/v1.md:65` says adding a vector is "part of the strict
    spec change process (a format version bump)", and in the next sentence that vectors are
    "append-only within a format version". `chunk-format/v1.md:163-168` requires new vectors for
    additions that do **not** raise the version. This brief takes the second reading: the vector is
    added to v1 with no bump. Precedent: `6b25a80` (#97) added two Reed-Solomon vectors to v1 the same
    way, stating "new vectors only, no format_version bump; the format stays v0/unstable". The human
    approves this reading at sign-off (below). Do states it, with the precedent, in `build-notes.md`.
  - Order of checks: a buffer that is too short stays `TruncatedPayload`. A corrupt payload
    **without** extra bytes stays `PayloadChecksumMismatch`. A header extension is still skipped, never
    counted as trailing bytes. /
  **out of scope:** the encoder; other decoders; recovering fragments already stored with extra bytes
  (next field); rewording `conformance/v1.md:65`, unless the human asks for it at sign-off.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 3 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 44 of 44 instrumentable changed lines executed (floor 80%); 44 of 67 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_281/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.78s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #281: reject bytes after a v1 fragment’s payload checksum; independent red→green checks support the fix, with human sign-off still required for compatibility and evidence limitations.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the normative reader rule — tightening the on-disk compatibility contract is reserved for human sign-off, although the acceptance cases are precise (`docs/design/specs/chunk-format/v1.md:120`; `brief.md:14`; `brief.md:81`). |
| C2 Reproduction (red pre-fix) | PASS | The unfixed decoder demonstrably accepts forbidden suffixes: stashing the tracked patch produced three assertion failures and one passing control; conformance independently rejected acceptance of the new invalid vector (`reviewer-rerun.log:77`; `reviewer-rerun.log:82`; `crates/chunk-format/tests/trailing_bytes.rs:43`). |
| C3 Change | PASS | The seven-file patch stays within the requested decoder/error/spec/vector scope; binary reverse-application succeeds, and existing vector files remain unchanged (`reviewer-checks.log:4`; `reviewer-grounding.log:20`; `xtask/src/vectors.rs:236`). |
| C4 Verification (red→green) | PASS | Restoring the patch passes all 23 chunk-format tests, the generator-to-fixture assertion, and all 12 conformance vectors; the frozen full CI log also ends successfully (`reviewer-rerun.log:109`; `reviewer-rerun.log:173`; `reviewer-rerun.log:269`; `gate-logs/C4-ci.log:6610`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether focused mutation evidence suffices pending the settled-round scan — the synthetic index lacks the advisory-db gitlink, preventing the broad local baseline; scoped runs catch seven viable mutants, while the length check directly repairs the decoder boundary (`reviewer-mutants.log:266`; `reviewer-mutants-capped.log:12`; `reviewer-mutants-capped.log:22`; `crates/chunk-format/src/codec.rs:134`). |
| T1 Structure | PASS | Validation remains at the shared decode boundary used by storage and repair, with no dependency or trait-seam expansion; the new test root forbids unsafe code (`crates/chunkstore-fs/src/lib.rs:166`; `crates/core/src/repair.rs:124`; `crates/chunk-format/tests/trailing_bytes.rs:5`). |
| T2 Shape | PASS | The change is localized and passes independent formatting, warning-denying clippy, spelling, and documentation lint checks (`reviewer-checks.log:7`; `reviewer-checks.log:10`; `reviewer-checks.log:44`; `reviewer-checks.log:47`). |
| T3 Runtime | PASS | Valid fragments retain their decoding behavior, while truncation and checksum errors remain distinguishable; rejection adds a constant-time length comparison before payload copying (`crates/chunk-format/src/codec.rs:123`; `crates/chunk-format/tests/trailing_bytes.rs:35`; `crates/chunk-format/tests/trailing_bytes.rs:67`). |
| T4 Contribution | NEEDS-HUMAN | Confirm affected-path merged and closed/rejected prior-art coverage, especially `xtask/src/vectors.rs` — the brief attests only chunk-format/spec searches, and investigation finds one synthetic commit, no remote, and no supplied closed-PR records; contribution-artifact auditing is separately N/A until publish (`brief.md:75`; `reviewer-grounding.log:5`; `reviewer-grounding.log:16`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Approve adding the vector to v1 without a format bump, or request reconciliation of the conflicting spec language — the conformance rule explicitly mentions a bump, while the format spec permits some additions without one (`docs/design/specs/conformance/v1.md:65`; `docs/design/specs/chunk-format/v1.md:166`; `brief.md:42`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the deployment compatibility impact and absence of recovery tooling — previously accepted stored fragments with suffixes become unreadable and unusable as repair sources; single-copy chunks cannot be reconstructed (`crates/chunkstore-fs/src/lib.rs:167`; `crates/core/src/repair.rs:125`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:54`). |

No builder-fixable defect was established. The decoder fixes the missing end-of-fragment invariant directly; the capability-probe/symptom-guard smell-test does not fire. Tests cover empty payloads, ordinary payloads, header extensions, three suffix shapes, and unchanged truncation/corruption classifications. The generator consistency test checks committed fragment bytes and invalid-vector reasons, and ran successfully (`crates/chunk-format/tests/trailing_bytes.rs:39`; `xtask/src/vectors.rs:266`; `reviewer-rerun.log:173`).

Independent verification used the actual Rust 1.96.0 toolchain and production decoder. The tracked patch was stashed with the new regression test and invalid vector retained, then restored before the green run. Target status was restored exactly (`reviewer-rerun.log:283`). Source citations resolve under `$PDCA_TARGET`; the supplied patch matches that target, including its binary addition (`reviewer-checks.log:4`). The brief declares no external application dependencies (`brief.md:66`).

Frozen gate adjudication is limited to what each captured log demonstrates:

- **C4-ci — PASS, recorded evidence:** formatting, clippy, build, workspace tests, documentation checks, dependency audits, conformance, and DST complete successfully (`gate-logs/C4-ci.log:11`; `gate-logs/C4-ci.log:5863`; `gate-logs/C4-ci.log:5886`; `gate-logs/C4-ci.log:6610`). Full CI was not independently repeated. The unsafe guard is internal to CI; the attempted standalone subcommand is unsupported, while the frozen CI log explicitly records its successful execution (`reviewer-checks.log:51`; `gate-logs/C4-ci.log:24`).
- **C4-verify — PASS, independently reproduced:** the frozen three-red/four-green result agrees with the local run (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:47`; `reviewer-rerun.log:151`).
- **C4-diff-cov — PASS, recorded evidence:** 44/44 instrumentable changed lines are covered; 23 further lines are unscored, and the log describes its generous treatment of co-located test lines (`gate-logs/C4-diff-cov.log:10`; `gate-logs/C4-diff-cov.log:402`; `gate-logs/C4-diff-cov.log:415`). This is not a claim that every changed line was instrumented.
- **T4-batch-review — PASS, recorded evidence:** three passes report no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS, recorded evidence:** both specified feature-compilation commands complete successfully; this establishes compilation, not a live TiKV exercise (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:114`; `gate-logs/host-tikv.log:213`).

The mutation limitation is a host/evidence caveat. The supplied C5 row is pending for the settled round and has no captured mutation log (`check-gates.json:69`). Independently running the broad scanner failed before mutation because this synthetic checkout omits the `.github/advisory-db` index entry required by `xtask/tests/advisory_db.rs:65` (`reviewer-mutants.log:266`). Focused runs used the complete chunk-format suite and xtask library/binary unit tests, with the scanner’s lint cap enabled so unused-code warnings would not disqualify meaningful mutants: seven mutants were caught and two were unviable because their replacement values require unavailable `Default` implementations (`reviewer-mutants-capped.log:5`; `reviewer-mutants-capped.log:12`; `reviewer-mutants-capped.log:21`). These results support the causal fix but do not turn the scheduled broad oracle into a completed gate. C5 asks for a human evidence decision; it does not request an implementation iteration.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 281, reject-trailing-fragment-bytes

**Result: could not refute the fix.** No implementation defect found. One effect on stored data
is missing from the brief and belongs in sign-off decision 3.

## For the human

- NEEDS-HUMAN [human] — The brief's *Effect on stored data* list leaves out draining a server.
  Decision 3 should be made knowing about it. Rebalance reads the source with a bare `?`
  (`crates/custodian/src/rebalance.rs:639`), and so does its caller's loop
  (`crates/custodian/src/rebalance.rs:222`). A stored fragment with extra bytes now makes
  `FsChunkStore::get_fragment` return `IntegrityFault` (`crates/chunkstore-fs/src/lib.rs:450`), and
  that error ends the whole pass. Evacuations planned after that fragment are not attempted.
  - **Failing case (run in a scratch clone):** one `EcScheme::None` chunk on a draining
    `FsChunkStore`, with one byte appended to its `.frag` file. Without the `codec.rs` change,
    `reconcile_step` returns `Ok(Changed)`. With it, `Err(Store(IntegrityFault { .. "buffer has bytes
    after the payload checksum" }))`. Reconstruction does not rebuild a single-copy chunk
    (`crates/custodian/src/reconstruction.rs:998`), so every later pass would hit the same error.
  - **Why this is not `[impl]`:** the bare `?` predates this patch, and any corrupt fragment already
    triggers it. The patch only adds fragments with extra bytes to that group. The deployed custodian
    loop does not run rebalance today: the only `RebalanceContext` values are built in tests, and
    `crates/server/src/custodian.rs:428` only takes it as a parameter.
  - **Decision:** accept this as part of decision 3, and consider a separate issue for the `?` in
    rebalance.

## Refutation attempts that failed

- **Red→green evidence: holds.** I re-ran it with only `crates/chunk-format/src/codec.rs` reverted.
  The three `rejects_bytes_after_*` tests fail and
  `a_short_or_corrupt_fragment_is_not_reported_as_trailing_bytes` passes, as in
  `gate-logs/C4-verify.log`. That fourth test is a regression guard, not red evidence. With the fix,
  all four pass. The tests call the production `decode` (`crates/chunk-format/src/codec.rs:72`), not a copy.
- **Second red from conformance: holds.** With the decoder reverted, `cargo xtask conformance` reports
  `1 of 12 vectors failed: invalid vector trailing-bytes was accepted`. With the fix, 5 valid and 7
  invalid vectors pass. The brief derived this red from the code without running it. It is now run.
- **Vector drift: none.** `cargo xtask gen-vectors` on the patched tree changed no committed file, so
  the existing vectors stay byte-identical and the new one matches its definition
  (`xtask/src/vectors.rs:196`).
- **Boundary slips in the new check: none.** `C5-mutants` is still pending, so I swept `decode` alone:
  27 mutants, 26 caught, 1 unviable, 0 missed. All three mutants of the new comparison
  (`crates/chunk-format/src/codec.rs:134`) are caught. I did not sweep `error.rs` or `xtask`.
- **The defect as reported, at the store: fixed.** A scratch test against the real `FsChunkStore` shows
  that `put_fragment` refuses a fragment with one extra byte, and that `get_fragment` refuses one
  already on disk. Both return `IntegrityFault` (`crates/chunkstore-fs/src/lib.rs:276`, `:450`).
- **A reader that bypasses `decode`, or a writer that pads: none found.** Every non-test reader of
  fragment bytes goes through `decode` (`crates/core/src/read.rs:320`, `:412`;
  `crates/core/src/repair.rs:108`, `:125`; `crates/chunkstore-fs/src/lib.rs:167`). Nothing in the
  workspace pads fragments.
- **Header extension miscounted as extra bytes: no.** `checksum_end` starts from `header_length`
  (`crates/chunk-format/src/codec.rs:123`), and the extension test covers both outcomes.

## Minor, not worth a round

- The doc line added at `crates/chunk-format/src/codec.rs:70` moves the code down by one, so the test
  comment at `crates/chunk-format/src/codec.rs:228-233` is now off by one. It cites `:72` and `:89`;
  those checks are now at 73 and 90. Behaviour is unaffected.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness defects found. The boundary check preserves truncation handling, accounts for header extensions, and rejects trailing bytes before processing the payload (`crates/chunk-format/src/codec.rs:130`). The regression tests verify valid counterparts, empty/non-empty payloads, extensions, and unchanged truncation/checksum errors (`crates/chunk-format/tests/trailing_bytes.rs:35`, `crates/chunk-format/tests/trailing_bytes.rs:67`).
- No actionable reuse, simplification, or efficiency findings. The decoder reuses the already-computed boundary, and the fixture consistency test uses the existing vector definitions and directory helpers to compare actual bytes and rejection reasons (`crates/chunk-format/src/codec.rs:134`, `xtask/src/vectors.rs:266`).

Validation evidence: the frozen C4 logs show all four regression tests passing, three failing with production code reverted, the fixture consistency test passing, and conformance passing for five valid plus seven invalid vectors. No builds or tests were rerun against the read-only target. Previously deferred sign-off decisions in the brief are not re-raised here.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: bulk chunk data / fragment integrity (§14.1); untrusted fragment bytes from the least-trusted D-server tier into storage verification, readers and maintenance (§14.2).

No security findings. The diff strengthens the existing malformed-fragment defence; no weakened mitigation, missing abuse-case test or threat-model mismatch was found.

- `crates/chunk-format/src/codec.rs:134` rejects trailing bytes after header verification and checked length arithmetic, before payload allocation or return. Existing truncation, checksum, extension and reserved-field checks remain intact. The new error contains only a fixed diagnostic (`crates/chunk-format/src/error.rs:79`); storage verification propagates it and repair excludes the fragment (`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/repair.rs:125`). This preserves fail-closed handling under §14.5 “Malformed / malicious fragment parse” and “Silent bit rot / fragment corruption” (ADR-0019).
- `crates/chunk-format/tests/trailing_bytes.rs:35` asserts rejection of appended bytes for empty, non-empty and extended-header fragments while accepting their original forms; `crates/chunk-format/tests/trailing_bytes.rs:67` preserves truncation and checksum-error expectations. These cover the changed surface under §14.6–§14.7 “Malformed-fragment parse.” Frozen `gate-logs/C4-verify.log` records three rejection tests failing without the fix and all four tests passing with it; `gate-logs/C4-ci.log` also records the existing header/payload corruption tests passing.
- `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237` and `xtask/src/vectors.rs:266` align the reader rule, invalid vector and committed-fixture consistency check with §14.5 “Multi-language client divergence” (ADR-0002). Frozen CI evidence records the consistency test and all 5 valid / 7 invalid vectors passing. No dependency, build-script or workflow changes widen the supply chain.

Read-only review of the target and frozen gate evidence; no build or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 5 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule that a v1 fragment MUST end at its payload checksum \(sign-off decision 1\). | docs/design/specs/chunk-format/v1.md:120 | check-review C1 Spec \(also deferred C1 items\) |
| HUMAN | P1 | Approve adding the trailing-bytes vector to v1 without a format\_version bump, or have conformance/v1.md:65 reworded in this PR \(sign-off decision 2\). | docs/design/specs/conformance/v1.md:65 | check-review T5 Judgment; open-items versioning-conflict item; deferred T5/C1 and spec-basis items |
| HUMAN | P1 | Accept that stored fragments with trailing bytes become unreadable with no recovery tool, including single-copy chunks raising repeated data-loss reports \(sign-off decision 3\). | crates/custodian/src/reconstruction.rs:998 | check-review Validation row \(concrete objection\); deferred stored-data items; open-items 'unsupported guarantee' item |
| HUMAN | P2 | A single stored fragment with trailing bytes now aborts every rebalance pass on its draining server, an effect missing from the brief's Effect on stored data list. | crates/custodian/src/rebalance.rs:639 | check-advisory-adversary |
| IMPL | P3 | Prior-art coverage for xtask/src/vectors.rs is not attested in the brief, though build-notes record a full merged/closed/open PR search finding nothing relevant. | brief.md:75 | check-review T4 Contribution |
| IMPL | P3 | Test comment cites decode check lines :72 and :89, now off by one after the added doc line \(checks are at 73 and 90\). | crates/chunk-format/src/codec.rs:228 | check-advisory-adversary |
| HUMAN | P3 | Decide whether focused mutation evidence \(7 caught, 2 unviable; adversary 26/27 caught on decode\) suffices until the settled-round C5 scan runs. | crates/chunk-format/src/codec.rs:134 | check-review C5 Causal adequacy \(also deferred C5 items\) |

Proposed follow-up issues (IMPL P3):

* Record the xtask prior-art search from build-notes in the brief's Prior-art check field
* Fix off-by-one line references in codec.rs test comment

Notes: All gating gates pass, C4-verify shows 3 red→green tests, diff coverage is 100%, and every reviewer failed to find an implementation defect; the success criterion is met. The many deferred items in §6 are duplicates of the three brief sign-off decisions plus C5 evidence and were consolidated above. The T4 prior-art finding has triggered five auto-iterations that no rebuild can fix: the human should copy the build-notes search \(xtask/src/vectors.rs: e051cbf, 6b25a80; 28 closed PRs, none touching these paths\) into the brief to stop it recurring. The adversary suggests a separate issue for the bare \`?\` in rebalance.rs. C5 mutation gate remains pending for the settled round and will need .git in the copy \(--copy-vcs=true\) to run at all.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C1 Spec — Approve the normative reader rule — tightening the on-disk compatibility contract is reserved for human sign-off, although the acceptance cases are precise (`docs/design/specs/chunk-format/v1.md:120`; `brief.md:14`; `brief.md:81`).
- [x] C5 Causal adequacy — Decide whether focused mutation evidence suffices pending the settled-round scan — the synthetic index lacks the advisory-db gitlink, preventing the broad local baseline; scoped runs catch seven viable mutants, while the length check directly repairs the decoder boundary (`reviewer-mutants.log:266`; `reviewer-mutants-capped.log:12`; `reviewer-mutants-capped.log:22`; `crates/chunk-format/src/codec.rs:134`).
- [x] T4 Contribution — Confirm affected-path merged and closed/rejected prior-art coverage, especially `xtask/src/vectors.rs` — the brief attests only chunk-format/spec searches, and investigation finds one synthetic commit, no remote, and no supplied closed-PR records; contribution-artifact auditing is separately N/A until publish (`brief.md:75`; `reviewer-grounding.log:5`; `reviewer-grounding.log:16`; `gate-logs/T4-contribution.log:10`).
- [x] T5 Judgment — Approve adding the vector to v1 without a format bump, or request reconciliation of the conflicting spec language — the conformance rule explicitly mentions a bump, while the format spec permits some additions without one (`docs/design/specs/conformance/v1.md:65`; `docs/design/specs/chunk-format/v1.md:166`; `brief.md:42`).
- [x] Validation — fitness-to-purpose — Accept the deployment compatibility impact and absence of recovery tooling — previously accepted stored fragments with suffixes become unreadable and unusable as repair sources; single-copy chunks cannot be reconstructed (`crates/chunkstore-fs/src/lib.rs:167`; `crates/core/src/repair.rs:125`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:54`).
- [x] The brief's *Effect on stored data* list leaves out draining a server. Decision 3 should be made knowing about it. Rebalance reads the source with a bare `?` (`crates/custodian/src/rebalance.rs:639`), and so does its caller's loop (`crates/custodian/src/rebalance.rs:222`). A stored fragment with extra bytes now makes `FsChunkStore::get_fragment` return `IntegrityFault` (`crates/chunkstore-fs/src/lib.rs:450`), and that error ends the whole pass. Evacuations planned after that fragment are not attempted.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The scope leaves a normative versioning conflict unresolved.** `brief.md:35-41` adds a conformance vector while keeping `format_version = 1`, and `brief.md:45-47` explicitly excludes the conformance version-bump wording. But target `docs/design/specs/conformance/v1.md:65` says: “Adding or changing a vector is part of the strict spec change process (a format version bump).” The draft-status check at `.github/workflows/docs-immutability.yml:160-169` permits editing; it does not resolve that rule. Conversely, `docs/design/specs/chunk-format/v1.md:163-168` permits some additions with new vectors without a version increment, so simply demanding a bump would not resolve the existing ambiguity either. Revise the brief to name this conflict explicitly in the human sign-off decision and specify how the v1 regression vector is authorized or the governing draft clarified. Leaving that decision outside scope makes the promised spec/vector change internally inconsistent.
- [x] **The exclusion of stored-data recovery rests on an unsupported guarantee.** `brief.md:45-47` says an existing fragment with extra bytes “now reads as damaged and the normal repair path rebuilds it.” Target `crates/chunkstore-fs/src/lib.rs:445-453` rejects damaged stored bytes, and `crates/core/src/repair.rs:124-129` also excludes any fragment rejected by `decode` from reconstruction. Recovery is conditional: `crates/custodian/src/reconstruction.rs:995-1004` classifies single-copy chunks as unrepairable; `crates/custodian/src/reconstruction.rs:1618-1637` reports fewer than k intact fragments as unreconstructable and leaves recovery to a human. Thus previously readable payloads can become unavailable if affected stored fragments leave insufficient valid redundancy. Revise the brief to state this compatibility consequence and the conditions for automatic recovery, with explicit human acceptance of leaving out-of-band recovery outside this fix, instead of promising that repair always rebuilds them.
- [x] C1 Spec — Approve the normative rejection rule and adding its vector to v1 without a version bump, or request the proposed wording clarification — the conformance versioning sentence conflicts with that interpretation (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81).
- [x] C5 Causal adequacy — Decide whether the narrowed mutation evidence suffices — the real decoder tests and five viable decoder/error mutants pass, but the full nine-mutant scan never reached mutations because its baseline lacked Git metadata, leaving generator mutation adequacy unassessed (reviewer-mutants.log:10; gate-logs/C5-mutants.log:308; gate-logs/C5-mutants.log:327).
- [x] Adding the vector to v1 without a version bump is defensible, but one of the brief's reasons for it does not hold. The brief cites `docs/design/specs/chunk-format/v1.md:165-170`. That passage covers only additions a conforming reader already skips or rejects (header-extension fields, reserved code points). The new rule at `docs/design/specs/chunk-format/v1.md:120` is different: a reader that accepted trailing bytes met the listed rules before and fails them now. The sounder basis is the draft status: `docs/design/adr/0037-proposal-and-spec-process.md:84` lets a draft be edited freely, and `docs/design/specs/chunk-format/v1.md:178` says the layout may change until it is stamped. If you accept on that basis, `docs/design/specs/conformance/v1.md:65` still says adding a vector is "a format version bump", which this patch contradicts. Decide whether to reword that line in this PR. I could not check the `6b25a80` precedent, because the target checkout has a single commit.
- [x] Stored fragments with extra bytes will be reported as lost data even though their payload is intact. I overwrote a stored fragment with the same fragment plus one byte: `get_fragment` now returns an integrity fault (`crates/chunkstore-fs/src/lib.rs:450`). For a single-copy chunk, a queued repair is classed `Unrepairable` (`crates/custodian/src/reconstruction.rs:998`), which calls `emit_data_loss` (`crates/custodian/src/reconstruction.rs:404`), an error that keeps firing while the obligation stays queued. The brief mentions the data-loss report only for Reed-Solomon chunks with fewer than k intact fragments. By the brief's account, only a non-Wyrd client could have stored such a fragment; I found no Wyrd writer that adds bytes. Decide whether that exposure is acceptable without a recovery tool.
- [x] `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237`, `crates/chunk-format/src/codec.rs:132`: Confirm the brief's three compatibility choices: the new normative rejection rule; adding the invalid vector to v1 without a version bump despite the conflicting wording at `docs/design/specs/conformance/v1.md:65`; and accepting that previously stored fragments with trailing bytes become unreadable without a recovery tool in this patch. Such fragments also cease to qualify as repair sources (`crates/core/src/repair.rs:125`), and single-copy chunks cannot be reconstructed (`crates/custodian/src/reconstruction.rs:998`). This is the planned scope/sign-off decision, not an implementation defect.
- [x] C1 Spec — Approve the stricter draft reader rule and adding a v1 vector without a version bump, or request the proposed spec clarification — the two versioning statements leave a normative compatibility decision (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81).
- [x] T5 Judgment — Accept the focused mutation evidence or require a full gate rerun on a complete checkout — the frozen gate lacked Git metadata, and this snapshot lacks the RustSec gitlink; focused runs catch all nine viable mutants but do not reproduce the original full-suite gate (gate-logs/C5-mutants.log:310; reviewer-grounding.log:13; reviewer-mutants.log:21; reviewer-mutants.log:35).
- [x] C5-mutants — Host/topology caveat: unrelated advisory-db tests failed because the copied baseline lacked .git, so the frozen gate exercised no mutants; this does not establish a patch defect (gate-logs/C5-mutants.log:310; gate-logs/C5-mutants.log:330). The T5 decision records the narrower independent evidence.
- [x] C1 Spec — Approve the stricter normative reader rule — the acceptance criteria are executable, but changing the on-disk contract requires human assent (`docs/design/specs/chunk-format/v1.md:120`; `brief.md:81`).
- [x] C5 Causal adequacy — Accept the mutation-evidence gap or require a Git-aware rerun — the direct length defect is corrected, but the mutation baseline lacked repository metadata and exercised zero mutants; this is a harness limitation, not a builder defect (`crates/chunk-format/src/codec.rs:129`; `gate-logs/C5-mutants.log:310`; `gate-logs/C5-mutants.log:329`).
- [x] T5 Judgment — Decide whether adding this vector to v1 without a version bump is approved, or whether the conflicting rule must be clarified in scope — conformance requires a bump while the format remains explicitly unstable (`docs/design/specs/conformance/v1.md:65`; `docs/design/specs/chunk-format/v1.md:176`; `brief.md:84`).
- [x] C5-mutants — Decide whether to accept missing mutation assurance or rerun with the required Git metadata — nine mutants were discovered but none tested because unchanged advisory-database baseline tests failed in a non-Git copy (`gate-logs/C5-mutants.log:11`; `gate-logs/C5-mutants.log:302`; `gate-logs/C5-mutants.log:329`).
- [x] The brief's reason for not raising `format_version` rests on a passage that does not cover this change. `brief.md:44` cites the "backward-compatible additions" rule. That rule (`docs/design/specs/chunk-format/v1.md:165-170` with the patch applied) lists only new header-extension fields and new reserved code points, and its reason is that a conforming reader already skips or rejects those. The new rule at `docs/design/specs/chunk-format/v1.md:120` is a different kind of change: a new MUST-reject. Concrete case: a third-party v1 reader that ignores trailing bytes conformed yesterday and fails `invalid/v1/trailing-bytes` today, with no version change to tell it so. The `#97` precedent (`brief.md:46`) does not match either: `docs/design/proposals/accepted/0003-milestone-1-erasure-coding.md:176-181` says those vectors exercised "an already-specified code point". The text that does support "no bump" is the draft clause in the same *Versioning* section ("This format remains **v0/unstable** … Until then, the layout MAY change"). Decide whether to accept "no bump" on that ground. If so, `docs/design/specs/conformance/v1.md:65` still says that adding a vector means a version bump, and the patch leaves it that way.
- [x] C1 Spec — Approve the normative reader rule and adding the vector to v1 without a version bump — the conformance spec's version-bump wording conflicts with its append-only reading (`docs/design/specs/chunk-format/v1.md:120`; `docs/design/specs/conformance/v1.md:65`; `brief.md:81`).
- [x] C5 Causal adequacy — Review the settled-round mutation evidence from a complete checkout — the local baseline lacks the advisory-db gitlink, so no mutants were tested, although functional causality is reproduced; this is a target-environment caveat, not an implementation defect (`reviewer-mutants.log:262`; `reviewer-mutants.log:276`; `xtask/tests/advisory_db.rs:67`; `check-gates.json:70`).
- [x] T5 Judgment — Accept previously stored suffixed fragments becoming unreadable without a recovery tool — they cannot serve as repair survivors, and single-copy chunks cannot be reconstructed (`crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:54`).
- [x] `crates/custodian/src/rebalance.rs:639`: the brief's *Effect on stored data*, which sign-off decision 3 rests on, does not mention draining a server. After this patch, one stored fragment with extra bytes makes every rebalance pass over its draining server fail.
- [x] C1 Spec — Approve the normative reader rule and adding the vector to v1 without a version bump — the draft conformance spec mentions both a version bump and append-only additions, so compatibility policy needs human interpretation (`docs/design/specs/chunk-format/v1.md:120`; `docs/design/specs/conformance/v1.md:65`; `brief.md:81`).
- [x] C5 Causal adequacy — Obtain the settled-round mutation result or accept the outstanding advisory evidence gap — no frozen C5 log was supplied, and my scanner tested zero mutants because the disposable checkout lacks the advisory-db gitlink; this is a target-state limitation, not an implementation defect (`check-gates.json:69`; `reviewer-mutants.log:301`; `reviewer-mutants.log:314`).
- [x] One stored single-copy fragment with extra bytes now stops its D server from ever finishing a drain. The brief's *Effect on stored data* lists unreadable objects and missing repair, but not this.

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
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue (under #35): reword `docs/design/specs/conformance/v1.md:65`, which ties adding a vector to a version bump; also fix the stale `:72` / `:89` line numbers in the `codec.rs` test comment
- Follow-up issue (before #1320): one unreadable fragment ends the whole rebalance pass through the bare `?` at `crates/custodian/src/rebalance.rs:639`
- Act: `scripts/mutants-in-diff` needs `--copy-vcs=true`; without it C5 errors on `xtask` changes (with it: 9 mutants, 7 caught, 2 unviable, 0 missed)
- Act: briefs should record the prior-art search for every changed path; the missing `xtask` search caused four of the five rebuilds
