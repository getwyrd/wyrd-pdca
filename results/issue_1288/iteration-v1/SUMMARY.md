# Result — issue 1288 / published-write-answers-success

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a write that has taken effect can answer an error. Once the publishing commit lands, the
  write deletes its `pending:` entries in a second commit, `write::release`, and passes that commit's
  failure on with `?` (`crates/server/src/lib.rs:479-482`). A client told that its PUT or CopyObject
  failed may retry it over a later write. The same `?` follows the publishing commit in both functions
  behind `wyrd put`: `write_new_object` (`crates/core/src/write.rs:569`) and `write_new_object_placed`
  (`:641`).
- Success criterion: once the publishing commit has answered `Committed`, the write answers success,
  whatever happens to the removal of its pending entries. A new test,
  `crates/server/tests/published_write_release_fault.rs`, uses a metadata store that fails every commit
  that only deletes `pending:` keys:
  (a) a buffered PUT, a streaming PUT (new key and overwrite of each) and a CopyObject through
  `Gateway`, and `write_new_object` and `write_new_object_placed`, all answer success. The
  PUT and copy answers carry the same facts as with a healthy store, and the object reads back whole;
  (b) the same when the removal answers `CommitUnknownResult`, in both forms that error can take: the store
  did not apply the batch, and the store **did** apply it and then answered the error;
  (c) the failed removal is reported: one warning event per write, naming the key or the write, the number
  of entries whose removal was **attempted**, and the cause. It says that they may have been left behind.
  It does not say that they were, nor how many: after `CommitUnknownResult` nobody knows
  (`crates/traits/src/lib.rs:208-216`, `:243-250`). The text holds in both forms of (b);
  (d) entries left behind do no harm: the object is still readable, and an overwrite and a delete of it
  succeed afterwards;
  (e) a **publishing** commit that fails or loses still answers its error or conflict, exactly as today.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the answer of every write path that removes pending entries after a winning commit: the
  gateway's shared commit step and the two whole-write functions in core. `write::release` itself may
  keep reporting failure to callers that want to know. / out of scope: retrying the removal; how expired
  pending entries are removed. State the leftover's fate truthfully in the comment at the call. It costs no
  bytes: GC never reclaims a fragment a committed object names, and after a delete the grace mark
  outranks the expired lease (`crates/custodian/src/gc.rs:903-912`, `:945-957`). But nothing removes it
  while the object lives. Where the operator arms `--gc-expired-pending`, GC deletes the entry together
  with the chunk's last fragment (`gc.rs:671-682`); in the default deployment nothing ever does. A crash
  between the two commits leaves the same entry today, so this adds no new kind of leftover.
  **This is a partial fix of the issue, on purpose.** The issue also expects the entries to be "cleaned up
  later". #1301 (open) owns that: its first case is an object published by a writer that failed to release
  its leases, and it names #1288. It covers a custodian run with `--gc-expired-pending`; without the flag,
  the default, GC does not touch these entries by design (#557). Put `// deferred: #1301` at each site
  where the failed removal is reported, and name #1301 in the PR text.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 93.3% — 14 of 15 instrumentable changed lines executed (floor 80%); 15 of 53 changed lines were instrument
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.86s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defect found in #1288’s fix for writes reporting failure after publication when pending-entry cleanup fails.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The commit-point contract is falsifiable: confirmed publication must remain successful, uncertain cleanup must be reported honestly, and publication failures must remain failures (`brief.md:11`; `docs/design/architecture/06-runtime-view.md:40`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix while retaining the regression test produced four assertion failures and two passing publication-failure controls (`pdca-reviewer-1288-scratch/red.log:276`; `pdca-reviewer-1288-scratch/red.log:314`). |
| C3 Change | PASS | All three in-scope release callers preserve confirmed publication, while callers of the explicit fallible release API retain its contract (`crates/core/src/write.rs:444`; `crates/core/src/write.rs:684`; `crates/core/src/write.rs:759`; `crates/server/src/lib.rs:484`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently gives 6/6 passing tests; frozen full CI passes, with the local full-CI rerun limited by the snapshot’s missing advisory-db gitlink (`pdca-reviewer-1288-scratch/green.log:17`; `gate-logs/C4-ci.log:6791`; `pdca-reviewer-1288-scratch/ci.log:6097`). |
| C5 Causal adequacy | PASS | The erroneous post-publication error propagation is removed; applied/unapplied unknown cleanup outcomes are distinguished in tests, and publishing errors still escape before cleanup (`crates/core/src/write.rs:469`; `crates/server/src/lib.rs:475`; `crates/server/tests/published_write_release_fault.rs:178`; `crates/server/tests/published_write_release_fault.rs:695`). |
| T1 Structure | PASS | The policy remains behind the existing MetadataStore seam without new backend coupling, production clocks, or shared mutable globals (`crates/core/src/write.rs:463`; `pdca-reviewer-1288-scratch/ci.log:5368`). |
| T2 Shape | PASS | The four-file scope supplies one independent regression file using existing public paths, preserves the unsafe-code convention, and updates the living API behavior documentation (`crates/server/tests/published_write_release_fault.rs:19`; `crates/server/tests/published_write_release_fault.rs:391`; `docs/design/architecture/06-runtime-view.md:40`). |
| T3 Runtime | PASS | Cleanup retains one attempt under the backend termination contract; failed removal emits one warning, and retained entries permit subsequent read, overwrite, and delete (`crates/core/src/write.rs:469`; `crates/traits/src/lib.rs:1783`; `crates/server/tests/published_write_release_fault.rs:261`; `crates/server/tests/published_write_release_fault.rs:364`). |
| T4 Contribution | N/A | The contribution-artifact audit is owed at publish: pr-description.md is intentionally not drafted during Check, and the gate explicitly requires the substantive publish-time audit (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm merged-history and closed/rejected prior-art searches by affected file path — the one-commit snapshot cannot substantiate the brief’s assertion, so prior rejection or superseding work remains unverified (`brief.md:63`; `pdca-reviewer-1288-scratch/source-checks.log:11`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this intentional partial fix is sufficient to close #1288 while #1301 owns cleanup — the default deployment can retain pending entries indefinitely (`brief.md:73`; `crates/core/src/write.rs:458`). |

Source citations resolve under `$PDCA_TARGET`; brief, gate-log, and reviewer-log citations resolve in the review directory. All four postimage hashes match `patch.diff`, and the supplied target is restored unchanged (`pdca-reviewer-1288-scratch/source-checks.log:27`).

Independent verification used `cargo test --frozen -p wyrd-server --test published_write_release_fault` on the real Rust toolchain and redb-backed fault fixture. Four tests failed before the fix; all six passed after restoration. The passing cases cover buffered and streaming creates/overwrites, CopyObject, both whole-write functions, truthful warnings for both unknown-result outcomes, and subsequent object operations. The two TiKV/server feature Clippy commands also independently passed (`pdca-reviewer-1288-scratch/tikv.log:107`; `pdca-reviewer-1288-scratch/tikv.log:208`).

The full local CI run has a snapshot caveat. Its advisory-pin test and advisory preparation failed because `.github/advisory-db` is absent from both the base tree and index; the patch changes neither (`pdca-reviewer-1288-scratch/source-checks.log:20`; `pdca-reviewer-1288-scratch/ci.log:5343`). Formatting, Clippy, build, documentation, conformance, statics, and completed DST checks passed; the main seeded campaign reports 76 passed and one ignored (`pdca-reviewer-1288-scratch/ci.log:5999`). A full local green is not claimed. C4’s full-gate verdict uses the frozen run, which records the actual advisory pin, successful dependency audits, and overall success (`gate-logs/C4-ci.log:6013`; `gate-logs/C4-ci.log:6036`; `gate-logs/C4-ci.log:6791`).

Supplementary frozen evidence supports its stated scope: diff coverage is 14/15 instrumentable changed lines, with 38 changed lines unscored and only the empty-plan return missed (`gate-logs/C4-diff-cov.log:1214`; `gate-logs/C4-diff-cov.log:1227`); the batch review records three clean passes (`gate-logs/T4-batch-review.log:10`). Mutation testing is pending for the settled round, so no mutation result is claimed (`check-gates.json:70`). The empty-plan check handles absent cleanup work; no capability probe or load-time symptom guard was introduced. The #1301 deferral remains settled; the Validation row records the brief’s explicit human scope decision.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1288 / published-write-answers-success

**Result:** I could not refute the behaviour fix or its red→green proof. I did refute two factual claims
the patch writes about leftover entries. Both are wording errors, low severity, with no runtime effect.

## Finding

- NEEDS-HUMAN [impl] — The patch describes the fate of a leftover `pending:` entry wrongly in two ways, although the brief asks for it to be stated "truthfully". The text is at `crates/core/src/write.rs:458-462`, in the call-site comments at `crates/core/src/write.rs:682-683`, `:757-758` and `crates/server/src/lib.rs:482-483`, and in the living doc at `docs/design/architecture/06-runtime-view.md:40`. The brief makes the same two statements, so the builder probably copied them.
  - **"Nothing removes the entry while the object lives" is false when `--gc-expired-pending` is armed.** GC deletes the entry once it has reclaimed any fragment of the chunk and no *unprotected* one is left (`crates/custodian/src/gc.rs:680-684`). A fragment the live object names returns at the safety gate without being counted as held (`gc.rs:862-869`), so it does not keep the entry. Failing case, run in a scratch copy: a committed one-chunk object on D server 0, its expired leftover entry, and a second, unnamed copy of the fragment on D server 1, as a move leaves behind. One `Reclaim` pass deleted the stray copy **and the entry**, while the object and its named fragment stayed. The result was the same with the stray copy unmarked and with it marked past its grace.
  - **"Costs no bytes, because GC never reclaims a fragment that a committed object names" has a known exception in this same code path.** `gc.rs:986-990` says of a fragment just moved back to a position: "that fragment is named, and is deleted here all the same" (`deferred: #1314`). That arm runs only for a chunk whose expired lease was revoked (`gc.rs:949`), so on a published object it needs exactly the entry this patch now leaves behind on a success answer. The GC defect is tracked and is not raised again here. I did not reproduce that race; this rests on the in-tree comment. The defect in this diff is that a new architecture paragraph promises the opposite without a qualifier.
  - Suggested fix, text only: say that the entry normally stays while the object lives, that an armed GC may remove it earlier when it reclaims a stray fragment of the chunk, and that "costs no bytes" holds except for the race in #1314.

## Attempted and not refuted

- **The proof is real, and wider than the gate log shows.** `gate-logs/C4-verify.log` shows red only for the plain error, because each test loops over the faults and panics on the first. I re-ran the base with each entry of `REMOVAL_FAULTS` (`crates/server/tests/published_write_release_fault.rs:81`) alone. All four release tests fail for the plain error and for both `CommitUnknownResult` forms by answering the injected error, and for `Conflict` by logging no warning. Both publishing-commit tests are green before and after, as criterion (e) asks. With the fix, 6 of 6 pass.
- **Each call site is pinned.** Restoring `release(..)?` only in `write_new_object_placed` (`crates/core/src/write.rs:759`) fails the whole-write test at `placed: true`. Restoring it only in the gateway (`crates/server/src/lib.rs:484`) fails the buffered, streaming and copy tests. Dropping the removal in `write_new_object` (`write.rs:684`) fails too.
- **The tests use the production path.** They drive the real `Gateway`, the S3 wire for CopyObject, and both core functions; only the metadata store is wrapped, and it forwards to redb.
- **I found no missed write path.** `write::release` has no production caller left, and `sweep_pending` is reached in production only through `release` and `release_published`. Nothing after a winning commit in `commit_written` or `stream_publish` can still fail (`crates/server/src/lib.rs:479-489`, `:725-731`).
- **The warning reaches the operator of `wyrd put`.** `install_logging` runs before every subcommand (`crates/server/src/cli.rs:145`), and the default level is `info`.
- **A slow removal still delays a success answer.** The removal is awaited before the write answers, as before this patch. On TiKV the commit has a deadline (`crates/metadata-tikv/src/lib.rs:1406`), so the wait is bounded. Not a finding.
- **The one uncovered line is harmless.** `crates/core/src/write.rs:467` returns early for an empty object, which has no entries. No test in the new file covers it.

`C5-mutants` was still pending; I ran no `cargo mutants` sweep, only the three hand-made edits above, in a scratch copy that I have deleted.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness findings: `crates/core/src/write.rs:463` handles cleanup errors and conflicts without changing a committed write’s result; `crates/server/src/lib.rs:480` preserves publication-error handling. The regression tests at `crates/server/tests/published_write_release_fault.rs:392` exercise the affected write paths and both applied and unapplied unknown cleanup results.
- No actionable reuse, simplification, or efficiency findings: the three write sites share `release_published` (`crates/core/src/write.rs:463`), which reuses the existing pending-entry sweep and skips empty plans.

Reviewed the diff against the read-only target and frozen gate evidence. The supplied logs show `cargo xtask ci` passing and all six regression tests passing, with four failing when the production fix is reverted. No tests were rerun and no target files were changed. Cleanup deferred to #1301 remains settled.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, pending leases, fragment integrity, event log; boundaries: gateway (L1) → metadata authority (L4), and indirectly custodian GC (§14.1–§14.2).

No security findings or adverse security effect identified in this diff.

- Publication errors and conflicts still propagate; only cleanup after confirmed publication becomes best-effort (`crates/core/src/write.rs:679`, `crates/core/src/write.rs:754`, `crates/server/src/lib.rs:479`). This preserves §14.5 “Torn write / half-commit observable” and its ADR-0015 commit authority.
- Leftover pending entries do not bypass the unchanged reference protection or reader grace (`crates/custodian/src/gc.rs:854`, `crates/custodian/src/gc.rs:908`). Existing seeded assertions protect fragments carrying expired pending entries across concurrent unlink (`crates/dst/tests/custodian.rs:2744`, `crates/dst/tests/custodian.rs:2845`), covering §14.5 “Premature GC” and §14.6–§14.7. Cleanup deferred to #1301 is not re-raised.
- The warning reports uncertain cleanup truthfully (`crates/core/src/write.rs:476`); object paths and backend errors already enter operator logs (`crates/gateway-s3/src/lib.rs:494`, `crates/gateway-s3/src/error.rs:137`). No additional disclosure boundary was identified under §14.4. The runtime description records the changed outcome and cleanup limitation (`docs/design/architecture/06-runtime-view.md:40`); no threat-model update is needed.

Reading review only. Frozen `gate-logs/C4-verify.log` records all six new tests passing and four failing without the fix; `gate-logs/C4-ci.log` records the relevant GC/DST tests passing. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); 1 AI-decided DESIGN P2/P3 to build; 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Closing #1288 with this deliberate partial fix means accepting that cleanup of leftover entries is left to #1301, and that a default custodian without \`--gc-expired-pending\` never removes them. | brief.md:73; crates/core/src/write.rs:458 | check-review \(Validation row\) / open-items |
| DESIGN | P3 | The patch's comments and architecture doc state two false facts about leftover \`pending:\` entries: that nothing removes them while the object lives, and that they never cost bytes. | crates/core/src/write.rs:458-462; crates/core/src/write.rs:682-683; crates/core/src/write.rs:757-758; crates/server/src/lib.rs:482-483; docs/design/architecture/06-runtime-view.md:40 | check-advisory-adversary |
| HUMAN | P3 | The prior-art searches of merged history and of closed or rejected work by affected file path could not be confirmed from the one-commit snapshot. | brief.md:63 | check-review \(T5 Judgment\) |

AI-decided (DESIGN P2/P3):

* The patch's comments and architecture doc state two false facts about leftover \`pending:\` entries: that nothing removes them while the object lives, and that they never cost bytes. → Correct the brief's scope paragraph and the patch text to say the entry normally stays while the object lives, that a custodian with \`--gc-expired-pending\` may remove it earlier when it reclaims a stray fragment of the chunk, and that 'costs no bytes' holds except for the known race tracked in #1314. This matches the adversary's reproduced case and the in-tree comment, and has no runtime effect.

Notes: All gating gates pass. Red→green is proven independently: 4 tests fail before the fix and 6 pass after. Every reviewer confirms criteria \(a\)–\(e\), including both forms of CommitUnknownResult. C5 mutants is pending and T4-contribution is deferred to publish. The §6 item 'warning criterion treats unknown outcome as confirmed leftovers' is a plan-review finding that the revised brief already resolved: \(c\) now reports the attempted count and says entries 'may' remain, and the tests cover both apply-then-error and refuse-without-applying. It is therefore not listed again and can be ticked. The cleanup-scope item from the same review remains a human acceptance at sign-off and is merged into the HUMAN P2 row. The reviewer's local full-CI rerun failed only on a snapshot that lacks the advisory-db gitlink; the frozen C4 run is green.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm merged-history and closed/rejected prior-art searches by affected file path — the one-commit snapshot cannot substantiate the brief’s assertion, so prior rejection or superseding work remains unverified (`brief.md:63`; `pdca-reviewer-1288-scratch/source-checks.log:11`).
- [ ] Validation — fitness-to-purpose — Decide whether this intentional partial fix is sufficient to close #1288 while #1301 owns cleanup — the default deployment can retain pending entries indefinitely (`brief.md:73`; `crates/core/src/write.rs:458`).
- [ ] The patch describes the fate of a leftover `pending:` entry wrongly in two ways, although the brief asks for it to be stated "truthfully". The text is at `crates/core/src/write.rs:458-462`, in the call-site comments at `crates/core/src/write.rs:682-683`, `:757-758` and `crates/server/src/lib.rs:482-483`, and in the living doc at `docs/design/architecture/06-runtime-view.md:40`. The brief makes the same two statements, so the builder probably copied them.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The warning criterion treats an unknown cleanup outcome as confirmed leftovers.** `brief.md:18-20` requires the same behavior for `CommitUnknownResult` and a warning reporting the leftover entries and their count. But the target contract explicitly says the batch “may or may not have been applied” (`crates/traits/src/lib.rs:208-216`), and it can even apply after the error returns (`:243-250`). Release submits the pending-key deletes as that batch (`crates/core/src/metadata/pending.rs:196-204`). A wrapper that only refuses the batch cannot verify the applied-but-unacknowledged case; a warning asserting that all entries remain would be false there. Revise the criterion to report cleanup uncertainty and the number of entries attempted, and require both apply-then-error and refuse-without-applying cases to return the published write's success without asserting a known residual count.
- [ ] **The scope leaves an explicit tracker requirement unresolved without a tracked disposition.** The expected behavior in `notes.json:1` is: “A published write answers success. The pending entries left behind are reported and cleaned up later.” `brief.md:40-46` excludes cleanup and acknowledges that nothing removes these entries while the object lives or in the default deployment. The target confirms that gap: deployment defaults to `ExpiredPendingPolicy::Defer` (`crates/server/src/cli/custodian_role.rs:184-187`); GC removes a pending entry only after reclaiming bytes of its chunk (`crates/custodian/src/gc.rs:672-680`), while referenced fragments are protected (`:850-864`). Read/overwrite/delete assertions in `brief.md:21-22` do not establish eventual entry cleanup. Preserve the single-fix scope by explicitly identifying this as a partial resolution and assigning the cleanup requirement to a concrete follow-up for human acceptance, or revise the scope and criterion to provide and verify that cleanup. Merely documenting the permanent residue does not fulfill the recorded expectation.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — The patch describes the fate of a leftover `pending:` entry wrongly in two ways, although the brief asks for it to be stated "truthfully". The text is at `crates/core/src/write.rs:458-462`, in the call-site comments at `crates/core/src/write.rs:682-683`, `:757-758` and `crates/server/src/lib.rs:482-483`, and in the living doc at `docs/design/architecture/06-runtime-view.md:40`. The brief makes the same two statements, so the builder probably copied them.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
