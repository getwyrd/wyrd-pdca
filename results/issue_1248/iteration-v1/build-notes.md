# Build notes — #1248 recovery-pages-inode-walk (687.4)

Base: `pdca-integration/main-racccbbf1a3ff` @ `4565dba82fe24f00c95f094dd6ed9c28cf3f9660`
(main `41ef9cf` + children 1–3). All `path:line` below are on that base with the patch applied
unless marked "base".

## What changed

1. **The walk** — `crates/core/src/metadata/ops.rs:800-824`. `high_water_marks` no longer calls
   `store.scan(b"inode:")` (base `ops.rs:782`). It loops over `paging::checked_page(store,
   INODE_PREFIX, INODE_WALK, after, INODE_WALK_PAGE)`, takes `max` of every row's key-derived id
   over every page, and resumes from `next` until `next` is `None`. The per-row logic (key first,
   then attribute an undecodable value or a segmented root, at most one event per row) moved
   unchanged into `inode_row_id` (`ops.rs:844-880`), so #652's totality rules are the same code.
   Constants: `INODE_PREFIX` (`ops.rs:827`), `INODE_WALK` (`ops.rs:830`), `INODE_WALK_PAGE = 1024`
   (`ops.rs:839`).
2. **The page check, once, in core** — new `crates/core/src/metadata/paging.rs`, registered at
   `crates/core/src/metadata.rs:31`. `checked_page` (`paging.rs:36-55`) calls `scan_page`,
   propagates a store error unchanged (`?`), then runs `contract_breach` (`paging.rs:58-95`):
   * `page.len() > limit` → refused;
   * empty page with `next = Some(_)` → refused;
   * non-empty page whose last key is `<= after` → refused;
   * non-empty page whose `next` is `Some(k)` with `k != last key` → refused (this is the clause
     the custodian's helper lacks, `crates/custodian/src/gc.rs:2277-2291`, and the reason the
     brief said not to copy it).
   The refusal names the walk, the prefix and the `after` cursor, rendered with `escape_ascii`
   (same injective rendering recovery's audit seam uses), e.g.
   `startup recovery's inode walk: scan_page under inode: after inode:2 returned rows ending at
   inode:3 with the cursor inode:2: … — refused rather than walked`.
   Unit test for every clause, both directions: `paging.rs:97-153`.
3. **Docs** — `high_water_marks` doc (`ops.rs:732-746`, `:769-776`) says it pages, why the
   mark is the max over all pages and not the last key, why a missed key is harmless (#1247's
   allocator skips occupied ids; the seed only raises the counter), and that store faults and
   broken pages are errors. Blueprint recovery sentence:
   `docs/design/architecture/m4-first-deployment-blueprint.md:224-228`.
4. **Test** — `crates/server/tests/recovery_pages_past_scan_cap.rs` (copy in this bundle).

STOP rule: no new key namespace, no new record kind, no change to the order of write phases.
`Gateway::recover` (`crates/server/src/lib.rs:223`) is untouched: walk, then seed.

## Red → green

Command (the same one `engine/scripts/run-verify.sh:441` runs for an added test), wrapped in
`timeout`, in `$PDCA_WORKTREE`:
`cargo test -p wyrd-server --test recovery_pages_past_scan_cap`

* **GREEN (fix applied): 6 passed, 0 failed.**
* **RED (production change reverted, test kept, base 4565dba): 0 passed, 6 failed.** Every leg
  fails on an assertion, not a compile error: `recover` returns `metadata scan exceeded the
  interim per-listing cap of 4 keys for prefix "inode:"` (A, B: `outcome.expect` fails; C: not an
  `InjectedFault`; D1–D3: message lacks the page-contract text). Matches the brief's
  falsifiability prediction.
* Core unit test `metadata::paging::tests::each_clause_refuses_the_page_that_breaks_it`: green;
  it calls a function the patch adds, so it has no base-red (it is a co-located test; C4-ci runs
  it).

I did not invoke `engine/scripts/run-verify.sh` itself: it runs `git fetch`, `worktree add -B
pdca-verify` and `reset --hard` against the primary `../wyrd` checkout, which is outside the
roots I may write to. The Check beat's C4-verify runs it. I ran its exact `cargo test` command
under `timeout`; the test also carries its own 60 s deadline per recovery (`RECOVER_BUDGET`,
test `:76`, enforced in `within`, `:115-137`).

## Refuting my own test

**(a) Genuine red? Yes.** Reverted the core change, kept the test: 6/6 red, as above. Then I
tried plausible wrong fixes, one at a time, each restored afterwards (fix re-verified
byte-identical to the saved diff):

| Variant of the fix | Leg(s) that went red |
|---|---|
| Custodian-style check: accept a page whose rows move past `after`, hand `next` back unchecked | D2 (walk loops; the 60 s deadline fires) |
| Paged walk keeps the last parsed id instead of the max | A, B (`meta:next_inode` = `10`, want `13`) |
| Undecodable row's id dropped (value read before key) | B (`12`, want `13`; `inode:12` is undecodable and the highest id) |
| Store error wrapped in a new message instead of passed through | C (no longer downcasts to `InjectedFault`) |
| Size check removed | D1 (`recover` returns `Ok`) |
| Empty-page check removed | D3 (walk loops; deadline fires) |
| Last-row-past-`after` check removed | core unit test (no recovery leg reaches this clause) |

**(b) Production path? Yes.** Every leg drives `Gateway::recover` (`lib.rs:223`) → the real
`high_water_marks` → the real `checked_page` → the real redb `scan_page`; then reads the real
`meta:next_inode` bytes and calls the real `wyrd_server::cli::alloc_inode`. The fixture objects
are written by the production `put_object` path. The wrappers only forward (`Recorded`, test
`:286`) or replace one page (`BreaksThePageAfterTwo`, test `:459`); none re-implements the walk.

**(c) Fixture includes the fault? Yes.** `capped_store` (test `:224-243`) asserts, before every
recovery, that `scan(b"inode:")` on the very store handed to the gateway answers
`ScanCapExceeded` and that `scan_page` answers a full capped page with a cursor. `seed_store`
(test `:187-212`) asserts the PUTs committed exactly ids 1..=12 and that `meta:next_inode` is
gone. (A) asserts from the recorded pages that the walk spanned several pages and that its last
key was `inode:9` (the byte-order trap is live). (B) asserts from the recorded pages that each
damaged key sits on a page edge. (C)/(D) assert the walk asked for exactly 2 pages (first real,
then the broken one), attributed nothing, and seeded no counter.

## Choices and what I ruled out

* **Copy the custodian's `checked_page`.** Ruled out per brief; the M1 variant above shows it
  loops on D2.
* **Move the custodian onto the core check.** Out of scope per brief. The core function is
  `pub(crate)`; making it `pub` for the custodian is a one-word change for that follow-up.
* **A typed error struct for a broken page** (callers could downcast). Ruled out: the test may
  only name API public on `origin/main`, so it can only check the message anyway, and the brief
  points at `checked_page`'s string errors as the shape to follow. A typed error would add ~25
  lines (struct, `Display`, `Error`, an enum of breaches) for no current caller.
* **Also check prefix membership and in-page order.** Not in the brief's list, and not needed
  for what the check protects: bound and termination. Termination follows from "`next` is `None`
  or the last key, and the last key is past `after`" (cursor strictly increases). A row outside
  the prefix would be attributed as an unparsable key; a row the store skipped could only lower
  the mark, which #1247 makes harmless.
* **Page size 1024.** One page in memory instead of up to 2^20 rows; 1024 round trips for a store
  at `SCAN_CAP`. The store clamps to its own cap (`page_limit`), so the test's caps of 4 and 5
  give 4- and 5-row pages without any test hook.
* **Extract `inode_row_id` vs. nest the body in `loop { for … }`.** Either re-indents the body;
  extraction keeps it at one level less and makes the loop readable. `git diff -w` on `ops.rs`:
  +74/−14 lines, most of it doc.
* **Two caps in the test.** (A)/(B) use 4 so (B)'s four damaged rows (`inode:12`, `inode:1x`,
  `inode:4`, `inode:5`) all land on page edges; (C)/(D) use 5 so the first page ends at `inode:2`,
  which D2's spec ("called with `after = inode:2`") requires.
* **Rustdoc links.** `cargo doc -p wyrd-core` already reports 25 errors on base (mostly public
  docs linking private items); CI does not run it. I wrote the two new private references as
  code spans, so the count stays 25.

## Concurrency (rubric: "new concurrent path lands with DST coverage")

Not a new concurrent path, in my reading. The old `scan` was one consistent cut, but recovery
already raced peer gateways' allocations: the seed is a compare-and-set that only raises the
counter (`crates/core/src/inode_alloc.rs:357-393`). Paging changes only which (possibly stale)
mark reaches the seed; a stale-low mark never rewinds the counter, and with the counter absent
or low the allocator skips every occupied id (#1247). So no DST leg added; the human may
disagree.

## Size

Patch 44 KB total: `ops.rs` 9.9 KB, `paging.rs` 6.6 KB (of which 2.2 KB is the inline unit
test), `metadata.rs` 0.3 KB, blueprint 1.4 KB, test file 25.9 KB. The brief's guide was "under
30 KB". The overrun is the test: six legs, two wrappers, the audit capture and the fixture
checks are each needed by a leg the brief names. Production logic is well inside the 150 KB
`logic_kb` signal.

## Gates I ran (all in `$PDCA_WORKTREE`)

* `cargo fmt --all -- --check`: clean.
* `cargo clippy -p wyrd-core -p wyrd-server --all-targets` (workspace lints, warnings are
  errors): clean.
* `typos` on every touched file: clean (`typos` external dependency present).
* `python3 docs/publishing/tools/lint_docs.py`: OK. `render_site.py --check` (output pointed at
  `$PDCA_SCRATCH`): link audit OK (`docs-renderer` external dependency present).
* `cargo xtask statics`: no DST-reachable shared mutable global state.
* `cargo test -p wyrd-core --lib`: 101 passed.
* `cargo test -p wyrd-server` for `recovery_pages_past_scan_cap` (6), `gateway_recover_totality`
  (#652, 4 — stays green), `inode_allocator_safety` (17), `gateway_multi_writer` (2),
  `closed_write_path` (1), `s3_http_wire` (19): all passed.
* Not run: the full `cargo xtask ci` (whole workspace test suite, DST sweep, deny); Check runs it.

## Follow-ups for the human (out of scope here)

* The custodian's `checked_page` (`crates/custodian/src/gc.rs:2261-2292`) accepts D2's page
  (rows past `after`, `next` behind them). Every paged walk built on it (orphan ledger, staged
  protection, retirement drain) can loop on such a store. Fix: move it onto the core check.
* Other full `scan(b"inode:")` walks fail the same way past `SCAN_CAP`, fail-closed, in the
  custodian: `gc.rs:1388`, `reconstruction.rs:686`, `rebalance.rs:343`, `restore.rs:1399`,
  `backfill.rs:127`. They do not stop the gateway from starting, but a large store would stall
  those passes.
