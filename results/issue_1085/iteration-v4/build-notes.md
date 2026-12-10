# Build notes — issue #1085, iteration 4 (child 3 of #1014: route big and segmented removals through one obligation)

Target: getwyrd/wyrd @ main. Patch base: the cycle worktree HEAD `bcbdfbe`, the same base as
iterations 1–3. That is `main` `be363db` plus two integrated slices that are still **open draft
PRs** on getwyrd/wyrd:

- `be78952` "custodian: leave no mark on a fragment rebuilt in place" = PR #1177 (issue #1175),
  draft, head `be78952bd7ea…`;
- `acf0ad5` "custodian: hold marked-fragment GC until stale orphan marks are gone" = PR #1178
  (issue #1176, child-1: the cleanup, the marker and GC's gate), draft, head `acf0ad5f2680…`.

(Checked with `gh pr list` / `gh pr view` on 2026-12-10.) "Base" line numbers below are on
`bcbdfbe`; "new" line numbers are in the patched tree.

Base check (as the brief asks): `crates/custodian/src/retirement/marks.rs` exists,
`reconcile_step` dispatches the retirement leg, child-1's marker and GC's gate reading are present,
and the committed movers pre-mark their destinations. Nothing was missing.

## Iteration 4: what changed and why

Iteration 3's patch is carried forward unchanged in behaviour. Round 3's review found no
builder-fixable defect in the code; its carry-forward lists two text fixes and two gate-evidence
items. This round does the two text fixes, adds one test the adversary suggested, and supplies
the gate evidence the Check run could not produce.

### 1. GC comment: name the obligation-routed removals as the exception (`gc.rs`)

The adversary's finding: the "Covered and absent" soundness paragraph of the expired-lease arm
said every writer that dereferences a fragment marks it in the same commit. After this patch that
is false for routed unlink and supersede (and was already false for a Complete supersede). The
paragraph (new `crates/custodian/src/gc.rs:813-826`) now says each writer either marks in the same
commit (inline unlink/supersede, repoint, evacuation) or, the exception, leaves the fragment
unmarked and names it in a `retire:bytes:` obligation (routed unlink/supersede, Complete
supersede); that the exception is what the `retirement-owed` arm above holds
(`gc.rs:789-800`); and why an obligation found absent there is safe (the drain marks before it
deletes the obligation, so the window sees the marks). Comment only, no behaviour change. The
paragraph that follows (`gc.rs:832-836`, the orphan-identity-gate note) is unchanged.

### 2. Runtime view: an empty placement is accepted too (`06-runtime-view.md`)

The adversary's finding: §6.7 said the proof requires "every chunk's placement has exactly one
server per fragment", but the code also accepts an **empty** placement (the identity fallback):
`proven_placements` → `ChunkRef::checked_fragments` → `placement_is_valid`
(`crates/core/src/metadata/chunk_map.rs:111-113`). The sentence
(`docs/design/architecture/06-runtime-view.md:92`) now reads "…exactly one server per fragment,
or none, for an object written before placement was recorded (fragment *i* is then on server
*i*, the rule every reader applies)". The parenthesis is `ChunkRef::placed_dserver`'s fallback
(`chunk_map.rs:71-76`, `unwrap_or(u64::from(index))`). The module comment in `retirement.rs`
(`:34-35`, "empty or exactly the fragment count") already said this; I checked the other
placement claims the patch adds (`retirement.rs`, `crates/server/src/lib.rs:311`, `:709`) and
none overstates it.

### 3. New test: the hold covers a session obligation too (adversary's coverage note)

The adversary's mutation "GC hold narrowed to `retire:bytes:g:`" survived all 21 tests. The
module doc (`gc.rs:46-57`) and `ExpiredPendingPolicy`'s doc say the hold is on **any**
`retire:bytes:` obligation, and the brief's settled rule is worded the same way ("only while a
`retire:bytes:` obligation is present"). Nothing pinned that.

New test `e2_a_session_obligation_alone_holds_expired_lease_garbage_until_drained`
(`crates/custodian/tests/retirement_routing.rs:1969-2002`): an unrelated expired fragment, a
multipart session with one part, the marker certified by the production cleanup, the clock past
the lease; then a production `abort_session` installs `retire:bytes:s:<id>:<E>` `{session, all}`
— the test asserts it is the **only** `retire:bytes:` record. Three GC passes under `Reclaim`,
each `GRACE + 1` apart, keep the unrelated fragment and never answer `Satisfied`; the drain runs
through `reconcile_step` until the obligation is gone; the next GC pass reclaims the unrelated
fragment (E3). Imports added at `:68` (`abort_session`) and `:75` (`AbortOutcome`); the file
header's (E) bullet says so (`:46-48`).

- Mutation (narrow `retirement_owed`'s scan to `retire:bytes:g:`, `gc.rs:1983`): **killed** — the
  new test fails at `retirement_routing.rs:996` ("FragmentId { chunk: 89400, index: 0 } on 0 was
  reclaimed"); the other 21 pass. Restored; `grep -c 'scan_page(RETIRE_BYTES_PREFIX, None, 1)'`
  = 1.
- On the base it is red for the same reason (no hold at all).

### 4. Gate evidence (C4-ci timed out; C4-diff-cov not measured)

Not patch defects; neither can be changed by the patch. What I found and ran:

**C4-ci timeout.** The Check log stops inside `crates/server/tests/custodian_day_one.rs` with 13
tests "running for over 60 seconds", then the 7,200 s kill. On the patched tree that binary
passes **15/15 in 0.19 s** (`cargo test -p wyrd-server --test custodian_day_one`, 18 s wall with
the build). It uses ephemeral ports only (`TcpListener::bind("127.0.0.1:0")`,
`custodian_day_one.rs:1595`) and tempdirs, so a fixed-port clash with a concurrent run is not the
cause. I could not reproduce the hang; it looks like the Check environment, not the patch. The
full gate result from this round is at the end of this file.

**C4-diff-cov "patch.diff does not apply on origin/main".** `run-diff-cov.sh` resolves its base
through `run-verify.sh --print-base` (`engine/scripts/run-diff-cov.sh:685`), which reads
`$PDCA_BASE` / `$PDCA_VERIFY_BASE` / `$WYRD_VERIFY_BASE` / `$PDCA_BRIEF_BASE` and otherwise
answers `origin/main` (`engine/scripts/run-verify.sh:263-269`). At Check it answered
`origin/main` (`coverage/diff-cov.json`: `"base_ref": "origin/main"`), while C4-verify, in the
same Check, ran on a base where the patch applies and passed red→green. This bundle's base is the
stack integration branch (`stack-base`: `pdca-integration/main-r181e93a18bbe`, tip `bcbdfbe`),
which is not on `origin`. So the coverage row is looking at the wrong base. That is a harness
question (which base the diff-cov row gets for a stacked bundle), for the human to raise
upstream; I did not change the harness or run the gate scripts by hand (both create worktrees in
the main Wyrd checkout, outside this leaf's roots). The patch cannot apply to bare `origin/main`
until PRs #1177 and #1178 merge: it moves `MARKER_KEY`/`Marker` out of
`crates/custodian/src/orphan_identity.rs`, which exists only on #1178's line.

**T4 prior art** (the reviewer could not check it from a remote-less snapshot). Searched
getwyrd/wyrd with `gh pr list --state all` for "retire unlink", "orphan marks unlink",
"segmented unlink", "SegmentedMapUnsupported", "retirement obligation delete overwrite",
"superseding retire", and closed-unmerged PRs matching retire/orphan/unlink: no merged, open or
closed PR routes unlink or supersede through an obligation. The only open PR touching
`metadata/ops.rs`, `custodian/src/gc.rs`, `multipart/complete.rs` or `metadata/retirement.rs` is
#1178, this bundle's own base. Issue #636 is CLOSED (its discontinued patch is the rejected
routing-without-dispatch); #1014 (split parent) and #1085 are OPEN.

## Batch counts asserted

Unchanged from iteration 3; no precondition was added to the inline batch, so the brief's pairs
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
`CLEANUP_BATCH = 1_000` blind deletes (base `crates/custodian/src/gc.rs:168`), pre-existing and
outside (B), which the brief scopes to the batches `unlink` and the superseding commits send.

## (S) end state

The Complete returns `CompleteError::Stopped` with `fence: FenceState::Released { .. }`; the
session is `Open` at epoch E+2; inode, dirent and every `seg:` row byte-identical; nothing at the
fresh inode; the `retire:` range unchanged. No `retire:records:` was added, because the new upload
was flat and wrote no segment batch. GC then answers `Blocked` (the hole).

## E2 rule chosen

The unrelated expired fragment **waits** while any `retire:bytes:` obligation is present, and the
tests assert that (now for a session obligation as well as a generation one). `retirement_owed()`
(`gc.rs:1982`) is one `scan_page(RETIRE_BYTES_PREFIX, None, 1)`, read only on a pass with
expired-lease input. Nothing is stored between passes, so a permanently held obligation holds
unrelated garbage exactly as long as it is held (the brief's settled rule).

## Demonstrated reds

### Iteration 4

| mutation | red tests |
|---|---|
| GC hold narrowed to `retire:bytes:g:` (`gc.rs:1983`) | the new `e2_a_session_obligation_alone_…` (was a surviving mutant in round 3) |

### Iterations 1–3 (unchanged code; see the table in `iteration-v3/build-notes.md`)

| mutation | red tests |
|---|---|
| routed-batch budget check disabled / one op early / bytes dropped | both B4; unit `a_routed_batch_is_refused_past_either_budget` |
| drain dispatch removed, routing on | A2 ×2, A3 ×2, B2 routed, B3 routed, E2 ×2, E4 |
| budget counts mutations only | A2 83×RS(4,2) boundary; B3 (inline at 501) |
| gate pin dropped | Gt restore race; also A2 ×2, A3, B3 on the routed op count |
| row check removed | S middle, S last |
| per-row placement check removed | L segmented |
| expired-lease protection removed | E2 routed delete, E2 Complete, E4 (and now the session E2) |
| budget excludes lease guards | B3 (501-op inline batch) |
| route taken one op early | B3 inline side (500). B1 (496) and B2 (497) sit 4 and 3 ops under the bound, so a one-op shift cannot flip them. |
| `Defer` everywhere | E1; E2 ×2 and E4 fail first at their "held is not certified" check |
| wait kept after the last obligation | E3 in E2 ×2 and E4; E1 too |
| `orphan_key_len` off by one | `the_counted_inline_marks_are_the_built_ones` |

## Refuting my own test

- **(a) Genuine red?** Yes, re-run this round. Every modified tracked file was checked out at
  `bcbdfbe` (`git diff --name-only --diff-filter=M | xargs git checkout bcbdfbe --`); the two new
  core modules stay on disk but are undeclared on the base, so uncompiled; the new test file kept.
  `cargo test -p wyrd-custodian --test retirement_routing`: **22 ran, 17 failed, 5 passed**. The 5
  are the controls the brief says are green on the base by design: A1 (inline 274), B1 (inline
  496), E1, and the two Gt legs (no marker; marker invalidated by a restore). The new session test
  fails at `:996`, the unrelated fragment reclaimed at once. Then the patch was restored with
  `git apply` (excluding the three new files, never touched); the regenerated diff is
  byte-identical to `patch.diff` (`cmp`), `git apply -R --check patch.diff` passes, and the file
  re-ran **22/22** green.
- **(b) Production path?** Yes. Every leg drives production code: `md::unlink`,
  `commit_chunk_map_superseding{,_leased}` via `write::commit_overwrite`, `complete_upload`,
  `create_session`, and now `abort_session`; the marker is written by the production cleanup
  through `reconcile_step`, never planted; the drain and GC run through `reconcile_step` with the
  deployed contexts; the backend is the real redb store behind a recording wrapper that forwards
  every call.
- **(c) Fixture includes the fault?** Yes. The new test's unrelated fragment has a real expired
  `pending:` entry (the production `put_pending`) and real bytes on the fleet; the session
  obligation is the real one an Abort installs, and the test asserts it is the only
  `retire:bytes:` record present, so the hold it observes can come from nothing else. The other
  fixtures are as in iteration 3: B4's 495 real leases; (S) deletes a real `seg:` row of a
  Complete-published object; (L) rewrites a real inode / `seg:` record; (Gt) commits a real next
  fence generation between the gate read and the routed commit; (E) leaves real unreleased
  leases; (E4) makes the reaper's profile differ from `mpuctl`.

## Self-review against the target's review rubric (`AGENTS.md`)

- **One clock per lifecycle:** no new clock read; the new test uses the rig's one `ManualClock`.
- **Dependency direction / seams:** unchanged; no new trait, seam or dependency.
- **Absent entries:** unchanged; the new test checks that the hold reads presence of any
  `retire:bytes:` row, which is the documented behaviour.
- **Test fidelity:** the new test drives production Abort, cleanup, drain and GC.
- **Docs currency:** the runtime view now states the empty-placement case the code accepts; the
  GC comment states the routed exception. No port, API, RPC, CLI flag or persisted field changed
  this round.
- No new crate root; the test file keeps `#![forbid(unsafe_code)]`.

## Deferred findings (not build work)

`deferred-findings.json` holds four items for the human. Two are the plan-review findings the
brief already folded in as (B) and (E). The other two are the round-1/2 adversary's: a corrupt
grace record on an owed position (a drain hold the proof does not cover), and a healthy flat
object near the value ceiling refused with `ValueOverCeiling`. Not acted on, as the carry-forward
says. Round 3's adversary adds a fact relevant to the second: a single PUT is at most
`MAX_MAP_CHUNKS` = 158 chunks (`crates/server/src/lib.rs:80-93`), so no real flat obligation
comes near `RETIRE_VALUE_CEILING`.

Round 3's other note, not acted on: a refusal on a *later* round's `read_target` of a Complete
(after segment batches may have landed, `crates/core/src/multipart/complete.rs:1767-1773`) goes
through the existing `end_publication` / `ReleaseFor::Fault` path and no test drives it. Reaching
it needs the target replaced by a damaged object between rounds; the adversary recorded it
without raising it.

## External dependencies

`typos` and the docs renderer are both run inside `cargo xtask ci` (result below). No
NEEDS-HUMAN external dependency.

## Gates run here (this round, on the final tree)

- `./engine/xtask.sh ci` (the project's gate, `cargo xtask ci`), run from the project root with
  `$PDCA_WORKTREE` set, under `timeout 5400`: **exit 0, "xtask ci: all checks passed", 4 min 29 s
  wall.** Steps, in order: `typos`; docs lint; docs render with link audit (100 pages, "link
  audit OK"); gitlink, unsafe and blackbox guards; `cargo fmt --all -- --check`; `cargo clippy
  --workspace --exclude wyrd-dst --all-targets`; `cargo build`; `cargo test --workspace
  --exclude wyrd-dst` (244 "test result: ok" lines, none failed; `retirement_routing` 22/22,
  `custodian_day_one` 15/15 in 0.19 s); `cargo-machete`; the three `cargo deny` runs; statics
  (ADR-0035); deploy-guard; DST clippy and DST tests under `--cfg madsim`.
- The run before it (started before the last GC comment edit) failed on exactly one test,
  `wyrd-gateway-s3` lib `tests::a_bodyless_response_is_recorded_complete_not_aborted`
  (`crates/gateway-s3/src/tests.rs:868`, the capture came back empty), and so stopped `cargo test`
  before the crates after `wyrd-gateway-s3`; every other step passed. The patch does not touch
  that crate. The test installs a thread-scoped `tracing` subscriber
  (`tests.rs:829-837`, `set_default` at `:837`) and reads its capture; an empty capture under a
  parallel workspace run is the `tracing` callsite-interest race between tests in one process.
  It is the same gateway-s3 tracing-capture flake iteration 2 recorded. Run alone 8 times on
  the patched tree: 97/97 each time. The second full run above passed it.
- `cargo fmt --all -- --check`: clean (after `cargo fmt --all` rewrapped the new test's import).
- `cargo clippy -p wyrd-core -p wyrd-custodian -p wyrd-server --all-targets -- -D warnings`: clean.
- `cargo test -p wyrd-custodian --test retirement_routing`: 22 passed (21 from iteration 3 plus
  the new session-obligation test).
- After the second full run I made one test-only edit: the new test built a part's chunk list,
  planted a clone and never used the original, so it now plants `part_chunks(85_500, 1)`
  directly. No assertion changed. Re-checked after it: `cargo fmt --all -- --check` clean,
  `cargo clippy -p wyrd-custodian --all-targets -- -D warnings` clean, `typos` on the three
  touched text files clean, the test file 22/22, the narrowed-hold mutation still red (at
  `:996`), and the base red leg again 17 failed / 5 passed with the new test failing at `:996`.

How the quick runs were done: `cargo test` scoped to the package and test, under `timeout`, as in
iterations 1–3; `cargo xtask` has no per-test subcommand. I did not run
`engine/scripts/run-verify.sh` or `run-diff-cov.sh` by hand: both create a worktree and branch in
the main Wyrd checkout (`../wyrd-verify`, `../wyrd-cov`), outside this leaf's roots. Check runs
them.

Scratch: CI logs and a temporary git index under
`$PDCA_SCRATCH/pdca-builder-1085-ci/` (`ci.log`, `ci2.log`, `idx`); left for the harness to
reclaim with the bundle's scratch.

Patch: 13 files, 3,250 insertions, 274 deletions against `bcbdfbe`; applies cleanly there
(`git apply --cached --check` on a fresh index of `bcbdfbe`). `patch.diff` is byte-identical to
`git diff bcbdfbe` of the worktree, and the bundle's `retirement_routing.rs` to the worktree's
(`cmp`). Against iteration 3's patch the changes are: the `gc.rs` comment (one paragraph), the
one `06-runtime-view.md` sentence, and the new test with its two imports and header lines.
