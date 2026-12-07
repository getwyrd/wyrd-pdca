# Adversarial review — issue 1083 / orphan-identity-cleanup-gate

Advisory only. Grounded on the target at `$PDCA_TARGET` (patch applied in its working tree). I
re-ran the proof in a scratch copy: green is 43/43 in `tests/orphan_identity_cleanup.rs` and 9/9
in the inline `orphan_identity::tests`. On the base, the frozen C4-verify log shows 42 of 43
legs red. I also ran two probes of my own, both red on this patch. Each is quoted below.

## Findings

- NEEDS-HUMAN [impl] — **T2 does not hold when the fence generation repeats: restoring the same backup twice lets an in-flight certification land.**
  - Where: `crates/custodian/src/orphan_identity.rs:554-557` (every lap-state and marker write requires only the fence record's bytes, the lap record and the marker as read) and `:567-572` (the marker commit). The fence record is just `{generation, complete}` (`crates/core/src/multipart/fence.rs:35-38`). `FenceGeneration::next` derives the new generation from the image's own record with no nonce (`fence.rs:44-55`, called by `crates/custodian/src/restore.rs:918-934`). So any two restores from backups taken at the same generation write byte-identical fence records. The common case is restoring the same old backup twice.
  - Failing case (probe run on this patch):
    1. A backup has a committed object, a legacy mark `1000` on one of its fragments, no fence record, no marker and no lap record.
    2. Restore #1 of that backup, then the production post-restore pass: the fence is `{"generation":1,"complete":true}`.
    3. The cleanup's one-pass lap reads that fence, an absent lap record and an absent marker. It drops the stale mark.
    4. Restore #2 of the same backup, plus the post-restore pass, lands just before the marker commit (the rig's `When::Certify` hook). The fence is `{"generation":1,"complete":true}` again, and the lap record and marker are still absent.
    5. The commit is not refused. The marker `fence=1 certified_at=10000000` is written, and the backup's stale mark `1000` is back.
    6. After one grace window, a production Complete supersedes the object. A GC-only pass at supersede + 0 then reclaims fragment `(0, chunk 70000, index 0)` before the drain. This is G2's bug, back again.
    7. The control (one restore, same steps) keeps the fragment.
  - The lap-record write (`:587-597`) has the same hole. If the first pass of a multi-pass lap is in flight across restore #2, it commits `after=P`, and the next pass skips the head of the restored ledger it never judged.
  - The T2 leg (`tests/orphan_identity_cleanup.rs:2682-2703`) only covers a fence going from absent to generation 1, so it cannot see this.
  - Reach: TiKV and FoundationDB. On redb the role holds an exclusive lock, so the restore one-shot cannot run beside it.
  - Fix within scope: have every lap write a lap-unique record at its start, even a one-pass lap (for example the loop clock's instant plus the fence bytes). Require that record on every drop, lap-state and marker commit. A restored image cannot carry it, because the image predates the generation the lap began under. The other option is a restore nonce in the fence record (#508's "restore-scoped signal"); that one is a human call. Add a same-generation case to T2 either way.

- NEEDS-HUMAN [impl] — **A forward jump of the loop clock pins the gate shut, and nothing re-walks.**
  - Where: `orphan_identity.rs:487-496` treats a marker as valid on decode plus a generation match, and never compares `certified_at` with now. The gate (`:398-404`) stays closed until `now >= certified_at + grace`.
  - Failing case (probe run on this patch):
    1. Certify with the clock at T0 + 1000·grace, so `certified_at = 70000000`.
    2. Correct the clock back to T0, then unlink an object.
    3. Ten grace windows later, after five full steps plus GC, the fragments are still held. The marker is unchanged, and every step returns `Satisfied` without walking.
  - Impact: the deployed grace is 60 s (`crates/server/src/custodian.rs:115`), so a jump of Δ stops all marked reclamation for about Δ. The only signal is GC's per-fragment `orphan-identity-unproven`, which is now false. On the base, only marks stamped during the jump were held.
  - This is liveness, not data loss. Fix: treat a marker whose `certified_at` is ahead of now by more than a skew budget (the reaper already has one) as needing a new lap, and name it on the audit seam.

- Test-fidelity note (no tag; for whoever signs off): the brief's Verification posture says existing tests should get a valid marker "as (G3) does". Instead, the existing stores are born holding a planted marker certified at 0 (`crates/custodian/tests/gc.rs:66-82`, `staged_protection.rs:186` and `:545-562`, and 13 more custodian test files). So no pre-existing fixture ever runs a lap. `staged_protection.rs:545-562` says outright that it plants the marker because some fixtures "seed the damage that would rightly keep a real lap from certifying". That is a fair reason. But it leaves Production reach (c)'s claim unexercised by those fixtures: that a repair's staged block in `staged_protection.rs`/`staged_repair.rs` clears once the records drain runs. Only J3c covers that rule, on the new file's own fixture. I don't repeat the DST point: T4 already raised it, and seeded DST is declined with #660.

- Weak leg (no tag): R3 does not test the inode guard it names. If I remove every guard record from `drop_batch` (`orphan_identity.rs:1532-1536`), only `r1_a_complete_before_the_drop_commits_wins` goes red. The overwrite in `r1_r3_an_overwrite_before_the_drop_commits_wins` rewrites the mark, so the drop fails on the mark's own precondition anyway. The guard is still covered by the R1 Complete leg, which is the case that matters, since Complete writes no mark.

- Unwarranted claim in `check-gates.json`: the C4-verify row says "43 test(s) ran red", but its own log ends `1 passed; 42 failed`. The green one is `d2_the_no_fleet_step_runs_no_cleanup`, which passes on a base with no cleanup by construction. I checked its red myself: running the cleanup on the no-fleet arm (`reconciliation.rs:219-232`) turns D2 red. This is a harness wording nit, not a patch defect.

## What I tried and could not break

- **The evidence.** Most base reds die in `certify` (`tests/orphan_identity_cleanup.rs:935`, "no marker within N steps"), so the base red alone does not separate the rules. To check that, I applied 14 of the brief's named mutations to the production code. Each turned at least one leg red:
  - G1: the gate read as open.
  - J3: a staged-named stale mark not blocking.
  - J4: a whole-chunk namer allowed to drop.
  - J5: a `reclaiming` mark under a committed reference not blocking.
  - J5a: the gate opening with no grace after certification.
  - J6: the "another obligation" block removed.
  - J6a: the own-obligation exemption widened to the whole upload.
  - R1: drops without guard records.
  - R2: committed maps read before the staged class.
  - K1: the marker written after an unreadable record.
  - T1: the generation ignored in the cleanup's marker check.
  - T1: the generation ignored in `gate_open`.
  - T2: the fence precondition removed.
  - D2: the cleanup run on the no-fleet arm.

  The legs drive `reconcile_step` with the deployed contexts and the production write, unlink, Complete and restore functions over redb. They are not a parallel copy.
- **Dispatch** (`reconciliation.rs:200-218`): the cleanup runs outside `if reap(...)`, after the retirement leg. Its error is joined last by `reconstruction_first`.
- **The resolver through `Observed`** (`orphan_identity.rs:1599-1665`): `metadata/resolve.rs` never commits, so the read-only wrapper cannot fail a pass.
- **Drop batch size** (`:1549-1595`): one drop is at most about 200 KB (mark, inode and `seg:` record), against a 5 MB `MAX_BATCH_BYTES`. The lap precondition fits in the envelope's other half.
- **The T4 memory findings** (`groups` and `by_upload` growth) are already blocking in T4, so I did not re-file them.

<!-- pdca:leaf-complete -->
