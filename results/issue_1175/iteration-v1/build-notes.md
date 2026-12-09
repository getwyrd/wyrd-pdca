# Build notes — #1175 (staged in-place re-place leaves no mark)

Base: `be363db` (`origin/main`). All `path:line` below are on the patched worktree unless marked
"base".

## The change

`crates/custodian/src/reconstruction/staged.rs` now keeps the committed movers' rule
(`crates/custodian/src/premark.rs:34-49`, the in-place arm `:478-484`) for a fragment the staged
re-place rebuilds in place:

- `Destination::in_place` (`staged.rs:208-213`): the destination is the server the part record's
  placement, as the assessment read it, already names for that index. Same test as
  `premark::Destination::in_place` (`premark.rs:425-430`), but against `plan.placement` because
  the staged `Destination` carries the vacated *mark*, not the vacated server.
- Pre-mark batch (`staged.rs:548-582`, base `:509-531`): the precondition on each destination's
  mark is unchanged (`require_absent` / `require` on its exact bytes). Then a new destination is
  `put` the pre-mark as before. An in-place destination with a stamped mark gets `delete(key)`
  under that exact-bytes precondition. An in-place destination with no mark gets nothing written.
  The batch keeps every pin (session, part record, drain key) and is always committed before any
  write. When it holds only preconditions, it still anchors `stamp` for the `W_repoint` gate
  (`:606`) and the deadline (`:610`). This mirrors `premark::premark`'s fold (`premark.rs:478-484`).
- Adoption (`staged.rs:658-678`, base `:606-627`): every destination still pins its drain key.
  An in-place destination no longer requires or deletes a pre-mark, because it has none. That is
  the in-place skip `PreMarked::adopt` makes (`premark.rs:536-538`). The adoption does **not**
  pin the in-place position as absent. Nothing marks a position the part record names without
  moving a record the adoption already pins: a fence rewrites `mpu:`, and a re-upload rewrites
  `part:`. The committed path makes the same argument (`premark.rs:44-46`).
- Docs: the module doc's sequence and its "no outcome strands a fragment" list
  (`staged.rs:12-75`), a new "A position the part record already names is never marked"
  paragraph (`:32-47`), the `deferred: #1100` paragraph (`:49-54`), `repair`'s doc
  (`:490-505`), the batch/adoption/conflict comments (`:548-557`, `:636-641`, `:681-683`).
  `docs/design/architecture/06-runtime-view.md:40` gets one clause: a staged part's re-place
  keeps the in-place rule.
  `crates/custodian/tests/staged_repair.rs:2379-2382`: doc comment only.

## Existing tests touched

- `staged_repair.rs::a_fragment_lost_from_a_live_server_is_rebuilt_in_place` (`:2383`). Only its
  **doc comment** changed: "the pre-mark goes on the fragment's own position, the adoption
  consumes it" became "no pre-mark goes on the fragment's own position …". Its assertions are
  byte-for-byte unchanged. `fx.mark(2, 2).is_none()` already asserted "no mark" after the
  adoption, and the `arrivals()` deadline assertion `NOW + W_WRITE_MILLIS` still holds, because
  the in-place batch's stamp is still `NOW`. The assertion message still reads "the pre-mark is
  consumed …". I left it alone so the brief's "assertions unchanged" holds literally. It is now
  slightly stale wording.
- No other test file changed. The whole `cargo test -p wyrd-custodian` run is green, including
  all 30 `staged_repair.rs` legs and all 55 `move_destination_marks.rs` legs.

## Alternatives ruled out

- **Keep the in-place pre-mark and add cleanup in the full-redundancy drain**
  (`staged.rs:287-297`, deleting a `replace:` mark on a named position when the obligation
  drains as a duplicate). This guards the symptom instead of removing the cause. The mark still
  stands between the lost adoption and the next pass, a custodian that stops there leaves it
  for as long as it is stopped, and #1083's certify-once marker would still have a writer
  breaking its premise. It also needs new code (read and decode the mark at every named
  position, then a conditional delete batch: about 30 lines plus a new failure mode), where the
  fix is a 6-line match arm. And the brief names C-1 as the invariant to restore. Rejected.
- **Pin the in-place position as absent in the adoption** (`require_absent(orphan:<P>)`). Not
  needed (see above), and `premark.rs` does not do it, so the two movers would differ for no
  reason. Rejected.
- **Skip the batch when it marks nothing.** Rejected by the brief (S4(b)). The batch's stamp is
  what proves the session and part record still held when the write was authorized. Mutation M4
  shows the test catches it.

## #1100 — reachable on the staged path?

Yes, by one route only: a **competing staged re-place of the same fragment** whose adoption was
built (its vacated mark stamped) before this move's in-place batch and committed after it. That
adoption pins the same session and part-record bytes, and the in-place batch does not change
them, so it can commit after the batch. It then marks the position this move is rebuilding with
a stamp read earlier. Every other unreference of a part's positions either moves a record the
batch pins (Complete, Abort and the reaper rewrite `mpu:`; a re-upload rewrites `part:`) or
stamps its marks later, at drain time. Two re-places of one chunk can overlap only across
custodian instances or leadership terms (a stalled pass of a deposed leader). The outcome is
the one `premark.rs:51-58` describes: bytes kept forever, never bytes lost. So I carry
`deferred: #1100` in the module doc (`staged.rs:49-54`) and on the in-place match arm
(`staged.rs:572-573`), as `premark.rs:51-58` / `:481-482` do.

## Test: `crates/custodian/tests/staged_in_place_marks.rs` (new, not cfg-gated)

Fixture: `RedbMetadataStore::in_memory()` behind a `Store` wrapper (hold a commit, fail it with a
store fault, run another writer first, act after a watched read). D servers: a placement-aware
double that enforces deadlines like `move_destination_marks.rs`'s `Server`, records arrivals,
and runs an **async** hook once a watched write is stored, before it answers. The brief's
`staged_repair.rs` hook is a sync closure over a sync in-memory map. Over redb, the reads and the
production Complete and Abort are async, so the hook is a boxed future awaited inside
`put_fragment`. It still runs after the batch committed and the bytes landed, and before the
write answers, the adoption runs or any drain starts. Sessions go through `create_session`.
Uploads go through `upload_part`, which is exactly `stage_part` then `commit_part`
(`crates/core/src/multipart/commit.rs:1714-1716`). Publication and supersede go through
`complete_upload`, Abort through `abort_session`. Every step goes through `reconcile_step`:
reconstruction steps with the reconstruction context and no reaper, GC-only steps with only the
GC context.

Mapping to the Success criterion:

- S1 (a)–(e): `s1` (`:996`) over `interrupt_in_place` (`:906`). Six tests, `:1044-1071`. The hook
  observation is `at_write == None`. (e) runs twice: a legacy mark, and another move's
  structured `replace:` mark.
- S2: `s2` (`:1092`), three tests: Fenced (S1(a)), Faulted (S1(c) then Complete), Twice (two
  in-place rebuilds, fragments 1 then 2, each adoption lost to a store fault, then Complete).
- S3: `:1213`. Uses an RS(2,2) chunk on 0–3 plus new server 4. RS(2,1) cannot lose two fragments
  and stay repairable; my first attempt did that and got `Satisfied`, because the chunk was
  below k. Fragment 0 is rebuilt in place and fragment 1 goes to server 4. The selector sorts
  free domains by name (`crates/core/src/placement.rs:289-294`), so `d<p0>` comes before `d4`.
- S4 (a)–(d): `:1265`, `:1321`, `:1362`, `:1395`. S4(b) does not assert "not Changed", because
  that step's retirement leg retires the published part's records and reports `Changed`. It
  asserts the race actually ran (the Complete committed inside the hook before the batch), that
  no write arrived, and that the obligation is still queued. S4(d) advances the clock 500 ms on
  the assessment's first read of the in-place `orphan:` key: after the pass's `now_millis`,
  before the batch's stamp.

### Red → green (run in the worktree, then through the project gate)

- With the fix: 14/14 pass (`cargo test -p wyrd-custodian --test staged_in_place_marks`).
- Production reverted (`staged.rs` from base, test kept): 10 fail, 4 pass. The failures are all
  six S1 cases, on the hook observation ("the in-place position was marked when its write
  landed"), all three S2 legs ("GC reclaimed … inside the supersede's grace, before the drain
  marked it"), and S3 ("the in-place position must hold no mark"). The 4 passes are S4(a)–(d),
  green on the base as the brief says.
- S1 final state on the base, checked by temporarily disabling the hook assertion: (a), (c),
  (d), (e)×2 fail on "the move's pre-mark outlived it", and (b) passes. That is the brief's
  base-green control: Abort's teardown drain overwrote the pre-mark. The disabled assertion was
  restored; the shipped test is the one in `patch.diff`.
- Project gate: `PDCA_BUNDLE=… ./engine/scripts/run-verify.sh` gave
  `PASS — red without the fix, green with it (14 test(s) ran red)`.

### Demonstrated reds (one mutation each, applied to the fixed `staged.rs`)

| Mutation | Red tests |
|---|---|
| M1 in-place pre-mark restored (`(_, true) => put(premark)`) | all six S1 (incl. (b) on the hook), all three S2, S3, S4(d) |
| M2 stale mark left (`(Stamped, true) => batch`) | S1(e) legacy, S1(e) another move |
| M3 deletion unconditional (no `require` on in-place stamped mark) | S4(c) |
| M4 batch skipped when it neither puts nor deletes | S4(b) |
| M5 no pre-mark at a new position (`(_, false) => batch`) | S3, S4(a) |
| M6 deadline from the pass's start (`now_millis` threaded from `reconstruction.rs:490`) | S4(d) |

M1 also turns S4(d) red, because the adoption no longer consumes an in-place mark, so a pre-mark
is left after `Changed`. Every mutation was reverted; the shipped production file is the fixed
one.

## Refuting my own test

- **(a) Genuine red?** Yes. With `staged.rs` reverted to `be363db`, 10 of 14 tests fail, every
  S1/S2/S3 case, as listed above. `run-verify.sh` independently gave a red leg of 14 tests ran,
  with failures. S4 is green on the base by design and goes red under M2–M6.
- **(b) Production path?** Yes. Every step is the production `reconcile_step` with production
  contexts. The re-place under test is the production `staged::repair`; no copy or mock exists.
  Uploads, publication, supersede and abort are the production `upload_part`, `complete_upload`
  and `abort_session` over a real redb store. GC is production GC. The only doubles are the D
  servers (enforcing the real `WriteDeadlineExpired` rules) and the store wrapper, which only
  holds, faults, or interleaves commits and passes everything else through to redb.
- **(c) Fixture includes the fault?** Yes. The fragment is actually removed from a live server
  that stays in the fleet, so the real chooser picks it in place. The interruptions are real:
  a production Complete or Abort committed between write and adoption, a real `Err` from the
  store on the adoption commit, and a step future actually dropped mid-adoption. S2 runs real GC
  after a real supersede with the clock past twice the grace, and its base failure is the actual
  reclaim of the fragment.

## Commit-readiness

- `cargo fmt --all -- --check`: clean.
- `cargo clippy -p wyrd-custodian --all-targets -- -D warnings`: clean. One `type_complexity`
  hit in the new test was fixed with a `type AfterRead` alias.
- `typos` on the four touched files: clean.
- `cargo test -p wyrd-custodian`: all green.
- Target commit hook (`.pre-commit-config.yaml`): secret scanning only (gitleaks, machine-local
  file guard). Nothing in the patch is a credential or machine-local file.
- Not run: the full `cargo xtask ci` (and its `host-tikv` / docs-renderer rows). Check's gates
  run those.
