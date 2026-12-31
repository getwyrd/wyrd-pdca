# Result — issue 1173 / listing-order-across-pages

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the validation tool passes a listing whose pages are out of order. It checks that keys
  ascend within one page (`Page::answering`, `crates/validate/src/s3/document.rs:299-311`), but never
  compares a page with the ones before it: `Pages::add` appends (`crates/validate/src/smoke/observe.rs:322`),
  and so do the client's own page-following calls (`crates/validate/src/s3/verbs.rs:321`, `:446`). So a
  listing that serves `[c, d]` and then `[a, b]` passes as long as every key appears once.
- Success criterion: a listing whose page starts with a key that sorts before the last key of an
  earlier page is a protocol error on that later page, found before the next page is asked for. A new
  test, `crates/validate/tests/s3_client_listing_order.rs`, answers from a scripted loopback endpoint, for
  `list_objects_v2` and `list_objects_v1`:
  (a) pages `[c, d]` then `[a, b]`: the call fails on page 2 with a detail naming both keys, and page 3 is
  never requested although page 2 says it exists;
  (b) the same with an empty page between the two;
  (c) order is by UTF-8 bytes: `Z` then `a` passes and `a` then `Z` fails;
  (d) a listing in order passes, and a key listed again at a page boundary (`[a, b]`, `[b, c]`) is not an
  order error: that stays the oracle's fact, as today;
  (e) a key listed again **out of order** (`[a, b]` then `[a]`) is an order error on page 2, as (a) is.
  A leg in `crates/validate/tests/smoke_loopback.rs` shows the same through the binary: a sweep listing
  whose second page sorts before its first ends in FAIL with class `protocol` on that listing's row,
  naming the order, and the next page is never asked for. A second leg shows (e) through the binary:
  `protocol`, where the base says `oracle`. The existing legs that expect `oracle` for a repeated or
  unknown key stay as they are: the repeated key there is the last key of the page before. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the order of keys between the pages of one listing, for both listing versions and for both
  ways the tool follows pages (the client's own calls and `smoke`'s page-by-page walk). A page that breaks
  the order is judged before its entries are compared with what the run wrote. **Decided at Plan:** this
  changes the class of one case, a repeated key that also goes backwards, from `oracle` to `protocol`. One
  page is judged that way already: `[a, b, a]` is refused for its order (`document.rs:303-312`), and only a
  repeat that keeps the order is left to the oracle. The issue asks for both ("a key that does not sort
  after it is `protocol`" and "a key listed again stays the oracle's fact, as it is today"), and they
  conflict only here. Docs in the same PR: the
  list of what ends a listing at a page, in `docs/design/architecture/05-building-block-view.md:346`. / out of scope: how
  a repeated key that keeps the order, an unknown key or a missing key is judged; the order within a page; the page limit; the opaque v2
  token.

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
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage 67.4% — 29 of 43 instrumentable changed lines executed (below the 80% floor); 43 of 81 changed lines were 
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 25 mutants tested in 11m: 21 caught, 4 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1173/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.88s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1173: reject S3 listings that go backwards across page boundaries, for both listing versions and the smoke walk, before requesting another page.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance cases distinguish backward order, empty intervening pages, UTF-8 ordering, and equal boundary duplicates for both clients; the classification change is explicitly scoped (`brief.md:10`, `brief.md:39`). |
| C2 Reproduction (red pre-fix) | PASS | Independent production-reverted runs reproduced four client failures, both smoke ordering failures, and the backward duplicate reported as `oracle`, establishing the claimed defect (`review-rerun.log:309`, `review-rerun.log:473`, `review-rerun.log:546`). |
| C3 Change | PASS | The change stays within the stated listing-order scope, adds only the designated new test file, and updates the living architecture description; no unrelated implementation change is required (`patch.diff:283`, `patch.diff:728`, `review-docs-lint.log:3`). |
| C4 Verification (red→green) | FAIL | The configured advisory coverage check still falls below its 80% floor at 29/43 lines (67.4%); red→green succeeds and including the modified smoke test target reaches 40/43 (93.0%), so the remaining failure concerns test selection (`gate-logs/C4-diff-cov.log:67`, `review-coverage-summary.log:13`). |
| C5 Causal adequacy | PASS | Retaining the last nonempty page's final key closes the demonstrated information gap; the regressions distinguish wrong ordering, equality, and lost history, and six viable mutations are caught; no capability-probe workaround was introduced (`patch.diff:42`, `patch.diff:558`, `review-mutants.log:5`). |
| T1 Structure | PASS | Both traversal paths use the existing shared page-validation boundary, so an invalid page cannot enter the aggregate or reach the smoke oracle first (`patch.diff:157`, `patch.diff:244`, `/home/eddie/wyrd/wyrd.pdca-wt/crates/validate/src/s3/verbs.rs:750`). |
| T2 Shape | PASS | The strict backward comparison preserves the specified equality distinction, and the small state accessors introduce no dependency or public-API expansion; formatting and spelling checks pass (`patch.diff:43`, `patch.diff:169`, `patch.diff:276`, `review-format.log:2`, `review-typos.log:2`). |
| T3 Runtime | PASS | Real loopback executions stop on the offending page, preserve written objects, and retain ordered-list success; the additional work is one key comparison and, for aggregate calls, one key clone per page (`patch.diff:678`, `review-rerun.log:588`, `review-rerun.log:608`, `review-rerun.log:627`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; the substantive artifact audit must rerun at publish, so their present absence is not a human action item (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm the Plan interpretation that a backward repeated key becomes `protocol` while an equal boundary repeat remains `oracle` — this changes the operator-facing failure class expressly reserved for sign-off (`brief.md:66`, `patch.diff:711`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept whether the demonstrated early termination, diagnostics, and preservation of evidence satisfy the validator's intended operational use — automated contract checks cannot settle product fitness (`brief.md:10`, `patch.diff:663`, `patch.diff:687`, `review-rerun.log:608`). |

No functional implementation defect was found; the remaining C4 failure is an advisory coverage-command issue, and acceptance remains the human's decision.

- **The behavior is independently reproduced and corrected.** In an isolated snapshot, the five client tests produced four failures and one pass without the production fix, then five passes with it. Both new smoke ordering tests changed from INCONCLUSIVE to the required protocol failure, and the backward-repeat test changed from `oracle` to `protocol`; all three passed with the fix. The complete available smoke suite also passed: 48 tests (`review-rerun.log:309`, `review-rerun.log:473`, `review-rerun.log:564`, `review-rerun.log:588`, `review-coverage.log:345`). These are real Rust builds and loopback exchanges, not code-read substitutes or tool shims. The brief declares no external dependencies (`brief.md:52`).
- **The coverage failure is real but narrower than a missing-test defect.** Repeating the frozen selection, `cargo llvm-cov test -p wyrd-validate --test s3_client_listing_order`, reproduced 29/43 executable added lines. Adding `--test smoke_loopback` exercised 40/43; the three remaining misses belong to the probe-bucket one-page call updated for the new argument; the cross-page comparison and both last-key accessors are exercised. Include both existing test targets in the advisory coverage invocation; no additional implementation change is demonstrated necessary (`review-coverage-summary.log:3`, `review-coverage-summary.log:11`). The frozen row remains FAIL; this review does not rewrite it or treat it as an acceptance gate.
- **The supplied gate evidence supports its claimed scope.** Full CI captured formatting, clippy, builds, tests, documentation checks, dependency checks, and DST, ending successfully (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5977`, `gate-logs/C4-ci.log:6749`); its 49 smoke tests include the three new regressions and the unchanged boundary-duplicate oracle test (`gate-logs/C4-ci.log:5385`, `gate-logs/C4-ci.log:5387`, `gate-logs/C4-ci.log:5418`). The TiKV log contains actual feature-enabled compilation, ending successfully (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). The batch-review log records three clean passes (`gate-logs/T4-batch-review.log:10`). These broader gates were assessed from their captured logs, not claimed as independently rerun. Formatting, spelling, and documentation lint were independently rerun successfully.

The mutation result is limited to viable mutations: an independent scan of the applied production diff found 25 candidates, caught six, and classified 19 as unviable, with no survivors or timeouts (`review-mutants.log:5`). The caught mutations include reversing/weakening the order comparison and removing or fabricating the smoke walk's remembered key. Unviable candidates are not counted as evidence of test strength; for example, replacing the aggregate last-key helper made its argument unused under denied warnings. The frozen `C5-mutants` row is still pending its scheduled settled-round run, not a recorded green (`check-gates.json:69`).

The supplied target differs from the frozen gate base, so patch-only additions are cited against `patch.diff`. `$PDCA_TARGET` resolves to the linked worktree `/home/eddie/wyrd/wyrd.pdca-wt` at `40298bb5`, with unrelated core edits, rather than a disposable self-contained copy (`review-target-state.log:1`). It lacks the #1105 changes present in several patch preimages; its architecture hunk also does not apply directly. This is a target-state caveat, not a compile/applicability defect. I left that worktree untouched, applied the source/test hunks to a HEAD snapshot inside this review directory, and reconstructed the documentation from its preimage blob in the target's Git database before applying its hunk and linting. This explains the local 48-test smoke suite versus the gate's 49-test suite. New code citations use the patch; existing-source citations were checked at the supplied target.

Prior art was checked by every affected path. Target merged history identifies [PR #1167](https://github.com/getwyrd/wyrd/pull/1167) and commit `19d2fde` as the earlier within-page/marker validation; the existing target still lacks a previous-page key comparison (`/home/eddie/wyrd/wyrd.pdca-wt/crates/validate/src/s3/document.rs:299`, `/home/eddie/wyrd/wyrd.pdca-wt/crates/validate/src/s3/verbs.rs:349`). The complete changed-file lists for all 31 [closed, unmerged PRs](https://github.com/getwyrd/wyrd/pulls?q=is%3Apr+is%3Aclosed+is%3Aunmerged) have no intersection with the seven affected paths; the search reported no incomplete results (`review-prior-art-summary.log:1`, `review-prior-art-closed.json:5`). No rejected overlapping attempt was found.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1173 / listing-order-across-pages

**Result: I could not refute the fix or its red→green proof.** One item is for the human: the class change is wider than the brief says.

Line numbers are for the patched files unless marked "base". I built the patch in a scratch clone at `6ee83b6` (main `40298bb` plus #1105), the tree the gates ran on. `$PDCA_TARGET` itself is unpatched main.

## For the human

- NEEDS-HUMAN [human] — `crates/validate/src/s3/document.rs:331`: more than one case moves from `oracle` to `protocol`. The brief says the patch "changes the class of one case" (a repeated key that also goes backwards) and puts how "an unknown key or a missing key is judged" out of scope. I ran the binary on the base and on the patch, with `s1/1` on page 1 of the sweep's `ListObjectsV2`. Each of these final second pages was `oracle` on the base and is `protocol` now:
  - `[s1/00-never]`, a key the run never wrote;
  - `[s1/0]` listed with size 5 instead of 0;
  - `[s1/0, s1/zz-never]`, where the FAIL line no longer names the never-written key; the base's did.

  All of them still end in FAIL, so no defect is hidden. The behaviour follows the brief's own rule ("judged before its entries are compared with what the run wrote"), and the patch documents that rule in `docs/design/architecture/05-building-block-view.md:346`. The decision is whether to accept the rule for every backwards page, not only for the repeated key named in the sign-off note.

## Tried and could not refute

- **Red→green, client.** Reproduced. With `crates/validate/src` reverted and the tests kept, 4 of 5 tests in `crates/validate/tests/s3_client_listing_order.rs` fail because the whole out-of-order listing comes back as `Ok`. The fifth, (d), is the pass-through control. All 5 pass with the fix. They drive the production `S3Client` over loopback.
- **Red→green, binary.** `C4-verify` never ran a red leg for the new legs in `crates/validate/tests/smoke_loopback.rs:2488`, `:2501` and `:2508`, so I did. All three fail on the base: the two order legs end INCONCLUSIVE on the cut third page, and the repeated-key leg has no `protocol` failure. All three pass with the fix.
- **Red `C4-diff-cov` row (67.4%).** Not a real gap. The gate measures only the new test file, and the 14 missed lines are the single-page methods and `smoke`'s use of them. For the lines that carry the fix, `smoke_loopback.rs` does the checking: passing `None` for `after` at `crates/validate/src/smoke.rs:788` (v2) or `:793` (v1) fails the matching legs.
- **Weak assertions.** Two more hand mutations were caught. Using the first key instead of the last in `crates/validate/src/smoke/observe.rs:308` fails all three smoke legs. Changing `<` to `<=` at `document.rs:331` fails (d) and the existing `oracle` leg at `smoke_loopback.rs:2330`. `C5-mutants` is still pending; I did not run a sweep.
- **Boundary repeat in version 1 through the binary.** `[s1/0, s1/1]` then `[s1/1]`, with a `NextMarker` that sorts before both, is still `oracle`, as on the base. A never-written key that keeps the order is also still `oracle`.
- **Empty pages and "last key" as the greatest.** Both walks take the last key from all entries so far (`crates/validate/src/s3/verbs.rs:779`, `observe.rs:308`), so an empty page does not reset it. Each accepted page ascends and starts no earlier than that key, so the last key is always the greatest.
- **Missed callers.** The other page calls, the run-prefix guard and the probe-bucket checks (`smoke.rs:331`, `:662`, `:821`), read one page and never follow it, so passing `None` is right.

## Note on merge order

- `docs/design/architecture/05-building-block-view.md:343`: the patch does not apply to main `40298bb` without #1105. Only this docs hunk fails; the code hunks apply. The brief lists #1105 as a conflict but also says "None needs another", so land #1105 first or rebase the docs hunk.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the diff against the target's shared page validation (`crates/validate/src/s3/document.rs:303`), client page handling (`crates/validate/src/s3/verbs.rs:731`), and smoke pagination (`crates/validate/src/smoke.rs:779`, `crates/validate/src/smoke/observe.rs:312`). The added boundary check preserves the last key across empty pages, allows equality, and rejects descending keys before accumulation or further requests. The regression assertions check the offending page, both keys, and stopping behavior.

Frozen evidence confirms five client tests pass, four fail without the fix, and all three added smoke cases pass in `C4-ci`. The non-gating diff-coverage result remains 67.4%; its command runs only `s3_client_listing_order`, excluding `smoke_loopback`. Tests were not rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries: namespace key metadata (§14.1), observed by the external S3 validation client across the client ↔ gateway boundary (§14.2).

- No security findings. The patch strengthens the existing listing validation at `crates/validate/src/s3/document.rs:303` and `crates/validate/src/s3/verbs.rs:747`: backwards keys are refused before entries are accumulated or pagination continues, including the smoke walk at `crates/validate/src/smoke.rs:779`. Empty pages retain the preceding key; ordered duplicates still reach the oracle. Existing body/page bounds and fail-closed error handling remain intact. The diagnostic uses the existing escaped key-reporting pattern. This is validation correctness hardening, with no security effect on the modelled storage defences (§14.5), no supply-chain expansion, and no required threat-model update or missing applicable §14.6–§14.7 abuse-case test identified.

Read-only review of the patch against the target source, threat model and SECURITY.md; no builds or tests run. Frozen evidence records five client tests passing (four fail without the fix), plus the smoke regressions passing in full CI. The non-gating 67.4% diff-coverage result selected only the client test; the smoke regressions separately assert stopping before another request and preserving written objects. All source citations refer to the target's existing lines.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Sign-off is needed on the Plan reading that a repeated key which also goes backwards \(\[a, b\] then \[a\]\) becomes \`protocol\`, while an equal boundary repeat stays \`oracle\`. | brief.md:66, patch.diff:711 | check-review T5 Judgment \(also the plan-review §6 item on duplicate classification\) |
| HUMAN | P2 | More than one case moves from \`oracle\` to \`protocol\`: any backwards later page now becomes \`protocol\`, including a never-written key, a size mismatch, and a mixed page whose FAIL line no longer names the never-written key. | crates/validate/src/s3/document.rs:331 | check-advisory-adversary |
| IMPL | P3 | The advisory diff-coverage gate reports 67.4% \(29/43\), below its 80% floor, because its command runs only s3\_client\_listing\_order and not smoke\_loopback; with smoke\_loopback included, coverage is 40/43 \(93%\). | — | C4-diff-cov gate \(non-gating\); check-review C4 |
| HUMAN | P3 | The patch's architecture-doc hunk does not apply to main 40298bb without #1105, although the brief says none of the conflicting bundles needs another. | docs/design/architecture/05-building-block-view.md:343 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Include smoke\_loopback in the diff-coverage test selection for validate listing bundles

Notes: All gating gates pass \(xtask ci, batch review, tikv\). The reviewer and adversary independently reproduced red→green for the five client tests and the three new smoke legs, and found no implementation defect. The third §6 item, the plan-review finding on duplicate classification, was already answered by the brief revision \(\(e\) added, scope qualified\). Its remaining substance is the T5 sign-off item, so it is folded into that finding rather than listed twice. The reviewer's working tree was unpatched main with unrelated edits, which explains its 48-test versus 49-test smoke count. C4-verify did not run red legs for the smoke tests, but the adversary did, and they fail on base. This bundle is 9 of 6 in track alpha under a human cap override.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T5 Judgment — Confirm the Plan interpretation that a backward repeated key becomes `protocol` while an equal boundary repeat remains `oracle` — this changes the operator-facing failure class expressly reserved for sign-off (`brief.md:66`, `patch.diff:711`).
- [x] Validation — fitness-to-purpose — Accept whether the demonstrated early termination, diagnostics, and preservation of evidence satisfy the validator's intended operational use — automated contract checks cannot settle product fitness (`brief.md:10`, `patch.diff:663`, `patch.diff:687`, `review-rerun.log:608`).
- [x] `crates/validate/src/s3/document.rs:331`: more than one case moves from `oracle` to `protocol`. The brief says the patch "changes the class of one case" (a repeated key that also goes backwards) and puts how "an unknown key or a missing key is judged" out of scope. I ran the binary on the base and on the patch, with `s1/1` on page 1 of the sweep's `ListObjectsV2`. Each of these final second pages was `oracle` on the base and is `protocol` now:
- [x] **The order-first rule changes duplicate classification despite the scope exclusion.** `brief.md:10-11,39-41` requires a backward boundary to be `protocol` before comparing entries with the oracle, yet excludes changes to how repeated keys are judged. The tracker explicitly says, “A key listed again stays the oracle's fact, as it is today” (`notes.json`, body, Expected Behavior). Consider otherwise valid V2 pages `[a, b]` then `[a]`, with matching sizes: today each page passes its local ordering check (`crates/validate/src/s3/document.rs:303-312`), `Pages::add` accumulates the duplicate and stops (`crates/validate/src/smoke/observe.rs:322-339,352-365`), and the matrix reports `oracle` (`crates/validate/src/matrix.rs:1339-1352`). The proposed rule instead reports `protocol` because `a < b`. The equal-boundary example in `brief.md:18-19` and existing regression at `crates/validate/tests/smoke_loopback.rs:2316-2331,2352` only repeat the previous last key, so keeping them green does not preserve this behavior. Revise the brief to explicitly resolve the tracker constraint: either authorize and test the classification change when repetition also breaks order, qualifying the scope exclusion, or preserve `oracle` for that case and amend the order-first criterion.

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
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
