# Adversarial review — #1248 (recovery reads `inode:` in pages)

**Verdict: I tried to refute the evidence, the walk, the page check and the reviewer's verdict, and could not.** No NEEDS-HUMAN items. Everything below was re-run in a scratch copy of `$PDCA_TARGET` (toolchain present: cargo 1.96).

## The evidence (red→green)

- Attempted: the red leg is fake or tests a parallel copy. **Could not refute.** I reverted `crates/core/src/metadata/ops.rs`, `crates/core/src/metadata.rs` and removed `paging.rs`, kept the test: all 7 tests fail, and the 3 C/D legs fail at `crates/server/tests/recovery_pages_past_scan_cap.rs:349` on `ScanCapExceeded`. That matches `gate-logs/C4-verify.log`. With the patch: 7/7 pass, plus 4/4 in `gateway_recover_totality.rs` and the core tests `each_clause_refuses_the_page_that_breaks_it` and `high_water_marks_is_total_over_records_it_cannot_read`. The tests drive the real `Gateway::recover` over a real capped redb store. The `Paged` wrapper only forwards to redb and records what it was asked; it does not stand in for the code under test.
- Attempted: the earlier rounds' surviving mutants still survive. **Could not refute.** Each was killed:
  - M1, the round-2 mutant (drop the rows of the final page, before `ops.rs:810`): killed by `every_row_is_read_once…` (`:326`, id 89 sits on the short last page `:333`) and by (B).
  - M2, the round-1 mutant (fold ids from page 1 only, `ops.rs:831`): killed by (A), where 12 sits on page 2 at cap 3 (`:283`), and by the every-row test.
- Attempted: new mutants of the walk and of the page check. All killed:
  - M3: skip folding page 1.
  - M6: resume from the page's last row and ignore `next`. Killed: an extra empty page breaks the exact page-sequence checks.
  - M7: skip the first row of every later page.
  - M10: keep the last parsed id instead of the max. Killed: the floor comes out as 10.
  - M8: off-by-one in the oversized-page check (`paging.rs:55`). Killed by D1.
  - M4: the custodian-style check, which accepts any `next` on a non-empty page (`paging.rs:80` guard forced true). Killed by D2 when the 60 s deadline (`:40`) fires. This is the gap the brief called out, and it is closed.
  - M5 and M11: drop the in-page row-order check (`paging.rs:69`), or drop the check of the first row against `after`. Both survive the server tests and are killed only by the unit test at `paging.rs:101`. That matches the unit test's own doc, and production backends cannot produce such a page, so I don't count it as a gap.
- Attempted: an over-broad assertion. (A) and (B) compare the **exact** page sequence. The every-row test compares the **exact** sorted list of audit events, one per row, so a row that is skipped or read twice changes it. C/D check error identity (`downcast_ref::<InjectedFault>`) or the exact message, not just `Err`. These are not count-based checks, so the rubric's "Absent or unsupported entries" rule is met.

## The fix

- Attempted: a real backend that the new, stricter `next == last key` rule (`paging.rs:80`) wrongly refuses. If one existed, recovery would break on every store above 1,024 inodes, which used to work through `scan`. **Could not refute.** redb (`crates/metadata-redb/src/lib.rs:252`), FDB (`crates/metadata-fdb/src/lib.rs:1898`), TiKV (`crates/metadata-tikv/src/lib.rs:1275`) and `test_double_scan_page` (`crates/testkit/src/lib.rs:871`) all build `next` with `page_cursor`, which gives exactly the last logical key. Every test double in `crates/server/tests` that implements `scan_page` forwards or uses the testkit helper; none is a stub that would make `recover` silently see an empty store.
- Attempted: a regression through `with_scan_cap(0)`. On an empty store, the old `scan` succeeded, while `scan_page` now returns `ZeroPageLimit`. Not reachable: no production code path calls `with_scan_cap`; only tests and the backend crates do.
- Attempted: the "harmless miss" claim (`ops.rs:732-741`). It holds. The allocator's claim commit carries `require_absent(inode_key(id))` (`crates/core/src/inode_alloc.rs:218`), and `seed_floor` only raises a readable counter (`inode_alloc.rs:357`). An id a concurrent gateway creates behind the cursor came from a counter that is already past it.
- Attempted: an infinite loop on a well-formed but growing store. The cursor moves strictly forward (`paging.rs:69`, `:80`), and every backend page is bounded by its own deadline (TiKV's `under_deadline`), so each await is bounded. On a finite store the walk ends.
- Observation, not a finding: no test runs a writer at the same time as the walk. The "harmless" argument rests on #1247's allocator tests, which cover a low or absent counter directly (`crates/server/tests/inode_allocator_safety.rs`). That is the same property, so I don't think the rubric's DST line is triggered: this is a read path whose only output is a hint.

## The verdict

- `check-gates.json` T4 row ("0 blocking"): the three review passes reasoned for only 592, 746 and 1,499 tokens (`gate-logs/T4-batch-review.log:10-12`), so on its own the clean T4 is thin evidence. The mutant runs above back it up, so I don't treat it as an unwarranted claim.
- `gate-logs/C4-diff-cov.log:991` MISS at `paging.rs:40`: the error text for a first page (no cursor) that breaks the contract is never exercised. It is a rendering branch only. Not worth a rebuild.
- Size: `patch.diff` is 29,942 bytes, under the brief's 30 KB budget (`brief.md:61`). Docs currency: the blueprint recovery sentence is updated.

Nothing found that needs a human or a rebuild.

<!-- pdca:leaf-complete -->
