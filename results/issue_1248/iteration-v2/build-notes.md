# Build notes — #1248 recovery reads `inode:` in pages (iteration 2)

Base: stack base `pdca-integration/main-racccbbf1a3ff` @ `4565dba` (main `41ef9cf` + children
#1245, #1246, #1247). Every `path:line` below is on that base with `patch.diff` applied.

## What changed

1. **The walk** — `crates/core/src/metadata/ops.rs:791-850`. `high_water_marks` no longer calls
   `store.scan(b"inode:")`. It pulls rows from the page in hand (`:794`, `:797`) and, when the page
   runs out, asks for the next one through the core page check (`:800-808`), resuming only from
   the `next` that check passed (`:810`). An absent cursor ends the walk (`:798-799`). The row body
   (key first, then value, damaged rows attributed and skipped) is unchanged, byte for byte, and
   `max_inode = max_inode.max(id)` (`:831`) still folds every row on every page. A store error from
   any page propagates with `?` (`:808`), unwrapped. Page size: `INODE_WALK_PAGE = 1024`
   (`:852-854`), clamped by a store with a lower cap.
2. **The page check, once, in core** — new `crates/core/src/metadata/paging.rs`, registered at
   `crates/core/src/metadata.rs:31`. `checked_page` (`paging.rs:26-45`) has the custodian helper's
   shape (`crates/custodian/src/gc.rs:2261`) but checks the contract itself
   (`crates/traits/src/lib.rs:1377-1389`), O(n) per page, before any row is read
   (`contract_breach`, `paging.rs:48-92`):
   * at most `limit` rows (`:55`);
   * every key under the prefix (`:63`) and strictly past the key before it, the first strictly
     past `after` (`:61`, `:69`, `:76`). **New this iteration**, see finding 4 below;
   * `next` is `None` or exactly `Some(last key)`; an empty page with a cursor is refused
     (`:78-91`).
   The refusal names the walk, the prefix and `after`, with `escape_ascii` (`:36-43`).
3. **Docs** — the function doc (`ops.rs:732-740`: why paging, why the mark is the max over all
   pages and not the last key, why a missed record is harmless, citing #1247's allocator) and the
   fault bullet (`ops.rs:763-767`). Blueprint recovery sentence:
   `docs/design/architecture/m4-first-deployment-blueprint.md:224-228`.
4. **Test** — `crates/server/tests/recovery_pages_past_scan_cap.rs` (new), legs A, B, C, D1–D3.

STOP rule: no new key namespace, no new record kind, no write reordering. The change is
read-only over `inode:`, and `Gateway::recover` (`crates/server/src/lib.rs:222-230`) is untouched.

## Carry-forward: what each finding got

1. **C5 / T4: the exactly-once check was a count** (`read.len() == 12`, old test `:361`).
   Replaced with an **exact page layout** check. (A) asserts the walk was handed exactly
   `[1,10,11] [12,2,3] [4,5,6] [7,8,9] []` (test `:308-312`); (B) asserts
   `[1,10,11,12] [1x,2,3,4] [5,6,7,8] [9]` (`:329-333`). That pins identity, multiplicity, order and
   page boundaries at once, so a duplicated `inode:1` with a missing `inode:2` fails. The fixture
   also compares the full uncapped key list, not a count (`:132-141`). The three T4 findings are the
   same finding and are all fixed by this; nothing goes into `review-rejected.md`.
2. **T2: size budget.** 44,038 → **29,737 bytes**. How: one store wrapper (`Paged`, `:236-279`)
   replaces the two old ones (`Recorded` and `BreaksThePageAfterTwo`); the layout assertion replaces
   four separate partial checks; the walk now pulls rows instead of wrapping the old `for` in a
   new loop, so the 36-line row body (`ops.rs:812-847`, 2,081 bytes) is neither re-indented nor
   moved into a new helper (the old patch moved it into `inode_row_id`: 36 lines / 2,169 bytes
   removed plus 32 lines / 1,787 bytes added, about 4 KB of diff); shorter docs. No functional scope was dropped. Breakdown: test 17.3 KB, `paging.rs` 4.9 KB,
   `ops.rs` 4.6 KB, blueprint 1.4 KB.
3. **The floor check did not show that later pages reach the mark** (adversary's mutant: fold
   only page 1). (A) now runs at cap 3, which puts id 12 on the **second** page (`:299-305`), and
   (B) runs at cap 4 with id 12 on the **first** page (`:316-327`). Measured:
   * mutant "fold only page 1" → (A) red (floor 12, not 13);
   * mutant "fold every page except page 1" → (B) red;
   so neither page-dropping direction survives. The last key is still `inode:9` in both layouts.
4. **The page check only looked at the last row.** It now checks every row (item 2 above). The
   adversary's three accepted pages are unit cases in `paging.rs:117-131` and are refused:
   `[p:1, p:3]` (behind the cursor), `[p:5, p:3]` (out of order), `[p:3, zz]` (outside the prefix),
   plus `[p:3, p:3]` (repeated) and `[p:2]` (equal to the cursor). The doc now says exactly what is
   checked (`paging.rs:6-20`), so the doc/code mismatch the adversary raised is gone.
5. **Minor: a looping red run reached ~2.2 GB.** The log capture is capped at 1 MiB
   (`:42`, `:52-58`) and the page record at 64 pages (`:43`, `:263-270`). Measured with the
   custodian-style check put back (D2 loops): fails at the 60 s deadline with **~20 MB** peak RSS
   (resident memory). The same for the empty-page mutant (D3): ~20 MB.

The two deferred findings in `deferred-findings.json` are held for the human and were not
touched.

## Red → green

Command, in `$PDCA_WORKTREE`, wrapped in `timeout`: the same `cargo test` line
`engine/scripts/run-verify.sh` runs for an added test file:
`cargo test -p wyrd-server --test recovery_pages_past_scan_cap`.

* **GREEN (fix applied): 6 passed, 0 failed.**
* **RED (production change reverted, test kept, base `4565dba`): 0 passed, 6 failed.** All fail on
  assertions, not compile errors: `recover` returns `metadata scan exceeded the interim
  per-listing cap of N keys for prefix "inode:"`. (A) and (B) fail on `outcome.expect`; (C) and
  D1–D3 fail on "the error must be the broken page's, not ScanCapExceeded" (test `:350-353`).
  This matches the brief's falsifiability prediction.
* Core unit test `metadata::paging::tests::each_clause_refuses_the_page_that_breaks_it`: green. It
  calls a function the patch adds, so it has no base-red; C4-ci runs it.

I did not run `engine/scripts/run-verify.sh` itself. It runs `git fetch`, `worktree add -B
pdca-verify` and `reset --hard` against the primary `../wyrd` checkout and writes a `wyrd-verify`
worktree beside it, outside the roots I may write to. Check's C4-verify runs it. I ran its exact
`cargo test` command under `timeout`, and the test carries its own 60 s deadline per recovery
(`RECOVER_BUDGET`, `:40`, enforced in `within`, `:74-98`).

## Refuting my own test

**(a) Genuine red? Yes.** Reverting the production change gives 6/6 red, as above. Then I tried
wrong fixes one at a time, restoring the fix after each (tree re-checked against `patch.diff`
with `cmp`):

| Wrong fix | Red |
|---|---|
| fold only page 1 into the mark (the adversary's mutant) | (A) |
| fold every page except page 1 | (B) |
| keep the last parsed id (`max_inode = id`) | (A), (B) |
| drop the row-count bound | (D1) |
| accept any `next` on a non-empty page (the custodian's check) | (D2), at the 60 s deadline, ~20 MB |
| accept an empty page with a cursor | (D3), at the 60 s deadline, ~20 MB |
| allow a row equal to the cursor (`<` for `<=`) | core unit test |
| drop the prefix check | core unit test |
| compare every row to `after` only, not to the row before | core unit test |

**(b) Production path? Yes.** Every leg calls the real `Gateway::recover` (`:294`), which calls
the real `high_water_marks` and `seed_floor`. The floor is read from the real redb store
(`counter`, `:170-173`) and the allocation is the real `wyrd_server::cli::alloc_inode`
(`:177-190`). The fixture is written by the real `Gateway::put_object` (`:126-129`). The wrapper
`Paged` only forwards to the real redb store, records what it hands out, and, for C/D only,
replaces the one page after `inode:2`.

**(c) Fixture includes the fault? Yes.** The store really is past its cap: `capped_store`
(`:157-168`) asserts `scan(b"inode:")` answers `ScanCapExceeded` before every recovery. The counter
is really deleted (`:142-145`), so the floor can only come from the walk. Ids 1–12 give the
byte-order trap (`inode:9` last, 12 highest), and the layouts put 12 on page 2 in (A) and page 1 in
(B). (B)'s damaged rows sit on page edges, asserted by the exact layout. (C) and D1–D3 inject
their fault on page 2 and assert exactly two pages were asked for, no row of the broken page was
read, and no floor was seeded (`:346-374`).

## Alternatives ruled out

* **A nested `for` over each page instead of pulling rows.** Clearer at first sight, but it
  re-indents the 36-line row body (`ops.rs:812-847`, 2,081 bytes): those lines would show as
  removed and re-added 4 spaces deeper, about 4.2 KB more diff for no change in behaviour, which
  would push the patch to about 34 KB against the budget the T2 finding enforces. The pull loop keeps `continue` meaning "next row", as before.
* **Putting the check inline in `ops.rs`.** The brief wants the check "written once, in core" so
  the out-of-scope loops (`resolve.rs:240` and others) can move onto it later; a module of its own
  makes that a one-line `use`. Same diff size either way.
* **Moving the custodian onto the core check, or fixing `gc.rs:2277-2280`.** Out of scope per the
  brief.
* **Checking only what the brief listed (bound, last row past `after`, `next`).** That ends the
  walk, but the adversary showed it accepts out-of-order, repeated, and foreign rows, which would
  attribute one damaged row twice and break "one event per row" (`ops.rs`, the
  `attribute_unaccounted_inode_row` doc). The per-row check costs about 15 lines.

## Rubric self-review

* **One clock per lifecycle:** no production clock read. The test's `RECOVER_BUDGET` is a test
  deadline, and says so (`:39`).
* **Narrow seams:** core uses only `MetadataStore::scan_page`; no new trait or dependency.
* **Absent or unsupported entries:** a broken page is an explicit error naming the page, never a
  silent skip. Damaged rows are attributed, not dropped. No count-based assertion is left in the
  test (finding 1).
* **Await discipline:** each `scan_page` await is as bounded as the `scan` it replaces (the
  backend's own timeouts); the walk itself now always ends (cursor strictly forward). No task is
  spawned in production code. The test's worker thread is deadline-bounded.
* **Test fidelity / DST:** this is a read-only startup walk, not a new destructive or concurrent
  path, so I added no DST leg. The concurrency effect (a missed record) is covered by #1247's
  allocator tests.
* **Docs currency:** no port, API operation, RPC, CLI flag or persisted field changed; the
  blueprint's recovery sentence is updated anyway, as the brief asks.
* **`#![forbid(unsafe_code)]`:** `paging.rs` is a module, not a crate root; the test file carries
  it (`:15`), like `gateway_recover_totality.rs:39`.

## Checks run

* `cargo fmt --all -- --check`: clean.
* `cargo clippy -p wyrd-core -p wyrd-server --all-targets` (workspace lints, warnings are errors):
  clean.
* `cargo test -p wyrd-core -p wyrd-server`: 1,388 passed, 0 failed (includes
  `gateway_recover_totality.rs`, 4/4, and `inode_allocator_safety.rs`).
* `cargo xtask statics`: clean.
* `typos` on the touched files: clean. `python3 docs/publishing/tools/lint_docs.py`: OK.
  `render_site.py --check`: link audit OK. (The brief's external dependencies, `typos` and
  `docs-renderer`, were both present.)
* Not run: the full `cargo xtask ci` (whole workspace, deny, DST sweep). Check's C4-ci runs it.
* The target's commit hooks (`.pre-commit-config.yaml`) are secret guards (gitleaks, machine-local
  files). The patch adds no credentials and no machine-local files.
