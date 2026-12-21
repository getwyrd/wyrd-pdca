# Result — issue 975 / post-deadline-publication-owner

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: proposal 0016 claims a property the landed code does not give, and credits the
  wrong mechanism for the one it does give. It says a fragment write authorized before a fence
  "can **not** land arbitrarily late" because `W_write` is an end-to-end deadline enforced at
  both ends (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1546-1576`; the knob
  row `:1480`; the clock-table rows `:2518-2519`; X49 `:2589`; X100 `:2639`), so
  `G_orphan > W_write + δ_clock` keeps every straggler evidenced. The storage contract that
  landed with #932 says otherwise: both ends judge the deadline *before* publishing, but the
  publishing step (a `rename`, an object `PUT`) can straddle it with no bound the store
  controls, and the store then answers `WriteEffect::Unknown` and leaves the bytes
  (`crates/traits/src/lib.rs:1128-1141`, rationale `:872-892`; `crates/chunkstore-fs/src/lib.rs:367`,
  `:403`). So `W_write` bounds **acceptance, not effect** (GC already says so,
  `crates/custodian/src/gc.rs:287-299`). What actually keeps a late multipart-part fragment
  evidenced today is that GC **never sweeps** a structured, event-carrying mark on the deadline
  (`event-may-await-write`, `gc.rs:1084-1087`, pinned by
  `crates/custodian/tests/gc_mark_sweep.rs` B(viii), `:1200-1210`), and the reaper's owned-staging
  walk writes exactly such marks over the full planned placement. Two residuals follow, and 0016
  names neither: (1) those marks are kept forever over positions where no fragment ever lands
  (an aborted upload's unwritten positions), so the `orphan:` ledger grows without bound; (2) a
  late fragment that lands, after the reaper's chunk-id listing, at a position the owned entry
  does not name is unmarked and kept forever. That happens when the entry's value will not decode
  (no position is known in advance; `crates/custodian/tests/multipart_session_terminal.rs`, E3,
  `:1757-1775`, "the stated residual") **and** when it decodes but its placement is damaged where
  the write went (`crates/custodian/src/retirement.rs:184-188`). The walk marks the positions the
  entry names plus the other fragments of its chunk the fleet listings find at that moment
  (`crates/custodian/src/retirement/sessions.rs:765-785`); a write to any other position after
  that listing escapes both. Both residuals are storage leaks, never data loss.
- Success criterion: (1) Proposal 0016 (`status: draft`, so editable) is made consistent at
  **every** site that makes the deadline claim or its corollaries:
  - the late-fragment argument (`:1546-1576`), the `W_write` knob row (`:1480`), the clock-table
    rows (`:2518-2519`), X49 (`:2589`), X100 (`:2639`);
  - the late-fragment row of the required-observables table (`:1776`), whose assertion (b) — the
    fragment write is `W_write`-bounded so it cannot land at or after its position's grace — is
    rewritten to the observable the code gives (the late fragment lands on an `orphan:`-covered
    position, which GC keeps because the mark carries an event);
  - the file-change list's late-fragment bound (`:2712-2719`: "bounded by the fail-closed
    `W_write` write deadline … so no straggler lands unevidenced");
  - the fragment-less mark sweep (`:1368-1390`) and X87 (`:2626`), which say GC deletes a
    fragment-less mark once it is older than the late-write deadline: qualified to what `gc.rs`
    does — it sweeps such a mark only when no write can still land under it, and keeps every
    structured, event-carrying, non-`reclaiming` mark (`event-may-await-write`, `gc.rs:1084-1087`,
    reasoning at `:287-299`), which is why the reaper's teardown marks over never-written
    positions stay (residual 1).
  At those sites 0016 states that the fragment-write deadline bounds *acceptance* at both ends,
  not when the bytes land; that a late landing at a marked position stays evidenced because the
  reaper's event-carrying marks are never swept on the deadline (citing `gc.rs` and B(viii)); the
  two residuals above, each called a leak, never a loss, with residual (2) covering both the
  undecodable entry and the damaged-but-decodable placement; and getwyrd/wyrd#1225 as the owner
  that closes them. **Acceptance check:** after the edit, no sentence of 0016 says or implies that
  a fragment cannot land arbitrarily late, cannot land at or after its grace, or is bounded in
  *effect* by `W_write`; and none says an event-carrying fragment-less mark is deleted on the
  deadline. Do greps 0016 for `arbitrarily late`, `cannot land`, `can not land`, `W_write`,
  `straggler`, `fragment-less` and `late-write deadline`, reads every hit, and lists in
  `build-notes.md` each hit with "fixed" or "true as written, because …". (2) The architecture risk register
  (`docs/design/architecture/10-quality-risks-glossary.md` §11, table at `:36`) gains one row for
  this gap naming #1225. (3) A new test leg in `crates/custodian/tests/multipart_session_terminal.rs`
  passes: an aborted session's owned entry is retired by the reaper walk (the E2 setup,
  `retire_by_chunk_id`, `:1677`), then GC runs several passes with the clock advanced far past
  `LATE_WRITE_DEADLINE_MILLIS + G_orphan` (as E3 advances it, `:1766-1769`), and only **then** a
  fragment lands at a position the entry named. It finds the walk's mark — read back through the
  rig — and is gone after the grace, while the committed object's fragments on the same servers
  are kept. This is the late landing 0016 now describes, at a delay no `W_write` bound covers. It
  pins the covered case only (a named position); the uncovered case is residual (2), already
  pinned for the undecodable entry by E3, and the new leg's doc comment says so rather than
  claiming more.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: edit proposal 0016 at every site the criterion lists (and any further hit the
  acceptance grep turns up that makes the same claim) so the late-fragment argument is true of
  the landed code; add the risk-register row; add the one test leg. Keep 0016's own
  voice and structure (the X-row tables stay tables; add a note to X49 and X100 rather than
  deleting their history). / out of scope: any production change — GC, the reaper, the storage
  servers and the `ChunkStore` contract stay as they are; implementing or designing #1225's
  reclaim-by-deadline (it needs its own design note); the ledger-growth bound itself; #1122's
  0016 edits; #825 and #1100 (other writers' late-landing gaps, already owned).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_975/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.38s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #975: correct proposal 0016’s false late-publication guarantee, record the leaks owned by #1225, and pin the owned-staging walk’s mark retention without changing production behavior.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The Alpha documentation-and-regression scope is explicit, with both remaining leaks assigned to #1225; the risk register states their impact (`brief.md:95`, `docs/design/architecture/10-quality-risks-glossary.md:45`). |
| C2 Reproduction (red pre-fix) | N/A | Existing runtime behavior is being pinned, so a pre-fix failing test is not expected; stashing reproduced the false documentation claim against the storage contract (`brief.md:109`, `reviewer-verification.log:42`, `crates/traits/src/lib.rs:1128`). |
| C3 Change | PASS | The three-file patch stays within the agreed documentation and regression scope, without a production change (`patch.diff:1`, `patch.diff:92`, `patch.diff:104`). |
| C4 Verification (red→green) | PASS | Independent negation fails at the missing-mark assertion and restoration passes; both relevant test files pass, while the frozen integrated verification is explicitly green-only (`reviewer-verification.log:10`, `reviewer-verification.log:35`, `gate-logs/C4-verify.log:208`). |
| C5 Causal adequacy | PASS | The regression detects loss of the retention mechanism and checks eventual reclamation plus committed-byte preservation; the prose correctly limits the guarantee to covered positions and distinguishes retirement tokens (`crates/custodian/tests/multipart_session_terminal.rs:1804`, `crates/custodian/tests/multipart_session_terminal.rs:1834`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1663`). |
| T1 Structure | PASS | The test uses the existing E2 rig and its clock, preserving the established test seams; no new runtime guard, dependency, or shared global is introduced (`crates/custodian/tests/multipart_session_terminal.rs:1799`, `crates/custodian/tests/multipart_session_terminal.rs:1815`). |
| T2 Shape | PASS | The draft retains its historical X-row structure while explicitly qualifying superseded deadline claims; formatting, spelling, documentation lint, rendering, and link checks pass (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:2697`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2747`). |
| T3 Runtime | N/A | No deployed runtime path, API, persisted field, or performance behavior changes; the added clock advances are confined to the existing test rig (`crates/custodian/tests/multipart_session_terminal.rs:1795`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally absent at Check; their substantive audit must rerun at publish, so this deferred row is neither verified nor an unresolved defect (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | No additional implementation defect was found; affected-path history and closed/rejected-work searches found no conflicting disposition, and the GC citation offset was traced to stale target state (`reviewer-prior-art.json:2`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1421`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept documentation plus a GC behavior pin as sufficient for Alpha — unwritten-position marks and uncovered late fragments still leak storage, with reclamation deferred to #1225 (`docs/design/architecture/10-quality-risks-glossary.md:45`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1663`). |

No builder-fixable finding remains. Independent checks support the documented mechanism; the only sign-off decision is fitness for Alpha with the named residuals.

All source citations above refer to the supplied `$PDCA_TARGET`; bundle evidence paths refer to this report’s directory.

The regression’s falsifiability is demonstrated. Removing only the `event-may-await-write` arm at the supplied target’s `crates/custodian/src/gc.rs:1044` makes the test fail at `multipart_session_terminal.rs:1806`, because the setup’s past-grace pass has already swept the empty-position mark. Restoring the original source makes it pass. This matches the corrected test comment at `multipart_session_terminal.rs:1791`; the failure does not depend on the three later GC passes. The source was restored byte-for-byte, and stash/pop also restored all three patched files byte-for-byte (`reviewer-verification.log:61`).

Independent validation passed:

- `cargo test --offline -p wyrd-custodian --test multipart_session_terminal --test gc_mark_sweep`: **45 + 21 tests passed**, including the new leg, E3’s uncovered-position residual, B(viii)’s retention, and B(ix)’s retirement-token exception.
- `cargo fmt --all -- --check`, `typos`, `python3 docs/publishing/tools/lint_docs.py`, and `git diff --check`: clean. `render_site.py --check` rendered 100 pages and passed its link audit.
- `cargo mutants --list --json --in-diff ../patch.diff`: **“No mutants to filter.”** The scheduled C5-mutants row has no frozen run log, but there are no production mutation candidates in this diff; the targeted retention negation above supplies the relevant causal check.
- The acceptance search covered `arbitrarily late`, `cannot land`, `can not land` including Markdown emphasis, `W_write`, `straggler`, `fragment-less`, and `late-write deadline`. Current guarantees distinguish acceptance from publication, retained owned-walk marks from swept retirement-token marks, and both uncovered-position cases. Historical claims in X49/X100 are explicitly qualified as superseded, as the brief requests.

The frozen gates support narrower claims than a complete pre-fix red→green. C4-ci records the new test passing at `gate-logs/C4-ci.log:2153` and the full CI suite passing at `gate-logs/C4-ci.log:5776`. C4-verify records green-only at `gate-logs/C4-verify.log:208`. Diff coverage is inapplicable because no production Rust changed (`gate-logs/C4-diff-cov.log:10`). The batched review reports three clean passes (`gate-logs/T4-batch-review.log:10`), and the TiKV/server feature compilation finishes successfully (`gate-logs/host-tikv.log:213`). These integrated and host results are frozen-log evidence, not claims that their instance-scoped wrappers were independently rerun. Contribution checking remains N/A until publish.

The GC citation discrepancy is a confirmed target-state caveat. The supplied snapshot identifies its base as `01d4403d37760267ee925cf414ad659d19ef55b2`. Upstream commit [c95d507](https://github.com/getwyrd/wyrd/commit/c95d507f56a6dc6fbcccfac20093c33b22d73530) adds a net 40 lines before the cited GC arms. Applying that commit’s GC hunk **in memory only** to the supplied file reproduces its exact upstream blob, `f4e2206907b9a3953f918b135c62afa1609199cb`. Thus the patch’s `gc.rs:1084` retention citation corresponds to this snapshot’s `gc.rs:1044`; the retirement arm shifts from `1037` to `1077`, and the grace arm from `765` to `805`. The affected new citations are grounded in `patch.diff:303` and the recorded upstream delta in `reviewer-prior-art.json`. This is not a C4 failure or a reason to repeat the previous citation finding.

Prior-art checking ran by all three affected paths. The GitHub path histories returned 14 proposal commits, 10 risk-register commits, and 7 test-file commits. Closed-PR searches using their filenames returned eight merged PRs, including [#1082](https://github.com/getwyrd/wyrd/pull/1082), which established the terminal-session rig and known uncovered-position residual. The additional closed/unmerged search for these surfaces and late-fragment/mark-sweep work returned no matches. Queries and compact results are preserved in `reviewer-prior-art.json`. The tracked #825 and #1100 deferrals remain settled and outside this patch.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 975 (iteration 3)

The test holds up: it is red under the brief's negation and green with the fix, and it runs the production GC. The doc does not hold up yet. One sentence still makes the claim the brief bans. One new sentence makes a claim the code does not support. The `gc.rs` citations still point at the wrong lines on this target.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1473-1475` still says, unqualified: "So every mark this protocol writes has a deleter whether or not its position is ever written". This closes the very paragraph whose sweep the patch qualifies. It contradicts residual (1), which the patch states 20 lines earlier at `0016:1449-1453` (the owned-staging walk's marks over never-written positions are "kept, not swept") and again at `0016:1664-1667`. It also fails the brief's acceptance check ("none says an event-carrying fragment-less mark is deleted on the deadline"). It slipped past because none of the brief's grep words appear in it. The code cites this exact sentence as the source for "nothing else would ever delete one" (`crates/custodian/src/gc.rs:977`, as `0016:1406-1408` on the base). Fix: give it the same #975 qualifier the other sweep sentences got. The owned-staging walk's marks have no deleter until #1225.

- NEEDS-HUMAN [impl] — `0016:1453-1457` (new text) says a teardown's marks over committed `part:` records are swept once the obligation drains, and that "no late landing is possible there, since a `part:` record commits only after every write of its chunk was answered `Ok`". That is false for writes made *after* the record committed. Here is a concrete case:
  1. A session is `Open@E` and its committed part's chunk C is missing fragment C:1 on server 1.
  2. The staged re-place rebuilds C:1 **in place** on server 1. Its pre-mark batch deletes any mark there and writes none (`crates/custodian/src/reconstruction/staged.rs:17-19`). It then sends `put_fragment` with deadline `t + W_write`, and the publication straddles that deadline.
  3. The client Aborts. The adoption loses, and the fragment "is marked by the fence's own drain" (`staged.rs:65-67`) with the session token `s:<id>:<E>`. The drain then deletes the `part:` record.
  4. The obligation drains. GC's `draining-retirement` arm stops keeping the mark (`gc.rs:1037-1043`), and the sweep deletes it once it is past the late-write deadline.
  5. The straddling publication lands with no mark and no record, and GC keeps it forever.

  `gc.rs:979-988` names exactly this: a write "that may still be unsettled there is … such an in-place repair's". The patch's own `0016:1435-1438` concedes the general case, so `:1455-1457` contradicts it within 20 lines. The headline exceptions also put the in-place leak "outside multipart's writers" and under #1100 (`0016:877-878`, `0016:1135-1137`). But #1100 as the code defines it covers only an unreference stamped *before* the in-place batch (`gc.rs:276-285`, `staged.rs:49-54`). This case is a post-fence drain mark, stamped after the batch. Fix: drop the absolute at `:1455-1457`, or name the staged in-place re-place as the exception. Then check that the #1100 attribution is right, or file this case on #1225.

- NEEDS-HUMAN [human] — The new `gc.rs` citations in 0016 still don't match `$PDCA_TARGET`. This is the third round with this finding, and nothing moved. The patch adds the following, each with what the line on this target actually holds:
  - 15× `gc.rs:1084-1087` for the `event-may-await-write` arm. Here those lines are `commit_sweep`'s "An `Err` ends the pass" doc. The arm is at `gc.rs:1044-1047`.
  - 5× `gc.rs:1077-1083` for the drain arm. It is at `:1037-1043`.
  - 4× `gc.rs:1012-1028` for the late-landing trade. It is at `:983-988`.
  - `:1002-1039` for the rules. They are at `:962-999`.
  - `:1063-1090` for the arms. They are at `:1020-1050`.
  - 2× `:805-813` for the `within-grace` check. On this target that is the expired-pending `None` arm. The check is at `:767-772`.

  The citations below line 302 (`:60-62`, `:277-285`, `:287-302`) are correct. The brief, written against `6a34d54`, uses the same `1084-1087`, but this target is "pre-fix base 01d4403". So the builder and the harness are probably reading different `gc.rs` revisions. A human should confirm which base the PR merges onto. Then either re-locate the citations or re-run Check on the right base. A fourth Do round on its own will likely repeat this.

- NEEDS-HUMAN [human] — The patch adds about 108 net lines in the middle of 0016. That moves roughly 646 `0016:N` line citations (N ≥ 874) in `.rs`/`.md` files outside 0016, by between 5 and 108 lines. 185 of them cite the base range 1340-1599 alone. Before the patch they matched: I sampled `crates/core/src/multipart/commit.rs:5` (`0016:1420-1431`, the post-staging refusal rule) and `knobs.rs` (`0016:1466`, the `MAX_MAP_CHUNKS` row). The ones that cite the passages #975 corrects now point at unrelated text:
  - `gc.rs:60` (`0016:1359-1408`), `gc.rs:264` (`:1551-1576`) and `gc.rs:977` (`0016:1406-1408`, which now lands on the iteration-12 deadline paragraph);
  - `crates/core/src/multipart/stage.rs:37` (`0016:1555-1557`, which now lands on a failure-table header) and `stage.rs:50` (`0016:1549-1552`);
  - `crates/chunkstore-fs/src/lib.rs:400` (`0016:1557-1564`) and `:415` (`0016:1547-1550`).

  No gate checks these citations. The brief puts production files out of scope. So whether to re-point them here (comment-only edits), file a follow-up, or accept the drift is a scope call for a human.

- Gate evidence, not a defect: T4-batch-review reports 3 passes with "NO FINDINGS", each using 329–696 reasoning tokens on a 485-line diff that still has the first three findings above. Don't count that `pass` as evidence the doc is accurate. C4-verify's "green-only" result fits the brief's posture, but the reason it gives is wrong: the test is not "co-located with the fix", because there is no production fix to revert. I reproduced the red myself (below).

- Minor, no action needed: the new leg advances by `LATE_WRITE_DEADLINE_MILLIS` (imported at `multipart_session_terminal.rs:127`). The file's other legs use the local `LATE_WRITE` constant, "stated here" (`:148`, used by E3 at `:1769`). That is two names for one value in one file. It does not change the result.

## What I tried and could not break

- **Red→green, re-run at `$PDCA_TARGET` (copy in scratch).** On the patched tree, E2, E3 and the new leg pass. With the `event-may-await-write` arm removed (`gc.rs:1044-1047`), the new leg fails at `multipart_session_terminal.rs:1806`: "the walk's mark over FragmentId { chunk: 24007, index: 3 } on 3, with nothing under it, survives the setup's past-grace pass". That matches the corrected doc comment at `:1791-1794`, so the round-1 comment finding is fixed. The original E2 (`:1753`) and E3 still pass under the negation, so the new leg pins something E2 did not.
- **Production path.** GC runs through the production `reconcile_step` (`:969`), and the walk runs through the deployed drain. The late landing at `:1827` is a direct insert into the test fleet, not a straddling `put_fragment`. That is fine, because the property pinned is GC retention, not the store's timing.
- **The long passes.** Reading the code, `:1814-1825` are not dead weight. A regression that keeps event marks only until some longer deadline would get past the setup capture but fail the byte-identical check.
- **"An attempt compensates only after every fragment write answered `Ok`"** (`0016:1675-1682`). This holds for client attempts. The chunk-bound break (`stage.rs:2104-2106`) comes before `stage_chunk`, so no write goes out past the bound, and any write error stops staging without compensating.
- **Other citations** match the target: `traits/src/lib.rs:1128-1141`, `chunkstore-fs/src/lib.rs:367`/`:403`, `retirement/sessions.rs:89-90`, `metadata/orphan.rs:119-126`, `premark.rs:497-510`, `stage.rs:40-56`/`:122-135`, `retirement.rs:183-188`, `AGENTS.md:196`, and `gc.rs:60-62`/`:277-285`/`:287-302`.
- **The risk-register row** (`10-quality-risks-glossary.md:45`) is accurate as worded. It names the owned-staging walk's marks, not "every event-carrying mark".

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1444`: Re-ground the added GC citations on the supplied target. The cited `gc.rs:1084-1087` is `commit_sweep` error-handling documentation; the `event-may-await-write` retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1434 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1438 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1658 is at `crates/custodian/src/gc.rs:767`. The sweep overview ranges at proposal lines 1426–1427 also miss the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.

No additional correctness or reuse/simplification/efficiency findings. The new regression uses the existing retirement rig and checks mark retention, late-fragment reclamation, and committed-fragment preservation; the frozen CI log records it passing. No tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan ledger, lease/fencing state; boundaries: custodian (L4), zonal metadata/coordination (L4/L5), and D servers — documentation and tests only.

- Threat-model wording update — `docs/design/architecture/10-quality-risks-glossary.md:45` now records indefinitely retained marks and unmarked late fragments, owned by #1225. Cross-reference this multipart exception in §14.8–14.9 and qualify §14.5 “Torn write / half-commit observable” and §14.6's interrupted-write collection claim (`docs/design/architecture/14-threat-model.md:102`, `docs/design/architecture/14-threat-model.md:128`). Those statements still promise failed-write collectability without the exception this diff documents. This is documentation alignment; the deferred reclamation implementation remains #1225's scope.

No runtime security effect or weakened defence found. The added regression at `crates/custodian/tests/multipart_session_terminal.rs:1796` checks mark retention beyond the deadline, eventual deletion of the covered late fragment, and preservation of committed fragments, supporting §14.5 Premature GC and §14.6–14.7. Existing abuse-case assertions remain intact; no dependencies or production code change.

Read-only review. Frozen C4-ci evidence reports the new test passing and all checks passed; C4-verify is green-only. No builds or tests were run for this review. No NEEDS-HUMAN findings.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept documentation plus a GC behavior pin as sufficient for Alpha — unwritten-position marks and uncovered late fragments still leak storage, with reclamation deferred to #1225 (`docs/design/architecture/10-quality-risks-glossary.md:45`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1663`).
- [ ] `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1473-1475` still says, unqualified: "So every mark this protocol writes has a deleter whether or not its position is ever written". This closes the very paragraph whose sweep the patch qualifies. It contradicts residual (1), which the patch states 20 lines earlier at `0016:1449-1453` (the owned-staging walk's marks over never-written positions are "kept, not swept") and again at `0016:1664-1667`. It also fails the brief's acceptance check ("none says an event-carrying fragment-less mark is deleted on the deadline"). It slipped past because none of the brief's grep words appear in it. The code cites this exact sentence as the source for "nothing else would ever delete one" (`crates/custodian/src/gc.rs:977`, as `0016:1406-1408` on the base). Fix: give it the same #975 qualifier the other sweep sentences got. The owned-staging walk's marks have no deleter until #1225.
- [ ] `0016:1453-1457` (new text) says a teardown's marks over committed `part:` records are swept once the obligation drains, and that "no late landing is possible there, since a `part:` record commits only after every write of its chunk was answered `Ok`". That is false for writes made *after* the record committed. Here is a concrete case:
- [ ] The new `gc.rs` citations in 0016 still don't match `$PDCA_TARGET`. This is the third round with this finding, and nothing moved. The patch adds the following, each with what the line on this target actually holds:
- [ ] The patch adds about 108 net lines in the middle of 0016. That moves roughly 646 `0016:N` line citations (N ≥ 874) in `.rs`/`.md` files outside 0016, by between 5 and 108 lines. 185 of them cite the base range 1340-1599 alone. Before the patch they matched: I sampled `crates/core/src/multipart/commit.rs:5` (`0016:1420-1431`, the post-staging refusal rule) and `knobs.rs` (`0016:1466`, the `MAX_MAP_CHUNKS` row). The ones that cite the passages #975 corrects now point at unrelated text:
- [ ] `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1444`: Re-ground the added GC citations on the supplied target. The cited `gc.rs:1084-1087` is `commit_sweep` error-handling documentation; the `event-may-await-write` retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1434 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1438 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1658 is at `crates/custodian/src/gc.rs:767`. The sweep overview ranges at proposal lines 1426–1427 also miss the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] Residual (2) excludes a supported failure case. `brief.md:30-32` limits the unmarked late-fragment leak to an owned entry that will not decode, and `brief.md:37-38` requires documenting only those stated residuals. The target explicitly includes a write landing after the listing where the entry's “value [is] undecodable, or its placement damaged where the write went” (`crates/custodian/src/retirement.rs:185-188`). The implementation covers named positions and additional positions found by the listing (`crates/custodian/src/retirement/sessions.rs:765-785`); a later write to an omitted position escapes both even when the entry decodes. Broaden residual (2) to include damaged but decodable placement, and qualify the claimed coverage accordingly. The proposed E2-based test deliberately lands at a named position and cannot establish coverage of this omitted case.
- [ ] The enumerated edit scope leaves the repaired argument contradicted elsewhere in the same proposal. `brief.md:33-39` requires eliminating the bounded-landing claim, but `brief.md:67-69` restricts edits to the listed sites. Unlisted `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1776` still requires asserting that a fragment “cannot land at or after its position's grace elapses”; `:2715-2718` repeats that deadline-based guarantee. Separately, `:1371-1390` and X87 at `:2626` promise deadline-based deletion of fragment-less planned-placement marks, contradicting the retained-event mechanism at `crates/custodian/src/gc.rs:1084-1087` and the brief's permanent-ledger-leak account. Expand the brief's documentation scope and acceptance check to reconcile these claims too; otherwise its new late-landing test contradicts the proposal's own required observable, and its “every claim” invariant (`brief.md:55-58`) remains unmet.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1473-1475` still says, unqualified: "So every mark this protocol writes has a deleter whether or not its position is ever written". This closes the very paragraph whose sweep the patch qualifies. It contradicts residual (1), which the patch states 20 lines earlier at `0016:1449-1453` (the owned-staging walk's marks over never-written positions are "kept, not swept") and again at `0016:1664-1667`. It also fails the brief's acceptance check ("none says an event-carrying fragment-less mark is deleted on the deadline"). It slipped past because none of the brief's grep words appear in it. The code cites this exact sentence as the source for "nothing else would ever delete one" (`crates/custodian/src/gc.rs:977`, as `0016:1406-1408` on the base). Fix: give it the same #975 qualifier the other sweep sentences got. The owned-staging walk's marks have no deleter until #1225.; `0016:1453-1457` (new text) says a teardown's marks over committed `part:` records are swept once the obligation drains, and that "no late landing is possible there, since a `part:` record commits only after every write of its chunk was answered `Ok`". That is false for writes made *after* the record committed. Here is a concrete case:; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1444`: Re-ground the added GC citations on the supplied target. The cited `gc.rs:1084-1087` is `commit_sweep` error-handling documentation; the `event-may-await-write` retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1434 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1438 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1658 is at `crates/custodian/src/gc.rs:767`. The sweep overview ranges at proposal lines 1426–1427 also miss the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
