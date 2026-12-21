# Adversarial review — #1248 (recovery reads `inode:` in pages)

**Verdict: I could not refute the fix.** I re-ran the red→green proof myself and tried eight
mutants of the walk and the page check, including the two that survived rounds 1 and 2.
The tests caught every one. I'm raising no NEEDS-HUMAN items. The three notes at the end are
informational only and need no rebuild.

## The evidence (re-run in a scratch copy of `$PDCA_TARGET`, `cargo 1.96.1`)

- Green: `recovery_pages_past_scan_cap` 7/7, `gateway_recover_totality` 4/4, and core's
  `paging::tests::each_clause_refuses_the_page_that_breaks_it` and
  `high_water_marks_is_total_over_records_it_cannot_read` both pass.
- Red: I reverted `crates/core/src/metadata.rs`, `crates/core/src/metadata/ops.rs` and the new
  `paging.rs` to the base and kept the test. All 7 tests fail at the same lines as
  `gate-logs/C4-verify.log`: `:281`, `:305` and `:332` fail with `ScanCapExceeded`, and the four
  (C)/(D) legs fail at `:349` ("not one scan's error"). The red is the defect the brief names.
- Production path, not a copy: the test drives `Gateway::recover`
  (`crates/server/src/lib.rs:224`), which calls `high_water_marks`
  (`crates/core/src/metadata/ops.rs:791`), then `paging::checked_page` (`ops.rs:800`), then the
  real redb `scan_page` (`crates/metadata-redb/src/lib.rs:252`) through a pass-through
  wrapper. The wrapper only swaps in a page after `inode:2` in the (C)/(D) legs.

## Refutation attempts (each mutant applied to the patched tree, then the suite re-run)

- Attempted: fold only page 1's ids, the round-1 surviving mutant, rebuilt for the new loop at
  `ops.rs:810`. **Caught** by (A) at
  `crates/server/tests/recovery_pages_past_scan_cap.rs:288`: at cap 3, id 12 is on page 2
  (`:283`). The every-row test catches it too.
- Attempted: drop the final page's rows (`if after.is_some() && next.is_none()`), the round-2
  surviving mutant. **Caught** by (B) (`:306`, damaged `inode:9` alone on the last page) and by
  `:333`/`:339` (89 on the last page).
- Attempted: skip the first row of every later page (an inclusive-cursor off-by-one).
  **Caught** by (A), (B) and the every-row test.
- Attempted: drop the last row of every full page. **Caught** by (B) and the every-row test.
- Attempted: resume from the last row and ignore `next = None`. **Caught**, because the exact
  page sequence at `:306` has no trailing empty page.
- Attempted: the custodian-style check the brief warns about (accept any `next` on a non-empty
  page) at `crates/core/src/metadata/paging.rs:80`. **Caught** by the unit test and by (D2) at
  `recovery_pages_past_scan_cap.rs:387`. (D2) fails through the 60 s deadline, so the loop
  really does happen without the check.
- Attempted: accept an empty page that carries a cursor (`paging.rs:87`). **Caught** by (D3)
  (also via the deadline) and by the unit test.
- Attempted: drop the row-to-row order check (`paging.rs:76`). **Caught** by the unit test
  only. The patch says so on purpose: no conforming store reaches that branch through redb.
- Attempted: find a page a *conforming* backend could return that the stricter check
  (`next` must be `None` or exactly the last key, `paging.rs:80`) would wrongly refuse. That
  would be a new way to stop the gateway, which breaks #652's totality rule. **None found.**
  redb (`metadata-redb/src/lib.rs:252-293`), FDB (`metadata-fdb/src/lib.rs:1898-1934`) and TiKV
  (`metadata-tikv/src/lib.rs:1275-1349`) all build `next` with `page_cursor`, which returns the
  last returned logical key. Each fills one page in byte order inside one transaction, so rows
  are strictly increasing and past `after`. The testkit double (`test_double_scan_page`) and
  the server-test doubles that `recover` runs over (`inode_allocator_safety.rs:610`, `:1262`;
  `gateway_multi_writer.rs:75`) forward or use the same helpers. The C4-ci run is green over
  them.
- Attempted: show that a mark lowered by paging is *not* harmless. This would need the walk
  to miss a record whose id is above a counter it then lowers. `seed_floor` only raises a
  readable counter under compare-and-set (`crates/core/src/inode_alloc.rs:357-378`). Any record
  created during the walk came from an allocation that already moved the counter past it. And
  `allocate` checks `require_absent(inode_key(id))` regardless (`inode_alloc.rs:218`). No
  failing case.
- Attempted: a cap-0 store (`with_scan_cap(0)`). An *empty* store used to recover and would
  now get `ZeroPageLimit`. Not reachable: no production composition calls `with_scan_cap`
  (only tests do), so I'm not raising it.

## Where the reviewer might have rationalized

- The T4 gate's "0 blocking" (`gate-logs/T4-batch-review.log`) came from three short codex
  passes of about 1.5k reasoning tokens each, so I don't lean on it. The mutant results above
  are the independent evidence. The round-1 and round-2 findings (oracle too weak to catch
  "fold only page 1" or "skip the last page", and a count-based check) are now caught by
  exact per-page key sequences (`:283`, `:306`, `:333`) and a per-key audit check (`:338`).

## Informational (no action needed, not NEEDS-HUMAN)

- `crates/core/src/metadata/paging.rs:40`: the error text for a broken *first* page
  (`after = None`, "the start of the prefix") is the one changed line the tests never run
  (`gate-logs/C4-diff-cov.log`, "MISS paging.rs:40"). It only formats a string, so this is a
  coverage gap, not a defect.
- `crates/core/src/metadata/ops.rs:767` says a refused page keeps "the walk ... bounded and
  ends". Strictly rising keys only guarantee an end because a real store is finite. A store
  that kept making up ever-longer keys (`inode:3`, `inode:30`, `inode:300`, …) with `next` set
  to the last key would pass every check forever. No real backend can do that, and the brief's
  (D) list doesn't ask for it, so I'm not treating it as a defect.
- `recovery_pages_past_scan_cap.rs:40`: if the page check regresses, (D2)/(D3) fail only after
  the 60 s deadline, and the looping worker thread keeps spinning until the test binary exits.
  It still fails correctly, just slowly.

<!-- pdca:leaf-complete -->
