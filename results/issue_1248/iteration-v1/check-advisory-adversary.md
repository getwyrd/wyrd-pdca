# Adversarial review: #1248 (recovery pages `inode:`)

**Verdict:** the fix itself holds up. I could not find an input that makes the paged walk loop, skip a stable key, refuse a legal page, or wrap a store fault. The weak spot is the test that is supposed to prove the walk counts every page: it does not prove that.

**What I re-ran.** I copied the target into scratch and built it there.
- GREEN: `cargo test -p wyrd-server --test recovery_pages_past_scan_cap` passed 6 of 6 on the patched tree.
- RED: I reverted `crates/core/src/metadata.rs` and `crates/core/src/metadata/ops.rs` to the base and kept the test. All 6 tests failed, and every failure was `ScanCapExceeded` ("interim per-listing cap of 4/5 keys"). That matches `gate-logs/C4-verify.log` and the brief's falsifiability claim. The red→green evidence is genuine, and the tests drive the production `Gateway::recover` path, not a copy of it.

## Findings

- NEEDS-HUMAN [impl] — **The floor check does not show that ids on later pages reach the mark. A mutant that drops them passes every test.** The brief calls (A)'s `meta:next_inode` read "the binding check of the walk". Under `CAP = 4` (`crates/server/tests/recovery_pages_past_scan_cap.rs:67`) the pages are `[1,10,11,12] [2,3,4,5] [6,7,8,9] []`, so the highest id (12, `:63`) is always on the **first** page. Concrete failing case: I changed `crates/core/src/metadata/ops.rs:813-815` to `if after.is_none() { max_inode = max_inode.max(id); }`. That walk still fetches every page but ignores every id after page 1. All 6 new tests passed, plus the 4 in `gateway_recover_totality.rs` and core's `high_water_marks_is_total_over_records_it_cannot_read`. The floor is still 13, (B)'s audit events still fire (attribution runs before the fold), and the "several pages" and `read.len() == 12` checks (`:355-364`) pass. Those checks count what the `Recorded` wrapper *handed out* (`:286`, `:308`), not what the walk folded into the mark. For the same reason, the T4 gate's blocking fix (compare the full key sequence at `:361`) is needed but does **not** close this gap. cargo-mutants (C5, deferred) will not generate this mutant either. Fix: run (A) under a cap that puts 12 off page 1. For example, `CAP = 3` gives `[1,10,11] [12,2,3] [4,5,6] [7,8,9]`, and the last key is still `inode:9`. Or add a fixture whose highest id sorts onto a later page. (B) can keep `CAP = 4` for its boundary layout.

- NEEDS-HUMAN [impl] — **The page check only looks at the last row, but the walk's doc says it refuses "rows that do not move past the cursor".** `contract_breach` (`crates/core/src/metadata/paging.rs:79`, `:86-87`) checks `page.last()` against `after` and against `next`, and nothing else. In scratch I added unit cases, and `contract_breach` returned `None` (page accepted) for each of these, with `after = p:2`:
  - `[p:1, p:3]` with `next = p:3` (a row behind the cursor, re-yielded);
  - `[p:5, p:3]` with `next = p:3` (rows out of byte order);
  - `[p:3, zz]` with `next = zz` (a row outside the prefix).

  The walk still ends: the cursor strictly increases, which is what the brief asked for. But `crates/core/src/metadata/ops.rs:773-776` states the walk refuses "rows that do not move past the cursor". The loop comment at `ops.rs:817-818` ("resumes strictly past every row it just read") is false for the out-of-order page. On such a store, a damaged `inode:1` re-yielded behind the cursor is attributed twice. That breaks "At most one event per row" (`ops.rs:843`) and the one-repair-obligation-per-row rule. A foreign key like `zz` is attributed as an `inode:` row. Smallest fix: reword both comments to say "a last row that does not move past the cursor". The stronger fix is an O(n) check that the rows are strictly ascending, carry the prefix, and that the first row is past `after`.

- **Minor, not a blocker.** D2's red run against the custodian-style check works, but it is expensive. I disabled the `next == last` clause (`paging.rs:87`), which makes the check equivalent to `gc.rs:2277-2280`. D2 then failed correctly at the 60 s `RECOVER_BUDGET` (`recovery_pages_past_scan_cap.rs:76`), but peak RSS (resident memory) reached about 2.2 GB in a debug build. The reason: the looping walk writes two `warn` lines per pass into an unbounded `Capture` (`:87`), and the stuck worker thread keeps writing after the test panics. Child-3's test caps its capture for exactly this reason (`crates/server/tests/inode_allocator_safety.rs:60`). On a faster or smaller CI runner this could OOM (run out of memory) rather than fail cleanly. It still goes red, so this is a robustness nit.

## Tried and could not refute

- **Would the stricter `next == last` check refuse a legal page?** No. All three production backends derive `next` with `page_cursor`, which gives `Some(last)` or `None`: redb `crates/metadata-redb/src/lib.rs:294`, FDB `crates/metadata-fdb/src/lib.rs:1934`, TiKV `crates/metadata-tikv/src/lib.rs:1353`.
- **Does the error from (C) get wrapped on the way out?** No. `paging.rs` passes `scan_page`'s error up with a plain `?`, and `Gateway::recover` (`crates/server/src/lib.rs:223-230`) adds nothing. The downcast to `InjectedFault` is a real identity check.
- **Is the fix incomplete because startup scans something else?** No. `recover` only runs `high_water_marks` and `seed_floor`, and `serve_s3` calls nothing else at startup that scans (`crates/server/src/cli/s3_role.rs:458`).
- **Regression with `with_scan_cap(0)`?** An empty store would now get `ZeroPageLimit` where the old `scan` returned an empty list. But `with_scan_cap` is only called from tests, so production can't hit this.
- **Can paging without a snapshot rewind the counter or cause a collision?** No. `seed_floor` only raises the counter (`crates/core/src/inode_alloc.rs:370`), and child-3's `a_put_commits_after_the_counter_is_lowered_to_a_live_id` covers what a low floor leads to.
- **Do D1–D3 really tell a refusal apart from a loop?** Yes. `pages == 2` plus the timeout does that, and D2 really does catch the custodian-style check (shown above).
- **Diff coverage:** the one missed line, `paging.rs:49`, is only the text of a refusal on the first page. Not raised.

<!-- pdca:leaf-complete -->
