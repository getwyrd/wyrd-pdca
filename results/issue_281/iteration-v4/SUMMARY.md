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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.5% — 52 of 55 instrumentable changed lines executed (floor 80%); 55 of 90 changed lines were instrument
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_281/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.50s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The v1 trailing-byte rejection for issue #281 passes independent functional verification; normative compatibility and incomplete audit evidence remain for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Approve the normative reader rule and adding the vector to v1 without a version bump — the conformance spec's version-bump wording conflicts with its append-only reading (`docs/design/specs/chunk-format/v1.md:120`; `docs/design/specs/conformance/v1.md:65`; `brief.md:81`). |
| C2 Reproduction (red pre-fix) | PASS | Removing the production fix makes all three suffix regressions fail because decoding returns success; conformance independently accepts the invalid vector (`reviewer-red.log:17`; `reviewer-red.log:37`; `reviewer-conformance-red.log:4`). |
| C3 Change | PASS | The patch meets the stated decoding/error contract and the carried-forward generator-consistency requirement; existing committed vectors remain unchanged (`crates/chunk-format/src/codec.rs:133`; `crates/chunk-format/src/error.rs:107`; `xtask/src/vectors.rs:287`; `brief.md:96`). |
| C4 Verification (red→green) | PASS | Restoring the fix passes all 23 chunk-format tests, all 12 conformance vectors, and generator consistency; the frozen full CI log also ends successfully (`reviewer-green-restored.log:27`; `reviewer-green-restored.log:44`; `reviewer-conformance-green.log:3`; `reviewer-generator.log:14`; `gate-logs/C4-ci.log:6613`). |
| C5 Causal adequacy | NEEDS-HUMAN | Review the settled-round mutation evidence from a complete checkout — the local baseline lacks the advisory-db gitlink, so no mutants were tested, although functional causality is reproduced; this is a target-environment caveat, not an implementation defect (`reviewer-mutants.log:262`; `reviewer-mutants.log:276`; `xtask/tests/advisory_db.rs:67`; `check-gates.json:70`). |
| T1 Structure | PASS | Structural rejection stays at the shared decode boundary used by storage verification; the generator remains in xtask, with no new dependency, clock, global-state, or unsafe seam (`crates/chunk-format/src/codec.rs:133`; `crates/chunkstore-fs/src/lib.rs:167`; `xtask/src/vectors.rs:248`). |
| T2 Shape | PASS | Error naming, display text, and the normative rule agree; independent formatting, Clippy, spelling, and docs lint pass, and the new test root forbids unsafe code (`crates/chunk-format/src/error.rs:79`; `crates/chunk-format/src/error.rs:107`; `crates/chunk-format/tests/trailing_bytes.rs:5`; `reviewer-checks.log:2`). |
| T3 Runtime | PASS | The additional comparison allocates nothing and precedes payload copying; tests preserve valid extensions, empty/nonempty fragments, and existing truncation/checksum errors (`crates/chunk-format/src/codec.rs:133`; `crates/chunk-format/src/codec.rs:158`; `crates/chunk-format/tests/trailing_bytes.rs:38`; `crates/chunk-format/tests/trailing_bytes.rs:78`). |
| T4 Contribution | NEEDS-HUMAN | Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec searches, and investigation found one synthetic commit with no remote or closed-PR records (`brief.md:75`; `reviewer-grounding.log:4`; `reviewer-grounding.log:9`). |
| T5 Judgment | NEEDS-HUMAN | Accept previously stored suffixed fragments becoming unreadable without a recovery tool — they cannot serve as repair survivors, and single-copy chunks cannot be reconstructed (`crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:54`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve deployment fitness after the format and compatibility decisions — executable tests establish rejection correctness, but cannot establish whether the loss of readability for existing nonconforming stored data is acceptable (`brief.md:81`; `crates/custodian/src/reconstruction.rs:1618`). |

No builder-fixable defect was established. The earlier generator-drift concern is discharged: the new test compares both the complete path set and every file's bytes against the same function used by the generator (`xtask/src/vectors.rs:287`; `xtask/src/main.rs:1841`; `reviewer-generator.log:14`). The production fix closes the missing length invariant at its source; it is input validation, not an optional-capability probe or a guard around an eager side effect (`crates/chunk-format/src/codec.rs:122`).

Independent verification used the supplied disposable `$PDCA_TARGET`, whose patch matches this bundle (`reviewer-grounding.log:20`). I stashed only `codec.rs` and `error.rs`, retained the regression tests and invalid vector, ran both red legs, popped the stash, and verified every affected file was restored byte-for-byte before running the green legs. The final reverse-application check and working-tree status remain consistent with the supplied patch (`reviewer-checks.log:20`). Source citations above are relative to that target; evidence citations are relative to this review directory. No builder rationale or other checkout was read.

The remaining evidence limits are specific:

- **Mutation audit: environment caveat.** The independent command was `cargo mutants --in-place --in-diff ../patch.diff -p wyrd-chunk-format -p xtask --output ../pdca-reviewer-281-work --timeout 60 --build-timeout 60 --caught --unviable --colors never`. It identified 14 candidates, then stopped on the unmutated baseline because `git ls-files --stage -- .github/advisory-db` returned nothing (`reviewer-mutants.log:1`; `reviewer-checks.log:14`). No mutation score or surviving-mutant defect is claimed. The configured gate is still pending for the settled round (`check-gates.json:70`); the complete-checkout result should resolve this human evidence item. This failure does not invalidate C4's direct red→green result.
- **Prior art: incomplete history evidence.** The investigation queried all eight affected file paths and found only the synthetic base commit (`reviewer-grounding.log:9`). The brief's narrower merged/closed-PR attestation is recorded, but does not establish coverage for either xtask path. This requires history evidence, not another source-code iteration.
- **Compatibility: a deliberate human decision.** Exact-length valid fragments continue to decode, including header extensions. Suffixed fragments now fail both storage verification and survivor selection (`crates/chunkstore-fs/src/lib.rs:167`; `crates/core/src/repair.rs:125`). Reed-Solomon repair still needs at least k intact survivors and suitable placement; single-copy chunks have no such repair route (`crates/custodian/src/reconstruction.rs:995`; `crates/custodian/src/reconstruction.rs:1006`). The brief explicitly excludes recovery tooling and leaves the conflicting conformance wording for sign-off (`brief.md:52`; `brief.md:81`).

Frozen gate evidence was read and adjudicated separately from the local reruns:

- **C4-ci — PASS:** captured fmt, Clippy, build, workspace tests, dependency checks, conformance, static/deployment guards, and DST finish successfully; there are 280 successful test-suite result lines (`gate-logs/C4-ci.log:30`; `gate-logs/C4-ci.log:5835`; `gate-logs/C4-ci.log:5889`; `gate-logs/C4-ci.log:6613`). Full instance-root CI was not re-executed here; local reruns cover the changed crates and relevant validators as recorded above.
- **C4-verify — PASS:** the frozen log shows four green tests and three expected red failures; both legs were independently reproduced (`gate-logs/C4-verify.log:10`; `gate-logs/C4-verify.log:50`).
- **C4-diff-cov — PASS, from frozen evidence:** 52 of 55 instrumentable changed lines execute, or 94.5%; the log explicitly leaves the generator's two write-loop lines and one assertion-diagnostic line uncovered (`gate-logs/C4-diff-cov.log:415`; `gate-logs/C4-diff-cov.log:421`). No local coverage rerun is claimed.
- **T4-batch-review — PASS, from frozen evidence:** three recorded passes report no findings (`gate-logs/T4-batch-review.log:10`). This review independently examined the diff against the supplied standing rubric.
- **T4-contribution — N/A:** `pr-description.md` is absent by design at Check; the substantive artifact audit must rerun at publish. This deferred row is not a missing-evidence finding (`gate-logs/T4-contribution.log:10`).
- **host-tikv — PASS, from frozen evidence:** both requested feature compilation/Clippy commands finish successfully; this establishes compilation, not a live TiKV service test (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:114`; `gate-logs/host-tikv.log:213`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 281 / reject-trailing-fragment-bytes

**Result:** I could not refute the decoder fix or its red→green evidence. One item needs a human: the
brief's *Effect on stored data* leaves out a consequence that I reproduced.

I ran everything below in a scratch copy of `$PDCA_TARGET`, which I have since deleted.

## For the human

- NEEDS-HUMAN [human] — `crates/custodian/src/rebalance.rs:639`: the brief's *Effect on stored data*, which sign-off decision 3 rests on, does not mention draining a server. After this patch, one stored fragment with extra bytes makes every rebalance pass over its draining server fail.
  - **Reproduced:** two single-copy objects on a draining `FsChunkStore`, with one extra byte appended to the first object's `.frag` file, then three passes of `reconcile_step`. Without the new check, both objects moved and the drain ended `Ok(Satisfied)`. With it, the last pass returned `Err("reconciliation store access: fragment integrity failure … buffer continues past the payload checksum")`, and the damaged object never moved. In one of six runs the healthy object did not move either.
  - **Cause:** the store now answers `IntegrityFault`. The `?` at `:639`, and again at `:222`, ends the whole pass, so chunks planned after the damaged one are not reached. The comment above it (`:614-621`) says a checksum-failing fragment only aborts that one move. Scrub (`crates/custodian/src/scrub.rs:313`) and reconstruction (`crates/custodian/src/reconstruction.rs:1143-1147`) both catch this fault.
  - **How long it lasts:** a single-copy chunk is never rebuilt (`reconstruction.rs:995-1004`), so its drain would stay blocked until someone steps in.
  - **Limits:** the `?` predates this patch, and from reading the code any bit rot triggers it too. The patch only adds a new kind of fragment that reaches it. No shipped role runs this loop today: every `reconcile_pass` call in `crates/server/src/custodian.rs` (`:547`, `:841`, `:947`) passes `None` for rebalance. I would not block this fix on it.
  - **Decision:** accept the wider effect and open a separate issue for `rebalance.rs:639`, or require that fix first.

## Attempted and not refuted

- **The red→green proof holds.** With only the check at `crates/chunk-format/src/codec.rs:132-135` removed, 3 of the 4 tests in `crates/chunk-format/tests/trailing_bytes.rs` fail, at `:45`. With it restored, all 4 pass. The fourth test guards the neighbouring errors and is meant to pass both ways. The tests call the production `decode`, not a copy.
- **The second red also holds.** Without the check, `cargo xtask conformance` reports ``invalid vector `trailing-bytes` was accepted but must be rejected (TrailingBytes)``. The brief had derived this red from the code and not run it.
- **The comparison is well tested.** `C5-mutants` is still `pending` in `check-gates.json`, so I changed the `<` at `codec.rs:133` by hand. `<=`, `>` and `==` all fail tests. `!=` passes, but it is equivalent, because the check above it has already returned for shorter buffers.
- **No reader bypasses the check.** The filesystem store (`crates/chunkstore-fs/src/lib.rs:167`), the read path (`crates/core/src/read.rs:320`, `:412`) and repair (`crates/core/src/repair.rs:108`, `:125`) all call this `decode`. I found no Wyrd writer that adds bytes after the payload checksum.
- **The vectors are sound.** `trailing-bytes.fragment` is 56 bytes: a valid 55-byte fragment plus `00`. Re-running `gen-vectors` reproduces the committed tree exactly, and the existing vectors are unchanged from the base.
- **The generator test detects drift.** After I edited `bad-magic.reason.txt` by hand, `committed_vectors_match_the_generator` (`xtask/src/vectors.rs`) failed and named that file.

## Minor notes, no action needed

- `crates/chunk-format/src/codec.rs:66-70`: the doc comment says the rules are enforced "in order", but no test fixes the order of the last two. Moving the new check after the payload checksum passes every `wyrd-chunk-format` test and conformance. Only a fragment with both a corrupt payload and extra bytes would report a different error. It is rejected either way, and neither the brief nor the spec says which error comes first.
- `xtask/src/main.rs:1841-1843`: no test runs the loop that writes the files. Making it write empty files broke no generator test. The new test compares `vectors::files()` with the committed tree, so it would catch bad output once the files were regenerated.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. The exact-length check preserves truncated-payload handling and accounts for header extensions (`crates/chunk-format/src/codec.rs:122`, `crates/chunk-format/src/codec.rs:129`, `crates/chunk-format/src/codec.rs:133`). The regression tests exercise valid counterparts, appended bytes, and unchanged truncation/checksum errors (`crates/chunk-format/tests/trailing_bytes.rs:38`, `crates/chunk-format/tests/trailing_bytes.rs:78`).
- No actionable reuse, simplification, or efficiency findings. Vector generation and fixture verification share the same serialization helper, and verification compares both file sets and contents (`xtask/src/main.rs:1841`, `xtask/src/vectors.rs:248`, `xtask/src/vectors.rs:287`).

Validation assessed from the frozen gate logs: all four regression tests pass with the fix; the three trailing-byte tests fail without it. CI, generator/fixture consistency, and conformance pass. Gates were not rerun; mutation testing remains pending in `check-gates.json`.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data / fragment integrity (§14.1); boundary: untrusted D-server/storage bytes entering the reader and maintenance paths (§14.2).

No security findings. This diff strengthens the existing malformed-fragment defence without weakening another mitigation.

- `crates/chunk-format/src/codec.rs:133` rejects trailing bytes after header verification and checked length arithmetic; accepted payloads still pass their checksum check. `crates/chunk-format/src/error.rs:79` exposes only a fixed error message. Storage verification and repair continue to reject decoder errors (`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/repair.rs:125`). This preserves §14.5 Malformed / malicious fragment parse and Silent bit rot / fragment corruption (ADR-0019).
- `crates/chunk-format/tests/trailing_bytes.rs:38` asserts rejection for empty, non-empty and extended-header fragments with extra bytes, while checking the originals remain readable; `crates/chunk-format/tests/trailing_bytes.rs:78` preserves truncation and payload-corruption assertions. The new invalid vector requires the specific rejection (`docs/design/specs/conformance/invalid/v1/trailing-bytes.reason.txt:1`). These cover the changed surface under §14.6–§14.7 Malformed-fragment parse.
- `docs/design/specs/chunk-format/v1.md:120` documents the rejection rule. `xtask/src/main.rs:1841` uses the extracted generator, and `xtask/src/vectors.rs:287` checks both fixture membership and exact contents. This preserves §14.5 Multi-language client divergence mitigation (ADR-0002); no dependency, feature, build-script or CI-action changes widen the supply chain. The existing threat model remains applicable.

Read-only review; no builds or tests run. Frozen `C4-verify.log` records four tests passing with the fix and three failing without it. Frozen `C4-ci.log` records existing checksum tests, the generator consistency test, and all five valid plus seven invalid conformance vectors passing.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 4 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Approve the new normative reader rule and adding the trailing-bytes vector to v1 without a format\_version bump, or have conformance/v1.md:65 reworded in this PR. | docs/design/specs/chunk-format/v1.md:120; docs/design/specs/conformance/v1.md:65; brief.md:81 | reviewer \(C1 Spec\); also plan-review and deferred rounds \(duplicates merged\) |
| HUMAN | P1 | Accept that previously stored fragments with trailing bytes become unreadable without a recovery tool: they are not repair sources, and single-copy chunks are reported as data loss. | crates/core/src/repair.rs:124; crates/custodian/src/reconstruction.rs:995 | reviewer \(T5 Judgment\); also deferred rounds \(duplicates merged\) |
| HUMAN | P2 | After this patch, one stored fragment with extra bytes makes every rebalance pass over its draining server fail, because the \`?\` aborts the whole pass; the brief's Effect on stored data omits this. | crates/custodian/src/rebalance.rs:639 | advisory adversary |
| HUMAN | P2 | Confirm merged and closed/rejected prior-art coverage for the xtask paths; the brief's attestation covers only chunk-format and spec paths. | brief.md:75; xtask/src/vectors.rs; xtask/src/main.rs | reviewer \(T4 Contribution\) |
| IMPL | P3 | Mutation evidence is missing because cargo mutants copies the tree without .git, so the advisory\_db tests fail on the unmutated baseline and no mutants run. | xtask/tests/advisory\_db.rs:67; reviewer-mutants.log:262 | reviewer \(C5 Causal adequacy\) |
| IMPL | P3 | decode casts payload\_length to usize, which would truncate a length over 4 GiB on a 32-bit build. | crates/chunk-format/src/codec.rs | build-notes \(builder, for the human\) |

Proposed follow-up issues (IMPL P3):

* mutants-in-diff: preserve VCS metadata \(--copy-vcs\) so xtask advisory\_db tests pass on the baseline
* chunk-format decode: reject payload\_length that overflows usize on 32-bit targets

Notes: All gating gates pass, and red→green was independently reproduced for the empty, non-empty and header-extension cases plus the conformance vector, so the success criterion is met. The open items are sign-off decisions, not builder defects. The T4 prior-art item has driven three auto-iterations without resolution; the builder's build-notes carry the evidence \(no earlier attempt on any affected path\), but only a brief or human update can clear it, so another rebuild would not help. Two older stored-data concerns, one deferred and one from plan review, are superseded: the revised brief now states that repair is not guaranteed. The adversary's minor notes need no action: the check order is an untested but defensible choice, and the gen-vectors write loop is untested.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Approve the normative reader rule and adding the vector to v1 without a version bump — the conformance spec's version-bump wording conflicts with its append-only reading (`docs/design/specs/chunk-format/v1.md:120`; `docs/design/specs/conformance/v1.md:65`; `brief.md:81`).
- [ ] C5 Causal adequacy — Review the settled-round mutation evidence from a complete checkout — the local baseline lacks the advisory-db gitlink, so no mutants were tested, although functional causality is reproduced; this is a target-environment caveat, not an implementation defect (`reviewer-mutants.log:262`; `reviewer-mutants.log:276`; `xtask/tests/advisory_db.rs:67`; `check-gates.json:70`).
- [ ] T4 Contribution — Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec searches, and investigation found one synthetic commit with no remote or closed-PR records (`brief.md:75`; `reviewer-grounding.log:4`; `reviewer-grounding.log:9`).
- [ ] T5 Judgment — Accept previously stored suffixed fragments becoming unreadable without a recovery tool — they cannot serve as repair survivors, and single-copy chunks cannot be reconstructed (`crates/core/src/repair.rs:124`; `crates/custodian/src/reconstruction.rs:995`; `brief.md:54`).
- [ ] Validation — fitness-to-purpose — Approve deployment fitness after the format and compatibility decisions — executable tests establish rejection correctness, but cannot establish whether the loss of readability for existing nonconforming stored data is acceptable (`brief.md:81`; `crates/custodian/src/reconstruction.rs:1618`).
- [ ] `crates/custodian/src/rebalance.rs:639`: the brief's *Effect on stored data*, which sign-off decision 3 rests on, does not mention draining a server. After this patch, one stored fragment with extra bytes makes every rebalance pass over its draining server fail.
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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior-art searches for every affected path, especially `xtask/src/main.rs` and `xtask/src/vectors.rs` — the brief attests only chunk-format/spec searches, and investigation found one synthetic commit with no remote or closed-PR records (`brief.md:75`; `reviewer-grounding.log:4`; `reviewer-grounding.log:9`).. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
