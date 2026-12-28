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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.9% — 46 of 47 instrumentable changed lines executed (floor 80%); 47 of 76 changed lines were instrument
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_281/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.92s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #281: rejecting trailing fragment bytes is implemented and independently verified; compatibility, prior-art coverage, and acceptance of substitute mutation evidence remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the stricter draft reader rule and adding a v1 vector without a version bump, or request the proposed spec clarification — the two versioning statements leave a normative compatibility decision (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the decoder fix reproduces acceptance of surplus bytes: four of five regressions fail and conformance rejects the accepted invalid vector (crates/chunk-format/tests/trailing_bytes.rs:54; reviewer-rerun.log:82; reviewer-rerun.log:103). |
| C3 Change | PASS | The changes stay within fragment validation, its draft specification, and conformance evidence; the generator-consistency addition is explicitly requested by the carry-forward brief (brief.md:31; brief.md:96; xtask/src/main.rs:2302). |
| C4 Verification (red→green) | PASS | Restoring the fix passes all 24 chunk-format tests and all 12 vectors; the generator consistency test also passes after an independently demonstrated failure with its vector definition removed (reviewer-rerun.log:155; reviewer-rerun.log:173; reviewer-rerun.log:188; reviewer-rerun.log:233; reviewer-rerun.log:269). |
| C5 Causal adequacy | PASS | The missing exact-length acceptance boundary is the demonstrated cause; valid extensions and truncation/checksum errors remain distinguished, with no capability probe or load-time workaround (crates/chunk-format/src/codec.rs:120; crates/chunk-format/tests/trailing_bytes.rs:42; crates/chunk-format/tests/trailing_bytes.rs:81). |
| T1 Structure | PASS | Validation remains at the shared decoder boundary used by storage and repair, preserving dependency direction and avoiding adapter-specific copies of the rule (crates/chunkstore-fs/src/lib.rs:167; crates/core/src/repair.rs:125). |
| T2 Shape | PASS | The boundary check fits the existing error flow, and generator output paths provide a narrow test seam; formatting and changed-crate Clippy checks pass (crates/chunk-format/src/codec.rs:129; xtask/src/main.rs:1834; reviewer-checks.log:2; reviewer-checks.log:37). |
| T3 Runtime | PASS | Surplus input is rejected before payload checksum work and allocation; exact-length fragments still pass, without new I/O, clocks, shared state, or dependencies in decoding (crates/chunk-format/src/codec.rs:132; crates/chunk-format/src/codec.rs:157; reviewer-rerun.log:173). |
| T4 Contribution | NEEDS-HUMAN | Confirm merged and closed/rejected prior-art coverage for every affected path, especially xtask/src/main.rs and xtask/src/vectors.rs — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no closed-PR evidence (brief.md:75; reviewer-grounding.log:5; reviewer-grounding.log:20). |
| T5 Judgment | NEEDS-HUMAN | Accept the focused mutation evidence or require a full gate rerun on a complete checkout — the frozen gate lacked Git metadata, and this snapshot lacks the RustSec gitlink; focused runs catch all nine viable mutants but do not reproduce the original full-suite gate (gate-logs/C5-mutants.log:310; reviewer-grounding.log:13; reviewer-mutants.log:21; reviewer-mutants.log:35). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept making already-stored surplus-byte fragments unreadable without a recovery tool — single-copy data cannot be reconstructed, and Reed-Solomon recovery requires enough intact survivors and placement capacity; test success cannot establish the deployed-data impact (brief.md:54; crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995; crates/custodian/src/reconstruction.rs:1006). |

No builder-fixable defect remains in the reviewed patch. The decoder regression and conformance corpus independently demonstrate the required behavior, and the previous generator-to-fixture test gap is discharged. The human decisions above concern compatibility, evidence provenance, and acceptance of the mutation gate's host limitation.

All source citations above refer to files beneath `$PDCA_TARGET`; bundle and reviewer-log citations refer to the review directory. The target is the stated e343dac base plus the patch, and reverse-application checking succeeds. Both stash/pop experiments restored the original patch bytes. The target is sufficient for source grounding and compilation, but its synthetic Git history cannot establish prior art or reproduce repository-topology-dependent checks (reviewer-grounding.log:6; reviewer-grounding.log:15; reviewer-rerun.log:202; reviewer-rerun.log:272). No INTEGRATION.md was supplied or found beneath the target; the explicit normative-spec sign-off requirements come from brief.md:81.

The frozen gate rows are adjudicated as follows; instance-root wrappers were assessed from their captured logs, without treating their absence from the target as a defect.

| Gate | Assessment | Evidence |
|------|------------|----------|
| C4-ci | PASS | The captured run includes docs lint/render, repository guards, fmt, workspace clippy/build/tests, dependency checks, conformance and DST, ending with all checks passed (gate-logs/C4-ci.log:11; gate-logs/C4-ci.log:5890; gate-logs/C4-ci.log:6614). Independently rerun fmt, changed-crate Clippy, docs lint, typos and statics also pass (reviewer-checks.log:2; reviewer-checks.log:39; reviewer-checks.log:52); the complete wrapper was not independently rerun. |
| C4-verify | PASS | The frozen run shows five green tests and four pre-fix assertion failures; independent compilation and reruns reproduce those outcomes (gate-logs/C4-verify.log:14; gate-logs/C4-verify.log:60; reviewer-rerun.log:82; reviewer-rerun.log:173). |
| C4-diff-cov | PASS | The captured measurement reports 46/47 instrumentable changed lines executed, 97.9%, with 29 unscored lines and the gen-vectors dispatch line uncovered; this is the logged metric, not a fresh coverage measurement (gate-logs/C4-diff-cov.log:414; gate-logs/C4-diff-cov.log:427). |
| C5-mutants | NEEDS-HUMAN | Host/topology caveat: unrelated advisory-db tests failed because the copied baseline lacked .git, so the frozen gate exercised no mutants; this does not establish a patch defect (gate-logs/C5-mutants.log:310; gate-logs/C5-mutants.log:330). The T5 decision records the narrower independent evidence. |
| T4-batch-review | PASS | The captured artifact reports three clean review passes and zero blocking findings; this is corroborating review evidence, not an independently repeated batch (gate-logs/T4-batch-review.log:10). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit is deferred to the required publish-time rerun (gate-logs/T4-contribution.log:10). |
| host-tikv | PASS | The captured commands compile/check both TiKV metadata tests and server TiKV/etcd selection, with successful completion for both; they do not demonstrate a live backend run (gate-logs/host-tikv.log:2; gate-logs/host-tikv.log:114; gate-logs/host-tikv.log:213). |

The independent mutation evidence covers all 11 generated mutants in the changed code: six chunk-format mutants and three xtask mutants are caught; two are unviable because their replacement values require unavailable Default implementations. The xtask run includes its binary tests and existing CLI integration tests. An initial binary-only run omitted those CLI tests and produced a dispatcher survivor; including the existing tests catches it, so it is not a patch finding. Mutation-induced unused-code warnings were capped before drawing conclusions (reviewer-mutants.log:16; reviewer-mutants.log:21; reviewer-mutants.log:31). This remains focused evidence, not a claim that the frozen full mutation gate passed.

The new consistency test compares both filenames and complete file bytes for the generated and committed corpora. Removing only the new generator entry produces the expected filename mismatch; restoring it passes. Thus existing vectors remain byte-identical and the added vector cannot silently drift from its definition (xtask/src/main.rs:2316; xtask/src/main.rs:2321; reviewer-rerun.log:224; reviewer-rerun.log:269).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 281, reject-trailing-fragment-bytes

**Result: attempted to refute the evidence, the fix and the verdict; could not.** No NEEDS-HUMAN
findings. Everything below was run on a scratch copy of `$PDCA_TARGET`, except where a gate log is
named. I did not re-run the full `cargo xtask ci`; for that I read `gate-logs/C4-ci.log`.

## What I tried

- **Evidence, red leg: holds.** I removed only the new check (`crates/chunk-format/src/codec.rs:132`)
  and kept the enum variant and vectors. 4 of the 5 tests in
  `crates/chunk-format/tests/trailing_bytes.rs` failed, because `decode` accepted the buffer.
  `cargo xtask conformance` failed too: "invalid vector `trailing-bytes` was accepted but must be
  rejected". With the check restored, both pass. The tests call the production `decode`. The fifth
  test pins existing behaviour and is meant to be green on both sides.
- **Evidence, header extension: holds.** The hand-built header is not a tautology. `decode` accepts
  it at its exact length, which needs a correct `header_length` and header checksum, before the
  longer buffers are rejected (`crates/chunk-format/tests/trailing_bytes.rs:42`).
- **Fix, breaking input: none found.** For payloads of 0, 1, 7 and 300 zero bytes, I tried every
  single-byte change at every offset, and inserted `0x00`, `0x01` and `0xff` at every position. All
  were rejected. Re-stamped headers with `payload_length` near `u64::MAX` or one too large return
  `TruncatedPayload`, and one too small returns `TrailingBytes`. None panicked or wrapped
  (`crates/chunk-format/src/codec.rs:123-134`).
- **Fix, readers that relied on the old leniency: none found.** The filesystem store, the read path
  and repair all call this `decode`, and the core writer builds fragments with `encode`
  (`crates/core/src/write.rs:148`). The `chunkstore-fs`, `core`, `custodian` and `chunkstore-grpc`
  suites pass with the fix.
- **Vector and generator: hold.** `patch.diff` applies to the base with `--binary` and reproduces the
  target. Running `gen-vectors` leaves the committed vectors byte-identical. The new guard
  (`xtask/src/main.rs:2302`) went red for each drift I introduced: an edited reason file, a missing
  fragment, an extra file, a changed trailing byte in the generator, and a generator that writes
  nothing.

## Notes, no action needed for this fix

- **C5 may error again in the settled round, and that would not be a defect in this patch.** The row
  is only deferred, and round 1 ended in "cargo test failed in an unmutated tree". I got the same
  error locally. `cargo mutants` copies the tree without `.git`, and two existing tests need a git
  checkout (`xtask/tests/advisory_db.rs:39` and `:211`). I have not seen the round 1 log, so the
  shared cause is an inference. Substitute evidence from narrow sweeps:
  - Decoder and error type: 7 mutants, 5 caught, 2 unviable, 0 missed.
  - `run_gen_vectors` and `invalid_vectors`, using only the xtask binary's tests: 3 mutants, all
    unviable because they do not compile. The two generator drifts above, applied by hand, were
    caught.
  - Not run: the one mutant that replaces `main` (`xtask/src/main.rs:117`).
- **One failure message gives advice that cannot work.** The guard says it also catches "a committed
  file no definition produces" (`xtask/src/main.rs:2299`), but its message says to run
  `cargo xtask gen-vectors` (`xtask/src/main.rs:2319`), which never deletes files. With an extra
  `old.fragment` in `invalid/v1`, the test stayed red after following the advice. The assertion also
  prints both file lists, so the cause is visible. Too small to justify a rebuild.
- **The one uncovered changed line is a real gap, but low risk.** Swapping the two directory
  arguments at `xtask/src/main.rs:129` compiles and leaves the new guard green. The order is correct
  today, and I confirmed it by running the command. Only a maintainer runs it by hand.
- **Already routed to the human by the brief, so not raised again:** the new reader rule
  (`docs/design/specs/chunk-format/v1.md:120`), the v1 vector without a version bump
  (`docs/design/specs/conformance/v1.md:65`), and stored fragments that become unreadable.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses.

- Correctness: no introduced defect found in the boundary check (`crates/chunk-format/src/codec.rs:132`), error mapping (`crates/chunk-format/src/error.rs:108`), or regression tests (`crates/chunk-format/tests/trailing_bytes.rs:42`). Exact-length fragments and header extensions remain accepted; truncation and payload-checksum errors retain their handling.
- Reuse, simplification, and efficiency: no actionable finding. The fixture consistency test uses the real generator and compares both filenames and file contents (`xtask/src/main.rs:2302`); the new invalid vector reuses the existing valid encoding (`xtask/src/vectors.rs:197`).

Validation used the frozen gate evidence; no tests were rerun. C4-verify records five passing tests with the fix and four failures without it. C4-ci records the fixture consistency test passing and all 5 valid / 7 invalid conformance vectors passing. Mutation testing remains pending in check-gates.json.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data/fragments (§14.1); boundary: least-trusted D-server fragment bytes entering verifying storage/read/scrub consumers (§14.2), supported by the format specification and conformance tooling.

- **No security findings.** The diff strengthens rejection of malformed fragments: `crates/chunk-format/src/codec.rs:132` refuses trailing bytes after header verification and checked length arithmetic, while preserving payload-checksum verification before returning data. The new error contains no fragment content (`crates/chunk-format/src/error.rs:80`); storage and repair consumers propagate rejection (`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/repair.rs:125`). No defence weakening was identified against §14.5 **Malformed / malicious fragment parse** or **Silent bit rot / fragment corruption** (ADR-0019).
- **Abuse-case coverage is present.** `crates/chunk-format/tests/trailing_bytes.rs:42` asserts rejection of trailing bytes for empty, nonempty and extended-header fragments, alongside acceptance at the exact length and rejection of truncation; `crates/chunk-format/tests/trailing_bytes.rs:81` preserves corrupt-payload rejection. The invalid vector requires `TrailingBytes` (`xtask/src/vectors.rs:237`), and the new generator comparison checks the committed corpus file by file (`xtask/src/main.rs:2302`). These support §14.6–§14.7 **Malformed-fragment parse**. The matching reader rule (`docs/design/specs/chunk-format/v1.md:120`) maintains the §14.5 **Multi-language client divergence** mitigation (ADR-0002); no diff-induced threat-model mismatch was identified.

Read-only review of the target, SECURITY.md, the threat model and relevant ADRs. Frozen evidence: `gate-logs/C4-verify.log` records five passing tests with the fix and four failures without it; `gate-logs/C4-ci.log` records passing existing header/payload-corruption tests, the generator comparison, and all five valid plus seven invalid conformance vectors. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule and adding the trailing-bytes vector to v1 without a format\_version bump, or have conformance/v1.md:65 reworded in this PR. | docs/design/specs/conformance/v1.md:65 | check-review C1 Spec \(NEEDS-HUMAN\); open-items deferred C1 and versioning findings |
| HUMAN | P1 | Accept that fragments already stored with trailing bytes become unreadable, with no recovery tool in this fix. | crates/custodian/src/reconstruction.rs:995 | check-review Validation — fitness-to-purpose \(concrete objection\); open-items deferred stored-data findings |
| HUMAN | P2 | Decide whether the focused mutation evidence is enough, or require a full C5 rerun on a complete checkout. | gate-logs/C5-mutants.log:310 | C5-mutants gate \(fail, advisory\); check-review T5 Judgment \(NEEDS-HUMAN\) |
| HUMAN | P2 | Confirm the merged and closed-unmerged prior-art coverage for xtask/src/main.rs and xtask/src/vectors.rs. | brief.md:75 | check-review T4 Contribution \(NEEDS-HUMAN\) |
| IMPL | P3 | The C5 mutants gate copies the tree without .git, so any patch touching xtask makes the unmutated baseline fail. | xtask/tests/advisory\_db.rs:39 | build-notes / check-advisory-adversary \(C5 host caveat\) |
| IMPL | P3 | The vector-consistency guard tells the user to run gen-vectors, which cannot remove a stale committed file the guard flags. | xtask/src/main.rs:2319 | check-advisory-adversary |
| IMPL | P3 | The gen-vectors dispatch line is uncovered, and swapping its two directory arguments leaves every test green. | xtask/src/main.rs:129 | check-advisory-adversary; C4-diff-cov \(46/47\) |

Proposed follow-up issues (IMPL P3):

* mutants-in-diff: pass --copy-vcs=true so git-dependent xtask tests pass in the mutant baseline
* xtask vector guard: tell the user to delete stale vector files, not just rerun gen-vectors
* xtask: test that the gen-vectors CLI arm writes valid and invalid vectors to the right directories

Notes: All gating gates pass, and the reviewer, the adversary and C4-verify independently confirm red-to-green for the empty-payload, non-empty and header-extension cases. The iteration-1 carry-forward items \(generator consistency test, diff coverage, prior-art search\) were addressed. The open-items list repeats the deferred versioning and stored-data findings several times; they are merged into the two HUMAN P1 rows above. The earlier objection that the brief promised repair would always rebuild stored fragments is resolved: the brief's 'Effect on stored data' section now states the conditions. Unspecified in the brief: a buffer that is both corrupt and too long returns TrailingBytes. This is a defensible choice the patch already makes, so it is not listed.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Approve the stricter draft reader rule and adding a v1 vector without a version bump, or request the proposed spec clarification — the two versioning statements leave a normative compatibility decision (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81).
- [ ] T4 Contribution — Confirm merged and closed/rejected prior-art coverage for every affected path, especially xtask/src/main.rs and xtask/src/vectors.rs — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no closed-PR evidence (brief.md:75; reviewer-grounding.log:5; reviewer-grounding.log:20).
- [ ] T5 Judgment — Accept the focused mutation evidence or require a full gate rerun on a complete checkout — the frozen gate lacked Git metadata, and this snapshot lacks the RustSec gitlink; focused runs catch all nine viable mutants but do not reproduce the original full-suite gate (gate-logs/C5-mutants.log:310; reviewer-grounding.log:13; reviewer-mutants.log:21; reviewer-mutants.log:35).
- [ ] Validation — fitness-to-purpose — Accept making already-stored surplus-byte fragments unreadable without a recovery tool — single-copy data cannot be reconstructed, and Reed-Solomon recovery requires enough intact survivors and placement capacity; test success cannot establish the deployed-data impact (brief.md:54; crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995; crates/custodian/src/reconstruction.rs:1006).
- [ ] C5-mutants — Host/topology caveat: unrelated advisory-db tests failed because the copied baseline lacked .git, so the frozen gate exercised no mutants; this does not establish a patch defect (gate-logs/C5-mutants.log:310; gate-logs/C5-mutants.log:330). The T5 decision records the narrower independent evidence.
- [ ] **The scope leaves a normative versioning conflict unresolved.** `brief.md:35-41` adds a conformance vector while keeping `format_version = 1`, and `brief.md:45-47` explicitly excludes the conformance version-bump wording. But target `docs/design/specs/conformance/v1.md:65` says: “Adding or changing a vector is part of the strict spec change process (a format version bump).” The draft-status check at `.github/workflows/docs-immutability.yml:160-169` permits editing; it does not resolve that rule. Conversely, `docs/design/specs/chunk-format/v1.md:163-168` permits some additions with new vectors without a version increment, so simply demanding a bump would not resolve the existing ambiguity either. Revise the brief to name this conflict explicitly in the human sign-off decision and specify how the v1 regression vector is authorized or the governing draft clarified. Leaving that decision outside scope makes the promised spec/vector change internally inconsistent.
- [ ] **The exclusion of stored-data recovery rests on an unsupported guarantee.** `brief.md:45-47` says an existing fragment with extra bytes “now reads as damaged and the normal repair path rebuilds it.” Target `crates/chunkstore-fs/src/lib.rs:445-453` rejects damaged stored bytes, and `crates/core/src/repair.rs:124-129` also excludes any fragment rejected by `decode` from reconstruction. Recovery is conditional: `crates/custodian/src/reconstruction.rs:995-1004` classifies single-copy chunks as unrepairable; `crates/custodian/src/reconstruction.rs:1618-1637` reports fewer than k intact fragments as unreconstructable and leaves recovery to a human. Thus previously readable payloads can become unavailable if affected stored fragments leave insufficient valid redundancy. Revise the brief to state this compatibility consequence and the conditions for automatic recovery, with explicit human acceptance of leaving out-of-band recovery outside this fix, instead of promising that repair always rebuilds them.
- [ ] C1 Spec — Approve the normative rejection rule and adding its vector to v1 without a version bump, or request the proposed wording clarification — the conformance versioning sentence conflicts with that interpretation (docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81).
- [ ] C5 Causal adequacy — Decide whether the narrowed mutation evidence suffices — the real decoder tests and five viable decoder/error mutants pass, but the full nine-mutant scan never reached mutations because its baseline lacked Git metadata, leaving generator mutation adequacy unassessed (reviewer-mutants.log:10; gate-logs/C5-mutants.log:308; gate-logs/C5-mutants.log:327).
- [ ] Adding the vector to v1 without a version bump is defensible, but one of the brief's reasons for it does not hold. The brief cites `docs/design/specs/chunk-format/v1.md:165-170`. That passage covers only additions a conforming reader already skips or rejects (header-extension fields, reserved code points). The new rule at `docs/design/specs/chunk-format/v1.md:120` is different: a reader that accepted trailing bytes met the listed rules before and fails them now. The sounder basis is the draft status: `docs/design/adr/0037-proposal-and-spec-process.md:84` lets a draft be edited freely, and `docs/design/specs/chunk-format/v1.md:178` says the layout may change until it is stamped. If you accept on that basis, `docs/design/specs/conformance/v1.md:65` still says adding a vector is "a format version bump", which this patch contradicts. Decide whether to reword that line in this PR. I could not check the `6b25a80` precedent, because the target checkout has a single commit.
- [ ] Stored fragments with extra bytes will be reported as lost data even though their payload is intact. I overwrote a stored fragment with the same fragment plus one byte: `get_fragment` now returns an integrity fault (`crates/chunkstore-fs/src/lib.rs:450`). For a single-copy chunk, a queued repair is classed `Unrepairable` (`crates/custodian/src/reconstruction.rs:998`), which calls `emit_data_loss` (`crates/custodian/src/reconstruction.rs:404`), an error that keeps firing while the obligation stays queued. The brief mentions the data-loss report only for Reed-Solomon chunks with fewer than k intact fragments. By the brief's account, only a non-Wyrd client could have stored such a fragment; I found no Wyrd writer that adds bytes. Decide whether that exposure is acceptable without a recovery tool.
- [ ] `docs/design/specs/chunk-format/v1.md:120`, `xtask/src/vectors.rs:237`, `crates/chunk-format/src/codec.rs:132`: Confirm the brief's three compatibility choices: the new normative rejection rule; adding the invalid vector to v1 without a version bump despite the conflicting wording at `docs/design/specs/conformance/v1.md:65`; and accepting that previously stored fragments with trailing bytes become unreadable without a recovery tool in this patch. Such fragments also cease to qualify as repair sources (`crates/core/src/repair.rs:125`), and single-copy chunks cannot be reconstructed (`crates/custodian/src/reconstruction.rs:998`). This is the planned scope/sign-off decision, not an implementation defect.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior-art coverage for every affected path, especially xtask/src/main.rs and xtask/src/vectors.rs — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no closed-PR evidence (brief.md:75; reviewer-grounding.log:5; reviewer-grounding.log:20).. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
