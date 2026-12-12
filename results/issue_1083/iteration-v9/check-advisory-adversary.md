# Adversarial review — issue 1083 (orphan-identity cleanup gate)

**Verdict: refuted on its own invariant, not on this re-plan's dispatch fix.** The new dispatch (records drain under a refusal), the J3d reclassification and the certification clock all hold, and their tests catch the mutations the brief names. But once the marker is written it is never re-checked, and an in-tree writer — the staged in-place rebuild — can still leave a mark that later goes stale. GC then reclaims a superseded generation's fragments inside the reader's grace. This is the T4 batch review's blocking finding (3 of 3 passes, `gate-logs/T4-batch-review.log`). I reproduced it with production paths, down to a chunk left with fewer than `k` fragments.

## Findings

- NEEDS-HUMAN [human] — **After certification a staged in-place pre-mark goes stale, and GC reclaims a superseded generation inside its grace.** `crates/custodian/src/orphan_identity.rs:630-634` answers `Satisfied` for good once the marker is valid. The staged repair pre-marks an in-place position (`crates/custodian/src/reconstruction/staged.rs:509-531`; `:614` skips only the vacated mark). If the adoption loses after the write landed, the next pass finds the chunk whole and drains the repair (`staged.rs:240-241`), so the `replace:` pre-mark stays on the part's own position. Complete publishes the part without touching marks, the records drain retires the part records, and a later Complete supersede writes no mark. GC then judges the `replace:` mark by its old stamp: `retirement_draining` answers false because a `replace:` event names no retire token (`crates/custodian/src/gc.rs:731`, `:811-812`), and the gate is open. **Probe** (code below; production `stage_part`/`commit_part`, the rig's own `fail_the_adoption` as J3a uses it, production `complete_upload` twice, `reconcile_step` for every pass): two in-place rebuilds of one RS(2,1) chunk lose their adoptions after certification. After the supersede, the first GC pass before the drain reclaimed both fragments **at the supersede instant**: 1 of 3 fragments left of a k=2 chunk, so a reader of the superseded generation cannot read it. **Control**: the same steps with no marker written first pass — the lap blocks, then drops the mark once the records drain. So the failure comes from the one-time marker plus this writer, not from the probe. The committed repair path already refuses to pre-mark in place for exactly this reason (`crates/custodian/src/premark.rs:34-44`); the staged path was never brought in line, and this patch does not touch either file. The `deferred: #825` at `staged.rs:533` lists other pre-mark residuals, not this one, so the rubric's deferral rule does not settle it. Not a regression against the base (no gate there), but it breaks the brief's invariant ("no fragment is reclaimed on the stamp of an event older than the one that last unreferenced it") in steady state, which is what matters after the single certification on deploy. A human must pick: (a) make the staged in-place path delete instead of pre-mark, as `premark.rs` does — outside this brief's file set and on #1084's surface, and it removes the writer J3a and D4b are built on; (b) drop "one-time" and keep the cleanup walking after certification; or (c) defer to a tracked issue and record the T4 finding as rejected with that reference. The gating T4 row stays red until one is chosen.

- NEEDS-HUMAN [human] — **The brief's Production reach (d) residual has an in-tree writer, which the brief said makes it a §6 item.** The same lost in-place adoption, under an `Open` upload, blocks every lap (`crates/custodian/src/orphan_identity.rs:106-111`; pinned by `crates/custodian/tests/orphan_identity_cleanup.rs:2686`). Under a lasting reaper refusal with an abandoned client, the only exit is an operator abort, and marked GC stays stopped store-wide until then. The brief: "If Do finds such a writer, that is a §6 item for the human, not a silent residual." The patch documents it (module doc, `06-runtime-view.md:94`), but a human must accept this exit or take fix (a) above, which removes this finding and the previous one together.

- NEEDS-HUMAN [impl] — **The docs say the pre-mark goes once the upload completes; after certification it never goes.** `docs/design/architecture/06-runtime-view.md:94` ("That record goes once the upload is completed, aborted or reaped") and `crates/custodian/src/orphan_identity.rs:108-110` ("That mark blocks until the session ends"). Completion neither writes nor removes a mark; only a later cleanup lap drops it, and none runs once the marker is valid (`orphan_identity.rs:630-634`). Whatever the first finding settles, the text must say what actually removes that mark, or stop saying it is removed.

## Refutation attempts that did not land

- **Red→green evidence.** The C4-verify red (72 of 74 red with production reverted) is mostly "no marker written", which alone does not show that each leg tells right from wrong. So I ran three of the brief's required mutations on a scratch copy:
  - records drain only when `reap()` answers true (iteration 8's dispatch, `crates/custodian/src/reconciliation.rs:213`): both D4 legs, the D4 records-cursor leg and D4b's unnamed-parts leg go red;
  - certification instant taken as the step's `now_millis` (`orphan_identity.rs:733`): both J5a step-7 legs go red;
  - teardown-owed part record kept in the staged class (the `owed_by` set in `Reading::obligation`): both J3d legs and both D4b legs go red.
  The re-plan's new legs discriminate.
- **J3d reclassification.** Only `session_teardown` and `unnamed_parts` give a `retire:bytes:` obligation a `{parts}`/`all` scope (`crates/core/src/multipart/retire.rs:1178-1190`, `:1271-1286`), both installed in the batch that ends the session. `owes` checks the upload id (`orphan_identity.rs:1771-1787`); the drop guard pins the part record, the obligation, the mark and the lap record; an unowed or overflow staged namer still blocks (`orphan_identity.rs:927-933`). I found no live record it wrongly drops under.
- **Records drain alone.** Own cursor (`RECORDS_CURSOR_KEY`), plans no `retire:bytes:` step, never answers `Satisfied`; the no-fleet arm is unchanged. A reaper fault still skips the drain that step, as on the base. Nothing found.
- **The gate's `Partial` answer in GC** cannot cause a busy loop: the deployed loop runs on an interval and only reports it (`crates/server/src/cli/custodian_role.rs:274`).

## Probe (appended to `crates/custodian/tests/orphan_identity_cleanup.rs` on a scratch copy; fails on the patch)

```rust
/// ADVERSARY PROBE (not part of the patch). After the marker is certified, a staged in-place
/// rebuild loses its adoption: its `replace:` pre-mark stays on the part's own position. The
/// upload then publishes, its records drain, and a production Complete supersedes the object.
/// GC-only passes before the marking drain (held by a refusal) must reclaim nothing of the
/// superseded generation inside the supersede's grace.
#[tokio::test]
async fn adversary_a_post_certification_in_place_pre_mark_is_judged_by_its_old_stamp() {
    let rig = Rig::new().await;
    rig.with_domains();
    rig.certify(3).await;
    rig.clock.advance(GRACE);

    let object = "photos/adv";
    let id = rig.session(1, object).await;
    let (chunk, digest) = rig.commit_staged_part(&id, 1, 9_800).await;
    let at = positions(std::slice::from_ref(&chunk));
    // The refusal keeps the reaper from ending the Open upload (its stamps are old) and, later,
    // holds the marking drain.
    rig.hold_drain(true);

    // Two in-place rebuilds, each losing its adoption, one fragment at a time.
    let mut premarked = Vec::new();
    for &lost in &[at[2], at[1]] {
        assert!(rig.fleet.take(lost.0, lost.1).is_some());
        enqueue_repair(&*rig.store.inner, chunk.id, "scrub").await.unwrap();
        rig.fail_the_adoption();
        let _ = rig.step().await.expect_err("the adoption's fault");
        assert!(rig.fleet.holds(lost), "the fragment was written in place");
        let premark = rig.mark(lost).await.expect("the pre-mark stands");
        rig.step().await.unwrap(); // whole again: the repair drains, nothing consumes the pre-mark
        assert_eq!(rig.mark(lost).await, Some(premark));
        premarked.push(lost);
        rig.clock.advance(GRACE);
    }
    assert!(rig.marker().await.is_some(), "the marker stays valid throughout");

    // Publish the part; the records drain retires its records under the refusal.
    complete_with(&rig.store.inner, &id, object, &[(1, digest)], 98).await;
    for _ in 0..3 {
        rig.step().await.unwrap();
    }
    assert_eq!(rig.store.value(&part_key(&id, part(1))).await, None, "records retired");
    rig.clock.advance(2 * GRACE);

    // A production Complete supersedes the object: one generation obligation, no marks.
    let superseded_at = rig.now();
    let key = rig.supersede(2, object, 98, 9_900).await;
    assert!(rig.store.value(&key).await.is_some());

    // GC before the drain, well inside the supersede's grace.
    rig.gc_before_the_drain().await;
    assert!(rig.now() < superseded_at + GRACE);
    let reclaimed: Vec<_> = premarked.iter().copied().filter(|&p| !rig.fleet.holds(p)).collect();
    assert!(
        reclaimed.is_empty(),
        "reclaimed {reclaimed:?} at {} inside the supersede's grace (superseded at {superseded_at}); \
         {} of 3 fragments left of a k=2 chunk",
        rig.now(),
        at.iter().filter(|&&p| rig.fleet.holds(p)).count()
    );
}
```

Output: `reclaimed [(2, FragmentId { chunk: 9800, index: 2 }), (1, FragmentId { chunk: 9800, index: 1 })] at 10300000 inside the supersede's grace (superseded at 10300000); 1 of 3 fragments left of a k=2 chunk`. The control (the same test without the first `rig.certify(3)`, asserting no marker yet) passes.

<!-- pdca:leaf-complete -->
