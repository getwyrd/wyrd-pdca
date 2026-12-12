# Build notes — issue #1085, iteration 5 (child 3 of #1014: route big and segmented removals through one obligation)

Target: getwyrd/wyrd @ main. Patch base: the cycle worktree HEAD `bcbdfbe`, the same base as
iterations 1–4. That is `main` `be363db` plus two integrated slices that are still **open draft
PRs** on getwyrd/wyrd (checked with `gh pr list` on 2026-12-10):

- `be78952` "custodian: leave no mark on a fragment rebuilt in place" = PR #1177 (issue #1175);
- `acf0ad5` "custodian: hold marked-fragment GC until stale orphan marks are gone" = PR #1178
  (issue #1176, child-1: the cleanup, the marker and GC's gate).

"Base" line numbers below are on `bcbdfbe`; "new" line numbers are in the patched tree.

Base check (as the brief asks): `crates/custodian/src/retirement/marks.rs` exists,
`reconcile_step` dispatches the retirement leg (base
`crates/custodian/src/reconciliation.rs:211`), child-1's marker and GC's gate reading are
present, and the committed movers pre-mark their destinations. Nothing was missing.

## Iteration 5: what changed and why

Round 4 had one builder finding (the adversary's): the expired-lease hold in GC is only safe
because of the **order** of three reads in one pass, and no test pinned that order. The
adversary moved the obligation read to either wrong place and all 22 tests stayed green.

The three reads, in the patched `crates/custodian/src/gc.rs` (`gc::reconcile`):

1. the reference set, `referenced_fragments` (new `:487`, base `:467`);
2. "is any `retire:bytes:` obligation present?", `retirement_owed` (new `:527`, the function at
   new `:1988-1991`; not on the base);
3. the window of the `orphan:` ledger, `OrphanWindow::read` (new `:532`, base `:501`).

Production code is **unchanged** this round apart from one comment (below). The work is two new
tests, a small addition to the test file's store wrapper, and one helper split.

### 1. A way to pause a GC pass at one read (`retirement_routing.rs`)

The store wrapper already forced one interleaving (Gt's `restore_before_routed`). It now has a
second one of the same kind:

- `GcRead` (new `crates/custodian/tests/retirement_routing.rs:350-368`) names the two reads a
  test can pause after: `Obligation` is exactly GC's call `scan_page(b"retire:bytes:", None, 1)`;
  `LedgerWindow` is any `scan_page` under `orphan:`.
- `Store::park_if_armed` (`:399-414`) and the hook in `Store::scan_page` (`:487-491`): when
  the armed read returns its page, the wrapper disarms itself, signals the test, and waits. The
  page has been read from the store but the pass has not seen it yet.
- `Rig::gc_parked_after(read, between)` (`:780-797`): arms the wrapper, starts one GC pass under
  `Reclaim` through `reconcile_step`, waits until it is paused, runs `between` to its end, then
  lets the pass finish and returns its outcome. If the pass ends without making that read, the
  helper panics with "the pass ended … without its … read". It cannot hang on a missing read.

`between` is ordinary test-body code with the whole rig in reach. So what lands in the gap is the
production operation: `rig.unlink` (`metadata::unlink`) in one test, `rig.drain_until_gone`
(`reconcile_step` with the deployed reconstruction and reaper contexts) in the other.

### 2. Test: the reference set is read before the obligation read

`e_gc_reads_its_reference_set_before_it_reads_for_an_obligation` (`:2089-2120`).

- Fixture: a 100-chunk RS(6,3) object whose `pending:` leases were never released; an unrelated
  expired fragment; the marker certified by the production cleanup; clock past the leases; no
  `retire:bytes:` record present (asserted).
- The pass is paused straight after it read "no obligation". In the gap a production `unlink` of
  the object commits and routes (asserted: `Committed`, the obligation key exists, no `orphan:`
  mark).
- After the pass: every one of the 900 owed fragments is still there, the unrelated fragment is
  gone, and the outcome is `Changed`. The unrelated fragment going shows the expired-lease arm
  was live in that very pass, so what kept the owed fragments was the reference set and nothing
  else.
- Then the normal lifecycle (`expired_leases_wait_on_the_retirement`): later passes hold the owed
  fragments while the obligation is present, the drain marks them, and they go only past the
  drain's grace.

### 3. Test: the obligation read comes before the ledger window read

`e_gc_reads_for_an_obligation_before_it_reads_its_ledger_window` (`:2122-2158`).

- Fixture: the same object and unrelated fragment; the object is deleted with a routed `unlink`
  first, so the obligation is present and there are no marks.
- The pass is paused straight after it read its (empty) window of the `orphan:` ledger. In the
  gap the production drain runs to its end: all 900 marks written (asserted, with the
  obligation's token and the drain's time), the obligation deleted (asserted: no `retire:bytes:`
  record left).
- After the pass: every owed fragment and the unrelated fragment are still there, and the
  outcome is `Partial` (held, nothing reclaimed). The pass had read the obligation before the
  window, so it holds.
- Then E3 (`reclamation_resumes_once_drained`, `:1955-1974`): the next pass reclaims the
  unrelated fragment and no owed one; a pass inside the drain's grace reclaims none; past it all
  900 go.

`reclamation_resumes_once_drained` is the tail of the existing
`expired_leases_wait_on_the_retirement`, split out so both use the same assertions
(`:1952` is the call from the old helper). No assertion of the older tests changed.

Together the two tests fix the whole order. Call the reads R (reference set), P (obligation
present?), W (window). Test 2 fails whenever P comes before R; test 3 fails whenever W comes
before P. Of the six possible orders only R, P, W passes both. I ran two of the five wrong orders
(below); the other three follow from the same two conditions and were not run.

### 4. One comment in `gc.rs`

New `crates/custodian/src/gc.rs:521-526`, under the existing comment that argues the read order
(new `:517-520`): a `deferred: #660` marker saying seeded simulation testing (DST) of this read
order is #660's, and that each half is driven deterministically in `retirement_routing.rs`. The
adversary noted that the existing `deferred: #660` marker (`crates/core/src/metadata/retirement.rs:48-51`)
covers only the routed removal and its gate pin. The brief keeps seeded DST out of scope, so the
marker now says so at the place the order lives. Comment only. It shifts the rest of `gc.rs` down
by six lines against iteration 4 (the hold arm is now `:799-806`, the expired-lease delete
`:843`).

### What I ruled out, with the cost

- **Run the interleaved operation inside the wrapper's hook, as `restore_before_routed` does**
  (the adversary's literal wording: "commit the drain's marks plus the obligation delete through
  the inner store"). For the delete that is about 10 lines (a `metadata::unlink` on the inner
  store with a captured name and time). For the drain it is one of two things: hand-write the 900
  `orphan:` puts and the obligation delete in the test, which is a copy of what the drain does
  and not the drain (the answer to "production path?" would be no for that half); or give the
  wrapper the fleet, the clock, the reaper profile and an election so it can call
  `reconcile_step` from inside `scan_page`, which is the body of `Rig::pass` (`:719-759`, about
  40 lines) moved or duplicated into the store. The pause-and-resume version adds about 62 lines
  of plumbing (`GcRead` 19, three fields and their initialisers 6, `park_if_armed` 16, the
  `scan_page` hook 4, `gc_parked_after` 17), and both operations stay the rig's existing
  production calls.
- **`tokio::join!` of the pass and the interleaved operation.** Shorter by about five lines, but
  if the pass never makes the read the other side waits for ever. On the base GC has no
  obligation read at all, so that test would hang there. With `select!` it fails in 0.3 s with a
  message (see the red leg).
- **Pin the order with a unit test inside `gc.rs`.** The reads are plain sequential `await`s in
  one function; a unit test there would need the same kind of wrapper store, and it would not
  drive the removal or the drain through their production entry points. No gain.

## Demonstrated reds

### Iteration 5 (run on this round's tree)

Each mutation was applied to `crates/custodian/src/gc.rs`, the test file run with
`timeout 1500 cargo test -p wyrd-custodian --test retirement_routing`, and `gc.rs` restored from
a saved copy and checked with `cmp`.

| mutation | result |
|---|---|
| (a) obligation read moved before `staged_fragments` / `referenced_fragments` (inserted before `:472`, the adversary's first mutation) | 23 passed, **1 failed**: `e_gc_reads_its_reference_set_before_it_reads_for_an_obligation`, at `retirement_routing.rs:1070` — "FragmentId { chunk: 86000, index: 0 } on 0 was reclaimed" |
| (b) obligation read moved after `OrphanWindow::read` (the adversary's second mutation) | 23 passed, **1 failed**: `e_gc_reads_for_an_obligation_before_it_reads_its_ledger_window`, at `:1070` — "FragmentId { chunk: 87000, index: 0 } on 0 was reclaimed" |

Both were survivors in round 4. Each is now killed by exactly one test, and the message names an
owed fragment deleted with no grace, which is the C-1 break.

### Iterations 1–4

Production code is byte-identical to iteration 4 except the comment above, so these still stand.
They were run in the rounds named in `iteration-v3/build-notes.md` and `iteration-v4/build-notes.md`
and were not re-run this round.

| mutation | red tests |
|---|---|
| GC hold narrowed to `retire:bytes:g:` | `e2_a_session_obligation_alone_…` |
| routed-batch budget check disabled / one op early / bytes dropped | both B4; unit `a_routed_batch_is_refused_past_either_budget` |
| drain dispatch removed, routing on | A2 ×2, A3 ×2, B2 routed, B3 routed, E2 ×2, E4 |
| budget counts mutations only | A2 83×RS(4,2) boundary; B3 (inline at 501) |
| gate pin dropped | Gt restore race; also A2 ×2, A3, B3 on the routed op count |
| row check removed | S middle, S last |
| per-row placement check removed | L segmented |
| expired-lease protection removed | E2 routed delete, E2 Complete, E4, the session E2 |
| budget excludes lease guards | B3 (501-op inline batch) |
| route taken one op early | B3 inline side (500). B1 (496) and B2 (497) sit 4 and 3 ops under the bound, so a one-op shift cannot flip them. |
| `Defer` everywhere | E1; E2 ×2 and E4 fail first at their "held is not certified" check |
| wait kept after the last obligation | E3 in E2 ×2 and E4; E1 too |
| `orphan_key_len` off by one | unit `the_counted_inline_marks_are_the_built_ones` |

## Refuting my own test

- **(a) Genuine red?** Yes, re-run this round. The ten modified tracked files were put back to
  `bcbdfbe` (`git checkout bcbdfbe -- <files>`, after saving the patched copies in a tar under
  scratch); the two new core modules stay on disk but the base does not declare them, so they
  are not compiled; the new test file was kept. `cargo test -p wyrd-custodian --test
  retirement_routing`: **24 ran, 19 failed, 5 passed.** The 5 are the controls the brief says
  are green on the base by design: A1 (inline 274), B1 (inline 496), E1, and the two Gt legs (no
  marker; marker invalidated by a restore). The two new tests fail there for the right reasons:
  the first with "the pass ended Changed without its Obligation read" (`:790`; the base GC has
  no such read), the second at `:2142`, "the delete routed" (the base unlinks inline). Then the
  patched files were restored from the tar. The two mutations above are the sharper red for
  this round's finding: with everything else in place, only the read order wrong.

  One trap on the way back, recorded so it is not repeated: `tar` restored the files with their
  old timestamps, older than the build cargo had just made from the base files. The next
  `cargo test -p wyrd-custodian` therefore reused that base build of `wyrd-core` and failed to
  compile the custodian ("could not find `identity_marker` in `metadata`"). The files
  themselves were right (`git apply -R --check patch.diff` passed). I refreshed the timestamps
  with `touch`; the file then ran 24/24, both mutations were re-run, and the full gate was run
  again (below). Iteration 4 restored with `git apply`, which writes fresh timestamps, and did
  not hit this.
- **(b) Production path?** Yes. The delete in the gap is `metadata::unlink`; the drain in the
  gap is the retirement leg through `reconcile_step` with the deployed contexts; the paused pass
  is GC through `reconcile_step`. The wrapper forwards every call to the real redb store and
  only adds a pause after one read. Nothing the drain or GC does is re-implemented in the test.
- **(c) Fixture includes the fault?** Yes. The fault is an interleaving, and it is really
  injected: the wrapper stops the pass between the two reads in question, and the test asserts
  the interleaved operation did land there (the obligation exists and there are no marks; or all
  900 marks exist and no obligation). The owed object has real unreleased `pending:` leases past
  expiry (the production `intent`, release omitted), which is what makes the expired-lease arm
  want its fragments. In the first test the unrelated fragment being reclaimed in the same pass
  shows the arm was not switched off.

## Batch counts asserted

Unchanged from iteration 4; no precondition was added to the inline batch, so the brief's pairs
hold unshifted. ops = preconditions + puts + deletes.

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
`CLEANUP_BATCH = 1_000` blind deletes (base `crates/custodian/src/gc.rs:168`), which is older
than this patch and outside (B); the brief scopes (B) to the batches `unlink` and the
superseding commits send.

## (S) end state

The Complete returns `CompleteError::Stopped` with `fence: FenceState::Released { .. }`; the
session is `Open` at epoch E+2; inode, dirent and every `seg:` row byte-identical; nothing at the
fresh inode; the `retire:` range unchanged. No `retire:records:` was added, because the new upload
was flat and wrote no segment batch. GC then answers `Blocked` (the hole).

## (L) choice

`unlink` and both overwrites **refuse** with a typed error (`UnretirableGeneration`, naming the
placement length against the scheme's fragment count, and the segment for a segmented object)
before removing anything. They do not retire the damaged object some other way.

## E2 rule chosen

The unrelated expired fragment **waits** while any `retire:bytes:` obligation is present, and the
tests assert that (for a generation obligation and for a session obligation). `retirement_owed()`
(new `gc.rs:1988`) is one `scan_page(RETIRE_BYTES_PREFIX, None, 1)`, read only on a pass with
expired-lease input. Nothing is stored between passes, so a permanently held obligation holds
unrelated garbage exactly as long as it is held (the brief's settled rule).

One consequence the new tests make visible, and which fits the rule: the answer is taken once
per pass. A pass that read "no obligation" reclaims unrelated garbage even if an obligation is
installed a moment later (first new test); a pass that read "present" holds even if the drain
finishes a moment later, and the next pass reclaims (second new test).

## The whole patch, by file (unchanged since iteration 4 unless marked)

| file | what |
|---|---|
| `crates/core/src/metadata/retirement.rs` (new, 740 lines) | the gate (`RoutingGate`, `:195`), the choice inline vs obligation (`judge` `:255`, `retire` `:297`), the proof (`prove_retirable` `:352`), the budget count (`inline_fits` `:468`, `install` `:507`), the typed refusal (`Unretirable` `:59`, `UnretirableGeneration` `:109`), 5 unit tests |
| `crates/core/src/metadata/identity_marker.rs` (new, 116 lines) | `Marker` / `MARKER_KEY`, moved here from the custodian so core's routing can read the marker child-1 writes |
| `crates/core/src/metadata/ops.rs` | `unlink` (base `:133`, refusal base `:167-169`), `commit_chunk_map_superseding` (base `:253`) and `_leased` (base `:452`, lease guards base `:501-503`) now call the routing instead of writing marks inline |
| `crates/core/src/metadata/resolve.rs` | `read_retiring_segments` (new `:384-403`): the row-completeness read the proof uses |
| `crates/core/src/metadata.rs` | module wiring; `orphan_key_len` (new `:102`) so the budget can count a mark without building it |
| `crates/core/src/staged_publication.rs` | `batch_bytes` / `batch_ops` (base `:827`, `:840`) made `pub(crate)` so the routing counts a batch the way the committer does |
| `crates/core/src/multipart/complete.rs` | `read_target` (base `:1934-1957`) runs the same proof; `Stop::Unretirable` |
| `crates/custodian/src/gc.rs` | the `retirement-owed` hold on the expired-lease arm (new `:799-806`), the obligation read (new `:527`, `:1988`), module and policy docs. **Iteration 5:** the six-line comment at `:521-526` |
| `crates/custodian/src/orphan_identity.rs`, `crates/custodian/tests/orphan_identity_cleanup.rs` | follow the marker's move to core |
| `crates/server/src/lib.rs` | doc comments only, on the overwrite and delete paths (base `:306-308`, `:693-714`): what is written now, and the refusal |
| `docs/design/architecture/06-runtime-view.md` | §6.7: deletes and overwrites install an obligation the custodian drains; grace starts at the drain; the refusals; the expired-lease rule and its cost |
| `crates/custodian/tests/retirement_routing.rs` (new, 2,158 lines) | the brief's test file, 24 tests. **Iteration 5:** +156 lines (the pause hook, the two tests, the helper split) |

## Self-review against the target's review rubric (`AGENTS.md`)

Read against this round's diff (test file + one comment) and the standing patch.

- **One clock per lifecycle:** no new clock read. The new tests use the rig's one `ManualClock`
  for the leases, the drain's stamps and GC's `now`.
- **Dependency direction / seams:** unchanged; no new trait, seam or dependency. `tokio::sync`
  is already a workspace feature (`Cargo.toml:194-201`) and `tokio` is already a dev-dependency
  of the custodian; `Cargo.lock` is untouched.
- **No shared mutable global state:** the pause state lives in the test's `Store` value.
- **Absent entries:** unchanged in production. The helper fails loudly if the pass never makes
  the read, instead of passing or hanging.
- **Await discipline:** the only new awaits are in the test wrapper. The pause ends when the
  test resumes it; a pass that never reaches the read is a panic, not a wait.
- **Test fidelity:** both interleaved operations and the paused pass are production code through
  their deployed entry points. Seeded Tier-0 DST of the read order is deferred to #660 with an
  in-code marker (`gc.rs:522`), as the brief's scope says.
- **Docs currency:** no port, API, RPC, CLI flag or persisted field changed this round. The
  module doc of `gc.rs` (`:51-52`) already states the order the tests now pin.
- No new crate root; the test file keeps `#![forbid(unsafe_code)]`.

## Gates run here (this round, on the final tree)

- `./engine/xtask.sh ci` (the project's gate, `cargo xtask ci`), run from the PDCA project root
  with `$PDCA_WORKTREE` set, under `timeout 5400`: **exit 0, "xtask ci: all checks passed",
  4 min 28 s wall.** Steps, in order: `typos`; docs lint; docs render with link audit (100 pages,
  "link audit OK"); gitlink, unsafe and blackbox guards; `cargo fmt --all -- --check`;
  `cargo clippy --workspace --exclude wyrd-dst --all-targets`; `cargo build`;
  `cargo test --workspace --exclude wyrd-dst` (244 "test result: ok" lines, none failed;
  `retirement_routing` **24/24** in 0.65 s; `custodian_day_one` 15/15 in 0.18 s); `cargo-machete`;
  the three `cargo deny` runs; conformance vectors; statics (ADR-0035); deploy-guard; DST clippy
  and DST tests under `--cfg madsim`.
- That is the second full run of the round. The first (same tree, same result: exit 0, 4 min
  31 s, 244 ok, this file 24/24) started before I refreshed the restored files' timestamps (see
  "Refuting my own test", (a)), so I ran the gate again afterwards to leave no doubt about stale
  build units. One run before those two I stopped myself after about a minute (exit 143), to
  add the `gc.rs` comment first; it is not a result.
- `cargo fmt --all -- --check`: clean on the final tree.
- `cargo clippy -p wyrd-custodian --all-targets -- -D warnings`: clean.
- `timeout 1500 cargo test -p wyrd-custodian --test retirement_routing`: 24 passed (22 from
  iteration 4 plus the two new ones), 0.62 s.
- Both mutations above were re-run on the final tree after the comment edit: same single
  failures, same messages; `gc.rs` restored and checked with `cmp` each time.

How the quick runs were done: `cargo test` scoped to the package and test, under `timeout`, as in
iterations 1–4; `cargo xtask` has no per-test subcommand. I did not run
`engine/scripts/run-verify.sh` or `run-diff-cov.sh` by hand: both create a worktree and branch in
the main Wyrd checkout (`../wyrd-verify`, `../wyrd-cov`), outside this leaf's roots. Check runs
them.

## The failing gate named in the carry-forward (C4 diff coverage)

"diff coverage not measured — patch.diff does not apply on origin/main" has been the same in all
four rounds and is not something the patch can change. `coverage/diff-cov.json` records
`"base_ref": "origin/main"`. This bundle's base is the stack integration branch
(`stack-base`: `pdca-integration/main-r181e93a18bbe`, tip `bcbdfbe`), which carries PRs #1177
and #1178. Checked again this round: `origin/main` is still `be363db`, both PRs are still open
drafts, and the patch fails to apply there on exactly the files those PRs add
(`crates/custodian/src/orphan_identity.rs`, `crates/custodian/tests/orphan_identity_cleanup.rs`)
and on `gc.rs`. On `bcbdfbe` it applies cleanly. So the coverage row measures against the wrong
base for a stacked bundle. That is for the human to raise with the harness; the C4-verify row, in
the same Check, uses a base where the patch applies.

## Deferred findings (not build work)

`deferred-findings.json` holds the items the carry-forward says are for the human; none was
acted on. In short: a corrupt grace record on an owed position (a drain hold the proof does not
cover); a healthy flat object near the obligation's value ceiling refused with
`ValueOverCeiling`; the two plan-review findings the brief already folded in as (B) and (E); and
the pending C5 mutants sweep. Round 3's fact still applies to the second: a single PUT is at most
`MAX_MAP_CHUNKS` = 158 chunks (`crates/server/src/lib.rs:80-93`), so no real flat obligation
comes near the ceiling.

## External dependencies

`typos` and the docs renderer both run inside `cargo xtask ci` (result above). No NEEDS-HUMAN
external dependency.

## Scratch

Everything this leaf made lived under `$PDCA_SCRATCH` in directories named
`pdca-builder-1085-*`: the saved copies of `gc.rs` for the mutation runs, the tar of patched
files and the base run's log, the gate logs, throwaway git index files. I removed all of them at
the end of this round, in one command that touched only those names. That included
`pdca-builder-1085-target`, a 41 GB cargo build cache left behind by iteration 1 (last written
03:35) and never removed by rounds 1–4, and the small log directories of earlier rounds
(`-logs`, `-mutants`). The gate logs went with them; their result lines are quoted under "Gates
run here". The many `.tmp*` and `wyrd-docs-build-*` directories in the same root are made by the
gate's own tests and docs render, not named by this leaf, and are left to the harness.

## Patch

13 files, 3,412 insertions, 274 deletions against `bcbdfbe`; applies cleanly there
(`git apply --cached --check` on a fresh index of `bcbdfbe`), and `git apply -R --check` passes
on the worktree, so `patch.diff` is the worktree's diff. The bundle's `retirement_routing.rs` is
byte-identical to the worktree's (`cmp`). Against iteration 4's patch (3,250 insertions) the
changes are: +156 lines in `crates/custodian/tests/retirement_routing.rs` and the six-line
comment in `crates/custodian/src/gc.rs`. Nothing else differs.
