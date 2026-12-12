# Adversarial review — issue 1085 (retirement routing for unlink / supersede)

**Verdict: I tried to refute the fix and could not.** The red→green evidence holds, the tests use the production path, and 12 of 13 targeted mutations were caught. What is left is two doc nits, one test gap that is not a defect, and a note on the CI gate that timed out.

## What I re-ran (scratch copy of `$PDCA_TARGET`, own cargo target dir)

- **Red→green.** `cargo test -p wyrd-custodian --test retirement_routing`: 21/21 green on the patched tree. The frozen red log (`gate-logs/C4-verify.log`) shows 16 tests red on the base. The other 5 pass there by design as controls: `a1_…`, `b1_…`, `e1_…`, `gt_with_no_marker_…`, `gt_a_marker_a_restore_invalidated_…`. The gate's wording "21 test(s) ran red" means 21 tests *ran* in the red leg, not 21 failed.
- **Production path, not a copy.** Deletes and overwrites go through `md::unlink`, `commit_chunk_map_superseding{,_leased}` and the production Complete (`crates/custodian/tests/retirement_routing.rs:822-912`). The marker is certified by running the real cleanup through `reconcile_step` (`:722-740`), never written by hand. Batches are recorded by a wrapper around `RedbMetadataStore` (`:345-447`).
- **Mutation probes, one at a time, against the new test file:**

  | Mutation | Result |
  |---|---|
  | GC hold removed (`gc.rs:521`) | killed: E2 ×2, E4 |
  | Hold made permanent (wait kept after the last obligation drains) | killed: E1, E2, E4 |
  | `retirement_held` never set (`gc.rs:798`) | killed: E2, E4 |
  | Gate ignores the fence generation (`retirement.rs:218`) | killed: both `gt_*` restore tests |
  | Missing marker treated as valid | killed: `gt_with_no_marker_*` |
  | Fence pin dropped (`retirement.rs:226-229`) | killed: `gt_a_restore_between_*`, plus 6 count tests |
  | Marker pin dropped (`retirement.rs:225`) | killed: 6 count tests |
  | Inline budget `<=` → `<` (`retirement.rs:470`) | killed: B3 |
  | Routed-batch budget check off (`retirement.rs:521`) | killed: B4 ×2 |
  | Per-row placement proof off (`retirement.rs:377`) | killed: L segmented |
  | Flat placement proof off (`retirement.rs:326`) | killed: L flat |
  | Complete's proof off (`complete.rs:1979`) | killed: S ×2, L ×2 |
  | GC hold narrowed to `retire:bytes:g:` (`gc.rs:1976`) | **survived** (see the last bullet below) |

- **The gating CI row (`C4-ci`, "unverifiable", 7200 s timeout).** The log stops inside `crates/server/tests/custodian_day_one.rs`, with 13 tests "running for over 60 seconds". On the patched tree that binary passes 15/15 in 0.19 s here. The whole `cargo test -p wyrd-server` run passes too (every suite green, including `s3_delete_objects`, `multipart_reaper*` and `last_modified_monotonic`). `xtask statics` and `cargo machete` are also clean. So the hang was the gate's environment, not this patch. I did not re-run the `conformance` step or the test crates after `wyrd-server` (testkit, traits, validate, xtask); the patch touches none of them.

## Attacks that failed (no finding)

- **The GC check races a removal** (`gc.rs:517-521`). A removal that commits after the reference-set read is still protected by that read. One that commits before it left its obligation visible to the later `retirement_owed` read. If its drain finished in between, its marks are visible to the window read that follows. Sound.
- **A restore lands between the gate read and the commit.** The fence pin makes the commit lose, and the test forces exactly that interleaving (`retirement_routing.rs:434-443`, `:1153-1203`).
- **Routing skips GC's post-certification wait** (`retirement.rs:191-194`). This is safe. While GC's gate is closed it holds every stamped mark past its grace (`gc.rs:768-769`). And the drain's marks are fresh anyway.
- **Production reach of `OverBudget` / `ValueOverCeiling`.** A single PUT is at most `MAX_MAP_CHUNKS` = 158 chunks (`crates/server/src/lib.rs:80-93`). So a routed batch has at most about 164 operations, and a flat obligation is far below `RETIRE_VALUE_CEILING`. No real PUT, overwrite or DELETE of a sound object is newly refused.
- **The stale-mark hazard on shared chunks** (a routed delete writes no fresh mark, so an older stamp on an aliased chunk would be judged instead). Not reachable: CopyObject is refused (`crates/gateway-s3/src/dispatch.rs:187-195`), so no two inodes name the same chunk.
- **A held obligation causing a hot loop.** No: `Partial` does not shorten the interval sleep (`crates/server/src/custodian.rs:728-746`).

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/gc.rs:814-819`: the soundness argument for the expired-lease arm still says "every in-tree writer of a mark that dereferences (unlink, supersede, repoint, evacuation) writes it in the SAME commit that dereferences the fragment". After this patch that is false for routed unlink and supersede: they write no mark at all, and the arm is safe for them only because of the new `retirement-owed` hold above it (`:789-800`). The new paragraph further down (`:824-828`) covers this, but the false sentence is still the premise of the argument. Reword it to name the obligation-routed removals as the exception the hold covers. (Comment only, no behaviour change.)
- NEEDS-HUMAN [impl] — `docs/design/architecture/06-runtime-view.md:92`: "every chunk's placement has exactly one server per fragment" overstates the proof. The code also accepts an **empty** placement, the identity fallback: `proven_placements` → `ChunkRef::checked_fragments` → `placement_is_valid` (`crates/core/src/metadata/chunk_map.rs:111-113`), and the patch's own module comment says "empty or exactly the fragment count" (`retirement.rs:34-35`). An operator reading the doc would expect a pre-placement (empty) object to be refused, and it is not. Add "or none, for an object written before placement was recorded".
- Note, no action required — `crates/custodian/src/gc.rs:1976`: narrowing the hold to `retire:bytes:g:` passes all 21 tests, so nothing pins the hold's coverage of session obligations (`retire:bytes:s:…`). The module doc (`gc.rs:46-57`) and the drop comment (`crates/custodian/src/orphan_identity.rs`, `drop_batch`) both claim the hold covers *any* `retire:bytes:` obligation. The code does the broader, safer thing, and the brief's (E) only demands generation obligations, so this is a coverage gap, not a defect. A one-case test with only a session obligation present would pin it if the builder iterates for other reasons.
- Note, no action required — `crates/core/src/multipart/complete.rs:1767-1773`: the refusal on a *later* round's `read_target`, after segment batches may have landed, goes through `end_publication` with `ReleaseFor::Fault`. That is the existing fence-and-release path, but no test drives it: (S) and (L) refuse only on the first read, before any segment batch. Reaching it needs the target to be replaced by a damaged object between rounds, which is contrived. Recorded, not raised.

<!-- pdca:leaf-complete -->
