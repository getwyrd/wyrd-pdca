# Result — issue 1280 / oversized-value-error-and-core-readers

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: no caller can tell "this one row's value is too large to read" from "the store is
  failing". There is no type for it, and `wyrd-core`'s readers `?` every read error. So when a store
  starts refusing oversized values (#674, the last sibling of this split), one bad row would stop
  gateway startup, the lease sweep and every pass that resolves a segmented object. Today each of
  those contains and names such a row.
- Success criterion: `crates/core/tests/oversized_value_readers.rs` passes on **two** stores: a
  test-local wrapper over `RedbMetadataStore::in_memory()` that refuses values over 100,000 bytes
  with the new typed error (Design §1), and plain in-memory redb. On both, for a value of 100,001
  bytes that does not decode:
  (a) an oversized `inode:<id>` with the highest id still sets the recovered floor to that id and is
  named, with healthy rows on both sides of it handled;
  (b) `sweep_expired_leases` lists an oversized `pending:` row as skipped and still reclaims the
  expired leases on both sides of it;
  (c) an oversized `seg:` row under a live root is `ChunkMapError::SegmentValueOverCeiling`, from a
  resolve and from `repoint_chunk`; under a root that has moved on, the resolve restarts;
  (d) an oversized root met on a re-read is `ChunkMapError::RootRecordUndecodable`.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the typed error, the one ceiling constant, and `wyrd-core`'s handling of that error
  (Design §1-§4). / out of scope: any store raising it, the `MetadataStore` contract text and the
  conformance suite (sibling); any `wyrd-custodian` file (sibling); changing `get` / `scan` /
  `scan_page` return types; moving a reader between `scan` and `scan_page`; any write-side change.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: unverifiable —                why this slice has no isolable red (the cargo output is above).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.0% — 238 of 248 instrumentable changed lines executed (floor 80%); 248 of 652 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.66s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1280: typed oversized-value errors and core reader containment pass the specified red→green cases; a retirement-test gap and the refused-counter policy remain unresolved.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The two-store criteria distinguish row containment from store failure and explicitly exclude backend enforcement; the broader counter case is separately escalated under C5 (`brief.md:8`, `brief.md:28`, `brief.md:38`). |
| C2 Reproduction (red pre-fix) | PASS | Retaining the new type and tests while stashing reader changes produces 18 behavioral failures, all on the refusing store; the 19 plain-redb controls pass (`reviewer-red-green.log:188`, `reviewer-red-green.log:342`). |
| C3 Change | PASS | The changed surfaces fit the shared-error/core-reader scope and document the distinct named-read outcome; no backend enforcement or persisted format change is introduced (`crates/traits/src/lib.rs:343`, `crates/core/src/metadata/resolve.rs:779`, `docs/design/architecture/06-runtime-view.md:31`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 38/38 integration tests; all 809 core/traits tests and eight local checks pass, supplementing the frozen full-CI evidence (`reviewer-red-green.log:421`, `reviewer-validation.log:1033`, `reviewer-validation.log:1189`, `gate-logs/C4-ci.log:6081`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide how refusal of `meta:next_inode` is contained within the no-write-change scope, or explicitly track the exception—both recovery and allocation still fail on this one row, and refused bytes cannot supply the existing CAS precondition (`crates/core/src/inode_alloc.rs:210`, `crates/core/src/inode_alloc.rs:373`, `crates/server/src/lib.rs:229`, `reviewer-counter-probe.log:19`). |
| T1 Structure | PASS | One private read adapter centralizes the row/error distinction, while the shared error lives in the trait seam; no new backend dependency or mutable global is introduced (`crates/core/src/metadata/stored_value.rs:15`, `crates/traits/src/lib.rs:353`, `reviewer-validation.log:1188`). |
| T2 Shape | PASS | Refused values retain keys and lengths without their bytes, and merged pages still enforce ordering, prefix, bound and cursor checks (`crates/traits/src/lib.rs:353`, `crates/core/src/metadata/stored_value.rs:124`, `crates/core/src/metadata/paging.rs:39`). |
| T3 Runtime | PASS | The specified healthy-row continuation, retired-root restart and typed-error outcomes execute successfully on both stores, preserving the existing caller-supplied sweep time and bounded resolver retries (`crates/core/src/write.rs:752`, `crates/core/src/metadata/resolve.rs:962`, `crates/core/tests/oversized_value_readers.rs:655`, `reviewer-red-green.log:421`). |
| T4 Contribution | FAIL | The required multi-pass review still has one grounded, undisposed test-fidelity finding; path-based prior-art checks completed, and publication-artifact review is separately N/A until publish (`gate-logs/T4-batch-review.log:13`, `crates/core/tests/oversized_value_readers.rs:895`, `AGENTS.md:221`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Make the retirement regression establish that every intended fragment has the correct mark—900 arbitrary keys or incorrect timestamps satisfy its current count-only assertion (`crates/core/tests/oversized_value_readers.rs:895`, `AGENTS.md:190`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept this as a preparatory reader change and confirm the sibling rollout sequence—the refusing-store evidence is a test wrapper, and no shipped backend yet raises the new error, so end-to-end production containment remains unexercised (`brief.md:28`, `brief.md:39`, `crates/traits/src/lib.rs:350`). |

Source citations above are relative to `$PDCA_TARGET`; evidence and brief citations are relative to this review directory. This is advisory and does not change deterministic gate decisions.

The refused counter needs an explicit policy before backend enforcement. With the patch applied, an independent executable seeded `meta:next_inode` with 100,001 undecodable bytes on fresh stores. Plain redb returned `Ok(())` from `seed_floor` and `Ok(1)` from `allocate`; the refusing store returned `ValueCeilingExceeded` from both (`reviewer-counter-probe.log:19`). Gateway recovery propagates the seed failure before serving (`crates/server/src/lib.rs:214`, `crates/server/src/lib.rs:229`). This contradicts the brief's blanket containment rule (`brief.md:31`, `brief.md:73`), but safely replacing a refused counter cannot reuse its unavailable bytes for the existing compare-and-set. The decision is whether to expand the recovery design or record an explicit scoped deferral; it is not evidence that shipped stores already regress. Reproduce with `CARGO_TARGET_DIR="$PWD/pdca-reviewer-1280-build" cargo run --offline --manifest-path pdca-reviewer-1280-counter-probe/Cargo.toml` from this directory. The probe uses the repository lockfile and real core/redb implementations.

The retirement test needs a stronger oracle. Its fixture names chunks 1–100 with nine fragments each and placements 0–8, but checks only the total number of `orphan:` keys (`crates/core/tests/oversized_value_readers.rs:871`, `crates/core/tests/oversized_value_readers.rs:895`). Compare the complete expected key/value set: each fragment's expected placement and key, and the legacy mark timestamp `T0` used by this fallback (`crates/core/src/metadata/retirement.rs:448`). Keep the existing absence checks. This confirms the frozen review finding; it does not assert that the current implementation actually writes incorrect marks.

Verification establishes the requested cases, with these evidence boundaries:

- The independent red leg stashed reader changes while retaining the new trait type/constant and integration test, as specified by `brief.md:20`; 18 tests failed and 20 passed. After `git stash pop`, all 38 passed (`reviewer-red-green.log:1`, `reviewer-red-green.log:342`, `reviewer-red-green.log:424`). The frozen verifier's compile-only red remains correctly classified as UNVERIFIABLE, rather than a behavioral failure (`gate-logs/C4-verify.log:15`).
- Independently rerun checks passed: diff whitespace, rustfmt, documentation lint, typos, all core/traits tests, clippy for both changed crates and all their targets, conformance vectors, and the DST shared-state scanner (`reviewer-validation.log:1`, `reviewer-validation.log:1033`, `reviewer-validation.log:1181`, `reviewer-validation.log:1189`). Full workspace CI, coverage and TiKV feature checks are frozen-log evidence, not claimed as full local reruns: CI completed; coverage was 238/248 instrumented changed lines, with 404 unscored lines; both TiKV clippy commands completed (`gate-logs/C4-ci.log:6081`, `gate-logs/C4-diff-cov.log:108`, `gate-logs/C4-diff-cov.log:131`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-contribution: N/A.** The artifacts are drafted after Check and the substantive audit reruns at publish; nothing is owed to the human for their designed absence (`gate-logs/T4-contribution.log:10`). C5-mutants is pending for the settled round, with no supplied log; no mutation result is claimed (`check-gates.json:69`).
- The target baseline differs from the patch's base blobs in `write.rs` and the runtime document. All patch hunks nevertheless pass a reverse-apply check on the restored target, and the relevant tests compile and run. This is a target-state caveat, not a C4 failure; the changed sweep grounds at target `crates/core/src/write.rs:756`, corresponding to `patch.diff:1101` (`reviewer-target-state.log:3`).

Prior art was checked by every affected path, including closed work. GitHub commit histories at base `6f1e86883b091e9c0a36d5c2c04a88288667d222` were fully paginated for all 18 paths. All 28 closed/unmerged PRs were enumerated and their changed-file lists intersected with those paths (`reviewer-prior-art.json:3`). Only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlapped; its [closing comment](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) requires smaller changes, consistent with this split. Relevant merged history includes the shared scan-cap error, paged startup recovery, and name-bound resolution. No conflicting rejected implementation was identified. Existing tracked deferrals, including retirement DST coverage, remain settled (`crates/core/src/metadata/retirement.rs:48`).

The C5 capability-probe smell test does not trigger: these branches classify actual read results, not an optional capability or a load-time side effect (`crates/core/src/metadata/stored_value.rs:73`). Unchanged fail-stop readers such as staged-publication verification and multipart Complete still propagate a store refusal, while ordinary malformed returned records take their existing publication/record error paths (`crates/core/src/staged_publication.rs:1131`, `crates/core/src/multipart/complete.rs:1253`); the brief explicitly allows readers that stop on both to keep stopping (`brief.md:73`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1280

**Result: partly refuted.** Criteria (a)-(d) hold, and the red leg is real. But the patch leaves at
least four `wyrd-core` readers that treat an undecodable value differently from a refused one. One of
them still lets a single bad row stop gateway startup, which is the defect the brief describes.

I probed with the patch's own `Refusing` wrapper and with plain redb, on a scratch copy. No shipped
store raises the error yet, so none of this is live until the sibling lands. `build-notes.md` is
withheld from me, so I cannot tell whether its §5 audit already lists these readers.

## Findings

- NEEDS-HUMAN [impl] — **An oversized `meta:next_inode` still stops gateway startup.**
  `seed_floor` reads the counter with a bare `?` (`crates/core/src/inode_alloc.rs:373`).
  `Gateway::recover` returns that error (`crates/server/src/lib.rs:229`) and `serve_s3` propagates it
  (`crates/server/src/cli/s3_role.rs:458`). Probe: a store holding only that key with a 100,001-byte
  value, then `seed_floor(&store, 7)`. Plain redb answers `Ok(())`; the refusing store answers
  `Err(ValueCeilingExceeded)`. An undecodable counter is attributed and survived today, and the
  `recover` doc promises startup is total over a counter it cannot read
  (`crates/server/src/lib.rs:215-219`). The patch edits this file (`is_free`) but not this read, and
  no test covers it. `seed_floor` already has an arm that warns and lets the gateway start
  (`inode_alloc.rs:388-399`), so a refused counter could be attributed and take it.

- NEEDS-HUMAN [human] — **With that same row, no inode can be allocated, and §2 gives no answer.**
  `allocate` has the same bare read (`crates/core/src/inode_alloc.rs:210`). Probe: plain redb answers
  `Ok(1)` and repairs the counter; the refusing store errors on every call, so every new-object write
  fails until someone repairs the key by hand. The undecodable branch replaces the counter under a
  compare-and-set on its exact bytes, and a refused read has no bytes. Someone must choose: fail
  closed, or claim ids by `require_absent` alone without touching the counter.
  `BucketPin::read_name` has the same gap for an oversized bucket marker
  (`crates/core/src/metadata.rs:246`): plain redb pins the raw bytes, the refusing store errors.

- NEEDS-HUMAN [impl] — **An Abort reports a settled fence as in doubt.** After a fence commit of
  unknown outcome, `fence_rounds` re-reads the session with a raw `get`
  (`crates/core/src/multipart/abort.rs:547`). Probe: `abort_session`, commit outcome unknown with
  `may_still_commit: false`, session then oversized. Plain redb answers
  `AbortError::Stopped { cause: Record }`, class `Terminal`. The refusing store answers
  `AbortError::InDoubt { cause: Store }`, class `Indeterminate`. This is more than the `Stop::Record`
  / `Stop::Store` relabelling §5 allows for: it changes whether the fence is reported as possibly
  landed. The patch converted the same settling read for Create (`read_own` in `multipart/create.rs`)
  and tested it. `crates/core/src/multipart/expire.rs:344` has the same shape (read, not run).

- NEEDS-HUMAN [impl] — **A Complete's release reports `FenceState::Unknown` where it reported
  `Gone`.** Probe: `fence_complete` whose session becomes oversized after the fence lands and whose
  named part disappears, so the release conflicts. Plain redb reaches `moved` and answers
  `Gone { epoch: 1 }` (`crates/core/src/multipart/complete.rs:1477`). The refusing store takes the
  failed-read arm and answers `Unknown { epoch: 1 }` (`complete.rs:1420-1425`). A refusal does show
  the session is no longer the fence's bytes, so `Gone` is still known.

- NEEDS-HUMAN [impl] — **Presence-only reads were converted in some places and missed in others.**
  `obligation_key_free` (`crates/core/src/multipart/commit.rs:834`) and `session_gone`
  (`commit.rs:855`) ask only whether a key exists. An oversized record there should answer
  `Stop::ObligationKeyTaken` and `RecordError::SessionRecordMissing`; it now answers `Stop::Store`.
  The patch converted the matching obligation-key read in `lost`
  (`crates/core/src/multipart/abort.rs:606-607`). From reading the code, not run.

- NEEDS-HUMAN [impl] — **One converted read has no test.** The own-commit proof's second part read
  (`crates/core/src/multipart/commit.rs:1061`) runs only for a first upload, where the part key was
  required absent. Reverting it to the old `doubt.read(..)` with `decode_part_record` leaves all 38
  new tests and the whole `wyrd-core` suite green. The only settle case re-uploads over an existing
  part (`crates/core/tests/oversized_value_readers.rs:1012`). The diff-coverage log lists
  `commit.rs:1035-1036` and `:1061-1062` as missed for the same reason. A first-upload case would
  cover them.

## Gate evidence

- **C4-verify "unverifiable" is not a defect.** I built the red leg the brief asks for: type and
  constant present, `crates/core/src` reverted, test kept. 18 of the 19 wrapper legs fail, covering
  (a)-(d), and all 19 plain-redb legs pass. With the fix, 38 of 38 pass. The tests call the production
  functions, not copies. The one wrapper leg green before the fix is
  `an_oversized_root_under_a_name_that_holds_is_reported`; it pins a default and proves no change.
- **The T4-batch-review blocker is correct about the test, but narrow.** Writing a zero timestamp into
  every orphan mark leaves all 38 new tests green, because
  `crates/core/tests/oversized_value_readers.rs:895` only counts keys. Three existing `wyrd-core` unit
  tests do catch that mutant, so the marks themselves are not unprotected.

## Attempted and not refuted

- Page merging: order, duplicates, an oversized row as cursor, the limit, keys outside the prefix.
- The startup walk across a page boundary, and the lease sweep's reclaim beside a skipped row.
- A `get` refusal that names a different key passes through as the store's own error.
- Named reads restart when the name moved and otherwise return the store's error unchanged, as §3 asks.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/tests/oversized_value_readers.rs:895`: The new oversized-gate unlink test asserts only that 900 `orphan:` keys exist. It still passes if those marks name the wrong chunks, fragment indices, or D servers, or carry incorrect timestamps, so it does not establish that every removed fragment has its correct retirement mark. Compare the complete key/value set for chunks 1–100, fragment indices 0–8 and their placements, with each value equal to the decimal encoding of `T0`. The existing exact-set assertion at `crates/core/src/metadata/retirement/tests.rs:698` provides a reusable pattern. This confirms the finding in the frozen T4 batch-review log.

No additional introduced correctness bugs or actionable reuse, simplification, or efficiency findings identified. Validation relied on the supplied frozen gate evidence: CI and all 38 reader tests passed; no builds were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and chunk-map integrity, commit atomicity, pending leases and orphan-ledger safety; boundaries: gateway/core ↔ zonal metadata and metadata ↔ maintenance/GC (§14.1–§14.2).

- NEEDS-HUMAN [impl] — `crates/core/tests/oversized_value_readers.rs:895`: the oversized retirement-gate test asserts only that 900 orphan keys exist. It can pass with incorrect fragment identities or stale mark timestamps, so it does not establish complete retirement coverage or the reader-safe grace required by §14.5 **Premature GC** and §14.6–§14.7. Assert the exact expected fragment-key set and each mark's `T0` timestamp for both oversized gate records on both stores. This is the same test gap already recorded in the frozen `T4-batch-review` evidence, with its reclamation-safety consequence identified here.
- Minor hardening — `crates/traits/src/lib.rs:352`: derived `Debug` includes every key and full value in `ValueCeilingExceeded.admissible` (`crates/traits/src/lib.rs:360`), although `Display` emits only a refusal summary. This exposes unrelated metadata through diagnostic formatting (§14.1 **Metadata / namespace**, §14.4 **Information disclosure**). Use a summary-only `Debug` implementation and assert that a sentinel admissible value is absent from its output. No shipped backend raises this error yet, so this is a latent diagnostic exposure, not an observed production leak.

No other weakening identified: refused records remain occupied or unreadable, bucket fences still block writes, name checks remain enforced, and typed resolver faults leave GC's reference set incomplete rather than permitting reclamation. No dependency, TLS, authorization or clock-source changes appear in the diff.

Reading review only; no build or tests run. Frozen evidence reports CI passing and the red leg unverifiable because the new error symbols are absent before the patch. This report is advisory and does not determine acceptance.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 6 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The retirement regression at the oversized gate only counts 900 \`orphan:\` keys, so wrong fragment identities, placements or \`T0\` timestamps would still pass; this keeps the gating T4 batch review red. | crates/core/tests/oversized\_value\_readers.rs:895 | T4 batched multi-pass rubric review \(gating\); also T5 Judgment, advisory code-review, advisory security-review |
| IMPL | P1 | An oversized \`meta:next\_inode\` still stops gateway startup: \`seed\_floor\` reads it with a bare \`?\`, and \`Gateway::recover\` and \`serve\_s3\` propagate the error. | crates/core/src/inode\_alloc.rs:373 | advisory adversary \(also reviewer C5\) |
| HUMAN | P1 | With a refused \`meta:next\_inode\`, every \`allocate\` fails, and the CAS repair cannot be made without the bytes; someone must choose between failing closed, claiming ids by \`require\_absent\` alone \(a write-side change the brief excludes\), or an explicitly tracked deferral. \`BucketPin\` and rename exact-bytes commits have the same gap. | crates/core/src/inode\_alloc.rs:210 | reviewer C5 Causal adequacy; advisory adversary; build-notes §5 NEEDS-HUMAN |
| IMPL | P2 | After a fence commit of unknown outcome, Abort's \`fence\_rounds\` re-reads the session with a raw \`get\`, so a refused session gives \`InDoubt\`/Indeterminate where plain redb gives \`Stopped\{Record\}\`/Terminal; \`expire.rs:344\` has the same shape. | crates/core/src/multipart/abort.rs:547 | advisory adversary |
| IMPL | P2 | When a Complete's release conflicts on a refused session, it reports \`FenceState::Unknown\` where plain redb reports \`Gone\`. | crates/core/src/multipart/complete.rs:1420 | advisory adversary |
| IMPL | P2 | The presence-only reads \`obligation\_key\_free\` and \`session\_gone\` were not converted, so an oversized record now answers \`Stop::Store\` instead of \`ObligationKeyTaken\` / \`SessionRecordMissing\`, while the matching read in \`lost\` was converted. | crates/core/src/multipart/commit.rs:834 | advisory adversary |
| IMPL | P2 | The derived \`Debug\` on \`ValueCeilingExceeded\` prints every admissible row's key and full value, although \`Display\` prints only a summary. | crates/traits/src/lib.rs:352 | advisory security-review |
| HUMAN | P2 | Size backstop: the patch touches 16 production files against a threshold of 15, with a recommendation to answer \`iterate-plan\` and split rather than \`iterate-do\`. | — | size backstop |
| IMPL | P3 | The own-commit proof's converted first-upload part read has no test: reverting it leaves all 38 new tests and the \`wyrd-core\` suite green, and diff coverage marks \`commit.rs:1035-1036\` and \`:1061-1062\` as missed. | crates/core/src/multipart/commit.rs:1061 | advisory adversary |
| IMPL | P3 | The C4 per-fix red-&gt;green gate is unverifiable because the red leg cannot compile without the net-new type. | — | C4 per-fix red-&gt;green \(C4-verify\) |

Proposed follow-up issues (IMPL P3):

* Add a first-upload settle case covering commit.rs:1035/1061 oversized part reads
* Let C4-verify accept a hand-captured red leg for net-new-type slices

Notes: The criterion holds: all 38 two-store tests pass, \(a\)-\(d\) are independently red on the wrapper and green after the fix, and \`cargo xtask ci\` is green. The gating failure is the retirement-test fidelity gap, reported identically by T4, T5 and two advisory reviewers and merged here into one finding. The multipart classification drifts \(Abort, Complete, the presence-only reads\) are not live until the sibling that makes stores refuse lands. The builder disclosed most of them in the build-notes §5 'stops on both' table, but the adversary shows they contradict the patch's own 'refused is not the bytes' rule. Build-notes also flags \`wyrd-server\` presence-only and exact-bytes reads that no named sibling owns; no reviewer raised them, but they need an owner before stores begin to refuse. The inode-counter decision \(seed\_floor vs allocate\) should be settled together: if the human chooses a scoped deferral, the seed\_floor fix may be folded into that decision.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Decide how refusal of `meta:next_inode` is contained within the no-write-change scope, or explicitly track the exception—both recovery and allocation still fail on this one row, and refused bytes cannot supply the existing CAS precondition (`crates/core/src/inode_alloc.rs:210`, `crates/core/src/inode_alloc.rs:373`, `crates/server/src/lib.rs:229`, `reviewer-counter-probe.log:19`).
- [ ] T5 Judgment — Make the retirement regression establish that every intended fragment has the correct mark—900 arbitrary keys or incorrect timestamps satisfy its current count-only assertion (`crates/core/tests/oversized_value_readers.rs:895`, `AGENTS.md:190`).
- [ ] Validation — fitness-to-purpose — Accept this as a preparatory reader change and confirm the sibling rollout sequence—the refusing-store evidence is a test wrapper, and no shipped backend yet raises the new error, so end-to-end production containment remains unexercised (`brief.md:28`, `brief.md:39`, `crates/traits/src/lib.rs:350`).
- [ ] **An oversized `meta:next_inode` still stops gateway startup.** `seed_floor` reads the counter with a bare `?` (`crates/core/src/inode_alloc.rs:373`). `Gateway::recover` returns that error (`crates/server/src/lib.rs:229`) and `serve_s3` propagates it (`crates/server/src/cli/s3_role.rs:458`). Probe: a store holding only that key with a 100,001-byte value, then `seed_floor(&store, 7)`. Plain redb answers `Ok(())`; the refusing store answers `Err(ValueCeilingExceeded)`. An undecodable counter is attributed and survived today, and the `recover` doc promises startup is total over a counter it cannot read (`crates/server/src/lib.rs:215-219`). The patch edits this file (`is_free`) but not this read, and no test covers it. `seed_floor` already has an arm that warns and lets the gateway start (`inode_alloc.rs:388-399`), so a refused counter could be attributed and take it.
- [ ] **With that same row, no inode can be allocated, and §2 gives no answer.** `allocate` has the same bare read (`crates/core/src/inode_alloc.rs:210`). Probe: plain redb answers `Ok(1)` and repairs the counter; the refusing store errors on every call, so every new-object write fails until someone repairs the key by hand. The undecodable branch replaces the counter under a compare-and-set on its exact bytes, and a refused read has no bytes. Someone must choose: fail closed, or claim ids by `require_absent` alone without touching the counter. `BucketPin::read_name` has the same gap for an oversized bucket marker (`crates/core/src/metadata.rs:246`): plain redb pins the raw bytes, the refusing store errors.
- [ ] **An Abort reports a settled fence as in doubt.** After a fence commit of unknown outcome, `fence_rounds` re-reads the session with a raw `get` (`crates/core/src/multipart/abort.rs:547`). Probe: `abort_session`, commit outcome unknown with `may_still_commit: false`, session then oversized. Plain redb answers `AbortError::Stopped { cause: Record }`, class `Terminal`. The refusing store answers `AbortError::InDoubt { cause: Store }`, class `Indeterminate`. This is more than the `Stop::Record` / `Stop::Store` relabelling §5 allows for: it changes whether the fence is reported as possibly landed. The patch converted the same settling read for Create (`read_own` in `multipart/create.rs`) and tested it. `crates/core/src/multipart/expire.rs:344` has the same shape (read, not run).
- [ ] **A Complete's release reports `FenceState::Unknown` where it reported `Gone`.** Probe: `fence_complete` whose session becomes oversized after the fence lands and whose named part disappears, so the release conflicts. Plain redb reaches `moved` and answers `Gone { epoch: 1 }` (`crates/core/src/multipart/complete.rs:1477`). The refusing store takes the failed-read arm and answers `Unknown { epoch: 1 }` (`complete.rs:1420-1425`). A refusal does show the session is no longer the fence's bytes, so `Gone` is still known.
- [ ] **Presence-only reads were converted in some places and missed in others.** `obligation_key_free` (`crates/core/src/multipart/commit.rs:834`) and `session_gone` (`commit.rs:855`) ask only whether a key exists. An oversized record there should answer `Stop::ObligationKeyTaken` and `RecordError::SessionRecordMissing`; it now answers `Stop::Store`. The patch converted the matching obligation-key read in `lost` (`crates/core/src/multipart/abort.rs:606-607`). From reading the code, not run.
- [ ] **One converted read has no test.** The own-commit proof's second part read (`crates/core/src/multipart/commit.rs:1061`) runs only for a first upload, where the part key was required absent. Reverting it to the old `doubt.read(..)` with `decode_part_record` leaves all 38 new tests and the whole `wyrd-core` suite green. The only settle case re-uploads over an existing part (`crates/core/tests/oversized_value_readers.rs:1012`). The diff-coverage log lists `commit.rs:1035-1036` and `:1061-1062` as missed for the same reason. A first-upload case would cover them.
- [ ] `crates/core/tests/oversized_value_readers.rs:895`: The new oversized-gate unlink test asserts only that 900 `orphan:` keys exist. It still passes if those marks name the wrong chunks, fragment indices, or D servers, or carry incorrect timestamps, so it does not establish that every removed fragment has its correct retirement mark. Compare the complete key/value set for chunks 1–100, fragment indices 0–8 and their placements, with each value equal to the decimal encoding of `T0`. The existing exact-set assertion at `crates/core/src/metadata/retirement/tests.rs:698` provides a reusable pattern. This confirms the finding in the frozen T4 batch-review log.
- [ ] `crates/core/tests/oversized_value_readers.rs:895`: the oversized retirement-gate test asserts only that 900 orphan keys exist. It can pass with incorrect fragment identities or stale mark timestamps, so it does not establish complete retirement coverage or the reader-safe grace required by §14.5 **Premature GC** and §14.6–§14.7. Assert the exact expected fragment-key set and each mark's `T0` timestamp for both oversized gate records on both stores. This is the same test gap already recorded in the frozen `T4-batch-review` evidence, with its reclamation-safety consequence identified here.
- [ ] C4 per-fix red->green: this patch's test red pre-fix, green post-fix unverifiable —                why this slice has no isolable red (the cargo output is above).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1280/review-
- [ ] size backstop — this slice is behaving oversized: patch touches 16 production file(s), 2 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): The design is right: keep the `stored_value.rs` adapter and the readers already converted. Fix only the list below, in files the patch already touches. 1. Inode counter (human decision). An oversized `meta:next_inode` must not stop gateway startup. `seed_floor` (`crates/core/src/inode_alloc.rs:373`) names the refused counter on the audit seam, warns, and returns `Ok(())`, like its existing gave-up arm. The give-up path's own re-read (`witness.settle`) must not let the error escape either. `allocate` (`:210`) fails closed: it returns the store's typed error and writes nothing. Do not replace the counter without its compare-and-set, since two writers could then get the same id. Correct the doc comments that say an allocation never fails on a counter it cannot read. Add a two-store test: on the refusing store `seed_floor` is Ok and leaves the counter as it was, and `allocate` returns `ValueCeilingExceeded`; on plain redb both behave as today. 2. Bucket records (human decision). `BucketPin` marker and creation reads, and `rename`, keep returning the store's error (fail closed, limited to that bucket or that rename). No change needed. 3. Blocking test gap, `crates/core/tests/oversized_value_readers.rs:895`. Replace the count of 900 `orphan:` keys with the exact expected key/value set: chunks 1-100, fragments 0-8, their placements, and each value the `T0` mark. The exact-set assertion at `crates/core/src/metadata/retirement/tests.rs:698` is a pattern to reuse. Keep the absence checks. 4. Add a first-upload settle case that covers the second part read at `crates/core/src/multipart/commit.rs:1061`. It must go red when that read is reverted. 5. `ValueCeilingExceeded`'s derived `Debug` prints every admissible row's full value. Print a summary instead, and test that a sentinel value does not appear. Out of scope for this round: the multipart classification differences (`abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`) and the `wyrd-server` reads. They go to a follow-up issue that must land before #1282. Do not convert more readers; list any new one in `build-notes.md`.
- By / date: Eduard Ralph / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
- Follow-up issue, must land before #1282: readers no slice owns that treat a refused value differently from an undecodable one. Multipart: `abort.rs:547`, `expire.rs:344`, `complete.rs:1420`, `commit.rs:834`, `:855`. `wyrd-server` presence-only reads listed in the build-notes §5 audit, including `lib.rs:488`, which every object read in a bucket makes first.
