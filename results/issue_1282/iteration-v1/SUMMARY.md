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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.4% — 368 of 374 instrumentable changed lines executed (floor 80%); 374 of 796 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.85s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1282’s 100,000-byte metadata read ceiling: the production regression is verified, but two shared-conformance test defects need builder revision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The inclusive boundary, healthy-row preservation and backend obligations are measurable, with reader changes and a page byte budget explicitly excluded (`brief.md:7`, `brief.md:36`; `crates/traits/src/lib.rs:1499`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining its new test reproduced four oversized-read failures; the exact-ceiling control passed (`reviewer-red.log:107`; `crates/metadata-redb/tests/value_ceiling.rs:78`). |
| C3 Change | PASS | The production changes address retention at the store boundary and preserve cap/cursor semantics; the living architecture describes the changed contract (`crates/traits/src/lib.rs:664`, `crates/metadata-redb/src/lib.rs:211`, `docs/design/architecture/05-building-block-view.md:268`). |
| C4 Verification (red→green) | PASS | Restoring the fix passed 5/5 regressions; all four native feature lint checks and live FDB conformance passed; full CI is supported by its frozen successful log, with the local snapshot caveat below (`reviewer-green.log:16`, `reviewer-fdb-live.log:30`, `gate-logs/C4-ci.log:6514`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Correct the conformance assertions before treating them as backend obligations — they reject legal unordered scans and short pages; three independent counterchecks reproduce the two defects (`crates/metadata-conformance/src/lib.rs:1742`, `crates/metadata-conformance/src/lib.rs:1753`, `crates/metadata-conformance/src/lib.rs:1841`; `reviewer-counterchecks.log:61`). |
| T1 Structure | PASS | Shared admission and row accounting keep the backend implementations aligned without reversing the trait dependency direction (`crates/traits/src/lib.rs:684`, `crates/traits/src/lib.rs:710`; `AGENTS.md:158`). |
| T2 Shape | PASS | Formatting, linting and repository structure checks passed on the changed code; the new test forbids unsafe code (`reviewer-ci.log:21`, `reviewer-fdb-crate.log:59`, `reviewer-tikv-crate.log:83`; `crates/metadata-redb/tests/value_ceiling.rs:10`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether simulation-only TiKV runtime evidence is sufficient for the stood-down fallback — no TiKV endpoint was configured, so native compilation does not establish live read refusal (`reviewer-environment.log:3`; `crates/metadata-tikv/tests/conformance.rs:27`; `brief.md:28`). |
| T4 Contribution | FAIL | The required review still has two confirmed, unresolved findings; its disposition is incomplete under the standing protocol, although contribution artifacts are legitimately deferred to publish (`gate-logs/T4-batch-review.log:13`; `AGENTS.md:221`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Scope and prior-art checks found no additional concern; adapted fallout tests still compare oversized bytes through preconditions or raw redb reads, preserving their original evidence (`crates/core/src/metadata/placement_move.rs:45`, `crates/metadata-redb/tests/redb_v4_compat.rs:272`; `reviewer-prior-art.json:3`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Ratify the per-value ceiling for alpha and disposition the page-byte-budget follow-up and skipped `draining_servers` rows — this change does not establish a total page-memory budget (`brief.md:167`; `crates/traits/src/lib.rs:1520`). |

Source citations under `crates/`, `docs/` and `AGENTS.md` refer to the supplied `$PDCA_TARGET`. The patch is applied coherently there; `git apply --reverse --check ../patch.diff` succeeded after the red→green run. No reviewed source was edited.

Two P2 findings account for the implementation verdict; both independently reproduce the frozen batch review’s findings.

1. **Unordered scans must remain conforming.** At `crates/metadata-conformance/src/lib.rs:1742` and `:1841`, the new clauses compare the refusal’s admissible rows directly with an ascending sequence. The trait explicitly leaves `scan` order unspecified (`crates/traits/src/lib.rs:1585`). A wrapper that only reverses redb’s scan results preserves every key/value and still fails both clauses (`reviewer-counterchecks.log:33`, `:47`). Sort the scan results before comparison and add a conforming unordered-scan control; retain the strict order checks for `scan_page`.

2. **A page limit does not require the first page to contain the entire prefix.** At `crates/metadata-conformance/src/lib.rs:1752`, the clause ignores `next` and demands the oversized key and all healthy rows in the first page. The contract permits at most the requested bound, with continuation while more may remain (`crates/traits/src/lib.rs:1592`, `:1621`). A wrapper that returns one row per page with the correct cursor passes the existing pagination checks but fails at `:1753` (`reviewer-counterchecks.log:28`, `:44`). Walk the continuation for limits 4 and 5, validating each page and eventual completeness, and include a valid short-page control.

The independent counterchecks are isolated from the target source in `pdca-reviewer-1282-counterchecks/src/lib.rs`. Reproduce from this report’s directory with `cargo +1.96.0 test --offline --manifest-path pdca-reviewer-1282-counterchecks/Cargo.toml`: two controls pass and three assertions fail, exposing the two conformance defects.

Gate evidence has the following limits and dispositions:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-verify | PASS | Independently rerun with the production diff stashed and restored: 4 failures/1 pass before, 5 passes after (`reviewer-red.log:107`, `reviewer-green.log:16`); agrees with `gate-logs/C4-verify.log:56`. |
| C4-ci | PASS | Frozen full run ends with all checks passed (`gate-logs/C4-ci.log:6514`). The independent full run completed with two failed check entries caused by the target-copy gitlink omission (`reviewer-ci.log:6014`); it is not an independently green full CI run. |
| C4-diff-cov | PASS | The supplied log records 368/374 instrumentable changed lines executed, 98.4%; 422 changed production lines were unscored (`gate-logs/C4-diff-cov.log:2945`). The instance-scoped wrapper is not among the inputs, so this measurement was read, not recomputed. |
| C5-mutants | N/A | Scheduled for the settled round, currently pending; no mutant-survival result is claimed (`check-gates.json:69`). |
| T4-batch-review | FAIL | Both reported defects were grounded in target source and reproduced independently; this is not a host failure (`gate-logs/T4-batch-review.log:13`, `reviewer-counterchecks.log:61`). |
| T4-contribution | N/A | PR/commit contribution artifacts are drafted after Check; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both native TiKV feature lint commands independently passed, including server selection arms (`reviewer-tikv-crate.log:83`, `reviewer-tikv-server.log:71`), agreeing with the frozen log. |

The independent reader regressions passed: 72 core cases and 123 custodian cases, including their plain-redb legs (`reviewer-ci.log:1689`, `:2541`). All three madsim conformance drivers passed (`reviewer-ci.log:5819`), and the remaining DST suite completed without a test failure.

The local full-CI limitation belongs to the disposable target, not this patch. Its index and base commit both omit `.github/advisory-db`, and the patch changes neither that path nor `.gitmodules` (`reviewer-environment.log:6`). Consequently `the_index_pins_the_rustsec_database_as_a_declared_submodule` fails and the advisory audit cannot prepare its pinned database (`reviewer-ci.log:5280`, `:5299`; `xtask/tests/advisory_db.rs:65`). The frozen full CI log supplies the successful audit evidence; no replacement pin or tool shim was introduced.

Native external dependencies were exercised beyond the supplied gates: FDB crate and server feature lint checks passed (`reviewer-fdb-crate.log:59`, `reviewer-fdb-server.log:106`), `libfdb_c.so` loaded, and the configured live FoundationDB cluster passed `cargo test --offline --locked -p wyrd-metadata-fdb --features fdb --test conformance trait_contract_against_fdb -- --exact --nocapture` (`reviewer-fdb-live.log:30`). That driver invokes both shared runners (`crates/metadata-fdb/tests/conformance.rs:136`, `:155`). TiKV remains the runtime evidence gap: set `WYRD_TIKV_PD_ENDPOINTS` to a test cluster and run `cargo test -p wyrd-metadata-tikv --features tikv --test conformance trait_contract_against_tikv -- --exact --nocapture` if live evidence is required at sign-off.

Prior-art review ran by all 22 affected file paths against history at the supplied base, and checked actual changed-file lists for all 28 closed, unmerged PRs (`reviewer-prior-art.json:3`). The only rejected-work path overlaps were [PR #647](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), closed because the segmented-map change needed splitting, and [PR #336](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816), withdrawn as a duplicate of ADR-0035. Neither rejects this store-level ceiling; their recorded dispositions are preserved in `reviewer-prior-art.json:524`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1282 (advisory)

Two findings stand. I built the server binary on the pre-fix base and with `patch.diff` applied, in a scratch clone, and ran both.

## Findings

- NEEDS-HUMAN [human] — **`wyrd put` can now acknowledge an object that can never be read back.** The change is at `crates/metadata-redb/src/lib.rs:211`; the unbounded writer is at `crates/server/src/cli/put_get.rs:44-49`.
  - **Cause:** `wyrd put` takes any `--chunk-size` and has no size limit. It goes through `write::write_new_object` (`crates/core/src/write.rs:553`), which writes one flat `inode:` record however many chunks there are. Only the gateway calls `admit_single_put` (`crates/server/src/lib.rs:316`, `:677`). redb still accepts the oversized write, and after this patch refuses to read it. The record is valid, not corrupt or hostile.
  - **Default flags:** `wyrd put` of an 800 MiB file prints `put ok … chunks=800` and exits 0. `wyrd get` then exits 1: `metadata read met 1 value(s) over the 100000-byte value ceiling … (first: inode:1, 105664 bytes)`. The base binary reads the same store back byte for byte.
  - **Small file:** a 1 MiB file with `--chunk-size 1024` fails the same way (132,158 bytes). On the base binary, put then get round-trips.
  - **Effect beyond that object:** I ran both custodians on one store holding a 182,334-byte root. The base one raised no warning. The patched one logged `unresolvable-chunk-map` for `inode:1`, and `marked reclamation stays stopped until the lap certifies`. An incomplete reference set also blocks all GC (`crates/custodian/src/gc.rs:1550-1555`, `:2742`). So one ordinary large `wyrd put` stops reclamation for the whole store.
  - **Unwarranted claim:** the envelope prose this patch rewrites still says the metadata model in `core` "writes small records and stays far inside" the limits (`crates/traits/src/lib.rs:1562-1563`). The brief treats an over-ceiling row as "corrupt or hostile". Neither holds for this path.
  - **Decision needed:** the brief puts write-side changes to a shipped store out of scope and does not mention this writer. Options: apply `max_single_put_bytes` in `write_new_object` or the CLI before this merges; or accept the gap for alpha with a tracked issue and corrected prose. I found no deferral marker for it in `write.rs`, `cli/store.rs` or `cli/put_get.rs`.

- NEEDS-HUMAN [impl] — **The new shared clause fails a store the contract allows** (`crates/metadata-conformance/src/lib.rs:1751-1759`). This confirms T4's first blocking finding.
  - **Problem:** at `limit` 4 and 5 the clause requires one `scan_page` call to return the oversized row and all three healthy rows. The same file says a page need not be full: "a short page carrying a cursor is conforming", and asserting otherwise "would fail a conforming store" (`:1213-1216`).
  - **Failing case:** redb behind a wrapper that caps each page at 2 rows. It passes `contract_scan_page_orders_by_raw_bytes`, `_cursor_is_exclusive`, `_limit_bounds_the_page` and `_no_skip_for_stable_keys`. It fails the new clause with `expected: [a, c, d] got: [a]`, although its cursor is correct.
  - **Fix:** use `assert_walk_past` at limits 4 and 5, as the next line already does at 2. Brief §3 step 3 words this as one page carrying A, B and C, so record the departure in `build-notes.md`.

## Gate adjudication

- **T4's second blocking finding is not warranted** (`crates/metadata-conformance/src/lib.rs:1742`, and `:1841` in the cap clause). It says `scan` order is unspecified, so the refusal's rows must be sorted before comparing. The clause compares `ValueCeilingExceeded::admissible`, which is documented as "in key order" for a `scan` as well (`crates/traits/src/lib.rs:362-363`). Where the clause compares a plain `scan` result it does sort (`:1687-1688`, `:1788-1789`). Reject it with that reason.

## Attempted and not refuted

- **Red→green** (`crates/metadata-redb/tests/value_ceiling.rs:75-141`): I re-ran it. With the patch, 5 of 5 pass. With only `crates/metadata-redb/src/lib.rs` reverted, 4 of 5 fail, each because the read returned the value, which matches `gate-logs/C4-verify.log`. They drive the real `RedbMetadataStore`. The fifth is the exact-ceiling boundary and is rightly green on both sides.
- **Simulated stores:** the redb, sim-TiKV and sim-FDB conformance tests all ran and passed in `gate-logs/C4-ci.log`, and each calls both runners (`crates/dst/tests/conformance.rs:35-80`).
- **sim-FDB write refusal** (`crates/dst/tests/support/mod.rs:838-850`): it returns before the resolver and the nemesis and draws no randomness. Checking preconditions first matches the real driver (`crates/metadata-fdb/src/lib.rs:1499-1514`).
- **Cap precedence and cursors:** redb, TiKV and FDB all count oversized rows towards both the cap and the page, and check the cap before raising the refusal. I found no input that skips a healthy row.
- **FDB feature build:** no Check row compiles it, so I ran clippy with `-D warnings` on `wyrd-metadata-fdb --features fdb` and `wyrd-server --features fdb,etcd`, both with `--tests`. Both are clean. The live FDB and TiKV legs remain unrun, as the brief states.
- **C5 mutants:** still pending in `check-gates.json`. I ran no sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/metadata-conformance/src/lib.rs:1752`: The new shared clause rejects legal short, non-terminal pages. With limit 4 or 5, a backend may return only `ceiling:a` with `next = Some(ceiling:a)`; the assertion at line 1753 fails before following that cursor. A page containing A and the oversized K also fails the subsequent whole-population comparison, although B and C remain reachable. The contract only imposes an upper bound (`crates/traits/src/lib.rs:1592`, `crates/traits/src/lib.rs:1621`), and the existing short-page regression explicitly preserves this freedom (`crates/metadata-conformance/tests/scan_page_demonstrated_red.rs:306`). Validate these limits through the existing `assert_walk_past` helper and add a ceiling-aware short-paging test double, so conforming backends remain accepted.

The frozen T4 gate's separate scan-order finding is not supported: `ValueCeilingExceeded::admissible` explicitly requires key order for both scan operations (`crates/traits/src/lib.rs:362`). The comparisons at `crates/metadata-conformance/src/lib.rs:1742` and `crates/metadata-conformance/src/lib.rs:1841` enforce that existing requirement; sorting before comparison would weaken it.

No additional correctness, reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no gates were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and referenced fragments; boundaries: zonal metadata (L4) → core readers and custodian (L4).

- Threat-model currency — `crates/traits/src/lib.rs:1499` adds a backend-independent defence against oversized metadata values, documented in `docs/design/architecture/05-building-block-view.md:268`, but absent from **§14.4 Denial of service, §14.5 storage attack catalog and §14.7 threat → test map** (`docs/design/architecture/14-threat-model.md:90`, `:113`, `:141`). Record the 100,000-byte read ceiling, refusal with healthy rows and continuation preserved, and its provisional owner #674. Link the existing abuse coverage at `crates/metadata-conformance/src/lib.rs:1711` and `:1809`. Preserve the stated limits: backend receipt/page reads and aggregate page bytes are not bounded by this mitigation. This is a documentation finding; the tests exist.

No implementation weakening found. The patch strengthens value-size checks while preserving scan-cap accounting, consistent reads and fail-closed GC protection. The §14.7 premature-GC assertions still check fragment survival through reader grace (`crates/dst/tests/custodian.rs:9912`); updated fixtures still compare refused values byte-for-byte (`crates/custodian/tests/vacated_mark_settlement.rs:666`). Error formatting omits stored values (`crates/traits/src/lib.rs:373`). No dependency, workflow, authentication or transport changes appear in the diff.

Read-only review; no builds or tests run. Frozen `C4-ci` evidence records passing conformance, oversized-reader and GC-grace tests; `C4-verify` records four tests failing before the fix and all five passing afterward. Live backend execution is not established by this evidence. The separate failed `T4-batch-review` gate remains the gate's determination.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 1 AI-decided DESIGN P2/P3 to build; gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched multi-pass rubric review is a red gating gate with 2 unchecked blocking findings: the short-page assertion at lib.rs:1753 and the scan-order comparison at lib.rs:1742. | crates/metadata-conformance/src/lib.rs:1742 | T4 batched multi-pass rubric review \(gate\) |
| HUMAN | P0 | A plain \`wyrd put\` \(any file over about 800 MiB at default chunk size, or a small file with a small --chunk-size\) now writes an inode record redb accepts but refuses to read. The object is acknowledged yet unreadable, and the custodian halts reclamation store-wide. | crates/server/src/cli/put\_get.rs:44-49 | advisory adversary |
| IMPL | P1 | The new run\_all value-ceiling clause requires a single scan\_page call at limit 4 or 5 to return K and all of A, B and C, so it rejects conforming stores that return short pages with a correct continuation cursor. | crates/metadata-conformance/src/lib.rs:1752-1753 | reviewer C5 + T4 batch review + advisory adversary + advisory code review |
| DESIGN | P2 | T4 \(and the reviewer\) say the clauses compare scan-refusal admissible rows against an ascending sequence although scan order is unspecified; both advisories dispute this, because ValueCeilingExceeded::admissible is documented as key-ordered. | crates/metadata-conformance/src/lib.rs:1742 | T4 batch review + reviewer C5 \(disputed by advisory adversary and advisory code review\) |
| IMPL | P3 | Live TiKV runtime evidence is missing: no TiKV cluster ran the read-refusal clause, only sim-TiKV and native compile/lint. | crates/metadata-tikv/tests/conformance.rs:27 | reviewer T3 Runtime |
| IMPL | P3 | The threat model's §14.4, §14.5 and §14.7 do not record the new 100,000-byte read ceiling, its stated limits, or its conformance coverage. | docs/design/architecture/14-threat-model.md:90 | advisory security review |

AI-decided (DESIGN P2/P3):

* T4 \(and the reviewer\) say the clauses compare scan-refusal admissible rows against an ascending sequence although scan order is unspecified; both advisories dispute this, because ValueCeilingExceeded::admissible is documented as key-ordered. → Keep the key-order obligation on ValueCeilingExceeded::admissible and record-reject the finding in review-rejected.md, citing traits/src/lib.rs:362-363. Stores already hold their rows in key order, and sorting before comparing would weaken a documented guarantee; the same applies at :1841.

Proposed follow-up issues (IMPL P3):

* Run live TiKV conformance \(trait\_contract\_against\_tikv\) for the metadata value ceiling
* Record the metadata read value ceiling in the threat model §14.4/§14.5/§14.7

Notes: Criteria \(a\)–\(e\) are met by the gates and reviewers. ci is green, red→green holds, all three madsim drivers pass, all four feature clippy commands pass, and the reviewer also ran live FDB conformance successfully. The open problems are the conformance clause rejecting legal short pages and the adversary's \`wyrd put\` finding, which shows the brief's premise that over-ceiling rows are only corrupt or hostile is false; that one needs a human scope decision before merge. The four \[human\] §6 items about definite refusal, feature-build evidence, the cap-precedence falsifier and simulator write scope appear to be earlier plan-review objections that the current brief already resolves \(§3 step 4, criterion \(e\), the run\_all\_cap\_scoped clause, §2's per-sim split\). They should be ticked rather than reworked. The reviewer's independent full ci failed only because the target copy omits the advisory-db gitlink, which is not a patch issue. The validation row's asks \(ratify the ceiling, file the scan\_page byte-budget follow-up, decide on draining\_servers\) are already in the brief's sign-off list. The patch also deliberately requires write refusals to classify as Terminal, which is stricter than the brief; that choice looks defensible.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Correct the conformance assertions before treating them as backend obligations — they reject legal unordered scans and short pages; three independent counterchecks reproduce the two defects (`crates/metadata-conformance/src/lib.rs:1742`, `crates/metadata-conformance/src/lib.rs:1753`, `crates/metadata-conformance/src/lib.rs:1841`; `reviewer-counterchecks.log:61`).
- [ ] T3 Runtime — Decide whether simulation-only TiKV runtime evidence is sufficient for the stood-down fallback — no TiKV endpoint was configured, so native compilation does not establish live read refusal (`reviewer-environment.log:3`; `crates/metadata-tikv/tests/conformance.rs:27`; `brief.md:28`).
- [ ] Validation — fitness-to-purpose — Ratify the per-value ceiling for alpha and disposition the page-byte-budget follow-up and skipped `draining_servers` rows — this change does not establish a total page-memory budget (`brief.md:167`; `crates/traits/src/lib.rs:1520`).
- [ ] **`wyrd put` can now acknowledge an object that can never be read back.** The change is at `crates/metadata-redb/src/lib.rs:211`; the unbounded writer is at `crates/server/src/cli/put_get.rs:44-49`.
- [ ] **The new shared clause fails a store the contract allows** (`crates/metadata-conformance/src/lib.rs:1751-1759`). This confirms T4's first blocking finding.
- [ ] `crates/metadata-conformance/src/lib.rs:1752`: The new shared clause rejects legal short, non-terminal pages. With limit 4 or 5, a backend may return only `ceiling:a` with `next = Some(ceiling:a)`; the assertion at line 1753 fails before following that cursor. A page containing A and the oversized K also fails the subsequent whole-population comparison, although B and C remain reachable. The contract only imposes an upper bound (`crates/traits/src/lib.rs:1592`, `crates/traits/src/lib.rs:1621`), and the existing short-page regression explicitly preserves this freedom (`crates/metadata-conformance/tests/scan_page_demonstrated_red.rs:306`). Validate these limits through the existing `assert_walk_past` helper and add a ceiling-aware short-paging test double, so conforming backends remain accepted.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-
- [ ] **Repeated commit errors do not establish the promised definite refusal.** `brief.md:90-92` permits two `Err` results plus reads showing K absent to satisfy the write-refusal branch. But `crates/traits/src/lib.rs:240-246` explicitly says absence cannot settle `CommitUnknownResult { may_still_commit: true }`; the simulated FDB model actually retains such in-flight batches (`crates/dst/tests/support/mod.rs:861-868`). Both attempts can remain unresolved while those reads pass. Revise §3 to reject unresolved commit outcomes as evidence of write refusal and require an identifiable definite size rejection for that branch; include this distinction in the demonstrated-red case.
- [ ] **The named gate does not ensure the real adapters compile.** `brief.md:18-20` says FDB/TiKV code is built here, but success only requires `cargo xtask ci` (`brief.md:14`). The default command skips their implementation bodies: `xtask/src/main.rs:1698-1708` enables feature checks only through separate `WYRD_TIKV_TOOLCHAIN` and `WYRD_FDB_TOOLCHAIN` flags, and `xtask/src/lib.rs:43-47` explicitly warns that type errors in those bodies pass the default gate. Specify the feature-enabled checks and their execution environment as acceptance evidence, or explicitly leave their compilation unverified; cluster-gated runtime tests and simulator runs do not establish this.
- [ ] **The new scan-cap precedence rule lacks a planned falsifier.** `brief.md:59` requires oversized rows to count toward the cap and `ScanCapExceeded` to outrank the value error, but §3 (`brief.md:81-93`) uses four keys through ordinary `run_all`, without lowering the cap. A store that counts only admissible rows can pass that scenario. Existing cap coverage uses small values (`crates/metadata-conformance/src/lib.rs:1273-1276`); lowered-cap cases have their own runner (`:1548-1569`). Add a mixed-size, lowered-cap acceptance case that distinguishes exactly-at-cap from over-cap and asserts the error precedence, using the existing cap-scoped runner where applicable.
- [ ] **The simulator option introduces an excluded write change and can evade TiKV read coverage.** Scope excludes “any write-side change” (`brief.md:31`), yet §2 allows either simulator to refuse on write (`brief.md:78-79`). Both currently apply values without a size check (`crates/dst/tests/support/mod.rs:214-221`, `:351`, `:836-838`). Choosing write refusal for sim-TiKV also bypasses the mixed-read assertions in §3, although the brief expressly says real TiKV accepts these values (`brief.md:71-74`); that conflicts with the model-fidelity requirement (`AGENTS.md:203`). Require sim-TiKV to exercise read refusal, and explicitly decide whether a new sim-FDB write limit belongs in this scope.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Correct the conformance assertions before treating them as backend obligations — they reject legal unordered scans and short pages; three independent counterchecks reproduce the two defects (`crates/metadata-conformance/src/lib.rs:1742`, `crates/metadata-conformance/src/lib.rs:1753`, `crates/metadata-conformance/src/lib.rs:1841`; `reviewer-counterchecks.log:61`).; T3 Runtime — Decide whether simulation-only TiKV runtime evidence is sufficient for the stood-down fallback — no TiKV endpoint was configured, so native compilation does not establish live read refusal (`reviewer-environment.log:3`; `crates/metadata-tikv/tests/conformance.rs:27`; `brief.md:28`).; **The new shared clause fails a store the contract allows** (`crates/metadata-conformance/src/lib.rs:1751-1759`). This confirms T4's first blocking finding.; `crates/metadata-conformance/src/lib.rs:1752`: The new shared clause rejects legal short, non-terminal pages. With limit 4 or 5, a backend may return only `ceiling:a` with `next = Some(ceiling:a)`; the assertion at line 1753 fails before following that cursor. A page containing A and the oversized K also fails the subsequent whole-population comparison, although B and C remain reachable. The contract only imposes an upper bound (`crates/traits/src/lib.rs:1592`, `crates/traits/src/lib.rs:1621`), and the existing short-page regression explicitly preserves this freedom (`crates/metadata-conformance/tests/scan_page_demonstrated_red.rs:306`). Validate these limits through the existing `assert_walk_past` helper and add a ceiling-aware short-paging test double, so conforming backends remain accepted.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1282/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-26

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
