# Adversary review: issue 1180

**Verdict: I could not refute the fix.** One minor comment defect the builder can fix, and one scope question for the human. Neither changes what the patch does for the objects the issue is about.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/retire.rs:320-324` and `crates/core/src/multipart/error.rs:340-343`: **two comments still state the rule this patch breaks.** (Comments only, minor.) `RetireGeneration`'s doc says "a flat generation retires by its copied `chunks`" and "The obligation mirrors the committed map it retires"; the doc of `RetireGenerationBothSources` repeats the second sentence. Since this patch, a flat generation past the ceiling is owed by a segment group its root never named (`crates/core/src/metadata/retirement.rs:463-469`). The patch corrected `RetiredMap`'s doc 40 lines above (`retire.rs:277-283`), so `retire.rs` now contradicts itself. The conclusion both comments draw, exactly one source and never both, is still true. Only the reason needs the same exception `RetiredMap` got.

- NEEDS-HUMAN [human] — `crates/custodian/tests/over_ceiling_flat_retirement.rs:1464-1467`: **one class of sound flat object still cannot be overwritten or replaced by a Complete, at any length, and no issue is named for it.** The brief's criterion is "every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete". A record stored before placement was recorded has no `placement` field. The two overwrites and the Complete flip pin the prior as re-encoded (`encode(prior)`: `crates/core/src/metadata/ops.rs:329`, `:660`; `crates/core/src/staged_publication.rs:1080`), and the re-encoding adds `"placement":[]`, so the pin can never match. I ran it with 1, 100 and 1,580 chunks: `unlink` answers `Committed`, both overwrites `Conflict`, Complete `Refused(OperationAborted)`. These are retry answers that no retry can satisfy. It is not a regression: the patch does not touch those lines, and only the test comment mentions the limit. Decide whether such records can exist in a real store. If they can, file an issue; if not, record that the criterion excludes them.

## What I attacked, and what held

- **Red→green, re-run in a scratch clone.** With the patch 15 of 15 pass. With the production files reverted, 9 of 15 fail. The base really does get stuck on (b): `value-past-ceiling: the advanced value is 100023 bytes, past 100000`. This matches `gate-logs/C4-verify.log`. The tests go through the production writers, `complete_upload` and `reconcile_step`, not a copy of them.
- **One of the 9 reds is weaker than it looks.** `f_a_long_run_of_chunks_of_no_bytes…` (`over_ceiling_flat_retirement.rs:1477`) fails on the base at its first removal, the `unlink`, because of the refusal's wording; the base refuses that `unlink` too. The other 8 fail on behaviour.
- **Lists the tests do not cover.** 12 generated roots of 99,995 to 99,999 bytes mixed four schemes, empty and full placements, repeated chunks and ids of many widths. Each was unlinked in 20 or 22 operations, every chunk was owed in order, and the drain and GC reclaimed every fragment with no hold.
- **Chunks of no bytes.** Ten of them alone in the last segment record are enough for a refusal. I found no writer that makes one: the write path and part staging both skip empty pieces.
- **Other readers of `seg:` records.** The orphan-identity cleanup walks any group an obligation names (`crates/custodian/src/orphan_identity.rs:1655-1720`). The restore pass reads only a session's own groups. I found no reader that takes the new records for damage or for live references.
- **A reused inode id.** Naming the group by inode and version alone makes test (g) and the unit test `a_retired_groups_name_is_one_objects_alone` fail, so the digest is really pinned.
- **The absence pins on the records.** Dropping `require_absent` from the `seg:` rows fails 1 unit test and 7 integration tests.
- **Mutants.** `C5-mutants` is still pending in `check-gates.json`. My narrow sweep over `owed_generation`, `retired_group`, `installed` and `superseded` gave 7 mutants: 2 caught, 0 missed, 5 that do not compile. The caught ones include the `Obligation => Stop::Record` arm that survived in round 2.
- **Budget.** No exception was added to the shared committer, and (e) is green before and after. The route adds at most 40 operations for the records.

## Not checked

- Nothing here ran on FoundationDB or TiKV. `host-tikv` only shows that the feature compiles. The large-batch timeout risk the brief accepted no longer applies under a valid marker, because no marks ride in these batches. With no valid marker, a flat delete still sends every mark in one batch, as before.

<!-- pdca:leaf-complete -->
