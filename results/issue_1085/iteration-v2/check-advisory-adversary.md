# Adversarial review — issue #1085 (retirement routing for unlink / supersede)

I could not break the main claims: the gate pin, the row and placement proofs, Complete's refusal, and the GC expired-lease hold all hold up. Two edge cases do break, both at budget limits.

## Refutation attempts that landed

- NEEDS-HUMAN [impl] — **A routed batch is never checked against `MAX_BATCH_OPS`, in either arm.** `crates/core/src/metadata/retirement.rs:279-281` (segmented) and `:287-293` (flat) both call `install` (`:461-466`), which adds 4 operations (two pins, a `require_absent` and a put) with no count. I added a probe test to a scratch copy of `retirement_routing.rs`, using the rig's production `commit_overwrite` with a valid marker certified by the cleanup:
  - a 1-chunk RS(6,3) **flat** prior overwritten by a 495-chunk leased plan: inline would be 506, so it routes, and it sends **501** operations;
  - a **segmented** prior overwritten by the same plan also sends **501**. On the base that overwrite was refused.

  The scope note in the brief does not excuse this. It excludes only plans "whose own lease guards alone exceed one batch", and this plan does not: `create_leased` sends it as 4 + 495 = 499 operations (`crates/core/src/metadata/ops.rs:42-67`). So the object can be written within budget, but it cannot be overwritten within budget. The T4 batch review raised only the segmented arm. The flat arm has the same gap, so a fix must cover `install` (or both callers), not just the segmented branch. Fix options: count `batch_ops(batch) + 4` (and the bytes) before installing and refuse with a typed error, or record a deferral. Also add a (B)-style fixture at 495/496 new chunks.

- NEEDS-HUMAN [human] — **A healthy flat object near the value ceiling becomes impossible to delete or overwrite once the marker is valid.** The flat route builds the obligation (`retirement.rs:291-292`) and refuses with `Unretirable::ValueOverCeiling` (`:373-379`). The error text says "the object needs repair before it can be removed" (`:145`). It does not fall back to the inline marks the base would have written. A flat inode may be as large as the full `MAX_VALUE_BYTES` (`crates/core/src/metadata.rs:235-249`), but the obligation must fit `RETIRE_VALUE_CEILING` = 99,931.
  - Probe, run as a unit test in a scratch copy: a 999-chunk RS(6,3) flat record with no etag and `modified` set encodes to **99,975 bytes** (storable), and its obligation to **99,944 bytes**, over the ceiling. Three of the shapes tried land in that gap.
  - The gap is narrow. An etag on the inode closes it, because the inode then carries about 40 more bytes than the obligation. Large objects with no etag, such as older records, can still hit it.
  - `crates/core/src/multipart/retire.rs:678` says installer values are "a chunk list one value already carried, at most half of `MAX_VALUE_BYTES`". That is not true for a flat inode, and this patch adds a new installer that relies on it.
  - Needs a decision: either fall back to inline marks for an undamaged object (what the base did, though over the ops budget), or keep refusing with an error that does not call the object damaged.

## Evidence re-run

- I rebuilt the patched tree in scratch and ran `cargo test -p wyrd-custodian --test retirement_routing`: 19/19 pass. Then I broke the code on purpose, one change at a time, to see which tests go red:
  - gate pin dropped in `install` (`retirement.rs:463`) → `gt_a_restore_between…` red, plus a2 ×2, a3 flat and b3;
  - GC hold off (`crates/custodian/src/gc.rs:521` forced false) → e2 ×2 and e4 red;
  - hold forced on whenever leases expire (blanket switch-off) → e1, e2 ×2 and e4 red;
  - budget test `<=` changed to `<` (`retirement.rs:427`) → b3 (the inline 500 side) red;
  - flat placement proof removed (`retirement.rs:290`) → `l_…routed_flat…` red;
  - Complete's `prove_retirable` removed (`crates/core/src/multipart/complete.rs:1979`) → s ×2 and l ×2 red.

  The tests run the production path (`md::unlink`, `commit_overwrite`, `complete_upload`, `reconcile_step`). The marker is written by the cleanup itself, never planted. The deployed loop also runs GC as its own pass (`crates/server/src/custodian.rs:917-933`), so the rig's split between GC-only passes and drain passes matches production.
- The C4-verify summary line overstates the evidence. `gate-logs/C4-verify.log:138` says "19 test(s) ran red", but the same log shows 14 failed and 5 passed on the base: a1, b1, e1 and the two "no marker" / "restore invalidated" gt tests. Those 5 are meant to pass on the base: the brief uses them as controls. The probes above show they do go red when the matching code is broken. This is a wording problem in the harness, not a problem with the patch.
- C4 diff-cov was not measured because the patch does not apply to `origin/main`: it is built on the #1176/#1175 integration line. That is a base mismatch, not evidence against the fix.

## Attacks that did not land

- **GC hold race** (`gc.rs:517-521`, `:789-800`). The obligation check runs after the reference-set read and before the window read. A removal that commits after the reference-set read is still protected by that set. If a drain finishes before the obligation check, its marks were committed before it deleted the obligation, and the window (read later) sees them. A chunk that is held also keeps its `pending:` entry (`still_held`). No deployed caller waits for GC to report `Satisfied`, so the steady `Partial` under a held obligation costs only what the brief already accepts.
- **Segment anomalies.** An undecodable row, a missing row, a row past the table and a bounds mismatch all come back as `ChunkMapError` (`crates/core/src/metadata/resolve.rs:316-370`). So they become the typed `Unretirable::Segments` error, not `Stop::Store`, in both unlink and Complete.
- **Gate scope.** Validity is the marker's bytes plus the fence generation. Both are pinned (`retirement.rs:196-202`), so a restore or a re-certification makes the routed commit lose. Routing does not wait for GC's grace after certification. That is safe because the drain's marks carry the obligation's event, and GC holds them while its own gate is closed.
- Side note, not for §6: the patch moves child-1's `Marker`/`MARKER_KEY` into `crates/core/src/metadata/identity_marker.rs` and makes the helpers `canonical`, `fields`, `fence_text` and `parse_fence` (`:80-108`) public in wyrd-core, so the custodian can import them (`crates/custodian/src/orphan_identity.rs:212`). ADR-0010 requires the move. If #1176 changes the marker before it merges, this copy has to be rebased with it.

<!-- pdca:leaf-complete -->
