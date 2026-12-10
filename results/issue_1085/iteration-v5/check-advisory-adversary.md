# Adversarial review — #1085 (retirement routing for unlink / supersede)

**Verdict: I tried to refute the fix and could not.** I found no input that breaks the routing, the gate, the (S)/(L) proof or the GC expired-lease hold. I re-ran the evidence myself in a scratch copy of `$PDCA_TARGET` with the toolchain available; it was not taken on trust. Nothing below needs a human or a rebuild. The last three bullets are minor notes only.

## Evidence re-run

- `crates/custodian/tests/retirement_routing.rs:1` — **Green:** 24/24 pass on the patched tree. **Red:** with the production files reverted to base and the test file kept, 19 fail and 5 pass, which matches `gate-logs/C4-verify.log`. The 5 that pass on base are the controls the brief expects to be green there: `gt_with_no_marker…`, `gt_a_marker_a_restore_invalidated…`, `a1_…`, `b1_…`, `e1_…`. The tests go through the production path: `metadata::unlink`, `write::commit_overwrite`, `complete_upload`, and `reconcile_step` with the deployed context shape. The marker is certified by the real cleanup (`:800` `certify`), never planted. The batch counter (`:210-224`) counts preconditions, puts and deletes, plus every key, value and expected value, the same way production does. I found no tautology and no mocked-away defect.
- **Mutations I ran (all caught):**
  - GC reads for an obligation *before* its reference set (`crates/custodian/src/gc.rs:527` moved above `:472`): caught by `e_gc_reads_its_reference_set_before_it_reads_for_an_obligation` (`retirement_routing.rs:2098`).
  - GC reads for an obligation *after* its ledger window (`gc.rs:527` moved below `OrphanWindow::read`): caught by `e_gc_reads_for_an_obligation_before_it_reads_its_ledger_window` (`:2131`).
  - The hold only checks `retire:bytes:g:` (`gc.rs:1988`): caught by `e2_a_session_obligation_alone…` (`:2060`) and the read-order test.
  - The fence pin is dropped from the routed batch (`crates/core/src/metadata/retirement.rs:224-230`): caught by the Gt race test (`:1231`, a `Committed` result where `Conflict` was expected).
  - Complete ignores its proof (`crates/core/src/multipart/complete.rs:1979`): caught by both (S) tests and both (L) tests.
  - The marker pin is dropped (`retirement.rs:225`): caught only by the exact op-count asserts, not by any behaviour test. That is acceptable: the marker is only ever replaced by another valid certification and is never deleted. A restore always changes the fence record, so the fence pin alone decides whether a routed commit loses.

## Refutation attempts that failed

- **Read-order hole in the GC hold** (`gc.rs:517-527`, `:799`). A routed delete landing right after GC's presence read is covered: GC read its reference set first. A drain finishing right after GC read its window is also covered: the drain marks before it deletes the obligation. Both orders are now pinned by tests (see the mutations above).
- **An obligation too large to install makes a flat object undeletable** (`retirement.rs:415-421`). I probed flat maps of 600 to 1400 RS(6,3) chunks, with and without etag and content-type. No map was found whose inode fits `MAX_VALUE_BYTES` while its obligation exceeds `RETIRE_VALUE_CEILING`. Gateway PUTs are also capped at 158 chunks (`crates/server/src/lib.rs:93`), so this case cannot be reached.
- **The budget refusal (`OverBudget`) breaks real overwrites** (`retirement.rs:520-528`). It only triggers when a plan has 495 or more chunks, and a single PUT is capped at 158 chunks (`lib.rs:93`). The gateway cannot reach it.
- **A segment row changes between the proof and the commit** (the routed batch does not pin `seg:` rows). Nothing deletes a live generation's rows. The routed batch's inode compare-and-swap (CAS) fails if the generation moves on, and the drain re-reads placements when it runs. I found no failing interleaving.
- **The new `.expect` in the cleanup** (`crates/custodian/src/orphan_identity.rs:678`, `Marker::new(...).expect(...)`). The fence generation is a `NonZeroU64` (`crates/core/src/multipart/fence.rs:64-65`), so this cannot panic.

## Minor notes (no action needed)

- `retirement.rs:320-328`: an **empty** flat prior whose own batch is over the operation budget still takes the routed path. It is then refused with `Unretirable::Obligation(RetireObligationOwesNothing)` and the text "the object needs repair before it can be removed", although the object is healthy. I confirmed this in scratch: a zero-byte object overwritten through `commit_overwrite` with a 499-chunk plan. With no marker it commits inline (501 ops); with a valid marker it gets that refusal. The gateway cannot produce a plan that size (158-chunk cap), so this is only an error-wording issue for direct core callers. A `chunks.is_empty()` check, or answering `OverBudget` instead, would fix it if anyone touches this code again.
- `docs/design/architecture/06-runtime-view.md:82`: still says, with no exception, that the bytes of an interrupted write "are reclaimed on their expired lease as before". The patch put the new exception at `:94` and in the code doc at `gc.rs:44`. A reader of `:82` alone misses it. This is a wording nit; the rule itself is documented.
- `check-gates.json`, C4-verify row: "24 test(s) ran red" overstates it. On base 19 fail and 5 are controls that pass by design. C4-diff-cov was "not measured" because the bundle sits on unmerged parent branches, not because of a defect. The mutations above partly fill that gap for the new branches.

<!-- pdca:leaf-complete -->
