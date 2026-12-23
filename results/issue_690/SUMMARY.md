# Result — issue 690 / restore-reports-malformed-placement

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the post-restore pass certifies a store that holds a committed chunk whose placement it
  could not trust. `committed_chunks` (`crates/custodian/src/restore.rs:1395`) meets a chunk whose
  `placement` is non-empty and the wrong length, remembers its id only so its fragments are not
  marked (`:1433-1440`), and moves on. No report field, no audit event, no effect on `is_clean()`
  (`:356`) or `needs_human()` (`:392`). `wyrd custodian --reconcile-after-restore` then prints
  "complete", names nothing and exits 0, though it judged nothing about that chunk. Every other
  consumer says so: GC and scrub emit `malformed-placement` (`gc.rs:2459`), the drain answers
  `PendingMalformed` (`desired_state.rs:96`). Restore is the one that stays silent.
- Success criterion: `crates/custodian/tests/restore_malformed_placement.rs` passes, RED on the base
  by assertion, over the production `reconcile_after_restore`. A store holds one healthy object and
  one committed object with a malformed placement, its fragment on disk:
  (1) the report is not clean and needs a human;
  (2) the report names the object (its `inode:` key) and the chunk (its hex id);
  (3) the audit target `wyrd.custodian.restore.audit` carries exactly one `malformed-placement` event
  per finding in the report, with both names (a chunk only the first reading found malformed has its
  chunk id and "object not established", in the event and in the report);
  (4) nothing of that chunk is marked, and a genuine stray beside it still is (`stranded_marked == 1`);
  (5) a store fault that ends the pass with `Err` loses nothing already known: when the `pending:` scan
  fails, between the two committed readings, an event names the chunk; when the fleet listing fails,
  after both, the event of (3) is out with both names;
  (6) a chunk with one malformed and one valid reference gets both answers. Two shapes, each with no
  fragment on disk: two objects sharing the chunk id, and one record malformed at the first reading
  and valid at the second. Each report names the malformed finding AND lists the chunk as dangling;
  (7) a store with no malformed placement reports exactly what it reports today.
  The CLI half is pinned in `crates/server/src/cli/tests.rs`: such a report gives exit status "needs
  a human" and a NEEDS-HUMAN paragraph naming the object and the chunk.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: report and count the finding, in `restore.rs`, the CLI verdict and the runbook.
  - **The report.** It carries each malformed committed placement with its object and its chunk, in a
    stable order, one entry per (object, chunk) however many references repeat it. Names go through
    `gc::object_name` (`gc.rs:1973`), which escapes, so two damaged records never share a name.
  - **Two readings.** The pass reads the committed namespace twice: `referenced_fragments` for marks,
    `committed_chunks` for verdicts (`:641-652`). Report the union. The first reading keeps only the
    chunk id (`gc.rs:1292`, `:1467`), so a chunk only it found malformed is one finding by id, saying
    the object was not established. Never drop it. A chunk the second reading also found malformed
    is reported by its (object, chunk) entries alone.
  - **Two audit events, with two action names.** Each goes out as soon as its reading returns, before
    the next store read; the comment at `:632-638` gives the reason.
    - After the first reading: `malformed-placement-seen`, once per malformed chunk, with the chunk id
      and the expected and actual lengths, saying the object is not established yet. It is a notice,
      not a finding: it feeds no report field and no counter. If the `pending:` scan or the second
      reading then fails, the chunk id is all the operator gets, and that is accepted.
    - After the second: `malformed-placement`, once per finding in the report, with object and chunk
      (or the chunk and "object not established"). Only this one ticks the counter.
  - **It needs a human (decided at Plan).** Nothing repairs such a record: GC keeps it, and
    reconstruction, rebalance and backfill skip it. ADR-0040 decision 4 already flags it NEEDS-HUMAN
    in two of those loops. So it belongs in `needs_human()`, and `is_clean()` follows, being
    written in terms of it. Update both doc comments.
  - **Not a session finding.** `sessions_settled()` and the restore-fence generation are unaffected: a
    bad committed placement says nothing about multipart sessions.
  - **"complete" stays.** The summary says INCOMPLETE only when a record could not be read. This one
    was read, and an existing test ties the word to `unresolvable` alone (`cli/tests.rs`, the
    agreement test ending near `:745`). Add the count to the summary line and to `emit_summary` (`:1839`).
  - **Verdicts from valid references stay.** Each reference is judged on its own (`:1288-1292`), so a
    chunk with a malformed reference can also be dangling, misplaced or under-replicated through a
    valid one. Do not suppress or change those verdicts.
  - **CLI.** `restore_verdict` (`crates/server/src/cli/custodian_role.rs:551`) gains the paragraph: what
    is damaged, what to repair, and to re-run. It speaks of the malformed **reference**, never of the
    chunk as a whole: that reference gave no verdict on the bytes, this pass marked none of the
    chunk's fragments, and a verdict on the same chunk elsewhere in the output comes from another
    reference and stands. It neither calls the data lost nor says it is safe. Use `named_records`
    (`:780`) for the capped list.
  - **Docs, same PR.** `docs/design/architecture/m4-first-deployment-blueprint.md:624-660` tells the
    operator the command "distinguishes five bills" and lists them. Add the sixth and correct the count.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 89 of 89 instrumentable changed lines executed (floor 80%); 89 of 280 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_690/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.69s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #690’s fix makes post-restore reconciliation name malformed committed placements and require human action; no implementation defect was found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted scope distinguishes unreadable metadata, malformed references, valid-reference verdicts and session fencing, with executable success criteria (`brief.md:16`, `brief.md:52`). |
| C2 Reproduction (red pre-fix) | PASS | The base omits damaged references and their audit evidence: independently stashing production changes yields seven assertion failures while the healthy control passes (`reviewer-red-green.log:10`, `reviewer-red-green.log:75`). |
| C3 Change | PASS | Operators receive repair targets and a failing exit status without widening reclamation authority; all five changed files match the supplied patch (`target/crates/server/src/cli/custodian_role.rs:485`, `target/crates/custodian/src/restore.rs:1419`, `reviewer-grounding.log:1`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch gives 8/8 passing regressions; full CI is supported by frozen passing evidence, with the local advisory-gitlink caveat below (`reviewer-red-green.log:111`, `gate-logs/C4-ci.log:6101`, `reviewer-ci.log:4834`). |
| C5 Causal adequacy | PASS | Both readings contribute findings before subsequent failure points, and valid references keep their verdicts; all 18 compilable diff mutants are caught (`target/crates/custodian/src/restore.rs:706`, `target/crates/custodian/src/restore.rs:1582`, `reviewer-mutants-custodian-capped.log:3`, `reviewer-mutants-server-capped.log:3`). |
| T1 Structure | PASS | Shared placement classification and escaped record naming preserve the existing metadata boundary and trait seams (`target/crates/core/src/metadata/chunk_map.rs:126`, `target/crates/custodian/src/restore.rs:1500`, `target/crates/custodian/src/restore.rs:1595`). |
| T2 Shape | PASS | Deduplication and deterministic ordering identify each repair target distinctly; the CLI counts names beyond its display cap (`target/crates/custodian/src/restore.rs:1508`, `target/crates/custodian/tests/restore_malformed_placement.rs:379`, `target/crates/server/src/cli/tests.rs:777`). |
| T3 Runtime | PASS | Production-pass tests preserve malformed fragments, mark the genuine stray, retain findings through store faults, and leave session completion intact; no new I/O or clock source is introduced (`target/crates/custodian/tests/restore_malformed_placement.rs:328`, `target/crates/custodian/tests/restore_malformed_placement.rs:443`). |
| T4 Contribution | N/A | Commit/PR artifacts are absent by design and require the substantive audit at publish; path-based prior-art checks completed separately (`gate-logs/T4-contribution.log:10`, `reviewer-prior-art.json:2`). |
| T5 Judgment | PASS | Settled Plan choices remain coherent: “complete” describes the reading, malformed references require human repair, and other references’ verdicts stand; the capability-probe smell-test does not trigger (`brief.md:69`, `target/crates/server/src/cli/custodian_role.rs:685`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the named placement-repair and rerun guidance is actionable during an actual restore — tests establish reporting behavior, while operational usability still requires sign-off (`target/docs/design/architecture/m4-first-deployment-blueprint.md:652`). |

Source citations use `target/`, the supplied `$PDCA_TARGET`. Every affected base and patched blob matches `patch.diff`; there is no stale-source caveat. Stash/pop restored the patch and added test byte-for-byte (`reviewer-grounding.log:1`, `reviewer-red-green.log:114`).

- **Independent behavior evidence:** the same regression compiled on both trees, failed by assertion on the base, and passed all eight cases after restoration. The CLI agreement and capped-list tests also passed during the workspace run (`reviewer-ci.log:3229`, `reviewer-ci.log:3247`). The TiKV crate and server feature checks both passed (`reviewer-tikv.log:107`, `reviewer-tikv.log:208`).
- **CI snapshot limitation:** the disposable repository omits `.github/advisory-db` from both its base tree and index, although `.gitmodules` declares it. This causes the unchanged advisory-pin test to fail and prevents the local dependency audit (`target/xtask/tests/advisory_db.rs:65`, `reviewer-ci.log:4834`, `reviewer-ci.log:4852`). The frozen run passed that test, fetched the pinned database, and passed the dependency audits (`gate-logs/C4-ci.log:4909`, `gate-logs/C4-ci.log:5349`, `gate-logs/C4-ci.log:5373`, `gate-logs/C4-ci.log:5395`). The local aggregate exited 1 with exactly these two failures. Formatting, Clippy/build, docs, conformance, statics, deployment guard and DST passed, including the seeded restore mark-safety property (`reviewer-ci.log:5432`). C4 uses the frozen evidence for the snapshot-dependent checks. This is a target-state limitation, not a patch defect.
- **Mutation and coverage evidence:** the frozen mutation run timed out on its unmutated baseline and tested no mutants (`gate-logs/C5-mutants.log:12`, `gate-logs/C5-mutants.log:1183`). Independent per-crate reruns with lint caps enabled exercised the added custodian regression and the server’s `restore_` unit tests: 17 custodian mutants and one server mutant were caught, with zero survivors. Three generated mutations are type-invalid because their replacement types lack `Default`. Frozen diff coverage reports 89/89 instrumentable changed lines executed, with 191 other changed lines unscored (`gate-logs/C4-diff-cov.log:1170`, `gate-logs/C4-diff-cov.log:1183`). The instance-scoped coverage wrapper was adjudicated from its captured log.
- **Prior art and review protocol:** GitHub merged history was queried for every affected path, and changed-file lists for all 28 closed, unmerged PR search results were intersected with those paths. Only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps, in `restore.rs`; its change concerns unreadable/segmented maps and retains the malformed-placement skip. The path history includes the earlier restore-containment work. Results are saved in `reviewer-prior-art.json:10` and `reviewer-prior-art.json:474`. The frozen three-pass review reports no findings (`gate-logs/T4-batch-review.log:10`). Publication-artifact deferral remains N/A and requires its publish-time rerun.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 690 / restore-reports-malformed-placement

**Verdict: I tried to refute the evidence, the fix and the gate claims, and could not.** I found no
input that breaks the fix, so nothing here is marked NEEDS-HUMAN. The three small observations at the
end are for information; none is worth a rebuild on its own.

I re-ran everything below in a scratch clone of `$PDCA_TARGET`, not just from the gate logs.

## Refutation attempts that failed

- **Red→green evidence holds.** `crates/custodian/tests/restore_malformed_placement.rs`: with the fix,
  8 passed. With only `crates/custodian/src/restore.rs` reverted to the base, 7 failed, all by assertion
  and none by a compile error. The eighth, `:480`, is the criterion (7) control, meant to pass on both.
  Every leg calls the production `reconcile_after_restore`; only the stores are doubles.
- **The tests are not passing for the wrong reason.** `cargo mutants --in-diff` on the `wyrd-custodian`
  half, run against this test and `restore_reconcile`: 19 mutants, 7 caught, 12 unviable, 0 missed.
  This covers that half of the still-pending C5 row only.
- **The CLI half is pinned.** C4-verify never turns it red, because its tests name the new field. By
  hand: dropping `restore.rs:448` from `needs_human()` fails the agreement test, and suppressing the
  paragraph in `crates/server/src/cli/custodian_role.rs` fails two tests.
- **Shapes the tests leave out behave correctly.** Added as probes:
  - A malformed placement inside a **segmented** object's `seg:` record is named under its `inode:` key,
    with nothing marked.
  - A record malformed at the first reading and **undecodable** at the second gives the chunk-only
    finding plus an `unresolvable` entry. A genuine stray beside it is withheld, as the one-reading rule
    requires.
  - A record **replaced by one naming a different chunk** between the readings still reports the old
    chunk, and its fragment is not marked.
  - **One object** holding a malformed and a valid reference to the same chunk gets both the finding and
    the dangling verdict. A truncated RS vector (1 entry of 3) is reported with the right lengths.
- **Event ordering is right.** The notice (`restore.rs:706`) precedes the `pending:` scan and the finding
  (`:717`) precedes the fleet listing, so neither can be lost to the next `?`.

## Observations (no action required)

- `crates/custodian/src/restore.rs:1808`: **the counter rule has no test.** The brief says only
  `malformed-placement` ticks the counter. Deleting this line, or also ticking it from
  `emit_malformed_seen` (`:1793`), leaves all 8 tests green, and no other test names the counter. So
  C4-diff-cov's 100% means this line ran, not that it was checked. The code is correct today, and no
  sibling `restore_*` counter is asserted by a test either, so I am not sending it back for this.
- `crates/server/src/cli/custodian_role.rs:688` (and
  `docs/design/architecture/m4-first-deployment-blueprint.md:657`): **one sentence is inaccurate in one
  narrow case.** The text says a verdict on the same chunk elsewhere "comes from another reference to
  it". In criterion (6)'s second shape (`restore_malformed_placement.rs:410-419`) the DANGLING verdict
  for `0xAB` comes from the *same* record, repaired between the readings. The verdict still stands, but
  an operator could look for a second object that does not exist. The brief prescribed this wording, and
  the case needs a write during a pass that is run with writers stopped.
- C4-verify's summary says "8 test(s) ran red". Its own log shows 7 failed and 1 passed. The PASS is
  right; the count is of tests run, not tests that failed.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: patch-introduced correctness defects (including test fidelity), and actionable reuse, simplification, or efficiency issues.

Reviewed attribution and deduplication across both readings (`crates/custodian/src/restore.rs:1582`), preservation of fragment protection (`crates/custodian/src/restore.rs:1420`), CLI reporting and capped names (`crates/server/src/cli/custodian_role.rs:675`), and the regression assertions (`crates/custodian/tests/restore_malformed_placement.rs:285`), grounded in `$PDCA_TARGET`.

Validation evidence: frozen CI and CLI tests passed; the new integration suite passed all eight tests, with seven assertion failures and one passing control on the base. Frozen diff coverage reports 89/89 instrumentable changed lines executed. Tests were not re-run in this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/chunk maps, fragment durability, audit/event log; boundaries: metadata/control plane → custodian (L4), custodian → D servers, custodian → admin/operator output (§14.1–§14.2).

No security findings. The diff strengthens malformed-placement reporting without weakening an existing defence.

- **Premature-GC protection remains intact.** `crates/custodian/src/restore.rs:1501` still validates placement before expansion; the attributed collection still protects every fragment of a malformed chunk through `crates/custodian/src/restore.rs:1420` and the mark gate at `crates/custodian/src/restore.rs:794`. This preserves §14.5 “Premature GC” and ADR-0040 decision 4.
- **Audit and operator reporting improve.** Malformed references now withhold a clean verdict (`crates/custodian/src/restore.rs:448`), use escaped record names (`crates/custodian/src/restore.rs:1595`), and emit identifiers and length counts on the existing audit channel (`crates/custodian/src/restore.rs:1807`). No key material, credentials or object contents are added to output (§14.4 Repudiation / Information disclosure; ADR-0011). The runbook describes the new outcome at `docs/design/architecture/m4-first-deployment-blueprint.md:652`; no threat-model boundary changes require an update.
- **Relevant abuse-case assertions remain.** `crates/custodian/tests/restore_malformed_placement.rs:319` checks the exact orphan-mark set; `crates/custodian/tests/restore_malformed_placement.rs:425` checks protection when only the second reading finds malformed placement. The existing multipart refusal test remains at `crates/server/tests/s3_multipart_complete.rs:2283` (§14.6–§14.7 Premature GC / Multipart publication from a restored image). No missing abuse-case test identified for this diff.

Reading review only; no build or tests run. Frozen C4-ci evidence records the relevant tests passing. C4-verify records all eight new tests passing with the fix, and seven assertion failures plus one passing control without it.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The C5 mutation gate tested no mutants because \`cargo test\` failed or timed out on the unmutated baseline. | gate-logs/C5-mutants.log:12 | C5-mutants |
| IMPL | P3 | Nothing tests the rule that only \`malformed-placement\` ticks the counter: deleting the tick, or also ticking from \`emit\_malformed\_seen\`, leaves every test green. | crates/custodian/src/restore.rs:1808 | advisory-adversary |
| IMPL | P3 | The NEEDS-HUMAN paragraph and the runbook say a verdict on the same chunk comes from "another reference to it", which misleads when the same record was repaired between the two readings. | crates/server/src/cli/custodian\_role.rs:688 | advisory-adversary |

Proposed follow-up issues (IMPL P3):

* C5 mutants-in-diff: unmutated baseline fails/times out on wyrd workspace, no mutants tested
* Assert restore malformed-placement counter ticks only on attributed findings, not the first-read notice
* Clarify restore malformed-reference paragraph/runbook for a record repaired between the two readings

Notes: The two \[human\] items in §6 are the Plan-review findings. The brief's Plan-review response says both were addressed: the brief now has a chunk-only \`malformed-placement-seen\` notice plus attributed findings, and criterion \(5\) and the two shapes of criterion \(6\) cover the cases. The patch, reviewer and adversary confirm that behaviour, so the human should be able to tick both. Gating gates are green. C4-verify shows a genuine red→green \(7 assertion failures plus 1 control on base, 8/8 with the fix\). The reviewer's local CI failures, a missing advisory-db submodule and a blocked network, are snapshot limitations; the frozen C4-ci run passed. C4-verify's "8 test\(s\) ran red" summary counts tests run, not tests failed, which is cosmetic.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Confirm the named placement-repair and rerun guidance is actionable during an actual restore — tests establish reporting behavior, while operational usability still requires sign-off (`target/docs/design/architecture/m4-first-deployment-blueprint.md:652`).
- [x] **Immediate audit attribution conflicts with the success criterion.** `brief.md:21` requires one event per finding containing both object and chunk; `brief.md:53-54` requires emission when each reading returns, before the next store read, while `brief.md:69-71` excludes changes to `ReferenceSet`. But `crates/custodian/src/gc.rs:1292` and `:1467` retain only chunk ID and length mismatch, discarding the object key. After that read, `crates/custodian/src/restore.rs:641-651` can fail in `pending_chunks` before the object-attributing second scan. At that point an event with both names is impossible. Even on a successful, unchanged store, immediate chunk-only emission followed by attributed emission produces two events for the same damage. The first-read-only fallback at `brief.md:50-52` does not settle this normal two-read case. Revise the brief to specify provisional versus attributed events, their counting/deduplication, and the weaker attribution available on an early error; require a fault test between the two committed reads. Alternatively, explicitly widen scope to retain attribution in the first reader.
- [x] **The promised CLI explanation can contradict the existing verdict.** `brief.md:49-52` includes damage seen only by the first read, but `brief.md:65-66` requires saying the bytes were neither judged nor marked and forbids calling them lost because the pass did not judge them. If the first read sees malformed placement and the second sees valid placement for that chunk, `crates/custodian/src/restore.rs:1452` includes the valid reference and `:842-875` judges it, reporting DANGLING when no fragments exist. The same overlap can occur with two objects sharing a chunk ID: `restore.rs:1288-1292` explicitly requires judging each valid reference independently. Thus the new paragraph could deny a judgment the same report makes; suppressing those existing judgments would introduce an additional behavior change. Specify that the malformed reference supplies no trustworthy placement verdict, preserve judgments from valid references, and add a first-malformed/second-valid case to the success criterion.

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
- By / date: Eduard Ralph / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Correct "comes from another reference" in the restore message and runbook for a record repaired between the two reads.
- Test that only `malformed-placement` ticks the restore counter, not the early notice.
- Extend #694 to cover repairing a malformed placement.
