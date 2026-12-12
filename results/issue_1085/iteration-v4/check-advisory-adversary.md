# Adversarial review — #1085 (route unlink and supersede through one retirement obligation)

I re-ran the proof on a scratch copy of `$PDCA_TARGET` (`cargo test -p wyrd-custodian --test retirement_routing`): 22/22 green. The frozen red leg (`gate-logs/C4-verify.log`) shows 17/22 failing on the base for the right reasons: A2 installs no obligation (`left: []`), S/L/A3 hit `SegmentedMapUnsupported`, E2 reclaims an owed fragment, Gt commits where it should get `Conflict`. The other 5 are the inline/no-marker/E1 controls, which are meant to pass on the base. Then I ran seven mutations to see which ones the tests catch. One real gap came out of it.

## Finding

- NEEDS-HUMAN [impl] — `crates/custodian/src/gc.rs:521`: whether the expired-lease hold is safe under concurrency depends only on the order of reads: reference set (`:487`), then the `retire:bytes:` presence read (`:521`), then the ledger window (`:526`). The comment at `:517-520` and the paragraph at `:814-828` argue this order. No test pins it. I tried both wrong orders and **all 22 tests stayed green**:
  (a) presence read moved before `staged_fragments`/`referenced_fragments` (`:472`);
  (b) presence read moved after `OrphanWindow::read` (`:526`).
  Concrete failing case for (a), under `--gc-expired-pending`: an object has an expired `pending:` lease that was never released. GC reads "no obligation". A routed `unlink` of that object then commits (inode gone, obligation installed, no marks). GC's reference-set read now misses the object, and the window has no mark. The arm at `:837` deletes the owed fragment at once, with no grace — exactly the C-1 break this hold exists to stop.
  Concrete failing case for (b): the drain writes its marks and deletes the obligation between the window read and the presence read. The window saw no mark and the presence read sees no obligation, so the fragment is reclaimed at once.
  The test file already has the tool for this: Gt forces a restore between two reads with a store-wrapper hook (`crates/custodian/tests/retirement_routing.rs:440`, `restore_before_routed`). Add the same kind of hook:
  - after GC's `scan_page(b"retire:bytes:", None, 1)` returns, commit a routed unlink of an owed-lease object, then assert every owed fragment is kept (this catches (a));
  - after the window's `orphan:` page read, commit the drain's marks plus the obligation delete through the inner store, then assert they are kept (this catches (b)).
  The in-code `deferred: #660` marker (`crates/core/src/metadata/retirement.rs:48-51`) covers only the routed removal and its gate pin, not GC's read order. So this is not a settled deferral.

## Attempted refutations that did not land

- Gate pin (`crates/core/src/metadata/retirement.rs:224-230`): dropping only the fence pin makes `gt_a_restore_between_the_gate_read_and_the_commit_makes_the_routed_commit_lose` fail (plus the op-count tests). Making `RoutingGate::read` (`:218`) ignore the fence generation fails both Gt marker tests. The marker pin alone is close to redundant with the fence pin (a valid marker only changes after a fence change, or when re-certified under the same fence), but dropping it is not unsafe. No finding.
- Complete's proof (`crates/core/src/multipart/complete.rs:1979`): ignoring its result fails all four S/L tests. So the Complete half of (S)/(L) really is exercised, not hidden behind the unlink assertion that fails first on the base.
- Routing one operation early (`retirement.rs:470`, `<=` → `<`) fails B3's 500-op inline side. Not setting `retirement_held` (`gc.rs:798`) fails all four E2/E4 tests.
- Count drift between `marks_ops` (counts each chunk's `fragment_count`) and `inline_marks` (builds from `fragments()`): `fragments()` always yields exactly `fragment_count()` entries (`crates/core/src/metadata/chunk_map.rs:94-96`), even for a damaged placement. So the counted batch can't differ from the built one.
- `Unretirable::OverBudget` (`retirement.rs:521`) refuses a leased overwrite with ≥495 new chunks that the base would have sent inline (over budget). `ValueOverCeiling` (`:416`) would refuse a sound but huge flat map as "needs repair". Neither is reachable from the gateway: a single PUT is capped at `MAX_MAP_CHUNKS` = 158 chunks (`crates/core/src/multipart/knobs.rs:100`, enforced at `crates/server/src/lib.rs:291`). That caps lease guards at 158, and a flat obligation at about 158 × 315 B ≈ 50 KB, under the 99,931 B ceiling.
- A segmented generation retired while the proof is reading it: `read_retiring_segments` turns `Superseded`/`Gone` into `Ok(None)`, so the result is `Conflict`, a retry rather than a false refusal (`retirement.rs:366-368`). A Complete in the same spot returns the target as read and loses its flip.
- Other fragment deleters that could get around the hold: only `gc.rs:837` (the expired-lease arm, now held) and `gc.rs:934` (mark-based reclaim behind grace, the orphan-identity gate and `retirement_draining`) call `delete_fragment`. `write::sweep_expired_leases` deletes `pending:` keys only, and only tests call it.
- Routing trusts the marker the moment it is certified, while GC's gate waits one grace window after certification (`retirement.rs:191-194`). That is safe: until GC's gate opens, it holds every stamped mark past grace, including the drain's (`gc.rs:749-771`).

## Note (not a refutation)

C4 diff coverage has not been measured in any of the four rounds ("patch.diff does not apply on origin/main" — the bundle sits on a stacked base). C5 mutants is deferred. So the mutation runs above are the only mutation evidence for this round, and they found the gap above.

<!-- pdca:leaf-complete -->
