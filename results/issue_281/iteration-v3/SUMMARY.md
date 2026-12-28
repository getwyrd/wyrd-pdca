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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 41 of 41 instrumentable changed lines executed (floor 80%); 41 of 70 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_281/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.88s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Reject bytes after a v1 fragment’s payload checksum: independent red→green checks pass; normative compatibility and evidence decisions remain for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the stricter normative reader rule — the acceptance criteria are executable, but changing the on-disk contract requires human assent (`docs/design/specs/chunk-format/v1.md:120`; `brief.md:81`). |
| C2 Reproduction (red pre-fix) | PASS | The original decoder accepts unchecked suffix bytes: independently stashing the production fix makes all three regressions fail on acceptance and the new conformance vector fail (`crates/chunk-format/tests/trailing_bytes.rs:55`; `reviewer-rerun.log:40`; `reviewer-rerun.log:76`). |
| C3 Change | PASS | The seven affected paths stay within the decoder/spec/vector scope and the requested consistency-test follow-up; the binary patch matches the supplied target (`crates/chunk-format/src/codec.rs:132`; `xtask/src/vectors.rs:278`; `reviewer-grounding.log:8`). |
| C4 Verification (red→green) | PASS | Restoring the fix passes 22 chunk-format tests, both generator/fixture consistency tests, and all 12 conformance vectors; formatting, affected-crate clippy, docs lint, spelling, and statics also pass independently (`reviewer-rerun.log:100`; `reviewer-rerun.log:151`; `reviewer-scanners.log:5`). |
| C5 Causal adequacy | NEEDS-HUMAN | Accept the mutation-evidence gap or require a Git-aware rerun — the direct length defect is corrected, but the mutation baseline lacked repository metadata and exercised zero mutants; this is a harness limitation, not a builder defect (`crates/chunk-format/src/codec.rs:129`; `gate-logs/C5-mutants.log:310`; `gate-logs/C5-mutants.log:329`). |
| T1 Structure | PASS | Validation remains at the shared decode boundary, so filesystem reads/writes and repair inherit the same rejection without new dependencies, traits, or global state (`crates/chunk-format/src/codec.rs:132`; `crates/chunkstore-fs/src/lib.rs:166`; `crates/core/src/repair.rs:124`). |
| T2 Shape | PASS | The rejection has consistent enum, display, and conformance names; the new test root forbids unsafe code, and formatting/clippy pass (`crates/chunk-format/src/error.rs:39`; `crates/chunk-format/src/error.rs:79`; `crates/chunk-format/src/error.rs:107`; `crates/chunk-format/tests/trailing_bytes.rs:5`; `reviewer-scanners.log:40`). |
| T3 Runtime | PASS | The added constant-time comparison rejects oversize buffers before payload copying while valid extensions, short-buffer errors, and checksum errors retain their tested behavior (`crates/chunk-format/src/codec.rs:122`; `crates/chunk-format/tests/trailing_bytes.rs:41`; `reviewer-rerun.log:105`). |
| T4 Contribution | NEEDS-HUMAN | Confirm affected-path merged and closed/rejected prior art, especially `xtask/src/vectors.rs` — the supplied history is one synthetic commit with no remote, and the brief’s search attestation omits xtask; contribution-artifact auditing itself is deferred/N/A until publish (`reviewer-grounding.log:1`; `reviewer-grounding.log:25`; `brief.md:75`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Decide whether adding this vector to v1 without a version bump is approved, or whether the conflicting rule must be clarified in scope — conformance requires a bump while the format remains explicitly unstable (`docs/design/specs/conformance/v1.md:65`; `docs/design/specs/chunk-format/v1.md:176`; `brief.md:84`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the deployment compatibility cost or require a recovery plan — previously readable fragments with suffix bytes become rejected repair sources, and single-copy chunks cannot be reconstructed by this path (`crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:51`). |

No builder-fixable defect was found. The implementation removes the permissive length condition at its source; the C5 capability-probe/load-time-guard smell-test does not fire. The new byte-boundary check is input validation, not a capability fallback. Generator consistency is now checked against committed bytes, invalid reasons, and complete filename sets, resolving the earlier test gap (`xtask/src/vectors.rs:266`; `xtask/src/vectors.rs:278`).

Independent verification used the actual Rust toolchain in the disposable `$PDCA_TARGET`, retaining the regression test and new vector while stashing only `codec.rs` and `error.rs`. The red failures were behavioral assertions, not compilation failures. With the fix restored, each empty/non-empty/extended-header case accepts the original fragment and rejects four suffix forms, including a complete second fragment (`crates/chunk-format/tests/trailing_bytes.rs:41`). Existing corruption and truncation tests also pass (`reviewer-rerun.log:110`; `reviewer-rerun.log:113`). The supplied patch is restored and no stash remains.

All repository citations resolve against `$PDCA_TARGET`; bundle and reviewer-log citations resolve in this report’s directory. The source matches the patch and is not stale. Its synthetic Git history omits the advisory-database gitlink (`reviewer-grounding.log:6`), so full repository-metadata-dependent CI is not independently reproducible here. The full CI, coverage, mutation, batch-review, and TiKV rows below were adjudicated from their frozen logs; no absent instance-root wrapper is treated as a defect. The brief declares no external dependency, and the decoder checks were compiled and executed without a substitute implementation (`brief.md:66`).

| Gate | Evidence verdict | Basis |
|------|------------------|-------|
| C4-ci | PASS (frozen log) | Captures docs lint/render, repository guards, fmt/clippy/build/tests, dependency scans, 12-vector conformance, statics, and DST; ends with all checks passed (`gate-logs/C4-ci.log:11`; `gate-logs/C4-ci.log:5834`; `gate-logs/C4-ci.log:5888`; `gate-logs/C4-ci.log:6612`). |
| C4-verify | PASS (independent rerun) | Three behavioral failures without the production fix become three passes with it; independent conformance also changes from rejection failure to success (`reviewer-rerun.log:69`; `reviewer-rerun.log:76`; `reviewer-rerun.log:141`; `reviewer-rerun.log:165`). |
| C4-diff-cov | PASS (frozen log) | Reports 41/41 instrumentable changed lines covered; 29 lines are unscored and xtask uses its existing suite, so this is not a claim that every changed line was measured (`gate-logs/C4-diff-cov.log:10`; `gate-logs/C4-diff-cov.log:402`; `gate-logs/C4-diff-cov.log:415`). |
| C5-mutants | NEEDS-HUMAN | Decide whether to accept missing mutation assurance or rerun with the required Git metadata — nine mutants were discovered but none tested because unchanged advisory-database baseline tests failed in a non-Git copy (`gate-logs/C5-mutants.log:11`; `gate-logs/C5-mutants.log:302`; `gate-logs/C5-mutants.log:329`). |
| T4-batch-review | PASS (frozen log) | Records three clean review passes and zero blocking findings; this is review evidence, not proof of affected-path historical searches (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | PR-description artifacts are absent by design at Check; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS (frozen log) | Captures successful feature-enabled clippy compilation, not a live TiKV service test; this patch changes no TiKV behavior (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:213`). |

Prior-art investigation covered every path named by `patch.diff`; only the synthetic base was available for existing files, with no history for new files and no closed/rejected PR records. `xtask/src/main.rs`, mentioned in the carry-forward note, is absent from the current diff and is not a current review finding (`reviewer-grounding.log:10`; `reviewer-grounding.log:28`). No other checkout or builder rationale was consulted. `INTEGRATION.md` is absent from the target; the explicit sign-off decisions supplied in `brief.md:81` are retained above.

Stored-data consequences remain a human deployment decision, not a requested implementation expansion: repair excludes decode failures, erasure reconstruction needs enough intact survivors and placement capacity, and the single-copy branch returns unrepairable (`crates/core/src/repair.rs:129`; `crates/custodian/src/reconstruction.rs:998`; `crates/custodian/src/reconstruction.rs:1006`). This review exercised decoder behavior; it does not assert that any deployed corpus is free of previously accepted suffix-bearing fragments.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 281 (reject-trailing-fragment-bytes)

**Result: I could not refute the fix or its red→green evidence.** I found no implementation defect. One claim in the brief is not supported by the text it cites, and that is for the human at sign-off.

## For the human

- NEEDS-HUMAN [human] — The brief's reason for not raising `format_version` rests on a passage that does not cover this change. `brief.md:44` cites the "backward-compatible additions" rule. That rule (`docs/design/specs/chunk-format/v1.md:165-170` with the patch applied) lists only new header-extension fields and new reserved code points, and its reason is that a conforming reader already skips or rejects those. The new rule at `docs/design/specs/chunk-format/v1.md:120` is a different kind of change: a new MUST-reject. Concrete case: a third-party v1 reader that ignores trailing bytes conformed yesterday and fails `invalid/v1/trailing-bytes` today, with no version change to tell it so. The `#97` precedent (`brief.md:46`) does not match either: `docs/design/proposals/accepted/0003-milestone-1-erasure-coding.md:176-181` says those vectors exercised "an already-specified code point". The text that does support "no bump" is the draft clause in the same *Versioning* section ("This format remains **v0/unstable** … Until then, the layout MAY change"). Decide whether to accept "no bump" on that ground. If so, `docs/design/specs/conformance/v1.md:65` still says that adding a vector means a version bump, and the patch leaves it that way.

## Attempted refutations that failed

- **Red→green evidence** (`crates/chunk-format/tests/trailing_bytes.rs:55`). I re-ran it in a scratch copy. With only the guard at `crates/chunk-format/src/codec.rs:132` removed and the new variant kept, all 3 tests fail with "decode accepted it". With the guard restored, all 3 pass. The tests call the production `encode` and `decode`, first assert that the bare fragment decodes, and check the specific variant name, so they do not pass for the wrong reason.
- **Second red** (`xtask/src/conformance.rs:84`). The brief derived this one without running it. I ran it: with the guard disabled, `cargo xtask conformance` reports `trailing-bytes` as accepted, 1 of 12 vectors failed. With the fix, 5 valid and 7 invalid vectors pass.
- **Weak comparison** (`crates/chunk-format/src/codec.rs:132`). Changing `<` to `<=`, `==` or `>` fails all 3 tests each time. The C5 row in `check-gates.json` is still pending, and in both earlier rounds it failed on the unmutated tree. These hand mutations cover the guard only. I did not run `cargo mutants`, and I did not establish why its baseline failed.
- **Boundary inputs** (`crates/chunk-format/src/codec.rs:129-135`). For payloads of 0, 1, 3, 4, 5, 64 and 1000 bytes, every truncation was rejected, the exact buffer decoded, and every tail of 1 to 199 zero bytes returned `TrailingBytes`. A corrupt payload with no tail is still `PayloadChecksumMismatch`. A fragment with both faults reports `TrailingBytes`, which matches the order documented at `codec.rs:69-70`. No test pins that order, but the fragment is rejected either way.
- **Production path beyond the codec** (`crates/chunkstore-fs/src/lib.rs:166`). A throwaway test against the real `FsChunkStore` showed that a put with one extra byte is refused and leaves nothing stored. A stored file that later grows by one byte is refused on get. Both surface as `IntegrityFault`, so the read path's existing corruption handling applies.
- **Committed vector** (`docs/design/specs/conformance/invalid/v1/trailing-bytes.fragment`). I parsed its 56 bytes with a separate crc32c implementation. Both checksums are valid and exactly one `00` byte follows, so the trailing byte is its only fault. Re-running `gen-vectors` changes no file.
- **Generator drift test** (`xtask/src/vectors.rs:278`). Changing the generator's appended byte from 0 to 1 fails this test, so it does detect the drift raised in round 1. `gate-logs/C4-ci.log:5385-5386` shows both drift tests running in the gating CI row.
- **Stored-data claim** (`brief.md:62`). I checked it against `crates/custodian/src/reconstruction.rs:998`: a single-copy chunk is classed `Unrepairable`. The brief states this correctly and already lists it for sign-off, so I am not raising it again.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

Reviewed the exact-length check and error ordering (`crates/chunk-format/src/codec.rs:132`), valid-fragment controls and extension regression (`crates/chunk-format/tests/trailing_bytes.rs:41`), and generator-to-fixture consistency assertions (`xtask/src/vectors.rs:266`, `xtask/src/vectors.rs:278`). All locations were grounded on `$PDCA_TARGET`.

Frozen evidence confirms three regression tests fail before the fix and pass afterward, both vector consistency tests pass, and conformance passes all 12 vectors. Validation used the supplied gate logs; no builds were rerun or target files modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data / fragment integrity (§14.1); boundary: untrusted fragment bytes from the least-trusted D-server tier into storage verification and trusted readers (§14.2).

No security findings. This diff strengthens malformed-fragment rejection without weakening an existing defence.

- `crates/chunk-format/src/codec.rs:132` rejects trailing bytes after header verification and checked length arithmetic, before payload allocation or return. Existing truncation and payload-checksum checks remain intact. Storage propagates rejection on both put and get (`crates/chunkstore-fs/src/lib.rs:276`, `crates/chunkstore-fs/src/lib.rs:450`); repair excludes rejected fragments (`crates/core/src/repair.rs:125`). This preserves §14.5 “Malformed / malicious fragment parse” and “Silent bit rot / fragment corruption” (ADR-0019).
- Abuse-case coverage satisfies §14.6–§14.7 “Malformed-fragment parse”: `crates/chunk-format/tests/trailing_bytes.rs:41` checks exact rejection for multiple tails across empty, non-empty and extended-header fragments, while accepting the originals. The committed invalid vector and generator-consistency assertion (`xtask/src/vectors.rs:237`, `xtask/src/vectors.rs:278`) reinforce §14.5 “Multi-language client divergence” (ADR-0002). Frozen gate evidence records all three regression tests red before the fix and green afterward, existing checksum/truncation tests passing, and conformance passing.

No new dependency, unsafe code, sensitive error content, or threat-model mismatch was identified. Review was read-only; no build or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 5 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule that a v1 fragment with bytes after its payload checksum MUST be rejected. | docs/design/specs/chunk-format/v1.md:120 | check-review C1 Spec \(NEEDS-HUMAN\) |
| HUMAN | P1 | Decide whether to add the trailing-bytes vector to v1 without a format\_version bump, given that conformance/v1.md:65 says adding a vector is a version bump, and whether to reword that line in this PR. | docs/design/specs/conformance/v1.md:65 | check-review T5 Judgment \(NEEDS-HUMAN\); check-advisory-adversary |
| HUMAN | P1 | Accept that stored fragments with trailing bytes become unreadable and stop being repair sources, with no recovery tool, so single-copy chunks become data loss. | crates/custodian/src/reconstruction.rs:998 | check-review Validation — fitness-to-purpose \(concrete objection\) |
| HUMAN | P2 | The mutation gate tested zero of 9 mutants because cargo mutants copies the tree without .git and two existing advisory-db tests fail on the unmutated baseline. Accept the narrower evidence or require a Git-aware rerun. | gate-logs/C5-mutants.log:329 | C5-mutants gate \(fail, non-gating\); check-review C5 Causal adequacy \(NEEDS-HUMAN\) |
| HUMAN | P3 | Confirm the merged and closed-unmerged prior-art search for every affected path, especially xtask/src/vectors.rs; the reviewer's one-commit checkout with no remote cannot verify it. | brief.md:75 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Notes: No builder-fixable defect remains. The gating gates pass, red→green is independently reproduced for the empty, non-empty and extended-header cases, diff coverage is 100%, and the code and security reviews are clean. A further rebuild would not help: this is round 3, and every open item needs human authority. Two §6 rows appear stale against the current brief. The 'stored-data recovery rests on an unsupported guarantee' item is already corrected, since the brief now says repair is not guaranteed and lists the conditions. The 'scope leaves the versioning conflict unresolved' item is now named explicitly as sign-off decision 2. Both fold into the HUMAN findings above. The many deferred rows duplicate the five findings listed. The mutants gate needs a harness fix: add --copy-vcs=true to scripts/mutants-in-diff. The builder reports that, with that flag, the baseline passes and the 9 mutants give 7 caught, 2 unviable and 0 missed. This is worth a harness follow-up issue whatever the human decides.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Approve the stricter normative reader rule — the acceptance criteria are executable, but changing the on-disk contract requires human assent (`docs/design/specs/chunk-format/v1.md:120`; `brief.md:81`).
- [ ] C5 Causal adequacy — Accept the mutation-evidence gap or require a Git-aware rerun — the direct length defect is corrected, but the mutation baseline lacked repository metadata and exercised zero mutants; this is a harness limitation, not a builder defect (`crates/chunk-format/src/codec.rs:129`; `gate-logs/C5-mutants.log:310`; `gate-logs/C5-mutants.log:329`).
- [ ] T4 Contribution — Confirm affected-path merged and closed/rejected prior art, especially `xtask/src/vectors.rs` — the supplied history is one synthetic commit with no remote, and the brief’s search attestation omits xtask; contribution-artifact auditing itself is deferred/N/A until publish (`reviewer-grounding.log:1`; `reviewer-grounding.log:25`; `brief.md:75`; `gate-logs/T4-contribution.log:10`).
- [ ] T5 Judgment — Decide whether adding this vector to v1 without a version bump is approved, or whether the conflicting rule must be clarified in scope — conformance requires a bump while the format remains explicitly unstable (`docs/design/specs/conformance/v1.md:65`; `docs/design/specs/chunk-format/v1.md:176`; `brief.md:84`).
- [ ] Validation — fitness-to-purpose — Accept the deployment compatibility cost or require a recovery plan — previously readable fragments with suffix bytes become rejected repair sources, and single-copy chunks cannot be reconstructed by this path (`crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:51`).
- [ ] C5-mutants — Decide whether to accept missing mutation assurance or rerun with the required Git metadata — nine mutants were discovered but none tested because unchanged advisory-database baseline tests failed in a non-Git copy (`gate-logs/C5-mutants.log:11`; `gate-logs/C5-mutants.log:302`; `gate-logs/C5-mutants.log:329`).
- [ ] The brief's reason for not raising `format_version` rests on a passage that does not cover this change. `brief.md:44` cites the "backward-compatible additions" rule. That rule (`docs/design/specs/chunk-format/v1.md:165-170` with the patch applied) lists only new header-extension fields and new reserved code points, and its reason is that a conforming reader already skips or rejects those. The new rule at `docs/design/specs/chunk-format/v1.md:120` is a different kind of change: a new MUST-reject. Concrete case: a third-party v1 reader that ignores trailing bytes conformed yesterday and fails `invalid/v1/trailing-bytes` today, with no version change to tell it so. The `#97` precedent (`brief.md:46`) does not match either: `docs/design/proposals/accepted/0003-milestone-1-erasure-coding.md:176-181` says those vectors exercised "an already-specified code point". The text that does support "no bump" is the draft clause in the same *Versioning* section ("This format remains **v0/unstable** … Until then, the layout MAY change"). Decide whether to accept "no bump" on that ground. If so, `docs/design/specs/conformance/v1.md:65` still says that adding a vector means a version bump, and the patch leaves it that way.
- [ ] **The scope leaves a normative versioning conflict unresolved.** `brief.md:35-41` adds a conformance vector while keeping `format_version = 1`, and `brief.md:45-47` explicitly excludes the conformance version-bump wording. But target `docs/design/specs/conformance/v1.md:65` says: “Adding or changing a vector is part of the strict spec change process (a format version bump).” The draft-status check at `.github/workflows/docs-immutability.yml:160-169` permits editing; it does not resolve that rule. Conversely, `docs/design/specs/chunk-format/v1.md:163-168` permits some additions with new vectors without a version increment, so simply demanding a bump would not resolve the existing ambiguity either. Revise the brief to name this conflict explicitly in the human sign-off decision and specify how the v1 regression vector is authorized or the governing draft clarified. Leaving that decision outside scope makes the promised spec/vector change internally inconsistent.
- [ ] **The exclusion of stored-data recovery rests on an unsupported guarantee.** `brief.md:45-47` says an existing fragment with extra bytes “now reads as damaged and the normal repair path rebuilds it.” Target `crates/chunkstore-fs/src/lib.rs:445-453` rejects damaged stored bytes, and `crates/core/src/repair.rs:124-129` also excludes any fragment rejected by `decode` from reconstruction. Recovery is conditional: `crates/custodian/src/reconstruction.rs:995-1004` classifies single-copy chunks as unrepairable; `crates/custodian/src/reconstruction.rs:1618-1637` reports fewer than k intact fragments as unreconstructable and leaves recovery to a human. Thus previously readable payloads can become unavailable if affected stored fragments leave insufficient valid redundancy. Revise the brief to state this compatibility consequence and the conditions for automatic recovery, with explicit human acceptance of leaving out-of-band recovery outside this fix, instead of promising that repair always rebuilds them.
- [ ] C1 Spec — Approve the normative rejection rule and adding its vector to v1 without a version bump, or request the proposed wording clarification — the conformance versioning sentence conflicts with that interpretation (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81).
- [ ] C5 Causal adequacy — Decide whether the narrowed mutation evidence suffices — the real decoder tests and five viable decoder/error mutants pass, but the full nine-mutant scan never reached mutations because its baseline lacked Git metadata, leaving generator mutation adequacy unassessed (reviewer-mutants.log:10; gate-logs/C5-mutants.log:308; gate-logs/C5-mutants.log:327).
- [ ] Adding the vector to v1 without a version bump is defensible, but one of the brief's reasons for it does not hold. The brief cites `docs/design/specs/chunk-format/v1.md:165-170`. That passage covers only additions a conforming reader already skips or rejects (header-extension fields, reserved code points). The new rule at `docs/design/specs/chunk-format/v1.md:120` is different: a reader that accepted trailing bytes met the listed rules before and fails them now. The sounder basis is the draft status: `docs/design/adr/0037-proposal-and-spec-process.md:84` lets a draft be edited freely, and `docs/design/specs/chunk-format/v1.md:178` says the layout may change until it is stamped. If you accept on that basis, `docs/design/specs/conformance/v1.md:65` still says adding a vector is "a format version bump", which this patch contradicts. Decide whether to reword that line in this PR. I could not check the `6b25a80` precedent, because the target checkout has a single commit.
- [ ] Stored fragments with extra bytes will be reported as lost data even though their payload is intact. I overwrote a stored fragment with the same fragment plus one byte: `get_fragment` now returns an integrity fault (`crates/chunkstore-fs/src/lib.rs:450`). For a single-copy chunk, a queued repair is classed `Unrepairable` (`crates/custodian/src/reconstruction.rs:998`), which calls `emit_data_loss` (`crates/custodian/src/reconstruction.rs:404`), an error that keeps firing while the obligation stays queued. The brief mentions the data-loss report only for Reed-Solomon chunks with fewer than k intact fragments. By the brief's account, only a non-Wyrd client could have stored such a fragment; I found no Wyrd writer that adds bytes. Decide whether that exposure is acceptable without a recovery tool.
- [ ] `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237`, `crates/chunk-format/src/codec.rs:132`: Confirm the brief's three compatibility choices: the new normative rejection rule; adding the invalid vector to v1 without a version bump despite the conflicting wording at `docs/design/specs/conformance/v1.md:65`; and accepting that previously stored fragments with trailing bytes become unreadable without a recovery tool in this patch. Such fragments also cease to qualify as repair sources (`crates/core/src/repair.rs:125`), and single-copy chunks cannot be reconstructed (`crates/custodian/src/reconstruction.rs:998`). This is the planned scope/sign-off decision, not an implementation defect.
- [ ] C1 Spec — Approve the stricter draft reader rule and adding a v1 vector without a version bump, or request the proposed spec clarification — the two versioning statements leave a normative compatibility decision (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81).
- [ ] T5 Judgment — Accept the focused mutation evidence or require a full gate rerun on a complete checkout — the frozen gate lacked Git metadata, and this snapshot lacks the RustSec gitlink; focused runs catch all nine viable mutants but do not reproduce the original full-suite gate (gate-logs/C5-mutants.log:310; reviewer-grounding.log:13; reviewer-mutants.log:21; reviewer-mutants.log:35).
- [ ] C5-mutants — Host/topology caveat: unrelated advisory-db tests failed because the copied baseline lacked .git, so the frozen gate exercised no mutants; this does not establish a patch defect (gate-logs/C5-mutants.log:310; gate-logs/C5-mutants.log:330). The T5 decision records the narrower independent evidence.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path merged and closed/rejected prior art, especially `xtask/src/vectors.rs` — the supplied history is one synthetic commit with no remote, and the brief’s search attestation omits xtask; contribution-artifact auditing itself is deferred/N/A until publish (`reviewer-grounding.log:1`; `reviewer-grounding.log:25`; `brief.md:75`; `gate-logs/T4-contribution.log:10`).. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
