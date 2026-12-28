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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran, 3 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage 30.8% — 4 of 13 instrumentable changed lines executed (below the 80% floor); 13 of 22 changed lines were i
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_281/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.90s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #281’s v1 trailing-byte rejection passes independent red→green checks; advisory test coverage remains below its floor, and specification, compatibility, and evidence decisions remain for sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the normative rejection rule and adding its vector to v1 without a version bump, or request the proposed wording clarification — the conformance versioning sentence conflicts with that interpretation (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81). |
| C2 Reproduction (red pre-fix) | PASS | The base demonstrably accepts unchecked suffix bytes: stashing the tracked fix leaves all three regression cases failing with actual Ok results, and conformance rejects the base for accepting the new invalid vector (crates/chunk-format/tests/trailing_bytes.rs:47; reviewer-rerun.log:35; reviewer-rerun.log:76). |
| C3 Change | PASS | The change stays within the approved decoder/error/spec/vector scope, preserves existing vector bytes, and applies cleanly to the supplied base (crates/chunk-format/src/codec.rs:129; crates/chunk-format/src/error.rs:39; reviewer-vectors.log:4). |
| C4 Verification (red→green) | FAIL | Functional red→green is confirmed, but the advisory coverage criterion is unmet: the complete frozen run covers 4/13 changed executable lines, 30.8% against an 80% floor; this is a test-coverage failure, not a decoder/build failure (reviewer-rerun.log:108; gate-logs/C4-diff-cov.log:456). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide whether the narrowed mutation evidence suffices — the real decoder tests and five viable decoder/error mutants pass, but the full nine-mutant scan never reached mutations because its baseline lacked Git metadata, leaving generator mutation adequacy unassessed (reviewer-mutants.log:10; gate-logs/C5-mutants.log:308; gate-logs/C5-mutants.log:327). |
| T1 Structure | PASS | Validation remains at the shared fragment decode boundary, so filesystem reads/writes and repair-source selection inherit the same rejection without a new dependency or duplicated parser (crates/chunk-format/src/codec.rs:132; crates/chunkstore-fs/src/lib.rs:167; crates/core/src/repair.rs:125). |
| T2 Shape | PASS | The public error follows the existing Display/variant_name conventions, the new test root forbids unsafe code, and formatting plus focused clippy checks pass (crates/chunk-format/src/error.rs:79; crates/chunk-format/src/error.rs:107; crates/chunk-format/tests/trailing_bytes.rs:5; reviewer-checks.log:51). |
| T3 Runtime | PASS | The constant-time length comparison preserves exact-length fragments, header extensions, and the existing truncation/checksum error distinctions; all 22 chunk-format tests pass (crates/chunk-format/src/codec.rs:122; crates/chunk-format/src/codec.rs:348; reviewer-checks.log:26; reviewer-checks.log:42). |
| T4 Contribution | NEEDS-HUMAN | Confirm prior-art coverage for xtask/src/vectors.rs and provide traceable merged/closed-rejected results — the brief attests searches only for chunk-format/spec paths, while this target has one synthetic commit and no remote, so the complete affected-path check cannot be established from the bundle (brief.md:75; xtask/src/vectors.rs:193; reviewer-vectors.log:15). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add an automated generator-to-fixture consistency assertion — conformance reads committed files, so it cannot detect drift in the new generator entry, whose eight changed executable lines are all uncovered by the measured suites (xtask/src/conformance.rs:18; xtask/src/vectors.rs:193; xtask/src/vectors.rs:237; gate-logs/C4-diff-cov.log:458). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept stricter reads without a recovery tool for already-stored suffixed fragments — those fragments cease to be usable repair sources, single-copy objects may become unreadable, and Reed-Solomon recovery requires enough intact survivors and placement capacity (crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995; crates/custodian/src/reconstruction.rs:1006; brief.md:54). |

Source citations above resolve under `$PDCA_TARGET`; brief and evidence-log citations resolve in this review directory. This is an advisory report, not an acceptance gate.

The functional fix addresses the cause directly. The old decoder checked only the lower length bound; the added upper bound establishes exact consumption before returning a payload. This is input validation, not a capability probe or a guard around an eager side effect, so the C5 symptom-guard trigger does not apply. Independent stashing/restoration reproduced three semantic failures, then three passes; the committed conformance set independently changed from one invalid vector accepted to all five valid and seven invalid vectors passing (`reviewer-rerun.log:70`, `reviewer-rerun.log:112`). Existing truncated and corrupt payload tests also pass. No compiler alias, service substitute, or code-read replaces the decoder execution.

The builder-fixable concern is durable coverage of the generator contract. All eight added executable generator lines and the new Display message are absent from the complete frozen coverage run (`gate-logs/C4-diff-cov.log:447`). A regression should locate the generated `trailing-bytes` entry, compare its bytes and reason with the committed files, require `TrailingBytes`, and require successful decoding after removing the suffix. This would protect the vector’s meaning and regeneration consistency. The independent `cargo xtask gen-vectors` run already confirms that the implementation is correct today: all 25 conformance files remained byte-identical (`reviewer-vectors.log:4`). That one-off check does not provide an automated regression assertion. The uncovered Display line is recorded as measurement detail, not a separate functional defect.

The evidence has these explicit limits and dispositions:

- **C4-verify — PASS:** independently rerun in the disposable target with the new tests and invalid fixture retained during the red leg; the original patch was restored. The binary patch passes reverse-application checking (`reviewer-rerun.log:79`; `reviewer-vectors.log:5`).
- **C4-ci — PASS from frozen evidence:** the log shows formatting, clippy, build, workspace tests, dependency scans, conformance, and DST completing successfully (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:5861`, `gate-logs/C4-ci.log:5884`, `gate-logs/C4-ci.log:6608`). Independently rerun: the complete chunk-format suite, formatting, clippy for chunk-format and xtask with warnings denied, docs lint, changed-file spelling, repository hygiene guards, and the statics scanner; all pass (`reviewer-checks.log:1`). `ci-dry-run` executed the repository guards only; it is not claimed as a full CI rerun.
- **C4-diff-cov — FAIL:** the complete frozen run reports 30.8%. The local instrumented run produces the same changed-line counts, but its xtask suite stops on the disposable snapshot’s missing `.github/advisory-db` gitlink (`reviewer-coverage.log:134`); it is therefore only a partial reproduction. That snapshot limitation is not a patch defect. The full frozen coverage log, which completed the xtask suite, supports the coverage finding (`gate-logs/C4-diff-cov.log:433`).
- **C5-mutants — host caveat, not a patch failure:** the frozen unmutated baseline fails Git-dependent advisory-database tests because its copy has no `.git`; no mutants were tested (`gate-logs/C5-mutants.log:308`). The independent chunk-format-only run has a passing baseline and reports five caught mutants plus two unviable mutants, with none surviving (`reviewer-mutants.log:4`). It does not substitute for the full diff scan.
- **T4-batch-review — PASS from frozen evidence:** all three recorded passes report no findings (`gate-logs/T4-batch-review.log:10`). This report independently checks the touched protocol-input, validation-boundary, test-fidelity, and documentation conventions; no clock, concurrency, workflow, or persisted-field change is introduced.
- **T4-contribution — N/A:** `pr-description.md` is absent by design at Check; the substantive contribution-artifact audit is deferred to publish and must rerun there (`gate-logs/T4-contribution.log:10`). The T4 human item above concerns prior art, not this expected deferral.
- **host-tikv — PASS from frozen compile evidence:** both requested feature-enabled clippy commands complete; this establishes compilation, not a live TiKV service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). The decoder fix has no external service dependency (`brief.md:66`).

Human sign-off must resolve the normative rule, the conflicting vector-versioning interpretation, and the accepted impact on existing stored data. The brief identifies these as INTEGRATION §4 decisions; that file is not present in the supplied target, so no additional human-only rules are inferred. Prior-art confirmation and acceptance of the incomplete full-diff mutation evidence are separately visible in the table. No production code or tests were edited by this review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 281, reject-trailing-fragment-bytes

**Result:** I tried to refute the evidence and the fix, and could not. No `[impl]` findings. Two
points about the spec and stored data need a human. The brief already lists both for sign-off; the
bullets below add what I found when checking its reasoning.

## For the human

- NEEDS-HUMAN [human] — Adding the vector to v1 without a version bump is defensible, but one of the brief's reasons for it does not hold. The brief cites `docs/design/specs/chunk-format/v1.md:165-170`. That passage covers only additions a conforming reader already skips or rejects (header-extension fields, reserved code points). The new rule at `docs/design/specs/chunk-format/v1.md:120` is different: a reader that accepted trailing bytes met the listed rules before and fails them now. The sounder basis is the draft status: `docs/design/adr/0037-proposal-and-spec-process.md:84` lets a draft be edited freely, and `docs/design/specs/chunk-format/v1.md:178` says the layout may change until it is stamped. If you accept on that basis, `docs/design/specs/conformance/v1.md:65` still says adding a vector is "a format version bump", which this patch contradicts. Decide whether to reword that line in this PR. I could not check the `6b25a80` precedent, because the target checkout has a single commit.
- NEEDS-HUMAN [human] — Stored fragments with extra bytes will be reported as lost data even though their payload is intact. I overwrote a stored fragment with the same fragment plus one byte: `get_fragment` now returns an integrity fault (`crates/chunkstore-fs/src/lib.rs:450`). For a single-copy chunk, a queued repair is classed `Unrepairable` (`crates/custodian/src/reconstruction.rs:998`), which calls `emit_data_loss` (`crates/custodian/src/reconstruction.rs:404`), an error that keeps firing while the obligation stays queued. The brief mentions the data-loss report only for Reed-Solomon chunks with fewer than k intact fragments. By the brief's account, only a non-Wyrd client could have stored such a fragment; I found no Wyrd writer that adds bytes. Decide whether that exposure is acceptable without a recovery tool.

## Refutation attempts that failed

- **Red→green proof.** Reproduced in a scratch copy. With only the check at `crates/chunk-format/src/codec.rs:132` removed, all 3 tests in `crates/chunk-format/tests/trailing_bytes.rs` fail; with it, they pass. They call the production `decode`, not a copy.
- **Second red.** Confirmed; the brief had only derived it. With the check removed, `cargo xtask conformance` reports `trailing-bytes` "was accepted but must be rejected". With it, 5 valid and 7 invalid vectors pass.
- **Weak assertions.** Changing `<` at `crates/chunk-format/src/codec.rs:132` to `==`, `>` or `<=` gives 8, 3 and 8 failing tests. These were hand mutations of that one comparison; the `C5-mutants` gate is still pending.
- **Breaking inputs.** For payloads of 0, 1, 4, 44 and 300 bytes, every truncation and every single-bit flip is rejected, and 1 to 199 extra bytes always give `TrailingBytes`. Payload lengths near `u64::MAX` give `TruncatedPayload`, with no overflow or panic.
- **Readers that bypass the check.** None found. The production readers in `crates/core/src/read.rs:292`, `crates/core/src/read.rs:384`, `crates/core/src/repair.rs:108`, `crates/core/src/repair.rs:125` and `crates/chunkstore-fs/src/lib.rs:167` all call `decode`.
- **Store path.** The patch does not test it, so I did, in scratch. `put_fragment` refuses the extended fragment as an integrity fault and stores nothing, and a later valid put replaces a bad stored copy.
- **Committed vector.** Re-running `cargo xtask gen-vectors` leaves the whole conformance directory byte-identical, including the existing vectors.
- **`C4-diff-cov` failure (30.8%).** Not a defect. Eight of the nine missed lines are the vector definition in `xtask/src/vectors.rs`, which `gen-vectors` runs and the patch's tests do not. The ninth is the message text at `crates/chunk-format/src/error.rs:80`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No introduced correctness bugs or actionable reuse, simplification, or efficiency findings found.

- NEEDS-HUMAN [human] — `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237`, `crates/chunk-format/src/codec.rs:132`: Confirm the brief's three compatibility choices: the new normative rejection rule; adding the invalid vector to v1 without a version bump despite the conflicting wording at `docs/design/specs/conformance/v1.md:65`; and accepting that previously stored fragments with trailing bytes become unreadable without a recovery tool in this patch. Such fragments also cease to qualify as repair sources (`crates/core/src/repair.rs:125`), and single-copy chunks cannot be reconstructed (`crates/custodian/src/reconstruction.rs:998`). This is the planned scope/sign-off decision, not an implementation defect.

Frozen evidence confirms all three regression tests fail before the fix and pass afterward, and CI passes all 5 valid and 7 invalid conformance vectors. Non-gating diff coverage is 30.8%: the missed lines are the error's Display arm and vector-generation code; the decoder check is exercised. No builds or tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data / fragment integrity and availability (§14.1); boundaries: untrusted fragment bytes from the least-trusted D-server tier into the format reader and its storage/read/repair consumers (§14.2).

No security findings. The diff strengthens malformed-fragment rejection; no weakening of a defence or missing abuse-case test was identified.

- `crates/chunk-format/src/codec.rs:132` rejects trailing bytes after header-checksum validation and checked length arithmetic, preserving truncation errors and payload-checksum verification before returning data. The new error contains no fragment data (`crates/chunk-format/src/error.rs:79`). This strengthens §14.5 **Malformed / malicious fragment parse** and preserves **Silent bit rot / fragment corruption** (ADR-0019).
- `crates/chunk-format/tests/trailing_bytes.rs:38` asserts both valid-input acceptance and exact `TrailingBytes` rejection for empty, non-empty and extended-header fragments. Existing checksum and truncation assertions remain at `crates/chunk-format/src/codec.rs:291`, `:348` and `:355`. The added conformance case (`xtask/src/vectors.rs:237`; `docs/design/specs/conformance/invalid/v1/trailing-bytes.reason.txt:1`) enforces the updated reader rule (`docs/design/specs/chunk-format/v1.md:120`), consistent with §14.6–§14.7 **Malformed-fragment parse** and §14.5 **Multi-language client divergence** (ADR-0002).

Frozen evidence: C4-verify records all three new tests red without the fix and green with it; C4-ci records the existing rejection tests and all 5 valid / 7 invalid conformance vectors passing. C4-diff-cov reports 30.8% coverage, with misses in the error's Display arm and vector generator; the new decoder rejection branch is covered. This does not establish a missing security assertion. Review was read-only; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule and adding the invalid \`trailing-bytes\` vector to v1 without a format\_version bump, which contradicts \`conformance/v1.md:65\`; or ask for that sentence to be reworded in this PR. | docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65 | reviewer C1 Spec; adversary review; code review; §6 plan-review item |
| HUMAN | P1 | Accept that stored fragments with trailing bytes become unreadable with no recovery tool: single-copy chunks become Unrepairable and keep emitting data-loss errors, and Reed-Solomon chunks recover only with at least k intact survivors and placement capacity. | crates/custodian/src/reconstruction.rs:998 | adversary review; code review; reviewer Validation basis; §6 plan-review item |
| IMPL | P3 | Diff coverage is 30.8%, below the 80% floor: the eight new generator lines in \`xtask/src/vectors.rs\` and the new Display arm are never executed, and no automated assertion checks that the generator still matches the committed fixture. | xtask/src/vectors.rs:237 | C4-diff-cov gate \(non-gating\); reviewer T5 Judgment |
| IMPL | P3 | The prior-art search did not cover \`xtask/src/vectors.rs\`, and the single-commit target with no remote cannot establish it from the bundle. | xtask/src/vectors.rs:193 | reviewer T4 Contribution |
| IMPL | P3 | RUSTSEC-2026-0592 \(\`url\` stack overflow in \`Url::origin\(\)\`\) fails the all-features advisory check on the unpatched base against the latest database, and will fail the gate once the ADR-0049 pin moves. | — | build-notes.md |
| HUMAN | P3 | The full mutants-in-diff scan tested no mutants because its unmutated baseline failed for lack of \`.git\` metadata, so mutation adequacy of the generator code is unassessed; the narrowed chunk-format run caught all five viable mutants. | gate-logs/C5-mutants.log:308 | C5-mutants gate; reviewer C5 Causal adequacy |

Proposed follow-up issues (IMPL P3):

* Add xtask test asserting gen-vectors trailing-bytes entry matches committed fixture
* Extend prior-art search to xtask/src/vectors.rs before publish
* Upgrade url to &gt;=2.5.9 before moving the advisory-db pin \(RUSTSEC-2026-0592\)

Notes: The fix is confirmed independently: red to green on all three cases, a second red from conformance, and hand mutations plus fuzzed inputs by the adversary. All gating gates pass, and the T4-contribution gate is deferred to publish. The two P1 HUMAN items are the sign-off decisions the brief already planned for. The last §6 item says the brief promises that repair always rebuilds affected fragments; the current brief already states repair is not guaranteed, so that part looks stale. Its remaining substance is merged into the stored-data finding, together with the adversary's point that single-copy data-loss errors keep firing while the obligation stays queued. One choice the patch made itself, defensibly, is left out of the list: a fragment with both trailing bytes and a corrupt payload reports TrailingBytes. The C5 failure is a host problem: the gate's baseline copy lacks \`.git\`. It is worth fixing in the harness.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Approve the normative rejection rule and adding its vector to v1 without a version bump, or request the proposed wording clarification — the conformance versioning sentence conflicts with that interpretation (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81).
- [ ] C5 Causal adequacy — Decide whether the narrowed mutation evidence suffices — the real decoder tests and five viable decoder/error mutants pass, but the full nine-mutant scan never reached mutations because its baseline lacked Git metadata, leaving generator mutation adequacy unassessed (reviewer-mutants.log:10; gate-logs/C5-mutants.log:308; gate-logs/C5-mutants.log:327).
- [ ] T4 Contribution — Confirm prior-art coverage for xtask/src/vectors.rs and provide traceable merged/closed-rejected results — the brief attests searches only for chunk-format/spec paths, while this target has one synthetic commit and no remote, so the complete affected-path check cannot be established from the bundle (brief.md:75; xtask/src/vectors.rs:193; reviewer-vectors.log:15).
- [ ] T5 Judgment — Add an automated generator-to-fixture consistency assertion — conformance reads committed files, so it cannot detect drift in the new generator entry, whose eight changed executable lines are all uncovered by the measured suites (xtask/src/conformance.rs:18; xtask/src/vectors.rs:193; xtask/src/vectors.rs:237; gate-logs/C4-diff-cov.log:458).
- [ ] Validation — fitness-to-purpose — Accept stricter reads without a recovery tool for already-stored suffixed fragments — those fragments cease to be usable repair sources, single-copy objects may become unreadable, and Reed-Solomon recovery requires enough intact survivors and placement capacity (crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995; crates/custodian/src/reconstruction.rs:1006; brief.md:54).
- [ ] Adding the vector to v1 without a version bump is defensible, but one of the brief's reasons for it does not hold. The brief cites `docs/design/specs/chunk-format/v1.md:165-170`. That passage covers only additions a conforming reader already skips or rejects (header-extension fields, reserved code points). The new rule at `docs/design/specs/chunk-format/v1.md:120` is different: a reader that accepted trailing bytes met the listed rules before and fails them now. The sounder basis is the draft status: `docs/design/adr/0037-proposal-and-spec-process.md:84` lets a draft be edited freely, and `docs/design/specs/chunk-format/v1.md:178` says the layout may change until it is stamped. If you accept on that basis, `docs/design/specs/conformance/v1.md:65` still says adding a vector is "a format version bump", which this patch contradicts. Decide whether to reword that line in this PR. I could not check the `6b25a80` precedent, because the target checkout has a single commit.
- [ ] Stored fragments with extra bytes will be reported as lost data even though their payload is intact. I overwrote a stored fragment with the same fragment plus one byte: `get_fragment` now returns an integrity fault (`crates/chunkstore-fs/src/lib.rs:450`). For a single-copy chunk, a queued repair is classed `Unrepairable` (`crates/custodian/src/reconstruction.rs:998`), which calls `emit_data_loss` (`crates/custodian/src/reconstruction.rs:404`), an error that keeps firing while the obligation stays queued. The brief mentions the data-loss report only for Reed-Solomon chunks with fewer than k intact fragments. By the brief's account, only a non-Wyrd client could have stored such a fragment; I found no Wyrd writer that adds bytes. Decide whether that exposure is acceptable without a recovery tool.
- [ ] `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237`, `crates/chunk-format/src/codec.rs:132`: Confirm the brief's three compatibility choices: the new normative rejection rule; adding the invalid vector to v1 without a version bump despite the conflicting wording at `docs/design/specs/conformance/v1.md:65`; and accepting that previously stored fragments with trailing bytes become unreadable without a recovery tool in this patch. Such fragments also cease to qualify as repair sources (`crates/core/src/repair.rs:125`), and single-copy chunks cannot be reconstructed (`crates/custodian/src/reconstruction.rs:998`). This is the planned scope/sign-off decision, not an implementation defect.
- [ ] **The scope leaves a normative versioning conflict unresolved.** `brief.md:35-41` adds a conformance vector while keeping `format_version = 1`, and `brief.md:45-47` explicitly excludes the conformance version-bump wording. But target `docs/design/specs/conformance/v1.md:65` says: “Adding or changing a vector is part of the strict spec change process (a format version bump).” The draft-status check at `.github/workflows/docs-immutability.yml:160-169` permits editing; it does not resolve that rule. Conversely, `docs/design/specs/chunk-format/v1.md:163-168` permits some additions with new vectors without a version increment, so simply demanding a bump would not resolve the existing ambiguity either. Revise the brief to name this conflict explicitly in the human sign-off decision and specify how the v1 regression vector is authorized or the governing draft clarified. Leaving that decision outside scope makes the promised spec/vector change internally inconsistent.
- [ ] **The exclusion of stored-data recovery rests on an unsupported guarantee.** `brief.md:45-47` says an existing fragment with extra bytes “now reads as damaged and the normal repair path rebuilds it.” Target `crates/chunkstore-fs/src/lib.rs:445-453` rejects damaged stored bytes, and `crates/core/src/repair.rs:124-129` also excludes any fragment rejected by `decode` from reconstruction. Recovery is conditional: `crates/custodian/src/reconstruction.rs:995-1004` classifies single-copy chunks as unrepairable; `crates/custodian/src/reconstruction.rs:1618-1637` reports fewer than k intact fragments as unreconstructable and leaves recovery to a human. Thus previously readable payloads can become unavailable if affected stored fragments leave insufficient valid redundancy. Revise the brief to state this compatibility consequence and the conditions for automatic recovery, with explicit human acceptance of leaving out-of-band recovery outside this fix, instead of promising that repair always rebuilds them.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm prior-art coverage for xtask/src/vectors.rs and provide traceable merged/closed-rejected results — the brief attests searches only for chunk-format/spec paths, while this target has one synthetic commit and no remote, so the complete affected-path check cannot be established from the bundle (brief.md:75; xtask/src/vectors.rs:193; reviewer-vectors.log:15).; T5 Judgment — Add an automated generator-to-fixture consistency assertion — conformance reads committed files, so it cannot detect drift in the new generator entry, whose eight changed executable lines are all uncovered by the measured suites (xtask/src/conformance.rs:18; xtask/src/vectors.rs:193; xtask/src/vectors.rs:237; gate-logs/C4-diff-cov.log:458).. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
