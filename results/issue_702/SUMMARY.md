# Result — issue 702 / resolver-none-means-deleted

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: none reachable. The issue fears that `resolve_chunk_map` answers `Ok(None)` for an object
  that is still live, so repair drops the last record saying a chunk is damaged. `Ok(None)` has two
  causes (`crates/core/src/metadata/resolve.rs`, `resolve_chunk_map` and `resolve_current_chunk_map`):
  1. **The object's record is gone.** Then it was deleted, nothing names its chunks (chunk ids are never
     shared), and dropping the repair is right.
  2. **The record exists but is not `Committed`.** This is the harmful case, and no production code writes
     such a record. The full list of places that build one under `crates/*/src` outside tests:
     - **set `Committed`:** `crates/core/src/write.rs:314`, `crates/core/src/staged_publication.rs:1029`,
       `crates/core/src/metadata/ops.rs:252`, `:314`, `:642`, `crates/custodian/src/backfill.rs:246`;
     - **keeps the state it read:** `repoint_chunk`, `crates/core/src/metadata/resolve.rs:1225`. Its
       custodian callers skip every record that is not `Committed` (`reconstruction.rs:771`,
       `rebalance.rs:381`).
     `InodeState::Pending` is built only by `InodeRecord::new_empty` (`metadata/inode.rs:244`) and its
     alias `default()`, which only tests use.
  The issue names #653 and #682 as the changes that would open the case. Both have merged, and neither
  writes a `Pending` record. An overwrite replaces the record in one commit, which the resolver answers by
  restarting onto the new version, not with `Ok(None)`.
- Success criterion: in **this build** (`e343dac`), `Ok(None)` for a record the pass saw `Committed`
  means the object was deleted. Either check below can disprove it:
  1. **No writer.** `git grep -nE 'InodeState::Pending|new_empty\(|InodeRecord::default' e343dac -- crates`
     and a read of every `InodeRecord {` under `crates/*/src` find no non-test code that stores a
     record which is not `Committed`. One such writer disproves it. Done at Plan: none.
  2. **The resolver's answers.** `cargo test -p wyrd-core --test segmented_map_resolution` passes. Done at
     Plan: 13 passed, 0 failed. The tests that matter are
     `a_generation_retired_mid_resolve_restarts_onto_the_live_root_or_reads_as_absent` (overwrite gives the
     new version, deletion gives nothing),
     `a_generation_retired_under_every_restart_is_a_typed_refusal_that_terminates`, and
     `a_delete_met_on_the_readers_last_attempt_is_no_such_object`.
  The human then accepts the close and the three answers at sign-off.
- Repo + branch target: getwyrd/wyrd @ main (no PR opens from this bundle)
- Scope: record the answer and close the issue / out of scope: code changes. **What this rests on:** no
  test stops a later change from writing a `Pending` record over a live one, so this close says nothing
  about later builds. A change that adds such a writer has to reopen the question. If you want that pinned,
  reject this close and ask for a brief that does it. **Left behind:** the comment `deferred: #702` at
  `crates/custodian/src/reconstruction.rs:719` would point at a closed issue.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: by-design
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — N/A — close disposition (no patch to verify)
- C3 Change: none — patch.diff
- C4 Verification (red→green): none — N/A — close disposition (no patch to verify)
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — N/A — close disposition (no patch to verify)
- T2 Shape: none — N/A — close disposition (no patch to verify)
- T3 Runtime: none — N/A — close disposition (no patch to verify)
- T4 Contribution: none — N/A — close disposition (no patch to verify)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — SKIPPED (close disposition)

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (by-design), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'by-design' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | Confirm or override the 'by-design' close of #702; no patch was built and the human must accept the close and its three answers at sign-off. | brief.md | check-review \(NEEDS-HUMAN, close disposition\) / §6 |
| HUMAN | P2 | An earlier objection asked for a falsifiable closure criterion: a reproducible non-test writer audit at e343dac, named tests with expected outcomes, recorded answers to the fleet-wide contract questions, and a current-build conclusion kept apart from any permanent guarantee. | brief.md:19-20 | §6 open item \(prior review\) |

Notes: No gate ran and the reviewer was skipped because this is a close disposition. The criterion's evidence comes from Plan: the git grep audit found no non-test writer of a non-Committed record, and segmented\_map\_resolution passed 13/0. Check did not re-run either. The revised brief now states falsifiable checks and limits its claim to e343dac, so the earlier falsifiability objection looks addressed; the human still has to tick it. The brief itself flags a leftover: the comment \`deferred: #702\` at crates/custodian/src/reconstruction.rs:719 will point at a closed issue. Consider a small follow-up to update it, since code changes are out of scope here. Nothing in this close stops a future change from adding a Pending writer.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'by-design' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [x] **Make the closure criterion falsifiable.** `brief.md:19-20` makes success “the human agrees” that `Ok(None)` means deleted and says “No gate can check it.” Agreement records a disposition; it does not specify evidence that would falsify the conclusion. The current API still returns `Ok(None)` for an existing non-committed root (`$PDCA_TARGET/crates/core/src/metadata/resolve.rs:653-657`), so the conclusion depends on the producer audit, not on the return value alone. Existing tests already check overwrite versus deletion (`$PDCA_TARGET/crates/core/tests/segmented_map_resolution.rs:880`), retry exhaustion (`:1073`), and deletion on the final attempt (`:1093`). Revise the criterion to require a reproducible non-test writer audit at `e343dac`, named existing checks with expected outcomes (for example, `cargo test -p wyrd-core --test segmented_map_resolution`), and a recorded closure rationale answering the thread’s fleet-wide contract questions (`notes.json`, “What this issue is asking for”). Keep the current-build reachability conclusion distinct from a permanent “every loop may skip” guarantee; these tests alone do not prove that future writers cannot introduce the transition.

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
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Add a guard or test that stops a not-committed record being stored over a live object (#702)
- Update the `deferred: #702` comment in reconstruction.rs once #702 is closed
