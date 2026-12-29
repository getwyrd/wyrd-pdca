# Adversary: issue 1180, round 6

**Not refuted.** I attacked the red→green proof, the new segment-record route, the group name and the drain, and found no input that breaks the fix. There are no NEEDS-HUMAN items. The last three bullets say what the green does not prove.

## The evidence

- **Red→green reproduced in my own copy.** With production reverted and the test kept, 9 of 15 tests in `crates/custodian/tests/over_ceiling_flat_retirement.rs` fail; with the fix, 15 of 15 pass. The failures are the right ones. The unlink and both overwrites are refused at 99,967 bytes. The Complete commits, and its obligation is then held on pass 1: `value-past-ceiling: the advanced value is 100023 bytes` (assertion at `:879`). That is the hold the brief asked to see on the base. (d), (e) and the at-ceiling case (c) pass on both sides, as the brief expects.
- **The tests go through production code.** They call the real writers, Complete, the production marker cleanup and `reconcile_step`. The store wrapper only records batches and can delay a call.
- **Ten hand-written mutants, all killed.** I ran these because the `C5-mutants` row is still pending. Each was run against the `wyrd-core` retirement unit tests, `multipart_complete` and the new file:
  - group named from inode and version only (`crates/core/src/metadata/retirement.rs:464`), killed by `g_a_late_drain_of_one_object…` as well as a unit test;
  - group at epoch 1 (`:500`);
  - ceiling `<=` changed to `<` (`:458`);
  - `seg:` rows put without `require_absent` (`:418`);
  - placement proof skipped on the flat route (`:329`);
  - gate pin dropped, and budget `||` changed to `&&` (`:593-595`);
  - last segment row dropped (`crates/core/src/staged_publication.rs:727`);
  - Complete's install skipped (`crates/core/src/multipart/complete.rs:1951`);
  - the `Unretirable::Obligation` arm deleted (`complete.rs:2019`), which is the mutant that survived in round 2.

## Attempts to break the fix

- **A sound list the new route would refuse.** `segment_rows` refuses a record that holds no bytes, even for a single zero-byte chunk alone in the last record. No writer makes one: `plan_write` cuts with `data.chunks` and the streaming writer skips an empty tail (`crates/core/src/write.rs:192`, `:895`). The other refusal, a chunk reference wider than 50,000 bytes, is out of reach: the widest scheme has 510 fragments, about 11 KB.
- **Another reader mistaking the new `seg:` rows.** The post-restore check reads only `Completing` sessions' groups (`crates/custodian/src/restore.rs:1251-1312`). The orphan-identity cleanup reads the rows through the obligation and has no epoch rule (`crates/custodian/src/orphan_identity.rs:1657-1716`). The terminal session delete looks up its own nonce. No global `seg:` scan exists.
- **GC running between drain steps.** A long list now drains per record, over several steps. GC cannot take the early marks meanwhile: a mark carrying the obligation's event protects its fragment until the obligation is gone (`crates/custodian/src/retirement/marks.rs:32-37`).
- **The earlier 500-operation concern.** It no longer applies. No mark rides in the removal's batch, no committer exception was added, and the longest root adds at most 20 records (`crates/core/src/metadata/retirement/tests.rs:179`). The FoundationDB/TiKV 5-second risk that the brief attached to the large batch goes with it.

## What the green does not prove

- **C5 is still open.** My mutants cover the added functions only, not the whole diff. The settled-round sweep is still owed.
- **Overwrite and Complete are not shown for records stored without `placement`.** The test covers only the unlink (`over_ceiling_flat_retirement.rs:1464-1470`). The other three require the prior as re-encoded (`crates/core/src/metadata/ops.rs:265`, `:329`; `crates/core/src/staged_publication.rs:1080`), so they conflict at any length. This predates the patch, and the field's own doc calls that schema never deployed (`crates/core/src/metadata/chunk_map.rs:29`), so I do not count it against the fix.
- **The patch documents a similar gap without an issue number.** A multipart part's `{chunks}` obligation is not measured against the ceiling and can be held for good under a much wider scheme (`crates/core/src/multipart/retire.rs:692`, `crates/custodian/src/retirement.rs:157`, and `06-runtime-view.md`). It is outside the brief's scope. I found no production caller that sets a gateway scheme other than RS(6,3) (`with_durability`, `crates/server/src/lib.rs:267`, is called only from tests). An issue reference would keep it from being lost.

<!-- pdca:leaf-complete -->
