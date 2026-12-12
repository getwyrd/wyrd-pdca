# Build notes — issue #1085, iteration 3 (child 3 of #1014: route big and segmented removals through one obligation)

Target: getwyrd/wyrd @ main. Patch base: the cycle worktree HEAD `bcbdfbe` (main `be363db` +
`pdca-integrate: issue_1175` + `pdca-integrate: issue_1176`), the same base as iterations 1 and 2.
"Base" line numbers below are on `bcbdfbe`; "new" line numbers are in the patched tree.

Base check (as the brief asks): `crates/custodian/src/retirement/marks.rs` exists, `reconcile_step`
dispatches the retirement leg, child-1's marker and GC's gate reading are present (#1176 on the
line), and the committed movers pre-mark their destinations (#1084 / #1175). Nothing was missing.

## Iteration 3: what changed and why

The carry-forward's finding (round-2 review, adversary, code review and T4 batch review all
agree): **a routed batch was never checked against the budget.** `install` (base of this patch:
iteration 2's `retirement.rs:461-466`) added four entries — the marker pin, the fence pin, the
obligation's `require_absent` and its put — to whatever the operation had built, and both routed
arms sent the result unmeasured. A leased overwrite carries one lease guard per new chunk, so with
495 new chunks the routed batch was 2 + 495 + 4 = 501 operations, over `MAX_BATCH_OPS` = 500
(`crates/core/src/multipart/knobs.rs:249`), for both a flat prior and a segmented one.

Fix: **the routed batch is measured whole, after it is built, and refused past either budget.**

- `install` (new `crates/core/src/metadata/retirement.rs:507-530`) now takes the operation, inode
  and prior, builds the batch as before, then measures it with the committer's own counters
  `batch_ops` / `batch_bytes` (`crates/core/src/staged_publication.rs:840,827`, already
  `pub(crate)` from iteration 1). Past `MAX_BATCH_OPS` operations or `MAX_BATCH_BYTES` bytes
  (`knobs.rs:249,210`) it returns the typed refusal instead of the batch (`:521-527`).
- Both routed arms of `retire` go through it with `?`: segmented `:308-316`, flat `:329-336`. No
  routed batch reaches `store.commit` without passing the check. Nothing is sent on a refusal:
  the callers in `crates/core/src/metadata/ops.rs` (`unlink` `:182`, `commit_chunk_map_superseding`
  `:305`, `_leased` `:519`) propagate the error before their `store.commit`.
- New variant `Unretirable::OverBudget { ops, bytes }` (`retirement.rs:94-99`), with its own
  Display arm (`:159-169`). The other variants end with "the object needs repair before it can be
  removed"; this one does not (the generation is sound). It says the batch's size, the two limits,
  that nothing was written, and that a plan with fewer chunks fits. `source()` gives `None` for it
  (`:180-182`). `UnretirableGeneration`'s doc (`:105-107`) now says what changes the answer for
  each kind (a repair, or a smaller plan).
- Docs: module comment (`retirement.rs:39-46`), `retire`'s doc (`:295-296`), `install`'s doc
  (`:503-506`); `commit_chunk_map_superseding_leased`'s doc (`ops.rs:458-463`); the server's
  overwrite doc (`crates/server/src/lib.rs:310-313`, within the hunk at `:306-313`); the runtime view, §6.7 paragraph on gateway
  deletes and overwrites (`docs/design/architecture/06-runtime-view.md:92`, the sentence starting
  "The commit that installs the obligation is counted the same way").

### Why refuse, and what it costs

There is nowhere else to put the four entries. The brief's design fixes them: the routed batch
carries `require_absent` on the obligation, its put, and a pin on the marker's validity (marker
bytes plus fence record). Falling back to inline marks would send a bigger batch, since the route
was taken because the inline batch did not fit.

The refusal never refuses an overwrite that fit on the base. The routed path is taken only when
(a) the prior is segmented — the base refused every such overwrite with `SegmentedMapUnsupported`
(base `ops.rs:452-466`) — or (b) the inline batch does not fit, in which case the base sent that
inline batch over the envelope (with a 56-chunk RS(6,3) prior and 495 new chunks: 2 + 504 + 495
= 1,001 operations). So each overwrite this refuses was either refused on the base or sent past the
budget on it.

What it does cost: a plan of 495 or 496 chunks can be created (`create_leased`, 4 + n = 499 / 500
operations, `ops.rs:42-67`) but not written over a prior that routes. Plans of 497 chunks or more
already exceed the budget on create; the brief puts that fan-out out of scope ("a new plan whose
own lease guards alone exceed one batch"). Unlinks never hit the refusal in practice: a routed
unlink is 8 operations (two CAS, two deletes, two pins, `require_absent`, put), and its bytes are
bounded by two inode values and one obligation value (each ≤ 100,000 bytes) against 5,000,000.

Without a valid marker nothing changes: the inline path is taken with no budget check, as (Gt)
requires ("behave exactly as on the base").

### Alternatives weighed

- **Count before building** (`batch_ops(batch) + 4`, and the bytes from the gate's and
  obligation's lengths) and refuse before calling `install`. It saves building one batch that
  might be thrown away, but `install` only adds four entries to a batch that already exists; the
  obligation value it carries had to be built anyway. It would also put a second copy of "what
  `install` adds" next to `install`. Measuring the finished batch with the committer's counters
  keeps one source of truth. Rejected.
- **Check in the callers** (`ops.rs`) after `retire` returns. Three call sites instead of one, and
  a caller added later could skip it. Rejected for the check in `install`, which every routed
  batch goes through.
- **A separate error type** (not an `Unretirable` variant). `Unretirable` already means "cannot be
  retired through one obligation by this operation", and callers that handle
  `UnretirableGeneration` (Complete downcasts it, `complete.rs:1979-1983`) need no new case. A new
  type would need its own Display/source/doc and a second downcast wherever the refusal is
  read. Rejected.
- **Record a deferral.** The adversary offered this. The fix is about 25 lines of production code,
  and the reviewers placed it in scope (the plan's guards alone fit; `brief.md`'s exclusion covers
  only guards that alone exceed a batch). Not taken.

## Tests added this iteration

- **Unit** `a_routed_batch_is_refused_past_either_budget` (`retirement.rs:649-711`). Drives the
  production `install` with a real gate, a real flat obligation and a batch of `require` guards:
  496 guards → exactly 500 operations, sent; 497 → refused, `OverBudget { ops: 501, bytes }`, with
  `bytes` equal to the sum of the parts, the text naming both, and no "needs repair". Then the byte
  edge: a filler put sized so the routed batch is exactly `MAX_BATCH_BYTES` → sent; one byte more
  → refused with `bytes: MAX_BATCH_BYTES + 1`. The byte side cannot be reached through the
  production writers with ≤ 500 operations (every value is capped at 100,000 bytes), so the unit
  test is where it is checked.
- **Integration (B4)**, in the brief's file `crates/custodian/tests/retirement_routing.rs`:
  `b4_a_routed_overwrite_of_a_flat_prior_counts_its_lease_guards_too` (`:1594`) and
  `b4_a_routed_overwrite_of_a_segmented_prior_counts_its_lease_guards_too` (`:1599`), both via
  `a_routed_overwrite_at_the_budget` (`:1535-1591`). Each one, on a fresh rig with the marker
  certified by the production cleanup, overwrites through `write::commit_overwrite`:
  - 494 new RS(2,1) chunks: committed; the one batch sent installs exactly
    `retire:bytes:g:<inode>:<version>`, has no `orphan:` put, and carries **exactly 500**
    operations; then `drain_and_reclaim` (the file's existing helper) shows nothing reclaimed
    before the drain's marks or inside their grace, every prior fragment gone after, the new
    plan's fragments kept, no ledger record left.
  - 495 new chunks: refused; the error text contains "501 operations"; no `ChunkMapError` in its
    source chain (so the base's `SegmentedMapUnsupported` cannot pass it); **nothing sent and the
    whole store byte-identical** (`assert_nothing_written`).

  The flat prior is 56 chunks of RS(6,3) (504 marks inline, so it routes on its own). I first
  tried a 1-chunk RS(6,3) prior (the adversary's probe), which routes only because of the guards.
  That works for the refusal side, but the drain finishes a 9-position flat obligation in one
  atomic commit (marks and delete together), and the shared `drain_and_reclaim` asserts more than
  one drain step. I chose the larger prior over weakening the shared helper. Both shapes go
  through the same `install` check.

  The file's header (`:28-31`) states the new boundary. Like the rest of the file, the test reads
  the refusal through its text and source chain, never through `Unretirable::OverBudget`, so it
  still compiles on the red leg.

The B3 counts are unchanged: with 3 new chunks inline at 500, with 4 routed at 10 operations
(2 + 4 guards + 4). The brief's pairs needed no shift: the inline batch carries no new
precondition.

## Demonstrated reds

### Iteration 3 (each mutation alone, then restored; restored text checked with `grep -c`)

| mutation in `install` | red tests |
|---|---|
| check disabled (`if false && (…)`, the iteration-2 behaviour) | `b4_…flat…` and `b4_…segmented…` (both at `:1570`, the 495-chunk overwrite committed a 501-op batch); unit `a_routed_batch_is_refused_past_either_budget` |
| refuse one op early (`ops >=`) | both B4 tests (the 494-chunk side refused at 500); the unit test |
| operations only (byte half dropped) | the unit test (its byte edge) |

### Iterations 1–2 (the brief's list; the routing decision and the inline count are unchanged)

| mutation | red tests |
|---|---|
| drain dispatch removed, routing on | A2 ×2, A3 ×2, B2 routed, B3 routed, E2 ×2, E4 |
| budget counts mutations only | A2 83×RS(4,2) boundary; B3 (inline at 501) |
| gate pin dropped | Gt restore race; also A2 ×2, A3, B3 on the routed op count |
| row check removed | S middle, S last |
| per-row placement check removed | L segmented |
| expired-lease protection removed | E2 routed delete, E2 Complete, E4 |
| budget excludes lease guards | B3 (501-op inline batch) |
| route taken one op early | B3 inline side (500). B1 (496) and B2 (497) sit 4 and 3 ops under the bound, so a one-op shift cannot flip them. |
| `Defer` everywhere | E1; E2 ×2 and E4 fail first at their "held is not certified" check |
| wait kept after the last obligation | E3 in E2 ×2 and E4; E1 too |
| `orphan_key_len` off by one | `the_counted_inline_marks_are_the_built_ones` |

## Refuting my own test

- **(a) Genuine red?** Yes, re-run this iteration. With every tracked file reverted to `bcbdfbe`
  (`git reset` + `git checkout -- .`; the new core modules then go undeclared and uncompiled) and
  the new test file kept, the file **built and ran 21 tests: 16 failed, 5 passed**. The 5 that pass
  are the controls the brief says are green on the base by design: A1 (inline 274), B1 (inline
  496), E1, and the two Gt legs (no marker; marker invalidated by a restore). New this iteration:
  - `b4_…flat…`: `assertion failed: flat` at `:1584`, `left: []` — the base sent inline marks, no
    obligation (it never reaches the 495 side);
  - `b4_…segmented…`: `SegmentedMapUnsupported { operation: "commit_chunk_map_superseding_leased" }`
    at `:1580`.

  The other 14 fail as in iteration 2, each on the defect it targets (S ×2 at `:317`, the absent
  segment not in the chain; L-segmented at `:325`; L-flat at `:1628`, the delete committed; A2 ×2
  at `:1284`, no obligation; A3 flat at `:1345`; A3 segmented at `:1397`, `SegmentedMapUnsupported`;
  B2/B3 at `:239`, over-budget inline batches; Gt restore race at `:1172`, the commit landed; E2
  routed delete at `:1900` and E4 at `:1946`, setup "the delete routed"; E2 after Complete at
  `:992`, a fragment reclaimed at once).

  The iteration-2 build (the patch minus this iteration's check) is red too: the "check disabled"
  row above is that build, and it fails both B4 tests on the 495 side.

  Then the patch was restored (`git apply` of `patch.diff` without the three new files, which were
  never touched). The regenerated diff is byte-identical to `patch.diff` (`cmp`),
  `git apply -R --check patch.diff` passes, and the file re-ran green: **21/21**.

- **(b) Production path?** Yes. B4 overwrites through the production `write::commit_overwrite` →
  `commit_chunk_map_superseding_leased` → `retirement::judge`/`retire`/`install`; the segmented
  prior is published by a production `complete_upload`; the marker is written by the production
  cleanup through `reconcile_step`, never planted; the drain and GC run through `reconcile_step`
  with the deployed contexts; the backend is the real redb store behind a recording wrapper that
  forwards every call. The unit test calls the production `install` and compares against the
  committer's real `batch_ops`/`batch_bytes`.

- **(c) Fixture includes the fault?** Yes. The 495-chunk plan holds 495 real live `pending:` leases
  (written by the production `intent`), so `live_lease_guards` returns 495 real guards and the
  routed batch really is 501 operations before the check; the 494-chunk control is the exact edge
  (500). The other fixtures are as in iteration 2: (S) deletes a real `seg:` row of a
  Complete-published object; (L) rewrites a real inode / `seg:` record; (Gt) commits a real next
  fence generation between the gate read and the routed commit; (E) leaves real unreleased leases
  and a real expired `pending:` entry; (E4) makes the reaper's profile differ from `mpuctl`.

## Gates run here

- `./engine/xtask.sh ci` (the project's gate, `cargo xtask ci`) on the patched worktree: see the
  result line at the end of this file.
- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-core -p wyrd-custodian -p wyrd-server --all-targets -- -D warnings`: clean.
- `cargo test -p wyrd-core --lib metadata::retirement`: 5 passed.
- `cargo test -p wyrd-custodian --test retirement_routing`: 21 passed.

How the quick runs were done: `cargo test` scoped to the package and test, under `timeout`, as in
iterations 1–2. `cargo xtask` has no per-test subcommand. I did not run
`engine/scripts/run-verify.sh` by hand: with no lane it resets the shared `../wyrd-verify`
worktree, and with a lane it creates a branch and worktree in the main checkout, both outside
this leaf's roots. Check's C4-verify runs it.

## Carry-forward item: C4 diff coverage "patch.diff does not apply on origin/main"

Not something Do can change, as in iteration 2. The patch is built on the base the brief
requires: child-1 (#1176) and its prerequisite #1175 integrated on top of `main`. The patch moves
`MARKER_KEY`/`Marker` out of `crates/custodian/src/orphan_identity.rs`, which exists only on
#1176's line, so it cannot apply to bare `origin/main` until #1175 and #1176 merge. Rebasing onto
`origin/main` alone would drop the marker the routing gates on, which the brief forbids.

## Deferred findings (not build work)

`deferred-findings.json` holds four items for the human. Two are the plan-review findings the
brief already folded in as (B) and (E). The other two are the adversary's: the corrupt grace
record on an owed position (a drain hold the proof does not cover), and a healthy flat object
near the value ceiling refused with `ValueOverCeiling`. I did not act on either. Note on the
second: this iteration's `OverBudget` refusal does not say "needs repair", but `ValueOverCeiling`
still does, and that wording is part of what the human is weighing.

---

# Unchanged from iteration 2 (citations re-checked on the patched tree)

## What the change does

With a valid orphan-identity marker, `metadata::unlink` and both superseding commits stop writing
one `orphan:` mark per fragment when that would not fit one batch, and for every segmented map.
They install one `retire:bytes:g:<inode>:<version>` obligation naming the removed map instead, and
the custodian's existing drain (#1062) marks the fragments before it deletes anything. Before any
obligation is installed — by these writers or by a multipart Complete — the writer proves it names
everything the map named in a form the drain can finish, or refuses with a typed error and writes
nothing. A routed batch past the budget is refused too (iteration 3). GC's opt-in expired-lease
arm waits while any `retire:bytes:` obligation is present.

## Changes, with citations

### Core: the routing (`crates/core/src/metadata/retirement.rs`, new, 740 lines)

- `Unretirable` (`:59`) and `UnretirableGeneration` (`:109`, Display `:120`, `source()` `:175`):
  the typed refusal. `Segments(ChunkMapError)` carries the resolver's own error (so
  `SegmentAbsent { index }` reaches an operator through `source()`); `Placement { chunk, segment,
  expected, actual }`; `Obligation(RecordError)`; `ValueOverCeiling { bytes, limit }`;
  `OverBudget { ops, bytes }` (iteration 3).
- `RoutingGate` (`:195`): `read()` (`:203`) reads `MARKER_KEY`, decodes it exactly, reads
  `MPUFENCE_KEY` and compares generations — the cleanup's own validity rule. No clock. `pin()`
  (`:224`) adds `require(marker bytes)` and `require(fence bytes)` / `require_absent(fence)`.
- `Retirement` (`:235`), `judge()` (`:255`): runs **first** in each operation, before
  `overwrite_modified` and the lease guards. A segmented map with no valid marker is refused
  `SegmentedMapUnsupported` at every lease state, as on the base. Under a valid marker it is proven
  (`prove_retirable`) and gets its `RetiredMap::Segmented(group)` obligation. `Moved` → the
  operation answers `Conflict` without sending.
- `retire()` (`:297`): inline when `inline_fits` (`:320`); otherwise the gate is read (`:323`); no
  valid marker → inline (base behaviour, the 904-op batch); valid → `proven_placements` (`:326`),
  then the obligation, installed and measured by `install()` (`:507`). Same shape as the peer
  Complete install (`crates/core/src/multipart/complete.rs:1928-1933`, `superseded` `:1992-1998`).
- `prove_retirable()` (`:352`, `pub(crate)`): flat → `proven_placements`; segmented →
  `resolve::read_retiring_segments` then `proven_placements` per row with its index.
- `generation_obligation()` (`:407`): refuses a value past `RETIRE_VALUE_CEILING`.
- Inline counting: `inline_fits` (`:468`), `marks_ops` (`:476`), `marks_bytes` (`:485`, keys via
  `orphan_key_len`), `inline_marks` (`:443`) rendered only on the inline branches. Unit tests
  `the_counted_inline_marks_are_the_built_ones` (`:590`), `the_inline_budget_edge_is_exact`
  (`:632`).
- `deferred: #660` (`:48-51`): seeded Tier-0 DST, out of scope per the brief.

### Core: the orphan key (`crates/core/src/metadata.rs`)

`orphan_key` (`:95`) renders through `OrphanKey` (`:118`); `orphan_key_len` (`:102`) is new and
shares that `Display`. Module declarations and re-exports at `:27-48`.

### Core: the marker codec moves to core (`crates/core/src/metadata/identity_marker.rs`, new)

Core must read the marker to gate the routing, and core may not depend on custodian (ADR-0010).
`MARKER_KEY` and `Marker` (base `crates/custodian/src/orphan_identity.rs:242,293`) move to core with
the **format unchanged**; custodian re-exports both (`orphan_identity.rs:242`).

### Core: the operations (`crates/core/src/metadata/ops.rs`)

- `unlink` (new fn `:150`, routing `:180-198`).
- `commit_chunk_map_superseding` (new fn `:277`, judge `:287`, retire `:305`).
- `commit_chunk_map_superseding_leased` (new fn `:483`, judge `:495`, guards `:497`, retire
  `:519`), so the guards are in the counted batch (inline and routed).
- `resolve.rs:393`: `read_retiring_segments`.

### Core: Complete (`crates/core/src/multipart/complete.rs`)

`read_target` runs `prove_retirable` on a bound target's prior (`:1979-1987`). A refusal becomes
`Stop::Unretirable` (`:720`, `source()` `:841`) through the existing `give_up` path: fence released,
nothing published, no obligation installed.

### Custodian: GC's expired-lease arm (`crates/custodian/src/gc.rs`)

**E2 rule chosen: the unrelated expired fragment WAITS while any `retire:bytes:` obligation is
present**, and the test asserts that. `retirement_owed()` (`:1975`) is one
`scan_page(RETIRE_BYTES_PREFIX, None, 1)`, run only on a pass with expired-lease input (`:521`).
The judge arm holds such a fragment and names it on the audit seam (`retirement-owed`, `:797`).
Nothing is stored between passes, so a permanently held obligation holds unrelated garbage exactly
as long as it is held (the brief's settled rule). GC cannot tell an owed unmarked fragment from an
unrelated one without resolving every obligation to its positions, which would grow reads and
memory with the whole retirement backlog (`0016:1236-1242`).

### Custodian: other

- `orphan_identity.rs`: doc updates and the re-export.
- `crates/custodian/tests/orphan_identity_cleanup.rs`: two fixtures adapted
  (`j4_j5_…`, `j6_…`): (L) now makes Complete refuse a wrong-length prior, so they supersede the
  sound root and then damage the placement the obligation copied. Every assertion's condition is
  unchanged.

### Server and docs

- `crates/server/src/lib.rs:306-313, 698-711, 723-725`: overwrite and delete docs.
- `docs/design/architecture/06-runtime-view.md` §6.7 (`:77`, `:80`, `:92-94`).

## (S) end state

The Complete returns `CompleteError::Stopped` with `fence: FenceState::Released { .. }`; the session
is `Open` at epoch E+2; inode, dirent and every `seg:` row byte-identical; nothing at the fresh
inode; the `retire:` range unchanged. No `retire:records:` was added, because the new upload was
flat and wrote no segment batch. GC then answers `Blocked` (the hole).

## Batch counts asserted

ops = preconditions + puts + deletes. No further precondition was added to the inline batch, so
the brief's pairs hold unshifted.

| case | inline | routed |
|---|---|---|
| unlink 100×RS(6,3), no/invalid marker (Gt) | 904 (900 marks) | — |
| unlink 30×RS(6,3) (A1) | 274 | — |
| unlink 82×RS(4,2) (B1) | 496 | — |
| unlink 83×RS(4,2) (A2/B1 boundary) | would be 502 | 8 |
| unlink 100×RS(6,3) (A2) | would be 904 | 8 |
| unleased overwrite of 55×RS(6,3) (B2) | 497 | — |
| unleased overwrite of 56×RS(6,3) (B2) | would be 506 | routed |
| leased overwrite of 55×RS(6,3), 3 new chunks (B3) | 500 | — |
| leased overwrite of 55×RS(6,3), 4 new chunks (B3) | would be 501 | 10 |
| leased overwrite of 56×RS(6,3), 494 new chunks (B4) | would be 1,000 | **500**, committed |
| leased overwrite of 56×RS(6,3), 495 new chunks (B4) | would be 1,001 | would be 501: **refused**, nothing sent |
| leased overwrite of a segmented prior, 494 new chunks (B4) | — | **500**, committed |
| leased overwrite of a segmented prior, 495 new chunks (B4) | — | would be 501: **refused**, nothing sent |

Every writer batch, and every drain step on the obligation, is asserted within 500 ops and
5,000,000 bytes. **Not asserted for GC's own batches**: GC's cleanup commits up to
`CLEANUP_BATCH = 1_000` blind deletes (base `crates/custodian/src/gc.rs:168`), pre-existing and
outside (B), which the brief scopes to the batches `unlink` and the superseding commits send.

## Self-review against the target's review rubric (`AGENTS.md`)

- **One clock per lifecycle:** no new clock read this iteration; the routing, proof, counting and
  GC hold read none.
- **Dependency direction (ADR-0010):** unchanged; no new trait, seam or dependency.
- **Validation boundaries (ADR-0045):** unchanged.
- **Absent entries → explicit error:** the over-budget routed batch is a typed refusal, never a
  silent over-envelope send.
- **Transactions:** the refusal returns before any commit; there is no live transaction to roll
  back.
- **Await discipline:** no new awaits.
- **Test fidelity:** B4 runs the production writer and drain; the byte edge is a unit test on the
  production `install`.
- **Docs currency:** the new refusal is in the runtime view §6.7, the leased-overwrite doc and the
  server's overwrite doc.
- No new crate root; the test file keeps `#![forbid(unsafe_code)]`.

## External dependencies

`typos` and the docs renderer are both run inside `cargo xtask ci` (result below). No NEEDS-HUMAN.

## `cargo xtask ci` result (this iteration)

`./engine/xtask.sh ci` on the patched worktree: **exit 0, "xtask ci: all checks passed"**. Steps
run, in order: `typos`; docs render with link audit (100 pages, "link audit OK"); gitlink, unsafe
and blackbox guards; `cargo fmt --all -- --check`; `cargo clippy --workspace --exclude wyrd-dst
--all-targets`; `cargo build`; `cargo test --workspace --exclude wyrd-dst` (244 "test result: ok"
lines, no `FAILED`; `retirement_routing` 21/21 including both B4 tests); `cargo-machete`; the three
`cargo deny` runs; conformance vectors; statics (ADR-0035); deploy-guard; DST clippy and DST tests
under `--cfg madsim`. The gateway-s3 tracing-capture flake seen in iteration 2 did not recur.

Extra, not a project gate: `cargo doc -p wyrd-core --no-deps --document-private-items` reports
no broken or private intra-doc link in the text this patch adds. The crate has pre-existing ones
(for example `[`live_lease_guards`]` in the `_leased` doc, already on the base at `ops.rs:432`).

Patch: 13 files, 3,198 insertions, 268 deletions against `bcbdfbe`. `patch.diff` and the bundle's
`retirement_routing.rs` are byte-identical to the worktree (`cmp`).
