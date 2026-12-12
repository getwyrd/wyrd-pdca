# Adversarial review — issue #1176 (orphan-identity cleanup, marker and GC gate)

Short version: I could not break the fix's core. The red→green proof holds, and the writer-premise
red for V1/V2 reproduces exactly as the brief says. The findings below are one design limit the
human should rule on (rollback / mixed versions after certification), three small test/doc fixes
the builder can make, and one gate-evidence gap (diff coverage never measured).

## What I re-ran (on a scratch copy of `$PDCA_TARGET`, toolchain present)

- **Writer-premise red, V1/V2 (reproduced, holds).** I reverted only child-1's in-place rule in
  `crates/custodian/src/reconstruction/staged.rs:567-576` (pre-mark every destination again) and
  `:660-664` (consume the in-place pre-mark in the adoption). Results:
  V1 (both legs) fails at `crates/custodian/tests/orphan_identity_cleanup.rs:1803`, with the
  `replace:…:10060000` pre-mark left at `(2, chunk 11000, index 2)`. With step 4's assertion turned
  off, V1 fails at `:1868` (step 7). The Fault leg reclaims both rebuilt fragments at the supersede
  instant, leaving 1 of 3 fragments of a k=2 chunk; the Publication leg reclaims one. V2 fails at
  `:1956`: no marker within 3 steps, and every lap is blocked naming `part:…:000001`. All three
  match the brief's Falsifiability text. The tests exercise the production paths (`reconcile_step`,
  `stage_part`/`commit_part`, `complete_upload`), not a copy of them.
- **Mutations I added. Each one is caught:**
  - the gate ignores the fence generation (`crates/custodian/src/orphan_identity.rs:568`) → T1 and
    K1 go red;
  - GC resumes `reclaiming` marks while the gate is closed (`crates/custodian/src/gc.rs:711`) →
    7 tests go red (G1, J4/J5, J5, J5a ×4);
  - the records drain runs on the no-fleet arm (`crates/custodian/src/reconciliation.rs:250`) →
    the D2 byte-identical leg goes red;
  - the cleanup runs on the no-fleet arm → both D2 legs go red.
- **CI's flaky first attempt is unrelated to this patch.** Attempt 1 failed in
  `wyrd-gateway-s3` (`a_bodyless_response_is_recorded_complete_not_aborted`,
  `gate-logs/C4-ci.log:2716`), a crate this patch does not touch.

## Findings

- NEEDS-HUMAN [human] — **A rollback or mixed-version leader after certification re-creates the stale marks the lap exists for, and nothing re-walks.**
  - **What the docs claim.** `crates/custodian/src/orphan_identity.rs:159-160` and
    `docs/design/architecture/06-runtime-view.md:92` call an older custodian's marks a
    "one-time population, which its own walk handles".
  - **Why that is not safe.** The architecture promises mixed-version operation across a
    one-version gap (`docs/design/architecture/08-crosscutting-concepts.md:81-83`). It already
    treats a downgraded custodian as a real case (`:87`). The custodian is one elected leader per zone,
    with leadership re-granted by election (`crates/custodian/src/leadership.rs:4-9`), so after a
    restart or failover the leader can be a binary of the previous release.
  - **Concrete failing case.**
    1. A #1176 custodian certifies the marker (`fence=none`).
    2. Leadership passes to a replica one release older. If #1175 and #1176 ship in the same
       release, that replica still has the old in-place pre-mark.
    3. Its staged in-place rebuild loses its adoption and leaves a `replace:` mark on a position
       the part record still names. This is exactly the mark my reverted run left.
    4. Leadership returns to a #1176 custodian. The marker is still valid, because
       `gate_open`/`run` check only the fence generation and the instant
       (`orphan_identity.rs:558-577`, `:655-667`). Nothing re-walks.
    5. A later Complete supersede lets GC reclaim inside the supersede's grace. That is V1's
       step-7 red: 1 of 3 fragments left of a k=2 chunk.

    Separately, while the older binary leads, its GC ignores the gate altogether.
  - **Decision needed.** The brief rules re-walk triggers out of scope, so this needs a human
    call. Options:
    - ship #1175 at least one release before #1176;
    - add a runbook step that deletes `custodian:orphan-identity-marker` after any custodian
      rollback;
    - at minimum, name this limit in the docs, as the restore-runbook dependency is named.

- NEEDS-HUMAN [impl] — **K3 does not keep its stated rate of new marks ahead of the lap, so it never tests the `a < W` bound under a steady load.**
  - **What the test assumes.** `crates/custodian/src/orphan_identity/tests.rs:586`
    (`K3_ADDED = 6`) and the bound at `:614` assume 6 marks land ahead of the lap's position on
    every pass. The brief's K3 asks for exactly that: "ahead of the lap's position, at a fixed `a`
    per pass".
  - **What actually happens.** Ledger keys sort as `orphan:<server>:<chunk>:<index>`
    (`crates/core/src/metadata.rs:89`). The added marks (chunks `1_000_000+n` and `5_000_000+n` on
    servers 0–2) sort before the stale ones (`9_000_000+n`) on each server, so once the lap passes
    a server, they land behind it. I instrumented the test: the marks added ahead of the lap were
    **6, 4, 2, 0** on passes 1–4, at both namespace sizes. The lap certified in 4 passes against a
    bound of 5. The test still passes, but under a falling rate, not the claimed `a = 6`.
  - **Fix.** Give the per-pass objects keys that sort after the lap's position every pass (for
    example, the highest server and chunk ids above the stale range), and assert how many land
    ahead of the stored lap position.

- NEEDS-HUMAN [impl] — **The premise's writer list cites a supersede function production does not use.**
  - **The mismatch.** `crates/custodian/src/orphan_identity.rs:137-139` names
    `commit_chunk_map_superseding` (`crates/core/src/metadata/ops.rs:253-298`) as the inline
    supersede. But the production overwrite, `write::commit_overwrite`
    (`crates/core/src/write.rs:323`, call at `:330`), calls
    `commit_chunk_map_superseding_leased` (`ops.rs:452-503`). In `crates/*/src`, the non-leased
    variant has only test callers.
  - **Impact.** The leased variant keeps the rule: it marks every prior fragment in the same CAS
    batch (`ops.rs:486-498`). So the premise holds. But the list the brief requires ("each with
    `path:line`") leaves out the writer that actually runs. The brief's own citation led the
    builder here.
  - **Optional.** `mark_orphaned` (`crates/custodian/src/gc.rs:390`, re-exported from `lib.rs:42`)
    is a public blind-put legacy-mark writer that is not on the list either. It has no production
    caller; naming it as test-only would close the list.

- NEEDS-HUMAN [impl] — **GC's outcome doc no longer matches its outcome.**
  - **The change.** The diff adds a new `Partial` cause, `sweep.gate_held`
    (`crates/custodian/src/gc.rs:560`).
  - **The stale docs.** `gc::reconcile`'s doc still defines `Satisfied` as "read the ledger to its
    end, lost no intent and no sweep…, reclaimed and swept nothing" (`gc.rs:419-428`).
    `Reconciled::Partial`'s list of GC causes (`crates/custodian/src/reconciliation.rs:49-63`) is
    also unchanged. A reader of either would expect a pass with due marks and no marker to answer
    `Satisfied`.
  - **Fix.** One sentence in each.

- NEEDS-HUMAN [human] — **This patch's diff coverage was never measured, and one gate claim overstates the red count.**
  - **Coverage.** C4-diff-cov is "unverifiable" because its coverage tree did not contain
    child-1. Under llvm-cov, V1 and V2 fail with the same messages as my child-1-reverted run
    (`gate-logs/C4-diff-cov.log:110-127`, the `replace:` pre-mark and "no marker within 3
    steps"). So that row ran on a base without #1175, not on `$PDCA_VERIFY_BASE`. This is not a
    defect in the fix. It does mean the row needs a re-run on the folded base before coverage can
    be cited.
  - **Red count.** `check-gates.json`'s C4-verify line says "76 test(s) ran red". The log shows
    74 failed and 2 passed on the base (`gate-logs/C4-verify.log`, final tally). The two are the
    D2 legs, which are "as on the base" by design. I confirmed both go red under the no-fleet
    mutations above. The red→green verdict stands; only the count is wrong.

## Attempted to refute; could not

- **The certification premise.** I listed every `orphan_key(` writer in `crates/*/src`. Each one
  keeps the rule:
  - inline unlink (`ops.rs:133-185`) and both supersede variants;
  - the committed in-place delete (`crates/custodian/src/premark.rs:478-485`);
  - the staged re-place (`staged.rs:567-576`) and the vacated marks (`staged.rs:665-677`,
    `premark.rs:538-563`);
  - the marking drain and the session leg;
  - restore marks, written only after `open_generation` (`crates/custodian/src/restore.rs:606`).

  No path shares chunks between objects: CopyObject is refused
  (`crates/gateway-s3/src/dispatch.rs:190-195`).
- **One clock (ADR-0009).** The GC gate compares the GC pass's `now_millis` with an instant
  stamped by the same `LoopClock` that `ReconstructionContext::clock` reads
  (`crates/server/src/custodian.rs:135-141`, `:718-723`, `:934`).
- **No busy loop from the new `Partial`.** The deployed loop ignores GC's outcome
  (`crates/server/src/custodian.rs:938`).
- **Restore ordering.** The post-restore pass opens the new generation before it writes anything
  (`restore.rs:606`) and runs no GC of its own, so a restored marker is never trusted inside that
  pass.

<!-- pdca:leaf-complete -->
