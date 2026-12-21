# Adversarial review — #1248 (recovery reads `inode:` in pages)

Verdict: the production fix holds up. I could not break `high_water_marks` or `checked_page`. One test gap remains, and it is the same kind of gap round 1 flagged: the tests do not prove that the walk reads the rows of the **last** page of a multi-page walk.

## Finding

- NEEDS-HUMAN [impl] — **A walk that skips the rows of the final page passes every test.** I added one line before `crates/core/src/metadata/ops.rs:810`: `let page = if after.is_some() && next.is_none() { Vec::new() } else { page };`. This walk fetches the last page, which has `next = None`, and then reads none of its rows. This is a common paging bug: the loop breaks on `next == None` before it handles the page it just got. All 6 tests in `recovery_pages_past_scan_cap.rs` still passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The reasons:
  - In (A), the last page is empty (`crates/server/tests/recovery_pages_past_scan_cap.rs:308`, where 12 rows at cap 3 end on a full page).
  - In (B), the last page is `[9]` (`:329`). That row is healthy and is not the highest id, so neither the floor nor the audit list depends on it.
  - The page check at `:308-312` compares what the `Paged` wrapper *handed out*, not what the walk *read*. So the test's claim that "recovery reads every record exactly once" (`:299`, `:311`) is not what the test shows.

  In production, such a walk would silently skip up to 1,023 rows. A damaged row there would never be attributed, which breaks #652's totality and the rubric's "never silent skip" rule. If the highest id's key sorts last (e.g. ids 1–99, where `inode:99` is both last and highest), the mark would also drop.

  **Fix, which I checked:** in (B), also damage `inode:9` after `:325` with `write_raw(&db, &inode_key(9), UNDECODABLE)`, and add `["undecodable-inode-record", "inode:9"]` to the expected audit list. With that change, the mutant fails (B) and the patched code passes it.

## Refutation attempts that failed

- **Red→green evidence.** I copied the target to scratch and ran `cargo test -p wyrd-server --test recovery_pages_past_scan_cap`. With the patch: 6/6 pass. With `ops.rs` and `metadata.rs` taken from `HEAD`, `paging.rs` removed, and the test kept: 6/6 fail. (A) and (B) fail on `ScanCapExceeded` at `:306`/`:328`, and (C)/(D) fail on the "not one scan's error" assertion. This matches `gate-logs/C4-verify.log`. The test runs the real path, `Gateway::recover` → `high_water_marks` → `paging::checked_page`, over a real redb store. `Paged` forwards every page except the one deliberately broken, so nothing in production is mocked out.
- **Cursor check.** I made `contract_breach` accept any `next` (`crates/core/src/metadata/paging.rs:79`). (D2) and (D3) then fail, but only by hitting the 60 s `RECOVER_BUDGET` (`:40`). So the legs do separate a last-row-only check (the custodian's style) from the real one. The round-1 mutant that folds only page 1 is now caught by (A): at cap 3, id 12 is on page 2 (`:308`). That case I checked by reasoning, not by running it.
- **Could the stricter check refuse a valid page and block startup?** No. redb, FDB, TiKV and the testkit double all build `next` with the shared `page_cursor` (`crates/traits/src/lib.rs:562`). That function returns `Some(last key)` or `None`, and every backend reads one page inside one read, so its rows come back sorted. No conforming store can fail `contract_breach`. Every test wrapper that `recover()` runs over forwards `scan_page` unchanged (`inode_allocator_safety.rs`, `gateway_recover_totality.rs`, `gateway_multi_writer.rs`).
- **Unbounded waits (rubric: await discipline).** The walk now makes many store calls instead of one `scan`. The trait contract requires every store operation to finish (`crates/traits/src/lib.rs:1334`), and each page strictly moves past the last one, so the loop ends on a finite store.
- **"A missed record is harmless" (doc at `ops.rs:741-748`).** I checked this against the allocator from #1247. `allocate` skips any id that already has an `inode:` record (`crates/core/src/inode_alloc.rs:314`), and `seed_floor` never lowers a counter it can read. A record another gateway creates behind the cursor was allocated from that counter, so the seed does nothing for it. The claim holds.
- **Scan cap of 0.** `scan_page` with cap 0 raises `ZeroPageLimit`, so in theory recovery on an empty store could now fail where one `scan` used to succeed. But nothing in `crates/server/src` sets a scan cap, so production cannot reach this. Not raised.
- **Review gates.** The T4 batch review came back clean. The size is 29,737 bytes, under the 30 KB budget. The one line coverage misses (`paging.rs:40`, the error text for a page with no cursor) is cosmetic. I found no claim in `check-gates.json` beyond the test-strength gap above.

<!-- pdca:leaf-complete -->
