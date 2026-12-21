# Build notes — #1248 recovery reads `inode:` in pages (iteration 4)

Base: stack base `pdca-integration/main-racccbbf1a3ff` @ `4565dba` (main `41ef9cf` plus children
#1245, #1246 and #1247). Every `path:line` below is on that base with `patch.diff` applied.

## What this round changes, and why so little

The round-3 Check found **no implementation finding**. The reviewer passed C1–C5 and T1–T3 and
wrote "No implementation finding was identified" (`iteration-v3/check-review.md`). The three
T4 batch-review passes were clean (`iteration-v3/gate-logs/T4-batch-review.log`). The code-review
and security advisories had no findings. The adversary tried eight mutants, could not refute the
fix, and raised no NEEDS-HUMAN item (`iteration-v3/check-advisory-adversary.md`). C4-ci,
C4-verify and C4-diff-cov all passed (`iteration-v3/check-gates.md`).

The round-3 rebuild was triggered by one T4 Contribution item marked NEEDS-HUMAN: *confirm prior
art by affected file path across merged history and closed/rejected work*. The reviewer could not
run that check because its copy of the target has one synthetic commit and no remote. That is a
limit of the reviewer's environment, not a defect in the patch, and no code change can close it.
What I can do is run the search myself against the real history and give the human the result.
That is the next section.

So the production code is **the same as round 3** apart from two doc comments. I changed those
because the round-3 adversary flagged them as slightly overclaiming (its "Informational" notes).
Both now say what is actually guaranteed:

- `crates/core/src/metadata/paging.rs:18-20` used to say a walk that resumes from a checked
  `next` "moves strictly forward, and ends". Strictly rising keys end the walk only because a
  store is finite. It now says "moves strictly forward, so it ends on a finite store".
- `crates/core/src/metadata/ops.rs:766-767` used to say a refused page keeps "the walk ...
  bounded and ends". It now says "the walk only moves forward, a page at a time".

I did not take up the adversary's third note (the worker thread in (D2)/(D3) keeps spinning
after the 60 s deadline if the page check regresses). The test still fails correctly in that
case, just slowly. Stopping the thread would need a cancel flag threaded through `Paged`, about
15 lines, and the patch has 58 bytes of budget left. The other note, `paging.rs:40` not covered
(the error text for a broken *first* page), is a `format!` argument only. Covering it needs an
async store double in a core unit test, which core's `paging` tests do not have today.

The test file is byte-identical to round 3.

I did not re-try anything the earlier rounds rejected. Round 1's escapes (fold only page 1; a
count-based every-row check) and round 2's escape (drop the final page's rows) stay closed by the
round-3 test, and I re-ran two of those mutants below to show it.

## Prior art by affected path (the round-3 T4 item)

Searched in the worktree, which has the real history (1,316 commits on `HEAD`, remote
`origin = github.com/getwyrd/wyrd`), and on the tracker with `gh pr list --repo getwyrd/wyrd
--state all --search …` for `high_water_marks`, `ScanCapExceeded`, `scan cap`, `recovery`,
`inode walk`, `paged`, `687` and `1248`.

| Affected path | History | Result |
|---|---|---|
| `crates/core/src/metadata/paging.rs` | new; 0 commits on `--all` | no earlier file |
| `crates/server/tests/recovery_pages_past_scan_cap.rs` | new; 0 commits on `--all` | no earlier file |
| `crates/core/src/metadata/ops.rs` | 7 commits since the split `298afbc` (#1148) | none pages `high_water_marks` |
| `crates/core/src/metadata.rs` | 31 commits on `HEAD`, 32 on `--all` | none pages `high_water_marks` |
| `docs/design/architecture/m4-first-deployment-blueprint.md` | 34 on `HEAD`, 36 on `--all` | no paging sentence before this one |

What the search found:

- **No merged or closed PR ever paged this walk.** `git log --all -S'scan_page'` on the two core
  metadata files finds only `99c7fcf` (the resolver, now `resolve.rs`) and the split `298afbc`.
  `-S'INODE_WALK_PAGE'` finds nothing.
- **Merged work this builds on:**
  - #645 (`18180a2`, 2026-07-26) added `scan_page` and the custodian's `checked_page`. That is
    the shape the new core check follows.
  - #802 paged the custodian's orphan-ledger walk. It is a peer conversion of the same kind,
    in the custodian.
  - #689 (`b083ec4`, 2026-08-05) is #652's fix that made this walk total over unreadable records.
    It kept the single `scan`. This patch keeps all of its rules, and
    `gateway_recover_totality.rs` stays 4/4.
  - #487 (`fdd34f1`) added the CAS allocator and the floor seeding that `recover` does.
- **Closed, not merged:** #647 (segmented chunk maps, closed 2026-07-30) touched
  `high_water_marks` in `crates/core/src/metadata.rs`, but only to resolve segmented roots. It
  did not page the walk.
- **Open siblings:** #1250 (child 1) and #1265 (child 3, the allocator this patch relies on).
  #1265 is the commit `0027300` on this stack base.
- **Rejected attempts at paging:** the brief says #652 v5–v7 paged this walk and were rejected
  because the allocator was not yet safe. Those were PDCA iterations that never became PRs: the
  tracker search above finds no PR for them. #1247 / #1265 now removes that reason. I did not
  open the #652 or #687 bundles (Do reads the brief only). I rely on the brief's account there.

So nothing on the tracker or in the history conflicts with or duplicates this change. The human
can clear the T4 item with this table.

**For the human, about the harness:** the reviewer's snapshot is the same every round, so it will
likely raise this same T4 NEEDS-HUMAN item again. If the auto-iterate keeps treating it as build
work, the bundle will loop without any code reason. That looks like a driver issue to raise
upstream (pdca-harness). It is your call.

## Production change (same as round 3)

1. **The walk**: `crates/core/src/metadata/ops.rs:791-850`. `high_water_marks` takes rows from
   the page in hand. When the page runs out, it asks for the next one through the core page check
   (`:800-807`) and resumes only from the `next` that check passed (`:810`). Every row on every
   page goes through the unchanged row body: key first, then value, damaged rows attributed and
   skipped, `max_inode = max_inode.max(id)` (`:831`). A store error on any page propagates with
   `?` (`:807`). Page size `INODE_WALK_PAGE = 1024` (`:854`).
2. **The page check, written once, in core**: `crates/core/src/metadata/paging.rs`, registered at
   `crates/core/src/metadata.rs:31`. `checked_page` (`paging.rs:26-45`) and `contract_breach`
   (`:48-92`) hold the page to the `scan_page` contract (`crates/traits/src/lib.rs:1377-1389`)
   before any row is read: at most `limit` rows; every key under the prefix and strictly past the
   one before it, the first strictly past `after`; `next` is `None` or exactly `Some(last key)`.
   So an empty page with a cursor is refused. This is the brief's required difference from the
   custodian's `checked_page` (`gc.rs:2277-2280`, `:2291`), which accepts (D2).
3. **Docs**: function doc `ops.rs:732-740` (why paging, why the max over all pages, why a missed
   record is harmless, citing #1247's allocator); fault bullet `ops.rs:763-767`; blueprint
   recovery sentence `docs/design/architecture/m4-first-deployment-blueprint.md:224-228`.

STOP rule: no new key namespace, no new record kind, no write reordering. `Gateway::recover`
(`crates/server/src/lib.rs:223-230`) is untouched: it still calls `high_water_marks` (`:224`),
then `seed_floor` with the mark's successor (`:229`).

## Red → green

Runner: `cargo test -p wyrd-server --test recovery_pages_past_scan_cap`, run in `$PDCA_WORKTREE`
under `timeout 1500`. That is the `cargo test` line `engine/scripts/run-verify.sh` runs for an
added test file. I did not run `run-verify.sh` itself: it does `git fetch`, `worktree add -B
pdca-verify` and `reset --hard` against the primary `../wyrd` checkout and creates a `wyrd-verify`
worktree beside it, outside the roots I may write to. `cargo xtask` has no per-test entry point.
Check's C4-verify runs `run-verify.sh`. Each recovery in the test also has its own 60 s deadline
(`RECOVER_BUDGET`, test `:40`, enforced in `within`, `:74-98`).

- **GREEN (fix applied): 7 passed, 0 failed.** `gateway_recover_totality.rs` (#652): 4 passed.
- **RED (base `4565dba`: `crates/core/src/metadata.rs` and `ops.rs` checked out from `HEAD`,
  `paging.rs` moved aside, test kept): 0 passed, 7 failed**, all on assertions, none on a compile
  error:
  - (A), (B) and the every-row leg fail on `outcome.expect` with
    `ScanCapExceeded { cap: 3 | 4 | 5, prefix: "inode:" }` (test `:281`, `:305`, `:332`).
  - (C) and D1–D3 fail at `:349` with "not one scan's error: metadata scan exceeded the interim
    per-listing cap of 5 keys for prefix "inode:"".

  This is the brief's falsifiability prediction. Afterwards I restored the three core files and
  checked each one with `cmp` against the saved copy.
- Core unit tests: `cargo test -p wyrd-core --lib metadata::` gave 65 passed, including
  `metadata::paging::tests::each_clause_refuses_the_page_that_breaks_it` and
  `high_water_marks_is_total_over_records_it_cannot_read`. The paging unit test calls a function
  the patch adds, so it has no base-red run. C4-ci runs it.

## Refuting my own test

**(a) Genuine red? Yes.** Reverting the production change gives 0/7 on assertions, as above. I
also re-ran two wrong walks against this round's tree and restored `ops.rs` after each (checked
with `cmp`):

| Wrong walk | Result |
|---|---|
| M5 keep the last parsed id (`max_inode = id`, `ops.rs:831`): seeds 10, the byte-order trap | red: (A), (B), every-row leg (3 failed) |
| M1 drop the final page's rows (the round-2 escape, inserted before `ops.rs:810`) | red: (B), every-row leg (2 failed) |

Round 3 ran the full set (fold only page 1, fold all but page 1, skip the first row, read the
final page twice, stop at a short page before reading it, drop the row bound, accept any `next`,
accept an empty page with a cursor). The round-3 adversary re-ran eight of those itself. All were
caught, and the walk and the test have not changed since.

**(b) Production path? Yes.** Every leg calls the real `Gateway::recover` (test `:269`), which
calls the real `high_water_marks` (`ops.rs:791`), then `paging::checked_page` (`ops.rs:800`), then
the real redb `scan_page`, then the real `seed_floor`. The floor is read from the real redb
store (`counter`, test `:152-155`). The allocation is the real `wyrd_server::cli::alloc_inode`
(`:166-172`). The fixture is written by the real `Gateway::put_object` (`:126-129`). The audit
events are the real `attribute_unaccounted_inode_row` events, captured from the JSON log on the
`wyrd.metadata.recovery.audit` target (`:89-96`). `Paged` (`:218-255`) only forwards to the real
redb store and records what it hands out. In (C)/(D) only, it swaps in the one page after
`inode:2`.

**(c) Fixture includes the fault? Yes.** The store really is past its cap: `capped_store`
(`:144-150`) asserts that `scan(b"inode:")` answers `ScanCapExceeded` before every recovery. The
counter is really deleted (`:131-133`), so the floor can only come from the walk. Ids 1–12 set
the byte-order trap (`inode:9` last, 12 highest), and the every-row leg keeps it with 89
(`inode:9` still last). The exact page layouts put the highest id on page 2 of 5 in (A) (`:283`),
page 1 of 4 in (B) (`:306`), and the final page in the every-row leg (`:333`). The exact audit
lists show each damaged row was read once (`:311-318`, `:335-338`).

## Alternatives ruled out

- **Rework the code to look different from round 3.** No reviewer, advisory, adversary or gate
  found a defect in it. Changing working, reviewed code only to answer a reviewer-environment
  item would add review surface and risk for nothing.
- **Put the prior-art result in the patch** (a comment or the test's module doc). Prior art
  belongs in the PR description, which publish drafts. A history note in the code would go
  stale and is not what the T4 item asks for.
- **Cancel the spinning worker thread in (D2)/(D3).** Explained above: about 15 lines against 58
  bytes of budget, for a failure mode that already reports correctly.

## Rubric self-review

- **One clock per lifecycle:** no production clock read. `RECOVER_BUDGET` is a test deadline and
  says so (test `:39`).
- **Narrow seams:** core uses only `MetadataStore::scan_page`. No new trait, no new dependency.
- **Metadata validation:** row decode is unchanged; damaged rows are still attributed, not
  turned into values.
- **Absent or unsupported entries / count-based assertions:** every page check is an exact
  layout comparison; the every-row leg compares the full audit list key by key. The `refused`
  helper's `pages.len() == 2` is paired with an exact check of page 1 and an empty audit.
- **Await discipline:** each `scan_page` await is as bounded as the `scan` it replaces, and the
  walk only moves forward. The test's worker thread has a deadline.
- **Test fidelity / DST:** a read-only startup walk, not a new destructive or concurrent path.
  The concurrency effect (a missed record) is covered by #1247's allocator tests.
- **Docs currency:** no port, API operation, RPC, CLI flag or persisted field changed. The
  blueprint's recovery sentence is updated, as the brief asks.
- **`#![forbid(unsafe_code)]`:** the test file has it (test `:15`). `paging.rs` is a module, not
  a crate root.
- **Size:** `patch.diff` is 29,942 bytes, under the brief's 30 KB (round 3: 29,911; the two
  doc sentences added 31 bytes).

## Checks run (this round)

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-core -p wyrd-server --all-targets -- -D warnings`: clean.
- `cargo test -p wyrd-server --test recovery_pages_past_scan_cap --test gateway_recover_totality`:
  7 + 4 passed.
- `cargo test -p wyrd-core --lib metadata::`: 65 passed.
- `cargo xtask statics`: clean.
- `typos` on the five touched files: clean.
- `python3 docs/publishing/tools/lint_docs.py`: OK. `render_site.py --check`: 100 pages, link
  audit OK. The brief's external dependencies, `typos` and `docs-renderer`, are both present.
- Target commit hooks (`.pre-commit-config.yaml`): `forbid-machine-local-files` matches none of
  the touched paths; `gitleaks dir` on each touched file: no leaks.
- `git apply -R --check patch.diff` against the patched worktree: clean.
- Not run: the full `cargo xtask ci` (whole workspace, deny, DST sweep). Check's C4-ci runs it.

Scratch: this round wrote `pdca-builder-1248-red` (the saved core files) and
`pdca-builder-1248-docs` (the rendered site) under `$PDCA_SCRATCH`, the harness's per-bundle
root. Earlier rounds' `pdca-builder-1248-*` dirs are there too. I left them for the harness to
reclaim rather than run `rm` (the Filesystem rule). The worktree holds the patch applied, with
the two new files untracked, as before.
