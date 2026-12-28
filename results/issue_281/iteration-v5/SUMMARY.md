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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.4% — 53 of 55 instrumentable changed lines executed (floor 80%); 55 of 87 changed lines were instrument
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_281/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.85s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review issue #281: reject bytes after a v1 fragment’s payload checksum while preserving valid fragments, header extensions, and existing truncation/checksum errors.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the normative reader rule and adding the vector to v1 without a version bump — the draft conformance spec mentions both a version bump and append-only additions, so compatibility policy needs human interpretation (`docs/design/specs/chunk-format/v1.md:120`; `docs/design/specs/conformance/v1.md:65`; `brief.md:81`). |
| C2 Reproduction (red pre-fix) | PASS | Independent stashing reproduces acceptance of unchecked suffixes: three regression tests fail and the new invalid vector is accepted, while the error-precedence test passes (`reviewer-red-green.log:19`; `reviewer-red-green.log:54`; `reviewer-red-green.log:61`). |
| C3 Change | PASS | The patch remains within the decoder/spec/conformance scope and the carried-forward generator-consistency requirement; regeneration preserves all 22 existing fixture files byte-for-byte (`brief.md:31`; `brief.md:96`; `reviewer-vectors.log:5`). |
| C4 Verification (red→green) | PASS | Restoring the patch makes all four regressions and all 12 conformance vectors pass; focused Clippy, formatting, docs lint, and hygiene checks also pass, with broader CI supported by the frozen log (`reviewer-red-green.log:126`; `reviewer-red-green.log:136`; `reviewer-red-green.log:264`; `gate-logs/C4-ci.log:6610`). |
| C5 Causal adequacy | NEEDS-HUMAN | Obtain the settled-round mutation result or accept the outstanding advisory evidence gap — no frozen C5 log was supplied, and my scanner tested zero mutants because the disposable checkout lacks the advisory-db gitlink; this is a target-state limitation, not an implementation defect (`check-gates.json:69`; `reviewer-mutants.log:301`; `reviewer-mutants.log:314`). |
| T1 Structure | PASS | Vector generation and consistency checking share serialization without adding dependencies or crossing runtime crate seams; the decoder remains the common validation boundary (`xtask/src/vectors.rs:248`; `xtask/src/main.rs:1841`; `crates/chunkstore-fs/src/lib.rs:167`). |
| T2 Shape | PASS | The error contract, unsafe-code convention, and repository formatting are satisfied; the new test checks both rejection identity and display text (`crates/chunk-format/tests/trailing_bytes.rs:5`; `crates/chunk-format/tests/trailing_bytes.rs:46`; `reviewer-static-checks.log:1`; `reviewer-hygiene.log:17`). |
| T3 Runtime | PASS | The added boundary comparison is constant-time and precedes payload copying; empty, ordinary, and extended-header valid inputs still pass, and short/corrupt inputs retain their expected errors (`crates/chunk-format/src/codec.rs:129`; `crates/chunk-format/src/codec.rs:158`; `crates/chunk-format/tests/trailing_bytes.rs:78`; `reviewer-red-green.log:126`). |
| T4 Contribution | NEEDS-HUMAN | Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no supplied closed-PR evidence (`brief.md:75`; `reviewer-grounding.log:11`; `reviewer-grounding.log:16`). |
| T5 Judgment | PASS | The tests distinguish valid inputs from malformed suffixes and compare actual fixture contents, addressing the previous generator-drift concern; independent generator execution reproduces all 24 files exactly (`crates/chunk-format/tests/trailing_bytes.rs:38`; `xtask/src/vectors.rs:287`; `reviewer-vectors.log:4`; `reviewer-vectors.log:13`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the stored-data compatibility consequence and the absence of a recovery tool — previously readable fragments with suffixes become unusable as reads or repair sources, and single-copy chunks cannot be reconstructed (`brief.md:54`; `crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`). |

No implementation defect was established. Independent red→green execution supports the decoder fix; policy approval, complete prior-art evidence, and the outstanding mutation result remain human decisions. This review is advisory and does not gate acceptance.

Source citations resolve against `$PDCA_TARGET`; brief, gate, and reviewer-log citations resolve against this review directory. Every changed target file matches its patch blob, including the binary vector (`reviewer-patch-integrity.log:9`). The stash was popped, the initial file contents were restored, and no stash remains (`reviewer-red-green.log:83`; `reviewer-final-checks.log:28`).

The causal check supports the chosen correction. The missing exact-length invariant is enforced at decode, which filesystem validation and repair already consume; the C5 capability-probe smell-test does not fire (`crates/chunk-format/src/codec.rs:133`; `crates/chunkstore-fs/src/lib.rs:167`; `crates/core/src/repair.rs:125`). The independent red leg kept the new tests and invalid fixture while stashing the tracked patch, so it failed on accepted malformed input rather than a missing enum variant or compilation error (`reviewer-red-green.log:14`; `reviewer-red-green.log:34`).

The independent checks used the actual pinned Rust 1.96.0 toolchain and copied locked dependency archives, with Cargo/build/temp writes confined to this review directory. All 23 chunk-format tests, 49 xtask unit tests, the generator consistency test, 29 hygiene tests, and six deployment-guard tests passed. The full xtask suite then failed its existing advisory-db index assertion: `git ls-files --stage -- .github/advisory-db` returns no entry although `.gitmodules` declares it (`reviewer-scanners.log:1`; `reviewer-red-green.log:221`; `xtask/tests/advisory_db.rs:65`). That missing Git metadata also stops the real mutation runner at its unmutated baseline: 14 candidates found, zero tested. No surviving-mutant conclusion follows, and this is not a C4 patch failure (`reviewer-mutants.log:2`; `reviewer-mutants.log:314`).

The frozen gates support these bounded conclusions:

| Gate | Evidence and limit |
|------|--------------------|
| C4-ci | PASS. The captured run includes docs lint/render, workspace build/test, dependency checks, conformance, and DST, ending successfully; the full run was not independently reproduced because of the synthetic target’s missing gitlink (`gate-logs/C4-ci.log:13`; `gate-logs/C4-ci.log:5832`; `gate-logs/C4-ci.log:6148`; `gate-logs/C4-ci.log:6610`). |
| C4-verify | PASS. The frozen three-red/four-green outcome agrees with the independent rerun (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:47`; `reviewer-red-green.log:126`). |
| C4-diff-cov | PASS. The frozen report measures 53/55 instrumentable changed lines, 96.4%, with 32 unscored lines; it explicitly misses the two generator write-loop lines and counts colocated test lines generously, so this is not complete behavioral coverage (`gate-logs/C4-diff-cov.log:10`; `gate-logs/C4-diff-cov.log:412`; `gate-logs/C4-diff-cov.log:425`). |
| C5-mutants | Pending; independently blocked. The frozen row is pending for the settled round and has no log; the independent scanner cannot supply a mutation verdict because its baseline fails on missing target Git metadata (`check-gates.json:69`; `reviewer-mutants.log:301`; `reviewer-mutants.log:314`). |
| T4-batch-review | PASS. The captured three passes each report no findings; this is recorded review evidence, not proof of affected-path historical searches (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A. Contribution artifacts are absent by design at Check; their substantive audit is owed to the mandatory publish rerun, not human clearance now (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS. The captured commands compile/check both TiKV feature selections successfully; they establish compilation, not a live-service exercise, which this pure decoder fix does not require (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:114`; `gate-logs/host-tikv.log:213`; `brief.md:66`). |

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 281 / reject-trailing-fragment-bytes

**Result:** I could not refute the decoder fix or its red→green evidence. I found one effect on
already-stored data that the brief does not list, and it bears on sign-off decision 3.

## For sign-off

- NEEDS-HUMAN [human] — One stored single-copy fragment with extra bytes now stops its D server from ever finishing a drain. The brief's *Effect on stored data* lists unreadable objects and missing repair, but not this.
  - **Path:** the new check (`crates/chunk-format/src/codec.rs:133`) makes the store's `get_fragment` return an `IntegrityFault`. `evacuate_chunk` passes it up with `?` (`crates/custodian/src/rebalance.rs:639`), and so does the loop over planned moves (`crates/custodian/src/rebalance.rs:222`). The pass ends there, and moves planned after that chunk are not attempted.
  - **Why it does not heal:** reconstruction does not rebuild an `EcScheme::None` chunk (`crates/custodian/src/reconstruction.rs:998`), so every later pass fails the same way.
  - **Reproduced** in a scratch copy with real `FsChunkStore`s: one draining server, one `None` fragment with one extra byte, and three healthy `None` objects. With the fix, all 3 passes returned `Err(IntegrityFault … "buffer continues past the payload checksum")` and the drain stayed `Pending`. Depending on scan order, healthy objects were also left on the draining server. With only the decoder check removed, pass 1 returned `Changed` and the drain was `Satisfied`.
  - **Limits:** the `?` handling is older than this patch and already applies to any corrupt single-copy fragment. What is new is that a fragment with extra bytes, which drains cleanly today, now takes that path. The brief says no Wyrd writer produces one, so exposure is limited to bytes put by other clients.
  - **Decision:** accept this as part of decision 3, or open a separate issue so a drain skips and names a corrupt fragment instead of ending the pass. I would not widen this patch.

## Attempted and not refuted

- **Red→green evidence holds.** I removed only the check at `crates/chunk-format/src/codec.rs:132-135` and kept everything else. The three `rejects_bytes_after_*` tests failed because `decode` returned `Ok`, and the fourth test passed, as it should. With the fix all four pass. The tests call the production `decode`, not a copy (`crates/chunk-format/tests/trailing_bytes.rs:45`).
- **The second red in the brief holds.** With the check removed, `cargo xtask conformance` reports ``invalid vector `trailing-bytes` was accepted but must be rejected (TrailingBytes)``. With the fix it reports 5 valid and 7 invalid vectors passing.
- **Boundaries hold.** By reading, `checksum_end` is overflow-checked and covers `header_length`, so an extension is not counted as trailing bytes (`crates/chunk-format/src/codec.rs:123-135`). One byte short is still `TruncatedPayload`, and a corrupt payload of the right length is still `PayloadChecksumMismatch`; both are tested.
- **No other reader bypasses the check.** The read path, scrub, reconstruction, rebalance and the filesystem store all verify through `wyrd_chunk_format::decode` (`crates/core/src/read.rs:320`, `crates/core/src/read.rs:412`, `crates/core/src/repair.rs:108`, `crates/core/src/repair.rs:125`, `crates/chunkstore-fs/src/lib.rs:167`).
- **The `gen-vectors` refactor changes no output.** Re-running it over the patched tree left every file under `docs/design/specs/conformance` byte-identical (`xtask/src/main.rs:1841`).
- **The new generator test is not a tautology.** `committed_vectors_match_the_generator` (`xtask/src/vectors.rs:287`) failed when I removed `trailing-bytes.fragment`, and again when I added a vector the generator does not define.

## Notes, no action needed

- The failure message at `xtask/src/vectors.rs:303` says to run `cargo xtask gen-vectors`. That does not help with a leftover file, because the generator never deletes: I ran it and the test still failed. Vectors are append-only within a format version, so this should be rare, and the message does name the file.
- `C5-mutants` is `pending` in `check-gates.json`, so there is no mutation evidence for this round yet. I did not run a sweep. By reading, changing `<` to `<=`, `==` or `>` at `crates/chunk-format/src/codec.rs:133` would fail the new tests.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. The exact-length check preserves truncation handling and includes header extensions in the boundary (`crates/chunk-format/src/codec.rs:122`). Tests verify valid inputs before appending bytes, require `TrailingBytes`, and preserve neighboring error cases (`crates/chunk-format/tests/trailing_bytes.rs:38`, `crates/chunk-format/tests/trailing_bytes.rs:78`).
- No actionable reuse, simplification, or efficiency findings. The shared generator helper serves both file generation and the fixture consistency test without duplicating serialization logic (`xtask/src/vectors.rs:248`, `xtask/src/vectors.rs:287`, `xtask/src/main.rs:1841`).

Validation used the frozen gate evidence: four regression tests pass with the fix, three fail without it; the generator consistency test and all 12 conformance vectors pass. No builds were rerun and the target was left unchanged.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data / fragment integrity (§14.1); boundaries: untrusted fragment bytes from the least-trusted D-server tier into storage verification, readers and custodian maintenance (§14.2).

No security findings or NEEDS-HUMAN items. This diff strengthens malformed-fragment rejection; no weakened defence or threat-model mismatch was found.

- `crates/chunk-format/src/codec.rs:133` rejects trailing bytes after header-checksum verification and checked length arithmetic, before payload copying. Existing truncation, payload-checksum and identity checks remain effective; downstream verification propagates rejection (`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/repair.rs:125`). The new error contains no fragment data (`crates/chunk-format/src/error.rs:79`). This reinforces §14.5 “Malformed / malicious fragment parse” and preserves “Silent bit rot / fragment corruption” and “Tampered-fragment substitution”.
- Abuse-case coverage asserts rejection, not merely successful execution: `crates/chunk-format/tests/trailing_bytes.rs:38` covers empty/non-empty payloads, header extensions and multiple suffix forms; `crates/chunk-format/tests/trailing_bytes.rs:78` preserves truncation/corruption errors. The new invalid vector requires `TrailingBytes` (`xtask/src/vectors.rs:237`), enforced by `xtask/src/conformance.rs:84`. These satisfy the touched §14.6–§14.7 malformed-fragment surface.
- The normative rule (`docs/design/specs/chunk-format/v1.md:120`) and generator/fixture consistency check (`xtask/src/vectors.rs:287`) reinforce §14.5 “Multi-language client divergence”. The generator refactor uses repository-defined paths and fixtures; no dependency, feature, build script or CI-action changes widen §14.5 “Supply-chain compromise”.

Read-only review. Frozen C4-verify evidence records four tests passing with the fix and three failing without it; C4-ci records existing corruption tests, generator consistency and all conformance vectors passing. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 5 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | C1 Spec: the new normative reader rule and the v1 vector without a version bump need human approval, because \`conformance/v1.md:65\` says adding a vector is a format version bump. | docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81 | check-review \(C1 Spec\) |
| HUMAN | P1 | Fragments already stored with trailing bytes become unreadable and unusable as repair sources, single-copy chunks cannot be reconstructed, and this patch adds no recovery tool. | crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995; brief.md:54 | check-review \(Validation — fitness-to-purpose\) |
| HUMAN | P1 | One stored single-copy fragment with extra bytes now makes every rebalance pass over its draining D server fail, so the drain never finishes and later moves are skipped; the brief's Effect on stored data does not list this. | crates/custodian/src/rebalance.rs:639 | check-advisory-adversary |
| HUMAN | P2 | T4 Contribution: prior-art searches for every affected path \(notably \`xtask/src/main.rs\` and \`xtask/src/vectors.rs\`\) are not attested in the brief, and the synthetic target history cannot confirm them. | brief.md:75 | check-review \(T4 Contribution\) |
| HUMAN | P2 | C5 Causal adequacy: there is no mutation result yet, and the reviewer's scanner tested zero mutants because the checkout lacks the advisory-db gitlink. | check-gates.json:69; reviewer-mutants.log:314 | check-review \(C5 Causal adequacy\) |
| IMPL | P3 | The generator consistency test's failure message tells the user to run \`cargo xtask gen-vectors\`, which cannot fix a leftover stray file because the generator never deletes. | xtask/src/vectors.rs:303 | check-advisory-adversary |
| IMPL | P3 | \`decode\` casts \`payload\_length\` to \`usize\`, which would truncate a length over 4 GiB on 32-bit builds. | crates/chunk-format/src/codec.rs | build-notes \(For the human\) |

Proposed follow-up issues (IMPL P3):

* Make the vector-consistency failure message say to delete stray conformance files
* chunk-format: guard payload\_length usize conversion on 32-bit targets

Notes: The success criterion is met: C4-verify shows 3 red without the fix and 4 green with it, C4-ci passes, diff coverage is 96.4%, and the batched review found nothing. No IMPL P0-P2 remains, so this round has nothing a rebuild can fix. The repeated T4 prior-art finding has driven four auto-iterations, yet the evidence already sits in build-notes.md where the reviewer cannot see it. The human should record that search in the brief's Prior-art field or accept it, or rebuilds will keep looping. Many deferred HUMAN items from earlier rounds duplicate the C1, C5 and stored-data items listed here. The two brief-level objections in §6 \(the versioning conflict being unnamed, and the promise that repair always rebuilds\) appear resolved by the current brief text, which names the conflict and says repair is not guaranteed; verify before ticking. C5-mutants is pending for the settled round and will likely error again for environmental reasons.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Approve the normative reader rule and adding the vector to v1 without a version bump — the draft conformance spec mentions both a version bump and append-only additions, so compatibility policy needs human interpretation (`docs/design/specs/chunk-format/v1.md:120`; `docs/design/specs/conformance/v1.md:65`; `brief.md:81`).
- [ ] C5 Causal adequacy — Obtain the settled-round mutation result or accept the outstanding advisory evidence gap — no frozen C5 log was supplied, and my scanner tested zero mutants because the disposable checkout lacks the advisory-db gitlink; this is a target-state limitation, not an implementation defect (`check-gates.json:69`; `reviewer-mutants.log:301`; `reviewer-mutants.log:314`).
- [ ] T4 Contribution — Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no supplied closed-PR evidence (`brief.md:75`; `reviewer-grounding.log:11`; `reviewer-grounding.log:16`).
- [ ] Validation — fitness-to-purpose — Accept the stored-data compatibility consequence and the absence of a recovery tool — previously readable fragments with suffixes become unusable as reads or repair sources, and single-copy chunks cannot be reconstructed (`brief.md:54`; `crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`).
- [ ] One stored single-copy fragment with extra bytes now stops its D server from ever finishing a drain. The brief's *Effect on stored data* lists unreadable objects and missing repair, but not this.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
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
- [ ] C1 Spec — Approve the stricter normative reader rule — the acceptance criteria are executable, but changing the on-disk contract requires human assent (`docs/design/specs/chunk-format/v1.md:120`; `brief.md:81`).
- [ ] C5 Causal adequacy — Accept the mutation-evidence gap or require a Git-aware rerun — the direct length defect is corrected, but the mutation baseline lacked repository metadata and exercised zero mutants; this is a harness limitation, not a builder defect (`crates/chunk-format/src/codec.rs:129`; `gate-logs/C5-mutants.log:310`; `gate-logs/C5-mutants.log:329`).
- [ ] T5 Judgment — Decide whether adding this vector to v1 without a version bump is approved, or whether the conflicting rule must be clarified in scope — conformance requires a bump while the format remains explicitly unstable (`docs/design/specs/conformance/v1.md:65`; `docs/design/specs/chunk-format/v1.md:176`; `brief.md:84`).
- [ ] C5-mutants — Decide whether to accept missing mutation assurance or rerun with the required Git metadata — nine mutants were discovered but none tested because unchanged advisory-database baseline tests failed in a non-Git copy (`gate-logs/C5-mutants.log:11`; `gate-logs/C5-mutants.log:302`; `gate-logs/C5-mutants.log:329`).
- [ ] The brief's reason for not raising `format_version` rests on a passage that does not cover this change. `brief.md:44` cites the "backward-compatible additions" rule. That rule (`docs/design/specs/chunk-format/v1.md:165-170` with the patch applied) lists only new header-extension fields and new reserved code points, and its reason is that a conforming reader already skips or rejects those. The new rule at `docs/design/specs/chunk-format/v1.md:120` is a different kind of change: a new MUST-reject. Concrete case: a third-party v1 reader that ignores trailing bytes conformed yesterday and fails `invalid/v1/trailing-bytes` today, with no version change to tell it so. The `#97` precedent (`brief.md:46`) does not match either: `docs/design/proposals/accepted/0003-milestone-1-erasure-coding.md:176-181` says those vectors exercised "an already-specified code point". The text that does support "no bump" is the draft clause in the same *Versioning* section ("This format remains **v0/unstable** … Until then, the layout MAY change"). Decide whether to accept "no bump" on that ground. If so, `docs/design/specs/conformance/v1.md:65` still says that adding a vector means a version bump, and the patch leaves it that way.
- [ ] C1 Spec — Approve the normative reader rule and adding the vector to v1 without a version bump — the conformance spec's version-bump wording conflicts with its append-only reading (`docs/design/specs/chunk-format/v1.md:120`; `docs/design/specs/conformance/v1.md:65`; `brief.md:81`).
- [ ] C5 Causal adequacy — Review the settled-round mutation evidence from a complete checkout — the local baseline lacks the advisory-db gitlink, so no mutants were tested, although functional causality is reproduced; this is a target-environment caveat, not an implementation defect (`reviewer-mutants.log:262`; `reviewer-mutants.log:276`; `xtask/tests/advisory_db.rs:67`; `check-gates.json:70`).
- [ ] T5 Judgment — Accept previously stored suffixed fragments becoming unreadable without a recovery tool — they cannot serve as repair survivors, and single-copy chunks cannot be reconstructed (`crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:54`).
- [ ] `crates/custodian/src/rebalance.rs:639`: the brief's *Effect on stored data*, which sign-off decision 3 rests on, does not mention draining a server. After this patch, one stored fragment with extra bytes makes every rebalance pass over its draining server fail.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec paths, and investigation found one synthetic commit, no remote, and no supplied closed-PR evidence (`brief.md:75`; `reviewer-grounding.log:11`; `reviewer-grounding.log:16`).. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
