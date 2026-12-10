# Build notes — issue #1085 (child 3 of #1014: route big and segmented removals through one obligation)

Target: getwyrd/wyrd @ main. Patch base: the cycle worktree HEAD `bcbdfbe` (main `be363db` +
`pdca-integrate: issue_1175` + `pdca-integrate: issue_1176`). "Base" line numbers below are on
`bcbdfbe`; "new" line numbers are in the patched tree.

## What the change does

With a valid orphan-identity marker, `metadata::unlink` and both superseding commits stop writing
one `orphan:` mark per fragment when that would not fit one batch, and for every segmented map.
They install one `retire:bytes:g:<inode>:<version>` obligation naming the removed map instead, and
the custodian's existing drain (#1062) marks the fragments before it deletes anything. Before any
obligation is installed — by these writers or by a multipart Complete — the writer proves it names
everything the map named in a form the drain can finish, or refuses with a typed error and writes
nothing. GC's opt-in expired-lease arm waits while any `retire:bytes:` obligation is present.

## Changes, with citations

### Core: the routing (`crates/core/src/metadata/retirement.rs`, new, 507 lines)

- `Unretirable` (`:55`) and `UnretirableGeneration` (`:94`, Display `:105`, `source()` `:150`):
  the typed refusal. `Segments(ChunkMapError)` carries the resolver's own error (so
  `SegmentAbsent { index }` reaches an operator through `source()`); `Placement { chunk, segment,
  expected, actual }`; `Obligation(RecordError)`; `ValueOverCeiling { bytes, limit }`.
- `RoutingGate` (`:167`): `read()` (`:175`) reads `MARKER_KEY`, decodes it exactly, reads
  `MPUFENCE_KEY` and compares generations — the same validity rule as the cleanup's
  (`crates/custodian/src/orphan_identity.rs` module doc, "A marker is valid while…"). No clock:
  GC's own `certified_at + grace` wait is not needed for routing, because the drain's structured
  marks are held by GC's keyed protection while their obligation is present, and by GC's gate
  until `certified_at + grace`. `pin()` (`:196`) adds `require(marker bytes)` and
  `require(fence bytes)` / `require_absent(fence)` to the routed batch.
- `Retirement` (`:207`, the obligation boxed for `clippy::large_enum_variant`), `judge()` (`:227`):
  runs **first** in each operation, before `overwrite_modified` and the lease guards, so a
  segmented map with no valid marker is refused `SegmentedMapUnsupported` at every lease state,
  as on the base (`ops.rs:253-265`, `:452-466` base). A segmented map under a valid marker is
  proven (`prove_retirable`) and gets its `RetiredMap::Segmented(group)` obligation; if the
  resolver finds the generation already retired under it, `Moved` → the operation answers
  `Conflict` without sending (its own CAS on `prior` would lose).
- `retire()` (`:264`): a flat map is built inline first (on a clone) and kept inline when
  `within_budget` (`:415`) — no gate read, no proof, exactly the base behaviour. Past the budget,
  the gate is read; no valid marker → still inline (base behaviour, the 904-op batch); valid →
  `proven_placements` then the obligation, installed by `install()` (`:420`): the gate's pins,
  `require_absent(key)`, `put(key, value)` — the same shape as the peer Complete install
  (`crates/core/src/multipart/complete.rs:1928-1933`, `superseded` `:1992-1998`).
- `prove_retirable()` (`:306`, `pub(crate)`): flat → `proven_placements` only; segmented →
  `resolve::read_retiring_segments` (the resolver's completeness proof) then
  `proven_placements` per row with its segment index. Typed `ChunkMapError` →
  `Unretirable::Segments`; any other error passes through as a store fault.
- `generation_obligation()` (`:361`): `RetireObligation::superseded_generation`; refuses a value
  past `RETIRE_VALUE_CEILING` (`ValueOverCeiling`), as the peer refuses its own obligation values
  past it (`complete.rs:1220-1230`).
- Budget counting: `within_budget` uses the staged-publication committer's own counters
  `batch_ops` / `batch_bytes` (`crates/core/src/staged_publication.rs:827,840`, made
  `pub(crate)`; base `:827,840` private), against `MAX_BATCH_OPS` / `MAX_BATCH_BYTES`
  (`crates/core/src/multipart/knobs.rs:249,210`). So every precondition, put and delete counts,
  and keys, values and expected values all count as bytes — the whole batch, CAS, deletes and
  lease guards included.
- Unit tests `:428-507`: the ceiling refusal (a 2,000-chunk flat map; 2 chunks fit) and the
  placement refusal's text with its segment.

### Core: the marker codec moves to core (`crates/core/src/metadata/identity_marker.rs`, new)

Core must read the marker to gate the routing, and core may not depend on custodian (ADR-0010's
direction). So `MARKER_KEY` and `Marker` (base `crates/custodian/src/orphan_identity.rs:242,293`)
move to core (`identity_marker.rs:23,36`), **format unchanged** (`encode` `:62`, exact `decode`
`:72`, `new` `:44` refusing generation 0), with the four parsing helpers. Fields became private
with accessors (`fence_generation()` `:52`, `certified_at_millis()` `:57`). Custodian re-exports both
(`crates/custodian/src/orphan_identity.rs:242`), so `wyrd_custodian::orphan_identity::{Marker,
MARKER_KEY}` still resolves and the cleanup's tests are unchanged; its uses moved to the
accessors (`:678` and the gate reads).

### Core: the operations (`crates/core/src/metadata/ops.rs`)

- `unlink` (base `:133`; new fn `:150`, routing `:176-200`): after the base batch (both CAS, both
  deletes) is built, `judge` → `retire`; `Moved` → `Unlinked { outcome: Conflict }`. Doc
  `:103-149`.
- `commit_chunk_map_superseding` (base `:253`; new fn `:277`, body `:286-319`): `judge` first,
  then the stamp rule, the CAS + put, `retire`. Doc `:245-276`.
- `commit_chunk_map_superseding_leased` (base `:452`; new fn `:479`, body `:490-529`): `judge`,
  stamp, lease guards (lapsed → `Conflict`), CAS + put + guards, then `retire` — so the guards are
  in the counted batch. Doc `:443-478` ("shape first, lease second", `:461`, now covers the
  marker and the refusal).
- `commit_chunk_map` doc (`:208-214`): the segmented refusal's reason updated.
- `metadata.rs:27-48`: `pub mod identity_marker`, `mod retirement`, re-exports
  (`Marker`, `MARKER_KEY`, `Unretirable`, `UnretirableGeneration`, `pub(crate) prove_retirable`).
- `resolve.rs:384-403`: `read_retiring_segments`, a thin wrapper over the resolver's private
  `read_segments` (base `:334`) mapping `Superseded | Gone` to `None`.

### Core: Complete (`crates/core/src/multipart/complete.rs`)

`read_target` (base `:1935`; new doc `:1952-1955`, proof `:1979-1987`) runs `prove_retirable` on a bound target's prior.
A refusal becomes the new `Stop::Unretirable(UnretirableGeneration)` (`:716-720`, Display
`:824-826`, `source()` `:841`), which goes through the existing `give_up` path: the fence is
released from the session's cursor, nothing is published, no obligation is installed. Module doc
`:171-178`.

### Custodian: GC's expired-lease arm (`crates/custodian/src/gc.rs`)

**E2 rule chosen: the unrelated expired fragment WAITS while any `retire:bytes:` obligation is
present.** `retirement_owed()` (`:1970-1978`) is one `scan_page(RETIRE_BYTES_PREFIX, None, 1)`; it runs
only on a pass with expired-lease input (`:521`), after the reference set and before the ledger
window (reason in the comment at `:517-520`). A new judge arm (`:789-800`, before the reclaim arm,
base `:750`) holds such a fragment, names it on the audit seam (`retirement-owed`), and makes the
pass answer `Partial` (`:591`) rather than `Satisfied`. Module doc `:44-57`,
`ExpiredPendingPolicy` doc `:388-393`; the base's `deferred: #1085` comment (base `:774`) is
replaced (`:825-829`). Nothing is stored between passes, so a permanently held obligation holds
unrelated garbage exactly as long as it is held (the brief's settled rule).

Why waiting rather than "reclaim the unrelated one": GC cannot tell an owed unmarked fragment
from an unrelated one without resolving every obligation to its positions. Cost of that
alternative, concretely: every pass with expired input would page the whole `retire:bytes:`
range, decode each payload, and for each `{generation: Segmented}` read up to
`MAX_ROOT_SEGMENTS` `seg:` rows — reads and memory proportional to the whole retirement backlog,
against this rule's one key of one page. The orphan-identity cleanup does exactly that resolution
(`orphan_identity.rs`, "the pending `retire:bytes:` obligations, each resolved"), and it needed
its own windowing machinery to stay O(window). The waiting rule's cost (the opt-in only) is the
one the brief settled.

### Custodian: other

- `orphan_identity.rs`: doc updates (the routed writers in the "what the certification rests on"
  list; the base `deferred: #1085` paragraph at base `:120` replaced by the GC hold), and the
  drop-batch comment (base `:1892`, new `:1800-1802`) now states why the expired-lease arm does
  not reach a dropped mark's fragment.
- `crates/custodian/tests/orphan_identity_cleanup.rs` — **two existing fixtures adapted**
  (`j4_j5_an_obligation_naming_a_chunk_whole_blocks`, `j6_own_obligation_and_a_committed_whole_
  chunk_namer_block`). Both manufactured "an obligation naming a chunk whole" by having a
  production Complete supersede a flat prior with a wrong-length placement. That Complete is
  exactly what (L) now requires to refuse, so both failed (`Stop::Unretirable … Placement {
  expected: 3, actual: 2 }`). The obligation shape is still reachable (an older build's Complete,
  a restored image), and the tests are about the cleanup's verdict on it, so the fixture now
  supersedes the sound root and then damages the placement the obligation copied
  (`damage_copied_placement`, `:1324`, checked to decode and be canonical). Every assertion's
  condition in both tests is unchanged (one message reworded: "Complete copied the placement as
  the root held it" → "the copied placement, one D server short"); J4/J5's later "repair" step
  already restores that exact text. 76/76 pass.

### Server and docs

- `crates/server/src/lib.rs:304-312, 690-709, 721-724`: the overwrite and delete docs now name the
  obligation shape and the `UnretirableGeneration` refusal.
- `docs/design/architecture/06-runtime-view.md` §6.7: step 1 (`:77`) states the two shapes; `:80`
  corrects "a single delete … writes more records" (now the drain does); new paragraph after the
  bytes-mode paragraph (`:92`) — routing, the whole-batch budget, the gate and its pin, the proof,
  the refusals (delete, overwrite, Complete releasing its fence); the cleanup paragraph's (`:94`)
  writer list and its "two limits" sentence (the base's "#1085 closes this") replaced by the
  expired-lease rule: waits while a bytes obligation is present, the permanently-held cost, that
  the operator clears the hold (profile or the record the drain names), and that the cost is the
  opt-in's only.

## Self-review against the target's review rubric (`AGENTS.md`)

- **One clock per lifecycle:** the routing, the proof and GC's hold read no clock. Marks keep
  their existing sources (the writer's `orphaned_at_millis` inline; the drain's own clock for the
  obligation). The test drives everything from one `ManualClock`.
- **Dependency direction (ADR-0010):** core reads the marker, so its codec moved to core; custodian
  re-exports it. No new trait or seam.
- **Validation boundaries (ADR-0045):** placement length stays liberal on read and in the inline
  path (base behaviour). It is strict only where an obligation would be installed, because the
  drain that finishes it is a maintenance path whose committed rule is strict
  (`crates/custodian/src/retirement/marks.rs:961` base, `ChunkRef::checked_fragments`); the
  writer applies the drain's rule so it never installs an obligation that rule would hold for
  good. The marker and fence decodes are exact.
- **Absent entries → explicit error:** a missing `seg:` row is the resolver's typed
  `SegmentAbsent`, surfaced through `UnretirableGeneration::source()`; never a silent drain.
- **Transactions:** the routed batch pins everything it decided on (CAS on dirent/inode or the
  prior, the marker, the fence record, the obligation's absence); a refusal sends nothing; commit
  errors pass through unchanged.
- **Await discipline:** the new awaits are `MetadataStore` reads, bounded as every other read.
- **Test fidelity / seeded DST:** out of scope per the brief (#660); recorded in code as
  `deferred: #660` (`crates/core/src/metadata/retirement.rs:44-47`), as `reconciliation.rs` and
  `orphan_identity.rs` already do for #660.
- **Docs currency:** §6.7 of the runtime view, the server's delete/overwrite docs, and the module
  docs of every touched file.
- No new crate root; the new test file carries `#![forbid(unsafe_code)]`.

## The test: `crates/custodian/tests/retirement_routing.rs` (new, 19 tests)

Production paths only: `md::unlink`, `md::commit_chunk_map_superseding`,
`write::commit_overwrite`, `complete_upload`, and `reconcile_step` with the deployed contexts
(`Rig::pass` `:656`: reconstruction + reaper, tombstone from `ReaperPolicy::tombstone()`, one
`ManualClock`; `Rig::gc` `:698`: GC alone). Backend `RedbMetadataStore::in_memory()` behind a
recording wrapper (`:413`); placement-aware `Fleet`/`Server` doubles. Objects are written by the
production write path (`plan_write`, `intent`, `write_fragments`, `commit_create`, `release`);
segmented objects by a production Complete over planted parts (> 158 chunks). **The marker is
never planted**: `Rig::certify` (`:719`) runs passes until the production cleanup writes it, and
checks it names the current fence generation. The test names no symbol the patch adds (it reads
refusals through `ChunkMapError` in the source chain and the error text), so it compiles on the
red leg.

Batch counts asserted (ops = preconditions + puts + deletes):

| case | inline | routed |
|---|---|---|
| unlink 100×RS(6,3), no/invalid marker (Gt) | 904 (900 marks) | — |
| unlink 30×RS(6,3) (A1) | 274 (270 marks) | — |
| unlink 82×RS(4,2) (B1) | 496 | — |
| unlink 83×RS(4,2) (A2/B1 boundary) | would be 502 | 8 |
| unlink 100×RS(6,3) (A2) | would be 904 | 8 = 2 CAS + marker + fence + absent; 2 deletes; 1 put |
| unleased overwrite of 55×RS(6,3) (B2) | 497 | — |
| unleased overwrite of 56×RS(6,3) (B2) | would be 506 | routed (one obligation, no marks; count not asserted) |
| leased overwrite of 55×RS(6,3), 3 new chunks (B3) | 500 | — |
| leased overwrite of 55×RS(6,3), 4 new chunks (B3) | would be 501 | 10 = CAS + put + 4 guards + 4 |
| overwrites of 100×RS(6,3) (A3) | — | 8 leased (2 new) / 6 unleased |

Every writer batch, and every drain step on the obligation (`steps_on`), is asserted within 500
ops and 5,000,000 bytes. **Not asserted for GC's own batches**: GC's cleanup commits up to
`CLEANUP_BATCH = 1_000` blind deletes (base `crates/custodian/src/gc.rs:168`, documented there as
not the `B_ops` calibration); the segmented A3 leg produced one of 600. That is pre-existing and
outside (B), which the brief scopes to "every batch `unlink` and the superseding commits send".
Flagging it here for a human: it may deserve its own issue against the `B_ops` calibration.

Drain ordering: the drain's last step marks the remaining positions **and** deletes the
obligation in one atomic batch, so the check is "marked no later than deleted" (`retirement_routing.rs:258`), per
obligation and per `seg:` row; no state exists where the record is gone and a position unmarked.
Grace from the drain: every mark is a structured mark of the obligation's event stamped at the
drain pass's clock, asserted exactly; GC at +0 and +GRACE/2 after the drain reclaims nothing, at
+GRACE+1 everything owed goes.

**(S) end state** (`assert_complete_refused` `:1581`): the Complete returns
`CompleteError::Stopped` with `fence: FenceState::Released { .. }`; the session is `Open` at epoch
E+2; inode, dirent and every `seg:` row byte-identical; nothing at the fresh inode; the `retire:`
range unchanged — no `retire:records:` was added, since the new upload was flat and wrote no
segment batch. GC then answers `Blocked` (the hole). The removals send no batch at all, and the
whole store is byte-identical after each.

## Demonstrated reds (each mutation applied alone, the routing test run, the file restored)

| mutation | red tests |
|---|---|
| drain dispatch removed (`reconciliation.rs`: `retirement::reconcile` → `drain_records_alone`), routing on | A2 ×2, A3 ×2, B2 routed, B3 routed, E2 ×2, E4 — "drains within 12 passes" |
| budget counts mutations only | A2 83×RS(4,2) boundary; B3 (inline at 501) |
| gate pin dropped | Gt restore-race (commit lands); also A2 ×2, A3, B3 on the routed op count |
| row check removed (typed segment error ignored) | S middle, S last — "the delete is refused: … Committed" |
| per-row placement check removed | L segmented |
| expired-lease protection removed | E2 routed delete, E2 Complete, E4 — "owed fragment was reclaimed" |
| budget excludes lease guards | B3 (501-op inline batch) |
| route taken one op early (`<` for `<=`) | B3 inline side (500). B1 (496) and B2 (497) sit 4 and 3 ops under the bound, so a one-op shift cannot flip them; only B3's 500 is on the boundary. |
| `Defer` everywhere (Reclaim reads no expired input) | E1; E2 ×2 and E4 fail first at their "held is not certified" check, before reaching E3 |
| wait kept after the last obligation (`&&` → `||`: waits on any expired input) | E3 in E2 ×2 and E4 ("unrelated … survived" after the drain); E1 too, since this form also waits with no obligation |

Three mutations first failed to compile under `deny(warnings)` (unused import / function /
`mut`); they were rewritten to compile, and only the compiled runs are reported above.

## Refuting my own test

- **(a) Genuine red?** Yes. With every production file reverted to `bcbdfbe` and the new
  test kept (the two new production modules then go undeclared and uncompiled), the test **built
  and ran 19 tests: 14 failed, 5 passed**. The 5 that pass are the controls the brief says are
  green on the base by design — A1 (inline 274), B1 (inline 496), E1, and the two Gt legs with no
  / an invalidated marker. Each failure is the defect it targets: S ×2 and L-segmented get
  `SegmentedMapUnsupported` where the missing segment / the placement must be named; A3-segmented
  likewise; A2 ×2, A3 and Gt-race see the inline batch (no obligation, the commit lands); L-flat's
  delete commits; B2 and B3 send 506- and 501-op batches; E2-delete and E4 find no obligation;
  E2-Complete's owed fragment is reclaimed at once by the expired-lease arm. Restored, the tree
  was byte-compared with `patch.diff` (identical) and the test re-run green (19/19).

  How it was run: in the cycle worktree, files backed up under `$PDCA_SCRATCH`, test through
  `cargo test -p wyrd-custodian --test retirement_routing` under `timeout`. I did **not** hand-run
  `engine/scripts/run-verify.sh`: with no lane set it resets the shared `../wyrd-verify` worktree
  (branch `pdca-verify`, checked out there for other cycles), and with a lane or a `WYRD_VERIFY`
  override it creates a new branch and worktree registration in the main checkout — both outside
  this leaf's roots. Check's C4-verify runs it on the real base.
- **(b) Production path?** Yes. Every removal goes through the production writers and
  `complete_upload`; every custodian effect through `reconcile_step` with the deployed contexts
  (reaper included); the marker is written by the production cleanup, never planted; the backend
  is the real redb store. The only doubles are the D-server fleet (placement-aware, holding real
  fragment bytes from `write_fragments`) and the recording/interleaving wrapper, which forwards
  every call to redb.
- **(c) Fixture includes the fault?** Yes. (S) deletes a real `seg:` row of a Complete-published
  object; (L) rewrites a real inode / `seg:` record with a wrong-length placement; (Gt) commits a
  real next fence generation (the restore's first write) between the gate read and the routed
  commit; (E) leaves real unreleased leases on the owed object and plants a real expired `pending:`
  entry with fragments for the unrelated chunk; (E4) makes the reaper's profile differ from the
  stored `mpuctl`, so the production reaper refuses and the production step holds the drain.

## Gates run here

- `cargo xtask ci` through `engine/xtask.sh ci` on the patched worktree: **"xtask ci: all checks
  passed"**. It ran before one last, comment-only edit (the `deferred: #660` marker in
  `retirement.rs:44-47`); after that edit `cargo fmt --check` and `typos` were re-run clean and
  `wyrd-core`'s retirement unit tests were rebuilt and passed. The run covered fmt, clippy, build, the whole test suite including `crates/dst` under madsim, deny,
  conformance, typos, the docs link audit and the guards. Its only warnings are two pre-existing
  `unknown-advisory` notes from `cargo deny` (no dependency file touched).
- `cargo clippy -p wyrd-core -p wyrd-custodian -p wyrd-server --all-targets -- -D warnings`: clean
  (it caught `large_enum_variant` on `Retirement`, fixed by boxing the obligation).
- `cargo fmt --all -- --check`: clean.
- Before the fixture adaptation, `cargo test -p wyrd-core -p wyrd-custodian -p wyrd-server`: all
  green except the two cleanup tests described above; after it, 76/76 there.

## External dependencies

`typos` (typos-cli 1.48.0) and the docs renderer's Python modules are both present. `typos` over
every touched file: clean. `render_site.py --check`: "link audit OK". No NEEDS-HUMAN.
