# Result — issue 1281 / custodian-readers-contain-oversized-values

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the custodian's readers contain and report a row whose value they cannot decode, but
  they `?` a store that refuses to return it. So once stores refuse values over 100,000 bytes (#674,
  the last sibling), one oversized `inode:`, `pending:`, `orphan:`, `part:` or cursor row would fail
  every GC, restore, backfill, rebalance, reconstruction or retirement pass until a human repaired
  it.
- Success criterion: `crates/custodian/tests/oversized_value_readers.rs` passes, RED on this
  child's base and GREEN with the change. It drives the public entry points (`reconcile_step`,
  `backfill::reconcile`, `restore::reconcile_after_restore`, `desired_state`) over a test-local
  wrapper on in-memory redb that refuses values over 100,000 bytes with the typed error child-1
  added to `wyrd-traits`. It shows:
  (a) **equivalence:** for each changed reader, a run with an oversized row under key K gives the
  same contained / unresolvable / held / skipped result and counters as a run with a short
  undecodable value under K. Message text may differ;
  (b) **no healthy row lost:** healthy rows on both sides of the oversized one, in the same page or
  the same `scan`, are handled as before;
  (c) **protection:** an oversized owned entry whose key names its chunk holds that chunk whole; an
  oversized `part:` record makes the staged class incomplete;
  (d) **positions:** an oversized GC orphan, retirement or reaper cursor, owned-walk position or
  bookmark restarts its walk from the head and is replaced or cleared, as an unusable one is today;
  (e) **replaced or left records:** an oversized orphan-identity lap record or marker is replaced by a
  new lap, and an oversized mark on a position a committed object's move vacates does not stop it.
  Each case also runs on plain in-memory redb with 100,001 bytes that do not decode.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: how `wyrd-custodian`'s readers handle the typed error (Design §1-§6). / out of scope:
  the error type and the core readers (child-1); any store raising it, the contract text and the
  conformance suite (sibling); moving a reader between `scan` and `scan_page` (its snapshot must not
  change); making `draining_servers` report what it skips.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (117 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.1% — 496 of 516 instrumentable changed lines executed (floor 80%); 516 of 1057 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.68s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — NOT COMPLETED

The reviewer did not produce a verdict table (reviewer leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=16G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.).

<!-- pdca:leaf-status human-empty -->

Failure class: **substantive — needs a human.** The leaf ran but did not yield a usable verdict; do not assume an infra blip. See `check-review.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — re-run the Check reviewer; this bundle has no advisory review and must not be accepted until one exists.

### Advisory — adversary

# Adversarial review: issue 1281, round 2

**Verdict: both sign-off fixes hold, but the new settle step breaks on two inputs, and one reader was missed.** I ran everything below on a scratch copy of the target. Each "Reproduced" line comes from a throwaway test over the patch's own harness.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:704-711` (`names`, called from `settle`, `:641-690`): `settle` re-reads the placement with the liberal `ChunkRef::fragments`, so a malformed placement gets a confident answer. `crates/core/src/metadata/chunk_map.rs:115-125` says every maintenance loop goes through `checked_fragments`, and the other loops in this crate do. It goes wrong both ways, silently. Two of the six T4 rows report this, and they are correct.
  - Reproduced, position hidden: the placement `[2,3,1]` vacates server 1, and the record is rewritten as `[2,3]` before the settle commit. `settle` writes a fresh `orphan:` mark and names nothing. If a human restores `[2,3,1]`, that mark stands on a named position, which the module doc forbids.
  - Reproduced, position invented: the placement `[2,1,3]` is rewritten as `[2]`. Identity fill "names" server 1, so no mark is written and nothing is reported.
  - An undecodable record at the same point correctly gives `MarkLeft::Unsettled`. A malformed placement should too. No test covers it.

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:655-662`: `settle` overwrites another move's live pre-mark. `Vacated::Stamped` matches any structured mark, including one a second mover has just written to come back to this position. Its adoption has not landed, so the record check still passes.
  - Reproduced: `{"orphaned_at_millis":…,"event":"repoint:the-other-move"}` becomes the legacy mark `10000000000`. The second mover's adoption requires those exact bytes, so it must then lose (read from `adopt`, not run).
  - Reproduced: with no fragment on that server, the next GC pass after grace sweeps the downgraded mark. Left alone, the same pre-mark is kept.
  - This removes the `event-may-await-write` protection (`crates/custodian/src/gc.rs:304-314`). A write that lands late with an unknown outcome is then unmarked for good. It also contradicts `premark.rs:64-67` ("only the adoption deletes it").
  - The harm needs a rare chain of races, but the fix is small: leave a mark already as young as the adoption. The seeded property 24 has a second mover but never asserts that its pre-mark survives.

- NEEDS-HUMAN [impl] — `crates/custodian/src/reaper.rs:1586` (`lost_any`, called at `:1535`): this reader was missed, and it breaks success criterion (a). When a session record is damaged between the reaper's read and its fence commit, the re-read goes through core's `lost`, which returns the refusal as an error. The caller then holds the session as `store-fault` (`:872-875`).
  - Reproduced with `abandoned(mpu 2).landing_under_a_pass()`. A short undecodable value gives `reaper_fences_lost=1` and no held event. A refused value gives `reaper_fences_lost=0`, `reaper_sessions_held=1` and a `store-fault` audit event for a healthy store.
  - The same race is handled and tested in the session leg, the restore fence and GC's sweep. The harm is a wrong operator signal, not data loss. The reaper can classify the refusal itself, without touching core.

- NEEDS-HUMAN [human] — `crates/custodian/src/premark.rs:594` and `:621-690`: the remaining grace gap is wider than the one accepted at sign-off, which named only a crash between the two commits. An ordinary overlapping GC pass is enough, and nothing reports it.
  - Reproduced: the refused mark is replaced by an expired one, the adoption lands, and GC runs before the settle commit. The vacated fragment is deleted with the clock not advanced at all. The move answers `Changed`, and `settle` writes a fresh mark over nothing and returns `Ok(None)`, so no `unsettled-vacated-mark` is emitted.
  - The module doc (`:107-112`) and `06-runtime-view.md` do disclose the GC case. Three of the six blocking T4 rows are this gap.
  - Decision needed: accept it and record that for T4, or ask for a durable follow-up or at least an audit event when `settle` finds the mark gone or `reclaiming` after first reading it as stale.

## Tried and could not refute

- **Red→green evidence.** All 117 tests pass with the patch. `gate-logs/C4-verify.log` shows 60 failing with production reverted. No plain-redb leg is among them, as the brief predicts. The tests drive the public entry points. The gate's "117 test(s) ran red" wording overstates this: 57 of them passed.
- **Sign-off item 1 (grace window).** With `settle` disabled, which is round-1 behaviour, 8 tests fail across the two test files, on flat and segmented maps. The loops stop at their first failing variant, so I did not see the replaced and cleared marks fail separately.
- **Sign-off item 2 (`sessions.rs:600`).** Removing `pins_session = true` fails `an_unread_owned_entry_outlives_a_session_that_changed`, and only that test.
- **Weak tests on the new code.** `C5-mutants` is still deferred, so I ran a narrow sweep of `settle`, `names`, `chunks_of`, `Vacated::read` and `adopt`: 19 mutants, 6 caught, 13 unviable, none survived. A second sweep, over the lap and owned-walk code, hit my time limit before finishing. Its only survivors on changed lines were two in the byte-cost sum at `sessions.rs:590`, and I ran it without the other retirement test files.
- **Other missed readers.** Searching `crates/custodian/src` for direct `get`, `scan` and `scan_page` calls left only the `Observed` wrapper, which is handled. The reaper case above comes through a core helper.
- **Lap record begun without its precondition.** I found no judgement that rests on a read made before the begin. The seeded race legs ran green in `gate-logs/C4-ci.log`.
- **T4 row on `sessions.rs:599` (no seeded coverage).** Settled: it is deferred to #660, with an in-code marker at `sessions.rs:264`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [human] — `crates/custodian/src/premark.rs:600`: The post-adoption refresh still permits premature reclamation during an otherwise successful move. If the refused mark is replaced with an expired stamp before adoption, GC can read the newly moved placement and that old stamp, then claim and delete the vacated fragment before `settle` refreshes it. Settlement leaves a `reclaiming` mark alone (`crates/custodian/src/premark.rs:658`). This breaks the grace owed to readers holding the old placement without requiring a crash. The new DST starts GC only after the move and competing writers finish (`crates/dst/tests/custodian.rs:9423`), so its passing result does not cover this interval. Beyond the crash gap acknowledged in the brief, accepting this live-GC gap versus adding protection spanning both commits needs an explicit architectural decision.

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:709`: Settlement retries bypass strict placement validation. After a lost CAS, a concurrently rewritten record containing the same chunk with a nonempty, wrong-length placement reaches `names`, which uses liberal `fragments()` and can conclude the position is unnamed. Settlement then pins those malformed bytes and writes a fresh mark instead of holding and reporting the uncertain placement (`crates/custodian/src/premark.rs:674`). Use the existing `ChunkRef::checked_fragments()` helper and propagate malformed placement as an unsettled mark; cover malformed flat-root and segment rereads in the settlement-race tests.

No additional reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no builds were rerun. CI, red/green verification, and diff coverage passed; the frozen T4 batch review failed. The brief's settled deferrals were not re-raised.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/chunk maps, lease/fence state and durability audit; boundaries: zonal metadata/coordination → fenced custodian → D-server deletion (§14.1–14.2).

- NEEDS-HUMAN [human] — **Reader-safe grace is weakened by the two-commit move.** `crates/custodian/src/premark.rs:594` omits the refused vacated mark's precondition; adoption commits before settlement at `crates/custodian/src/premark.rs:606`. A concurrent replacement can therefore leave an expired mark visible to GC after the placement moves, allowing reclamation inside an old reader's grace. An interrupted settlement also leaves no durable retry obligation, as `crates/custodian/src/premark.rs:107` acknowledges. The brief explicitly permits separate commits, so retaining this exposure versus requiring durable GC protection needs a security-scope decision against **§14.5 Premature GC**. The new DST case awaits the completed move at `crates/dst/tests/custodian.rs:9376` before running GC at `crates/dst/tests/custodian.rs:9435`; it does not assert **§14.6–14.7** protection during the interval or after interruption. Those cases should assert that the old reader's fragment survives its full grace.

- NEEDS-HUMAN [impl] — **Settlement retries bypass strict placement validation.** After a conflict, `crates/custodian/src/premark.rs:674` decodes the changed placement record, but `crates/custodian/src/premark.rs:709` uses liberal `ChunkRef::fragments()` to decide whether the position is still named. Decode permits non-empty, wrong-length placements; this expansion silently fills missing entries and can authorize an orphan-mark write from untrusted placement evidence. Treat a malformed placement for the affected chunk as unknown, report it and withhold settlement, using the existing strict classifier. Add the malformed-placement case beside `crates/custodian/tests/oversized_value_readers.rs:1747`. This weakens the metadata-to-custodian validation boundary supporting **§14.5 Premature GC** (ADR-0040 decision 4; ADR-0045 decision 3). GC's separate malformed-placement hold remains intact; this finding does not establish immediate deletion through that hold.

- **Threat-model currency:** `docs/design/architecture/06-runtime-view.md:44` now explicitly describes premature reclamation between the two mutations, but `docs/design/architecture/14-threat-model.md:103` still states the reader-safe mitigation without this exception, and **§14.8–14.9** record neither its acceptance nor its disposition. If retained, document the precise limitation and corresponding **§14.7** test coverage in the threat model.

These refusal-path concerns are latent until a production store raises the typed ceiling error; this patch adds the consumers. No additional leak, transport, tenant-isolation or supply-chain weakening found. Read-only review: no build or tests run; frozen CI and red/green evidence inspected. The explicit #660 and #1303 deferrals are not re-raised.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 4 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched rubric review is red with 6 unchecked blocking rows: 3 on the premark.rs:594 grace gap, 2 on premark.rs:709 placement validation, and 1 on the sessions.rs:599 seeded-coverage gap. | — | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P1 | settle's helper \`names\` re-reads a concurrently rewritten placement with the liberal ChunkRef::fragments instead of checked\_fragments, so a malformed placement either invents or hides the vacated position. | crates/custodian/src/premark.rs:704-711 | advisory-adversary, advisory-code-review, advisory-security-review, T4 batch review \(2 rows\) |
| IMPL | P1 | The reaper's fence re-read \`lost\_any\` was missed: when the session record is refused, core's \`lost\` returns an error and the session is held as store-fault. | crates/custodian/src/reaper.rs:1586 | advisory-adversary |
| HUMAN | P1 | The Check reviewer leaf failed \(codex exited with status 1\), so this bundle has no advisory verdict table. | — | check-review \(reviewer leaf\) |
| HUMAN | P1 | A refused vacated mark replaced by an expired one lets an ordinary overlapping GC pass reclaim the vacated fragment between the adoption commit and settle, inside the old readers' grace, and nothing reports it. | crates/custodian/src/premark.rs:594 | advisory-adversary, advisory-code-review, advisory-security-review, T4 batch review \(3 rows\) |
| IMPL | P2 | settle's Vacated::Stamped branch re-stamps any structured mark, overwriting a second mover's live pre-mark with a legacy stamp. | crates/custodian/src/premark.rs:655-662 | advisory-adversary |
| IMPL | P3 | The threat model still states the reader-safe grace mitigation without the two-commit exception that 06-runtime-view.md now documents. | docs/design/architecture/14-threat-model.md:103 | advisory-security-review |
| IMPL | P3 | Deleting a refused owned entry under the session-only guard has no seeded Tier-0 coverage. | crates/custodian/src/retirement/sessions.rs:599 | T4 batch review |
| HUMAN | P3 | The size backstop reports an oversized slice: 226 KB of production logic across 16 production files. | — | size backstop |

Proposed follow-up issues (IMPL P3):

* Document the two-commit move grace gap in the threat model \(§14.5/§14.7-14.9\)
* Seeded coverage of the refused owned-entry delete in the session walk \(#660\)

Notes: The literal gates pass: the new test runs red→green \(60 of 117 fail on base\), xtask ci is green, and diff coverage is 96%. Even so, the adversary reproduced a missed reader \(reaper lost\_any\) that breaks criterion \(a\)'s equivalence, and the gating T4 gate is red. The three T4 rows on premark.rs:594 cannot clear until the human decides on the live-GC grace gap, by accepting it or demanding protection; if accepted, they should be recorded-rejected along with the #660 row. The reviewer leaf must be re-run before any accept. Minor point: the C4-verify wording '117 test\(s\) ran red' overstates the result, since 57 of those tests passed on base.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] leaf produced no usable verdict (needs a human) — re-run the Check reviewer; this bundle has no advisory review and must not be accepted until one exists.
- [ ] `crates/custodian/src/premark.rs:704-711` (`names`, called from `settle`, `:641-690`): `settle` re-reads the placement with the liberal `ChunkRef::fragments`, so a malformed placement gets a confident answer. `crates/core/src/metadata/chunk_map.rs:115-125` says every maintenance loop goes through `checked_fragments`, and the other loops in this crate do. It goes wrong both ways, silently. Two of the six T4 rows report this, and they are correct.
- [ ] `crates/custodian/src/premark.rs:655-662`: `settle` overwrites another move's live pre-mark. `Vacated::Stamped` matches any structured mark, including one a second mover has just written to come back to this position. Its adoption has not landed, so the record check still passes.
- [ ] `crates/custodian/src/reaper.rs:1586` (`lost_any`, called at `:1535`): this reader was missed, and it breaks success criterion (a). When a session record is damaged between the reaper's read and its fence commit, the re-read goes through core's `lost`, which returns the refusal as an error. The caller then holds the session as `store-fault` (`:872-875`).
- [ ] `crates/custodian/src/premark.rs:594` and `:621-690`: the remaining grace gap is wider than the one accepted at sign-off, which named only a crash between the two commits. An ordinary overlapping GC pass is enough, and nothing reports it.
- [ ] `crates/custodian/src/premark.rs:600`: The post-adoption refresh still permits premature reclamation during an otherwise successful move. If the refused mark is replaced with an expired stamp before adoption, GC can read the newly moved placement and that old stamp, then claim and delete the vacated fragment before `settle` refreshes it. Settlement leaves a `reclaiming` mark alone (`crates/custodian/src/premark.rs:658`). This breaks the grace owed to readers holding the old placement without requiring a crash. The new DST starts GC only after the move and competing writers finish (`crates/dst/tests/custodian.rs:9423`), so its passing result does not cover this interval. Beyond the crash gap acknowledged in the brief, accepting this live-GC gap versus adding protection spanning both commits needs an explicit architectural decision.
- [ ] `crates/custodian/src/premark.rs:709`: Settlement retries bypass strict placement validation. After a lost CAS, a concurrently rewritten record containing the same chunk with a nonempty, wrong-length placement reaches `names`, which uses liberal `fragments()` and can conclude the position is unnamed. Settlement then pins those malformed bytes and writes a fresh mark instead of holding and reporting the uncertain placement (`crates/custodian/src/premark.rs:674`). Use the existing `ChunkRef::checked_fragments()` helper and propagate malformed placement as an unsettled mark; cover malformed flat-root and segment rereads in the settlement-race tests.
- [ ] **Reader-safe grace is weakened by the two-commit move.** `crates/custodian/src/premark.rs:594` omits the refused vacated mark's precondition; adoption commits before settlement at `crates/custodian/src/premark.rs:606`. A concurrent replacement can therefore leave an expired mark visible to GC after the placement moves, allowing reclamation inside an old reader's grace. An interrupted settlement also leaves no durable retry obligation, as `crates/custodian/src/premark.rs:107` acknowledges. The brief explicitly permits separate commits, so retaining this exposure versus requiring durable GC protection needs a security-scope decision against **§14.5 Premature GC**. The new DST case awaits the completed move at `crates/dst/tests/custodian.rs:9376` before running GC at `crates/dst/tests/custodian.rs:9435`; it does not assert **§14.6–14.7** protection during the interval or after interruption. Those cases should assert that the old reader's fragment survives its full grace.
- [ ] **Settlement retries bypass strict placement validation.** After a conflict, `crates/custodian/src/premark.rs:674` decodes the changed placement record, but `crates/custodian/src/premark.rs:709` uses liberal `ChunkRef::fragments()` to decide whether the position is still named. Decode permits non-empty, wrong-length placements; this expansion silently fills missing entries and can authorize an orphan-mark write from untrusted placement evidence. Treat a malformed placement for the affected chunk as unknown, report it and withhold settlement, using the existing strict classifier. Add the malformed-placement case beside `crates/custodian/tests/oversized_value_readers.rs:1747`. This weakens the metadata-to-custodian validation boundary supporting **§14.5 Premature GC** (ADR-0040 decision 4; ADR-0045 decision 3). GC's separate malformed-placement hold remains intact; this finding does not establish immediate deletion through that hold.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- [ ] size backstop — this slice is behaving oversized: production logic is 226 KB, tests 162 KB (threshold 150 KB of logic); patch touches 16 production file(s), 4 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Rebuild for three local fixes. The rest of the round-2 patch holds: keep its design and tests, and add to them. Both round-1 fixes were confirmed. All three bugs below were reproduced at sign-off. (Paths are the round-2 patched tree.) 1. BUG, must fix: `settle` trusts a malformed placement. `names` (`crates/custodian/src/premark.rs:704-711`) uses the liberal `ChunkRef::fragments` on the re-read record. ADR-0040 decision 4 requires `checked_fragments` in maintenance code. - Seen: `[2,3,1]` rewritten as `[2,3]` before the settle commit gets a fresh mark; `[2,1,3]` rewritten as `[2]` gets none. Neither is reported. - Fix: a malformed placement of the affected chunk gives `MarkLeft::Unsettled` and writes nothing, as an undecodable record does. - Tests: both cases, for a flat root and a `seg:` record, beside `a_vacated_marks_second_write_is_raced`. 2. BUG, must fix: `settle` overwrites another move's live pre-mark (`premark.rs:655-662`). `Vacated::Stamped` also matches a structured pre-mark a second mover has just written to return to this position. - Seen: `{"orphaned_at_millis":10000000000,"event":"repoint:the-other-move"}` became the legacy mark `10000000000`. - Suggested fix: leave a mark that is already at least as young as the adoption. An older stamp must still be re-stamped. - Tests: the pre-mark survives byte for byte; the seeded vacated-mark race in `crates/dst/tests/custodian.rs` also asserts the second mover's pre-mark survives. 3. BUG, must fix: a missed reader, which breaks success criterion (a). `lost_any` (`crates/custodian/src/reaper.rs:1577`, called at `:1535`) goes through core's `lost`, whose session `get` returns the refusal as an error. - Seen with `abandoned(mpu 2).landing_under_a_pass()`: a short undecodable value gives `reaper_fences_lost=1` and no hold; a refused one gives `reaper_fences_lost=0`, `reaper_sessions_held=1` and a `store-fault` event. - Fix: classify a refused session record as moved, in the reaper; core's readers are out of scope. - Test: that case through `same_as_undecodable`, on both stores. Add the row to the build-notes audit, and check for other reads that reach the store through a core helper. Not in this round: the gap between the adoption and `settle` (`premark.rs:594`, three of the six batch-review rows). Closing it needs a durable record and is not a local fix, so do not attempt it. Keep the code and `06-runtime-view.md` describing it honestly. No tracking issue number was given at sign-off, so do not invent a `deferred:` marker; list it as open in `build-notes.md`. The batch-review row on `retirement/sessions.rs:599` (seeded coverage) is already deferred to #660, which is open. Put a `// deferred: #660` marker at that site too, since the existing one is at `:264`. Size: the brief already accepts it. Keep this as one slice.
- By / date: Eduard Ralph / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
