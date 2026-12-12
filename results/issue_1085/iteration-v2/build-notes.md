# Build notes — issue #1085, iteration 2 (child 3 of #1014: route big and segmented removals through one obligation)

Target: getwyrd/wyrd @ main. Patch base: the cycle worktree HEAD `bcbdfbe` (main `be363db` +
`pdca-integrate: issue_1175` + `pdca-integrate: issue_1176`), the same base as iteration 1. "Base"
line numbers below are on `bcbdfbe`; "new" line numbers are in the patched tree.

## Iteration 2: what changed and why

The carry-forward's one build finding: the routed flat-map path cloned the base batch and rendered
every inline `orphan:` mark before checking the budget, then threw the marks away to install the
obligation. A 100-chunk RS(6,3) delete formatted 900 keys and values it never sent.

Fix: the budget is now judged on the inline batch **counted, not built**, and the marks are
rendered only when the inline route is taken.

- `retire()` (`crates/core/src/metadata/retirement.rs:268`, decision at `:284-289`): no
  `batch.clone()`. `inline_fits` decides first; `inline_marks` runs only when it says yes (`:285`)
  or when no valid marker is found (`:288`, the base behaviour that (Gt) pins — the 904-op batch).
  The routed path renders no mark at all.
- `inline_fits` (`:425`): base ops + `marks_ops` against `MAX_BATCH_OPS` first. `marks_ops`
  (`:433`) is one `fragment_count()` per chunk: no rendering, one pass over the chunk list. Only
  when the ops fit — so at most `MAX_BATCH_OPS` marks remain — does `&&` go on to `marks_bytes`
  (`:442`), base bytes from the committer's own `batch_bytes`.
- `marks_bytes` counts each key through a new `orphan_key_len` (`crates/core/src/metadata.rs:102`)
  that renders the key into a length-only `fmt::Write`, with no allocation. To keep one source of
  truth for the key format (the doc above `orphan_key` stresses this, issue #364), `orphan_key`
  (`metadata.rs:95`) and `orphan_key_len` now share one `Display` impl, `OrphanKey`
  (`metadata.rs:118`). `orphan_key`'s output is unchanged: same format string, `to_string()`
  instead of `format!`. The value's length is the decimal width of `orphaned_at_millis`
  (`checked_ilog10`).
- Two unit tests bind the count to what is built:
  `the_counted_inline_marks_are_the_built_ones` (`retirement.rs:526`) asserts
  `batch_ops`/`batch_bytes` of the built inline batch equal base + counted. It covers stamps at
  0, 9, 10, 13 digits and `u64::MAX`; chunk ids 0, 9, 10 and `u128::MAX`; dserver ids 0, 9 and
  `u64::MAX`; empty and full placements; `EcScheme::None` and RS. It also covers every kind of
  batch entry: `require` with a value, `require_absent`, `put`, `delete`.
  `the_inline_budget_edge_is_exact` (`:568`) checks a 55×RS(6,3) map with exactly 5 base ops
  (500 total) fits, and 6 (501) does not.
- One doc word in `unlink`'s doc (`crates/core/src/metadata/ops.rs:128`): "Before the batch is
  built" → "Before anything is sent". For a flat map the proof runs after the base batch exists in
  memory but before anything is committed, so the old wording was loose.

Alternatives weighed for the byte count:

- **Count digits by arithmetic** (`7 + width(dserver) + 1 + width(chunk) + 1 + width(index)`). No
  rendering at all, but it copies the key format into a second place. A drift would move the
  routing boundary without failing anything but a unit test. I rejected it for the shared
  `Display`, which costs 29 added lines and 1 removed in `metadata.rs` (the arithmetic
  version would be about 10 lines) and cannot drift. The rendering it does is
  bounded: at most 500 keys, and only when the ops already fit.
- **Count ops only, then build and measure bytes; take the marks back off if bytes are over.**
  One source of truth with no new helper, but it still builds up to 500 marks it may throw away.
  It also needs either a clone of the base batch or `batch.puts.truncate(...)` on a public field
  of another crate's type. Rejected: the finding asked that the inline batch be finished "only when
  that route is needed".

The routing decision itself is unchanged: the same operations and bytes, counted the same way,
against the same limits. The routing test file is byte-identical to iteration 1's
(`cmp` against the bundle's `retirement_routing.rs`: same), and its 19 tests pass on the new code.
The exact boundaries B1 (496 / 502), B2 (497 / 506) and B3 (500 / 501) would catch a counting
change that shifted the decision.

### The other carry-forward item: C4 diff coverage "patch.diff does not apply on origin/main"

Not something Do can change. The patch is built on the base the brief requires: child-1 (#1176)
and its prerequisite #1175 integrated on top of `main`. Neither has merged into `main`: `origin/main`
is still `be363db`, and `origin/enhancement/1175-…` and `origin/enhancement/1176-…` are separate
branches. The patch moves `MARKER_KEY`/`Marker` out of `crates/custodian/src/orphan_identity.rs`,
which exists only on #1176's line. So it cannot apply to bare `origin/main` until #1175 and #1176
merge. The iteration-1 reviewer recorded the same thing as a base-state caveat, not a patch defect.
Rebasing onto `origin/main` alone would drop the marker the routing gates on, which the brief
forbids ("Do not write … the marker … yourself").

### Deferred findings (not build work)

`deferred-findings.json` holds three items for the human. Two are the plan-review findings the
brief already folded in as (B) and (E). The third is the adversary's corrupt-grace-record hold,
which it tagged [human] because each fix crosses a scope line. I did not act on any of them.

## What the change does (unchanged from iteration 1)

With a valid orphan-identity marker, `metadata::unlink` and both superseding commits stop writing
one `orphan:` mark per fragment when that would not fit one batch, and for every segmented map.
They install one `retire:bytes:g:<inode>:<version>` obligation naming the removed map instead, and
the custodian's existing drain (#1062) marks the fragments before it deletes anything. Before any
obligation is installed — by these writers or by a multipart Complete — the writer proves it names
everything the map named in a form the drain can finish, or refuses with a typed error and writes
nothing. GC's opt-in expired-lease arm waits while any `retire:bytes:` obligation is present.

## Changes, with citations

### Core: the routing (`crates/core/src/metadata/retirement.rs`, new, 612 lines)

- `Unretirable` (`:55`) and `UnretirableGeneration` (`:94`, Display `:105`, `source()` `:149`):
  the typed refusal. `Segments(ChunkMapError)` carries the resolver's own error (so
  `SegmentAbsent { index }` reaches an operator through `source()`); `Placement { chunk, segment,
  expected, actual }`; `Obligation(RecordError)`; `ValueOverCeiling { bytes, limit }`.
- `RoutingGate` (`:167`): `read()` (`:175`) reads `MARKER_KEY`, decodes it exactly, reads
  `MPUFENCE_KEY` and compares generations. That is the cleanup's own validity rule
  (`crates/custodian/src/orphan_identity.rs` module doc, "A marker is valid while…"). No clock:
  GC's own `certified_at + grace` wait is not needed for routing, because GC's keyed protection
  holds the drain's structured marks while their obligation is present, and GC's gate holds them
  until `certified_at + grace`. `pin()` (`:196`) adds `require(marker bytes)` and
  `require(fence bytes)` / `require_absent(fence)` to the routed batch.
- `Retirement` (`:207`; the obligation is boxed for `clippy::large_enum_variant`), `judge()`
  (`:227`): runs **first** in each operation, before `overwrite_modified` and the lease guards.
  So a segmented map with no valid marker is refused `SegmentedMapUnsupported` at every lease
  state, as on the base (`ops.rs:253-265`, `:452-466` base). A segmented map under a valid marker
  is proven (`prove_retirable`) and gets its `RetiredMap::Segmented(group)` obligation. If the
  resolver finds the generation already retired under it, `Moved` → the operation answers
  `Conflict` without sending (its own CAS on `prior` would lose).
- `retire()` (`:268`): see "Iteration 2" above. Inline when `inline_fits` (`:425`); otherwise the
  gate is read; no valid marker → inline (base behaviour, the 904-op batch); valid →
  `proven_placements` then the obligation, installed by `install()` (`:461`): the gate's pins,
  `require_absent(key)`, `put(key, value)`. That is the same shape as the peer Complete install
  (`crates/core/src/multipart/complete.rs:1928-1933`, `superseded` `:1992-1998`).
- `prove_retirable()` (`:309`, `pub(crate)`): flat → `proven_placements` only; segmented →
  `resolve::read_retiring_segments` (the resolver's completeness proof) then `proven_placements`
  per row with its segment index. A typed `ChunkMapError` → `Unretirable::Segments`; any other
  error passes through as a store fault.
- `generation_obligation()` (`:364`): `RetireObligation::superseded_generation`; refuses a value
  past `RETIRE_VALUE_CEILING` (`ValueOverCeiling`), as the peer refuses its own obligation values
  past it (`complete.rs:1220-1230`).
- Budget counting uses the staged-publication committer's own counters for the base batch,
  `batch_ops` / `batch_bytes` (`crates/core/src/staged_publication.rs:840,827`, made
  `pub(crate)`; private on the base, same lines), plus `marks_ops` / `marks_bytes` for the marks
  not yet built. Limits: `MAX_BATCH_OPS` / `MAX_BATCH_BYTES`
  (`crates/core/src/multipart/knobs.rs:249,210`). Every precondition, put and delete counts, and
  keys, values and expected values all count as bytes — the whole batch, CAS, deletes and lease
  guards included.
- Unit tests `:469-612`: the ceiling refusal (a 2,000-chunk flat map; 2 chunks fit), the two
  counting tests above, and the placement refusal's text with its segment.

### Core: the orphan key (`crates/core/src/metadata.rs`)

`orphan_key` (`:95`) now renders through `OrphanKey` (`:118`); `orphan_key_len` (`:102`) is new.
Module declarations and re-exports at `:27-48` (as in iteration 1).

### Core: the marker codec moves to core (`crates/core/src/metadata/identity_marker.rs`, new)

Core must read the marker to gate the routing, and core may not depend on custodian (ADR-0010's
direction). So `MARKER_KEY` and `Marker` (base `crates/custodian/src/orphan_identity.rs:242,293`)
move to core (`identity_marker.rs:23,36`) with the **format unchanged** (`encode` `:62`, exact
`decode` `:72`, `new` `:44` refusing generation 0), along with the four parsing helpers. Fields
became private with accessors (`fence_generation()` `:52`, `certified_at_millis()` `:57`).
Custodian re-exports both (`crates/custodian/src/orphan_identity.rs:242`), so
`wyrd_custodian::orphan_identity::{Marker, MARKER_KEY}` still resolves and the cleanup's tests are
unchanged; its uses moved to the accessors.

### Core: the operations (`crates/core/src/metadata/ops.rs`)

- `unlink` (base `:133`; new fn `:150`, routing `:181-200`): after the base batch (both CAS, both
  deletes) is built, `judge` → `retire`; `Moved` → `Unlinked { outcome: Conflict }`. Doc
  `:103-149`.
- `commit_chunk_map_superseding` (base `:253`; new fn `:277`, judge `:287`, retire `:305`):
  `judge` first, then the stamp rule, the CAS + put, `retire`. Doc `:245-276`.
- `commit_chunk_map_superseding_leased` (base `:452`; new fn `:479`, judge `:491`, retire `:515`):
  `judge`, stamp, lease guards (lapsed → `Conflict`), CAS + put + guards, then `retire`, so the
  guards are in the counted batch. Doc `:443-478`.
- `commit_chunk_map` doc (`:208-214`): the segmented refusal's reason updated.
- `resolve.rs:393`: `read_retiring_segments`, a thin wrapper over the resolver's private
  `read_segments` (base `:334`) that maps `Superseded | Gone` to `None`.

### Core: Complete (`crates/core/src/multipart/complete.rs`)

`read_target` (base `:1935`; new doc `:1953`, proof `:1979-1987`) runs `prove_retirable` on a bound
target's prior. A refusal becomes the new `Stop::Unretirable(UnretirableGeneration)` (`:720`,
Display `:824`, `source()` `:841`), which goes through the existing `give_up` path: the fence is
released from the session's cursor, nothing is published, no obligation is installed.

### Custodian: GC's expired-lease arm (`crates/custodian/src/gc.rs`)

**E2 rule chosen: the unrelated expired fragment WAITS while any `retire:bytes:` obligation is
present**, and the test asserts that. `retirement_owed()` (`:1975`) is one
`scan_page(RETIRE_BYTES_PREFIX, None, 1)`. It runs only on a pass with expired-lease input
(`:521`), after the reference set and before the ledger window. A new judge arm (`:789-800`,
before the reclaim arm) holds such a fragment, names it on the audit seam (`retirement-owed`,
`:797`), and makes the pass answer `Partial` rather than `Satisfied`. Nothing is stored between
passes, so a permanently held obligation holds unrelated garbage exactly as long as it is held
(the brief's settled rule).

Why wait rather than reclaim the unrelated fragment: GC cannot tell an owed unmarked fragment
from an unrelated one without resolving every obligation to its positions. That costs, on every
pass with expired input: page the whole `retire:bytes:` range, decode each payload, and for each
`{generation: Segmented}` read up to `MAX_ROOT_SEGMENTS` `seg:` rows. Reads and memory grow with
the whole retirement backlog, against this rule's one key of one page.

### Custodian: other

- `orphan_identity.rs`: doc updates (the routed writers in the "what the certification rests on"
  list; the base `deferred: #1085` paragraph replaced by the GC hold) and the drop-batch comment.
- `crates/custodian/tests/orphan_identity_cleanup.rs`: **two existing fixtures adapted**
  (`j4_j5_an_obligation_naming_a_chunk_whole_blocks`,
  `j6_own_obligation_and_a_committed_whole_chunk_namer_block`). Both built "an obligation naming a
  chunk whole" by having a production Complete supersede a flat prior with a wrong-length
  placement. (L) now requires that Complete to refuse. The obligation shape is still reachable (an
  older build's Complete, a restored image), so the fixture now supersedes the sound root and then
  damages the placement the obligation copied (`damage_copied_placement`). Every assertion's
  condition in both tests is unchanged.

### Server and docs

- `crates/server/src/lib.rs:304-312, 690-709, 721-724`: the overwrite and delete docs name the
  obligation shape and the `UnretirableGeneration` refusal.
- `docs/design/architecture/06-runtime-view.md` §6.7: the two shapes, the whole-batch budget, the
  gate and its pin, the proof, the refusals, and the expired-lease rule with its
  permanently-held cost. The text speaks of what is counted, not how, so iteration 2 needed no
  doc change there.

## Self-review against the target's review rubric (`AGENTS.md`)

- **One clock per lifecycle:** the routing, the proof, the counting and GC's hold read no clock.
  Marks keep their existing sources (the writer's `orphaned_at_millis` inline; the drain's own
  clock for the obligation). The test drives everything from one `ManualClock`.
- **Dependency direction (ADR-0010):** core reads the marker, so its codec moved to core and
  custodian re-exports it. No new trait or seam.
- **Validation boundaries (ADR-0045):** placement length stays liberal on read and in the inline
  path. It is strict only where an obligation would be installed, because the drain that finishes
  it is a maintenance path whose committed rule is strict (`ChunkRef::checked_fragments`).
- **Absent entries → explicit error:** a missing `seg:` row is the resolver's typed
  `SegmentAbsent`, surfaced through `UnretirableGeneration::source()`; never a silent drain.
- **Transactions:** the routed batch pins everything it decided on; a refusal sends nothing;
  commit errors pass through unchanged.
- **Serialization identity:** `orphan_key`'s bytes are unchanged (same format string); the
  existing `parse_orphan_key` round-trip tests still pass under `cargo xtask ci`.
- **Await discipline:** the new awaits are `MetadataStore` reads, bounded as every other read.
- **Test fidelity / seeded DST:** out of scope per the brief (#660); recorded as
  `deferred: #660` (`retirement.rs:44-47`).
- **Docs currency:** §6.7 of the runtime view, the server's delete/overwrite docs, the module docs.
- No new crate root; the new test file carries `#![forbid(unsafe_code)]`.

## The test: `crates/custodian/tests/retirement_routing.rs` (new, 19 tests; unchanged from iteration 1)

Production paths only: `md::unlink`, `md::commit_chunk_map_superseding`,
`write::commit_overwrite`, `complete_upload`, and `reconcile_step` with the deployed contexts
(`Rig::pass`: reconstruction + reaper, tombstone from `ReaperPolicy::tombstone()`, one
`ManualClock`; `Rig::gc`: GC alone). Backend `RedbMetadataStore::in_memory()` behind a recording
wrapper; placement-aware `Fleet`/`Server` doubles. Objects are written by the production write
path; segmented objects by a production Complete over planted parts (> 158 chunks). **The marker
is never planted**: `Rig::certify` runs passes until the production cleanup writes it. The test
names no symbol the patch adds, so it compiles on the red leg.

Batch counts asserted (ops = preconditions + puts + deletes). No further precondition was added to
the inline batch, so the brief's pairs hold unshifted:

| case | inline | routed |
|---|---|---|
| unlink 100×RS(6,3), no/invalid marker (Gt) | 904 (900 marks) | — |
| unlink 30×RS(6,3) (A1) | 274 (270 marks) | — |
| unlink 82×RS(4,2) (B1) | 496 | — |
| unlink 83×RS(4,2) (A2/B1 boundary) | would be 502 | 8 |
| unlink 100×RS(6,3) (A2) | would be 904 | 8 = 2 CAS + marker + fence + absent; 2 deletes; 1 put |
| unleased overwrite of 55×RS(6,3) (B2) | 497 | — |
| unleased overwrite of 56×RS(6,3) (B2) | would be 506 | routed (one obligation, no marks) |
| leased overwrite of 55×RS(6,3), 3 new chunks (B3) | 500 | — |
| leased overwrite of 55×RS(6,3), 4 new chunks (B3) | would be 501 | 10 = CAS + put + 4 guards + 4 |
| overwrites of 100×RS(6,3) (A3) | — | 8 leased (2 new) / 6 unleased |

Every writer batch, and every drain step on the obligation, is asserted within 500 ops and
5,000,000 bytes. **Not asserted for GC's own batches**: GC's cleanup commits up to
`CLEANUP_BATCH = 1_000` blind deletes (base `crates/custodian/src/gc.rs:168`, documented there as
not the `B_ops` calibration); the segmented A3 leg produced one of 600. That is pre-existing and
outside (B), which the brief scopes to "every batch `unlink` and the superseding commits send". It
may deserve its own issue against the `B_ops` calibration.

**(S) end state**: the Complete returns `CompleteError::Stopped` with
`fence: FenceState::Released { .. }`; the session is `Open` at epoch E+2; inode, dirent and every
`seg:` row byte-identical; nothing at the fresh inode; the `retire:` range unchanged. No
`retire:records:` was added, because the new upload was flat and wrote no segment batch. GC then
answers `Blocked` (the hole). The removals send no batch at all.

## Demonstrated reds

### Iteration 2 (the counting), each mutation applied alone and the file restored

| mutation | red tests |
|---|---|
| `orphan_key_len` off by one (`count.0 + 1`) | `the_counted_inline_marks_are_the_built_ones` |
| route taken one op early (`ops < MAX_BATCH_OPS` for `<=` in `inline_fits`) | `the_inline_budget_edge_is_exact`; routing file `b3_a_leased_overwrite_counts_its_lease_guards` (inline side, 500) |

### Iteration 1 (the brief's list; the routing decision is unchanged, so they still hold)

| mutation | red tests |
|---|---|
| drain dispatch removed, routing on | A2 ×2, A3 ×2, B2 routed, B3 routed, E2 ×2, E4 |
| budget counts mutations only | A2 83×RS(4,2) boundary; B3 (inline at 501) |
| gate pin dropped | Gt restore-race; also A2 ×2, A3, B3 on the routed op count |
| row check removed | S middle, S last |
| per-row placement check removed | L segmented |
| expired-lease protection removed | E2 routed delete, E2 Complete, E4 |
| budget excludes lease guards | B3 (501-op inline batch) |
| route taken one op early | B3 inline side (500). B1 (496) and B2 (497) sit 4 and 3 ops under the bound, so a one-op shift cannot flip them. |
| `Defer` everywhere | E1; E2 ×2 and E4 fail first at their "held is not certified" check |
| wait kept after the last obligation | E3 in E2 ×2 and E4; E1 too |

## Refuting my own test

- **(a) Genuine red?** Yes, re-run this iteration. With every tracked file reverted to `bcbdfbe`
  (`git checkout -- .`) and the new test kept (the two new core modules then go undeclared and
  uncompiled), the test **built and ran 19 tests: 14 failed, 5 passed**. The 5 that pass are the
  controls the brief says are green on the base by design: A1 (inline 274), B1 (inline 496), E1,
  and the two Gt legs with no marker and with an invalidated marker. Each failure is the defect it
  targets:
  - S ×2: `expected the absent segment 1 in the chain, got Some(SegmentedMapUnsupported …)` (and
    segment 2 for the last row);
  - L-segmented and A3-segmented: `SegmentedMapUnsupported { operation: "unlink" }`;
  - L-flat: the delete commits (`outcome: Committed`) instead of refusing;
  - A2 ×2, A3: no obligation installed (`left: []`);
  - Gt restore race: the commit lands (`left: Committed`);
  - B2: `batch 0 carries 506 operations`; B3: `batch 0 carries 501 operations: 5 preconditions …,
    496 puts`;
  - E2 after a routed delete and E4: setup fails at "the delete routed";
  - E2 after a Complete supersede: `FragmentId { chunk: 83000, index: 0 } on 0 was reclaimed`, the
    expired-lease arm reclaiming at once.

  Then the patch was restored (`git apply` of `patch.diff`, excluding the three new files, which
  were never touched). The regenerated diff is byte-identical to `patch.diff` (`cmp`), the test
  file is byte-identical to the bundle's `retirement_routing.rs`, and the test re-ran green
  (19/19). `git apply -R --check patch.diff` passes on the restored tree.

- **(b) Production path?** Yes. Every removal goes through the production writers and
  `complete_upload`; every custodian effect through `reconcile_step` with the deployed contexts
  (reaper included); the marker is written by the production cleanup, never planted; the backend
  is the real redb store. The only doubles are the D-server fleet (placement-aware, holding real
  fragment bytes from `write_fragments`) and the recording/interleaving wrapper, which forwards
  every call to redb. The new unit tests call the production `inline_fits`, `marks_ops`,
  `marks_bytes`, `inline_marks` and `orphan_key_len`, and compare against the committer's real
  `batch_ops`/`batch_bytes`.
- **(c) Fixture includes the fault?** Yes. (S) deletes a real `seg:` row of a Complete-published
  object; (L) rewrites a real inode / `seg:` record with a wrong-length placement; (Gt) commits a
  real next fence generation between the gate read and the routed commit; (E) leaves real
  unreleased leases on the owed object and plants a real expired `pending:` entry with fragments
  for the unrelated chunk; (E4) makes the reaper's profile differ from the stored `mpuctl`. For
  iteration 2, the counting test's fixture includes the digit-width edges where a hand count goes
  wrong (9→10, `u64::MAX`, `u128::MAX`, a zero stamp).

  What no test shows directly: that the routed path allocates no marks. That is the finding's
  subject, and it is visible in the code (`retire()` `:284-289` calls `inline_marks` only on the
  two inline branches). A test would need an allocation counter or a hook inside production code.
  I judged that not worth adding for an efficiency property.

## Gates run here

- `engine/xtask.sh ci` (the project's gate, `cargo xtask ci`) on the patched worktree: every step
  passed except one test in `cargo test --workspace --exclude wyrd-dst`:
  `wyrd-gateway-s3` `tests::a_bodyless_response_is_recorded_complete_not_aborted`
  (`crates/gateway-s3/src/tests.rs:825`), which got an empty capture instead of a log row. That
  test drives only the gateway's `finish_response` under a thread-local tracing subscriber; no
  code this patch changes is on its path. It passed when re-run alone and in 5 back-to-back runs
  of the whole `wyrd-gateway-s3` lib suite (97/97 each time). I read it as a flake of the
  thread-local `tracing` capture under a loaded parallel run, not a patch defect. Steps that
  passed: typos, docs lint, docs render with link audit, gitlink/unsafe/blackbox guards, fmt,
  clippy, build, cargo-machete, `cargo fetch --locked`, the three `cargo deny` runs, statics,
  deploy-guard, DST clippy, and the DST test run under madsim.
- Because `cargo test` stops at the first failing test binary, the binaries after gateway-s3's lib
  did not run in that pass. I then ran `cargo test --workspace --exclude wyrd-dst --no-fail-fast`:
  **exit 0, 231 test binaries ok, no failure**, the flaky one included.

- `cargo fmt --all -- --check`: clean (after `cargo fmt --all` rewrapped one test tuple).
- `cargo clippy -p wyrd-core -p wyrd-custodian -p wyrd-server --all-targets -- -D warnings`:
  clean.
- `cargo test -p wyrd-core --lib metadata::`: 50 passed (4 of them the retirement unit tests).
- `cargo test -p wyrd-custodian --test retirement_routing`: 19 passed.

How tests were run: `cargo test` scoped to the package and test, under `timeout`. `cargo xtask`
has no per-test subcommand, and I did not hand-run `engine/scripts/run-verify.sh`: with no lane
set it resets the shared `../wyrd-verify` worktree, which other cycles use, and with a lane it
creates a branch and worktree in the main checkout. Both are outside this leaf's roots. Check's
C4-verify runs it on the real base.

## External dependencies

`typos` and the docs renderer are present; both ran inside `cargo xtask ci` (see above). No
NEEDS-HUMAN.
