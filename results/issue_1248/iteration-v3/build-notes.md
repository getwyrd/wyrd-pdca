# Build notes — #1248 recovery reads `inode:` in pages (iteration 3)

Base: stack base `pdca-integration/main-racccbbf1a3ff` @ `4565dba` (main `41ef9cf` + children
#1245, #1246, #1247). Every `path:line` below is on that base with `patch.diff` applied.

## What changed this round

The round-2 adversary found no fault in the production code; its one finding was a test gap.
So the production change is **byte-identical to round 2** (`crates/core/src/metadata.rs`,
`crates/core/src/metadata/ops.rs` and `crates/core/src/metadata/paging.rs`: I compared each file's
section of the two `patch.diff`s and they match). Only the test changed, plus one shorter clause
in the blueprint sentence to stay under budget.

Production, for reference (unchanged since round 2):

1. **The walk**: `crates/core/src/metadata/ops.rs:791-850`. `high_water_marks` pulls rows from the
   page in hand and, when the page runs out, asks for the next one through the core page check
   (`:800-808`), resuming only from the `next` that check passed (`:810`). Every row on every page
   goes through the unchanged row body: key first, then value, damaged rows attributed and
   skipped, `max_inode = max_inode.max(id)` (`:831`). A store error from any page propagates with
   `?` (`:808`). Page size `INODE_WALK_PAGE = 1024` (`:854`).
2. **The page check, once, in core**: `crates/core/src/metadata/paging.rs`, registered at
   `crates/core/src/metadata.rs:31`. `checked_page` (`paging.rs:26-45`) checks the `scan_page`
   contract (`crates/traits/src/lib.rs:1377-1389`) before any row is read: at most `limit` rows;
   every key under the prefix and strictly past the one before it, the first strictly past `after`;
   `next` is `None` or exactly `Some(last key)`, so an empty page with a cursor is refused.
3. **Docs**: function doc `ops.rs:732-740` (why paging, why the max over all pages, why a missed
   record is harmless, citing #1247's allocator), fault bullet `ops.rs:763-767`, blueprint
   `docs/design/architecture/m4-first-deployment-blueprint.md:224-228`.

STOP rule: no new key namespace, no new record kind, no write reordering. `Gateway::recover`
(`crates/server/src/lib.rs:223-230`) is untouched.

## Carry-forward: the round-2 finding

**"A walk that skips the rows of the final page passes every test."** True for the round-2 test,
and I confirmed it, plus three more wrong walks of the same kind. Run against the **round-2 test
file**, each of these passed 6/6:

- M1 the adversary's mutant: drop the rows of a page with `after.is_some() && next.is_none()`;
- M2 the final page's rows are attributed but never folded into the mark
  (`if cursor.is_some() { max_inode = max_inode.max(id); }`);
- M6 skip the first row of the walk;
- M7 read the final page's rows twice.

The cause is the one the adversary gave: the page-layout checks compare what the `Paged` wrapper
*handed out*, not what the walk *read*. The walk has only two outputs for a row: the mark, and an
audit event if the row is damaged. A healthy row that is not the highest id leaves no trace, so a
walk that drops or repeats one is invisible. The round-2 legs also never put the highest id on the
final page: with ids 1–12 the highest key, `inode:12`, is 4th of 12 in byte order, so no cap below
12 can put it on the last page.

Fix, all in `crates/server/tests/recovery_pages_past_scan_cap.rs`:

1. **A new leg, `every_row_is_read_once_and_the_last_page_reaches_the_floor`** (`:322-340`). It
   overwrites every record with undecodable bytes and adds `inode:89` (`:328-330`), then recovers at
   cap 5. The pages are `[1 10 11 12 2] [3 4 5 6 7] [8 89 9]` (`:333`). The last page is short, so
   it has `next = None` and ends the walk, and it holds the highest id, 89. 89 is not the last key,
   so the byte-order trap still holds: `inode:9` is last, and a walk keeping the last parsed id
   would seed 10. Because every row is damaged, every row the walk reads makes exactly one audit
   event. The leg asserts the sorted audit list is **exactly** one `undecodable-inode-record` per
   key, in key order (`:335-338`). That shows each row was read, and read once, on every page. Then
   `meta:next_inode` must be exactly 90 before any allocation, and `alloc_inode` must return 90
   (`:339`). The 90 shows the final page's rows reached the mark.
2. **The adversary's own fix in (B)**: `inode:9`, the only row of (B)'s final page `[9]`, is now
   damaged (`:302`), and its event is in the expected list (`:314`). Every page of (B) now has a
   damaged row on an edge.
3. **(A)'s wording** no longer claims it shows records are "read": it says the walk "asks for each
   page once, is handed every key once" (`:274`, `:286`). The reading is now shown by the audit in
   (B) and the new leg.

Why a new leg and not a change to (A) or (B): the brief pins (A) and (B) to the 1–12 fixture with
highest id 12 and a floor of 13. With 1–12 the highest id can never be on the final page (above),
so the terminal-page check needs one extra id. Adding it to (A) or (B) would change their floor to
90 and drop what they show now: (A) has 12 on a middle page (cap 3) and (B) has 12 on the first
page (cap 4). With the new leg, the highest id sits on the first, a middle, and the last page in
one leg each.

`assert_floor_above_the_highest_id(db)` became `assert_floor_above(db, highest)` (`:157-173`) so
the new leg can pass 89. The checks are unchanged: counter exactly `highest + 1` before any
allocation, then `alloc_inode` returns it.

## Size budget

`patch.diff` is **29,911 bytes** (round 2: 29,737), under the brief's 30 KB. The new leg and the
(B) change added about 900 bytes. I took them back out of the test file without dropping a check:

- `fixture()` no longer runs an uncapped `scan` to compare the stored keys (round-2 file, `:132-141`).
  Every leg now asserts its exact page layout, and (A)'s five pages cover all twelve keys, so that
  check repeated what the legs already assert. About 500 bytes.
- `capped_store` (`:143-150`) no longer asks for one `scan_page` up front. Every leg's exact
  layout shows the store pages past its cap (several pages, the first one full). About 230 bytes.
- Shorter forms that `rustfmt` keeps on one line: the page recording in `Paged`
  (`:246-249`, `Result::iter` + `flat_map` instead of a `map_or_else` block) and the five
  assertions in `refused` (`:344-357`). They make the same assertions.
- One shorter clause in the blueprint sentence (`m4-first-deployment-blueprint.md:226-228`), same
  meaning.

## Red → green

Command, run in `$PDCA_WORKTREE` under `timeout`: the same `cargo test` line
`engine/scripts/run-verify.sh` runs for an added test file,
`cargo test -p wyrd-server --test recovery_pages_past_scan_cap`.

- **GREEN (fix applied): 7 passed, 0 failed.**
- **RED (production change reverted with `git apply -R` of the `crates/core` diff, test kept,
  base `4565dba`): 0 passed, 7 failed**, all on assertions, none on compile errors. (A), (B) and
  the new leg fail on `outcome.expect` with `ScanCapExceeded { cap: 3 | 4 | 5, .. }` (`:281`,
  `:305`, `:332`). (C) and D1–D3 fail on "not one scan's error: metadata scan exceeded the interim
  per-listing cap of 5 keys" (`:349`). This matches the brief's falsifiability prediction.
- Core unit test `metadata::paging::tests::each_clause_refuses_the_page_that_breaks_it` is green.
  It calls a function the patch adds, so it has no base-red run; C4-ci runs it.

I did not run `engine/scripts/run-verify.sh` itself. It runs `git fetch`, `worktree add -B
pdca-verify` and `reset --hard` against the primary `../wyrd` checkout and puts a `wyrd-verify`
worktree beside it, outside the roots I may write to. Check's C4-verify runs it. Each recovery in
the test also has its own 60 s deadline (`RECOVER_BUDGET`, `:40`, enforced in `within`, `:74-98`).

## Refuting my own test

**(a) Genuine red? Yes.** Reverting the production change gives 0/7, as above. Then I ran wrong
walks one at a time against the new test, and restored the fixed file after each (checked with
`cmp` against a saved copy):

| Wrong walk | Round-2 test | This test |
|---|---|---|
| M1 drop the final page's rows (the adversary's round-2 mutant) | 6/6 pass | red: (B), new leg |
| M2 final page's rows attributed, never folded into the mark | 6/6 pass | red: new leg |
| M3 fold only page 1 (the adversary's round-1 mutant) | — | red: (A), new leg |
| M4 fold every page except page 1 | — | red: (B) |
| M5 keep the last parsed id (`max_inode = id`) | — | red: (A), (B), new leg |
| M6 skip the first row of the walk | 6/6 pass | red: new leg |
| M7 read the final page's rows twice | 6/6 pass | red: (B), new leg |
| M8 stop at the first page shorter than the limit, before reading it | — | red: (A), (B), new leg |
| P1 drop the page check's row bound | — | red: (D1) |
| P2 accept any `next` once past the first page (the custodian's check) | — | red: (D2), at the 60 s deadline |
| P3 accept an empty page with a cursor | — | red: (D3), at the 60 s deadline |

"—" means I did not re-run it against the round-2 file; round 2 already showed the round-2 test
catches those.

**(b) Production path? Yes.** Every leg calls the real `Gateway::recover` (`:269`), which calls the
real `high_water_marks` and `seed_floor`. The floor is read from the real redb store (`counter`,
`:152-155`). The allocation is the real `wyrd_server::cli::alloc_inode` (`:166-172`). The fixture is
written by the real `Gateway::put_object` (`:126-129`). The audit events are the real
`attribute_unaccounted_inode_row` events (`ops.rs:704-718`), captured from the JSON log on the
`wyrd.metadata.recovery.audit` target (`:89-96`). `Paged` only forwards to the real redb store,
records what it hands out, and, in C/D only, replaces the one page after `inode:2`.

**(c) Fixture includes the fault? Yes.** The store really is past its cap: `capped_store`
(`:143-150`) asserts `scan(b"inode:")` answers `ScanCapExceeded` before every recovery. The
counter is really deleted (`:131-133`), so the floor can only come from the walk. Ids 1–12 give the
byte-order trap (`inode:9` last, 12 highest), and the new leg keeps it with 89 (`inode:9` still
last). The highest id is on page 2 of 5 in (A), page 1 of 4 in (B), and the final page in the new
leg, each asserted by the exact layout. Every page of (B) and every row of the new leg is damaged
where the leg says, and the exact audit list shows each one was read.

## Alternatives ruled out

- **Assert on what the walk read with an extra hook in production.** That would need a test-only
  seam in `high_water_marks`, to observe healthy rows that leave no trace. The audit seam already
  exists, so damaging every row makes every read visible with no production change.
- **Change (A) or (B) to carry the extra id.** Rejected above: it changes their brief-pinned floor
  of 13 and drops the first-page and middle-page cases.
- **Write id 89 through the production PUT path** (set `meta:next_inode` to 89, PUT, delete it).
  It works, but the new leg overwrites every record with damaged bytes anyway, so a raw
  `inode:89` row is the same fixture with fewer lines. (B) already uses raw damaged rows.
- **Production changes.** None needed. The adversary could not break the walk or the page check,
  and the round-2 review passed C1–C5 and T1–T3.

## Rubric self-review

- **One clock per lifecycle:** no production clock read. `RECOVER_BUDGET` is a test deadline and
  says so (`:39`).
- **Narrow seams:** core uses only `MetadataStore::scan_page`. No new trait or dependency.
- **Absent or unsupported entries / count-based assertions:** the new leg compares the full audit
  list, key by key, not a count. Every page check is an exact layout comparison. The `refused`
  helper's `pages.len() == 2` is paired with an exact check of page 1 and an empty audit, as in
  round 2.
- **Await discipline:** each `scan_page` await is as bounded as the `scan` it replaces, and the
  walk always ends because the cursor moves strictly forward. The test's worker thread has a
  deadline.
- **Test fidelity / DST:** read-only startup walk, not a new destructive or concurrent path. The
  concurrency effect (a missed record) is covered by #1247's allocator tests.
- **Docs currency:** no port, API operation, RPC, CLI flag or persisted field changed. The
  blueprint's recovery sentence is updated as the brief asks.
- **`#![forbid(unsafe_code)]`:** the test file carries it (`:15`). `paging.rs` is a module, not a
  crate root.

## Checks run

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-core -p wyrd-server --all-targets -- -D warnings`: clean.
- `cargo test -p wyrd-core -p wyrd-server`: 104 suites, **1,389 passed, 0 failed** (round 2: 1,388;
  the new leg is the one more). Includes #652's `gateway_recover_totality.rs` 4/4,
  `inode_allocator_safety.rs`, core's `high_water_marks_is_total_over_records_it_cannot_read`
  and `each_clause_refuses_the_page_that_breaks_it`.
- `cargo xtask statics`: clean.
- `typos` on the four touched source/doc files: clean.
- `python3 docs/publishing/tools/lint_docs.py`: OK. `render_site.py --check -o <scratch>`: 100
  pages, link audit OK. The brief's external dependencies, `typos` and `docs-renderer`, were both
  present.
- Not run: the full `cargo xtask ci` (whole workspace, deny, DST sweep). Check's C4-ci runs it.
- The target's commit hooks (`.pre-commit-config.yaml`) are secret guards (gitleaks,
  machine-local files). The patch adds no credentials and no machine-local files.

Scratch files (mutant scripts, saved copies, the rendered site) are under
`$PDCA_SCRATCH/pdca-builder-1248-*`, the harness's per-bundle scratch root. I left them for the
harness to reclaim rather than run `rm` (the Filesystem rule). Both edited files in the worktree
were restored after every mutant run and checked with `cmp`.
