# Build notes — #1175 (staged in-place re-place leaves no mark), iteration 2

Base: `be363db` (`origin/main`). Every `path:line` below is on the patched worktree unless marked
"base".

## What iteration 2 changes, against the carry-forward

Iteration 1's production change was not refuted (the adversary re-ran red→green and could not
break the fix). It is carried forward unchanged: `crates/custodian/src/reconstruction/staged.rs`.
The three implementation findings are each addressed:

1. **Seeded Tier-0 DST coverage (the gating T4 finding, 3 passes + adversary + code and security
   review).** New property **17b** in `crates/dst/tests/custodian.rs:5141-5957`
   (`mod in_place_rows`), registered as two campaign tests (`:11588-11598`) and added to the
   committed regression-seed replay (`:11836`). Details below.
2. **The wrong-index mutant** (`placement.contains(&self.dserver)` in `Destination::in_place`,
   `staged.rs:210-212`). New leg
   `s3_fragments_swapping_servers_the_placement_names_are_both_pre_marked`
   (`crates/custodian/tests/staged_in_place_marks.rs:1298`): RS(2,2) on servers 0–3, fragments 0
   and 1 lost from live servers 0 and 1, server 0 given utilization 10 in the repair step's
   topology (`Topology::set_utilization`, `crates/core/src/placement.rs:99`), so the selector's
   `(utilization, label)` order (`placement.rs:289-294`) gives fragment 0 server 1 and fragment 1
   server 0. Both destinations are positions the part record names for *another* index, so both
   must be pre-marked. The leg reads each position's mark when its write is stored, faults the
   adoption, then checks the pre-marks stand, the named positions are unmarked, and GC reclaims
   both written fragments after grace. Under the mutant it goes red at `:1322` (the hook
   observation: no pre-mark when the write landed). Verified both by hand and as M7 below.
3. **Stale assertion message** at `crates/custodian/tests/staged_repair.rs:2406`. Text only:
   "the pre-mark is consumed and nothing is marked vacated" → "the position the part record names
   carries no mark, and nothing is marked vacated". The assertion expression
   (`fx.mark(2, 2).is_none()`) is unchanged.

The deferred finding in `deferred-findings.json` (S1(b)'s base-green final state) is a plan-level
item already resolved in the brief (S1(b) is red only on the hook observation); no build work.

## The production change (unchanged from iteration 1)

`staged.rs` keeps the committed movers' rule (`crates/custodian/src/premark.rs:34-49`, in-place arm
`:478-484`) for a fragment the staged re-place rebuilds in place:

- `Destination::in_place` (`staged.rs:208-213`): the destination is the server the part record's
  placement, as read, names for that same index. Same test as `premark::Destination::in_place`
  (`premark.rs:425-430`), but against `plan.placement`, because the staged `Destination` carries
  the vacated *mark*, not the vacated server.
- Pre-mark batch (`staged.rs:558-582`, base `:509-531`): the precondition on each destination's
  mark is unchanged (`require_absent` / `require` on its exact bytes). A new destination is `put`
  the pre-mark as before. An in-place destination with a stamped mark gets `delete(key)` under that
  exact-bytes precondition (`:574`); an in-place destination with no mark gets nothing written. The
  batch keeps every pin (session, part record, drain key) and is always committed before any write
  (`:579`); its stamp (`:558`) still anchors the `W_repoint` gate and the deadline (`:610`).
- Adoption (`staged.rs:656-678`, base `:606-627`): every destination still pins its drain key; an
  in-place destination neither requires nor deletes a pre-mark (`:660-664`), the skip
  `PreMarked::adopt` makes (`premark.rs:536-538`).
- Docs: module doc sequence and the "no outcome strands a fragment" list (`staged.rs:12-75`), the
  new rule paragraph (`:32-47`), the `deferred: #1100` paragraph (`:49-54`), `repair`'s doc
  (`:491-505`), the batch/adoption/conflict comments (`:548-557`, `:636-641`, `:681-683`).
  `docs/design/architecture/06-runtime-view.md:40`: one clause saying a staged part's re-place keeps
  the in-place rule.

### Why the adoption does not pin the in-place position as absent

Reviewers noted the adoption used to `require` the pre-mark bytes at the in-place position and now
pins no mark there. Nothing marks a position the part record names without moving a record the
adoption already pins: Complete, Abort and the reaper rewrite `mpu:` (pinned), a re-upload rewrites
`part:` (pinned), and each drain they install stamps its marks after that rewrite. The committed
path makes the same argument and the same choice (`premark.rs:44-46`, `:536-538`). Pinning
`require_absent(orphan:<P>)` would make the two movers differ for no reason. The only writer that
can mark the position without moving a pinned record is the #1100 case (below).

## #1100 — reachable on the staged path?

Yes, by one route: a **competing staged re-place of the same fragment** whose adoption was built
(its vacated mark stamped) before this move's in-place batch and committed after it. It pins the
same session and part-record bytes, which the in-place batch does not change, so it can commit after
the batch, marking the position under an earlier stamp. Two re-places of one chunk overlap only
across custodian instances or leadership terms. The outcome is the one `premark.rs:51-58` names:
bytes kept forever, never bytes lost. So `deferred: #1100` is carried in the module doc
(`staged.rs:49-54`) and on the in-place match arm (`staged.rs:572-573`), as `premark.rs:51-58` /
`:481-482` do.

## Tests

### `crates/custodian/tests/staged_in_place_marks.rs` (new, not cfg-gated) — the brief's test

Fixture: `RedbMetadataStore::in_memory()` behind a `Store` wrapper (hold a commit, fault it, run
another writer first, act after a watched read). D servers: a placement-aware double that enforces
deadlines on the test's clock, records arrivals and runs an async hook once a watched write is
stored, before it answers. The hook is async (the brief's `staged_repair.rs` hook is sync over a
sync map): over redb the reads and the production Complete/Abort are async. It still runs after the
batch committed and the bytes landed, and before the write answers, the adoption runs or any drain
starts. Sessions through `create_session`; uploads through `upload_part` (exactly `stage_part` then
`commit_part`, `crates/core/src/multipart/commit.rs:1714-1716`); publication and supersede through
`complete_upload`; Abort through `abort_session`. Every step through `reconcile_step`:
reconstruction steps with the reconstruction context and no reaper (`Rig::repair`/`repair_over`,
`:757-786`), GC-only steps with only the GC context.

Mapping to the Success criterion:

- S1 (a)–(e): `s1` (`:1027`) over `interrupt_in_place` (`:937`), six tests `:1075-1102`. The hook
  observation is `at_write == None`. (e) runs twice: a legacy mark, and another move's structured
  `replace:` mark.
- S2: `s2` (`:1123`), three tests (`:1219-1232`): Fenced (S1(a)), Faulted (S1(c) then Complete),
  Twice (two in-place rebuilds, adoptions lost one after the other, then Complete — the #1083
  iteration-9 probe).
- S3: `:1244` (mixed move), plus the new swap leg `:1298` (carry-forward finding 2).
- S4 (a)–(d): `:1363`, `:1406`, `:1447`, `:1480`. S4(b) does not assert "not Changed", because that
  step's retirement leg retires the published part's records and reports `Changed`; it asserts the
  race ran (the Complete committed inside the hook before the batch), no write arrived, and the
  obligation is still queued. S4(d) advances the clock 500 ms on the assessment's first read of the
  in-place `orphan:` key: after the pass's `now_millis`, before the batch's stamp.

### `crates/dst/tests/custodian.rs` property 17b (new) — the seeded Tier-0 coverage

`mod in_place_rows` (`:5169`). Over the simulated-TiKV model (1 ms hops, pessimistic-lock commits),
production `reconcile_step` passes run back to back while a genuinely concurrent madsim task runs a
production `complete_upload` at a seed-chosen instant — or the adoption commit is answered with a
store fault and a production Complete follows. The seed also picks the stale mark planted on the
in-place position first (none, legacy, another move's structured mark).

- Fixture: production `create_session`; the part's `part:`/`psum:` records planted as a part commit
  writes them (the reaper rows' pattern, `committed`, `:8352`, and `created_with_one_part`, `:9390`), over RS(2,1) on servers 0, 1, 2; fragments 0
  and 1 really encoded and stored; fragment 2 lost from server 2, which stays in the fleet, so with
  domains C and D free, C sorts first and every re-place is in place. `assert_named_positions_unmarked`
  also asserts every fragment of the chunk sits where the placement names it, so a fixture drift
  into a moved re-place fails loudly.
- `Tap` (`:5293`) logs the re-place's batches by shape (pins session and part record, writes
  neither the session nor — but the adoption — the part record; the pre-mark batch also pins the
  in-place position), since an in-place batch writes no pre-mark key to recognise. It logs the
  Complete's fence on the first committed `mpu:` put. Property 17's `replace_run` then classifies
  the landing.
- `Observed` (`:5350`) wraps property 17's deadline-enforcing `DeadlineDServer` and reads the
  in-place position's mark once a write of the in-place fragment is stored on its named server,
  before the answer reaches the mover: the hook observation, in DST.
- After every pass (`:5558`): no position the placement names holds a mark, except the planted one
  while no in-place batch has committed; every in-place write landed with no mark on its position.
- Then the gap end to end (`:5755-5885`): settle until the obligation drains and the records drain
  retires the part's records; all three fragments intact, no marks; sleep past `started + 2×grace`;
  a second production Create + Complete supersedes the object; two GC-only steps inside the
  supersede's grace reclaim nothing; reconstruction steps drain the `retire:bytes:g:` obligation and
  every position carries its event; GC inside the earliest drain mark's grace (with 1 s slack for
  GC's own simulated hops) reclaims nothing; past the latest, GC reclaims all three.
- Campaign leg (`:5894`): seed picks stale kind, Fault (1 in 4) or Complete at
  `(rng % 33) ms + 0.5 ms`. Coverage leg (`:5913`): for each stale kind, sweeps the Complete over the
  whole span and requires all four landings (before the batch, batch→write, write→adoption with the
  in-place write observed, after the adoption), adopted and not adopted; plus a Fault run per kind
  that must stop the move after its write.
- Cost: both tests together take about 9 s at the project's 50 seeds
  (`MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test custodian staged_in_place`: `finished in
  9.26s`). The whole custodian DST file: 58 passed, 1 pre-existing ignore, 152 s.

**DST red on the base** (production `staged.rs` from `be363db`, `MADSIM_TEST_NUM=20`): both new
campaign tests fail. First failure:

```
Clean, Fault, pass 1: fragment 2 on server 2, a position the placement names, is marked
Ok(OrphanMark { orphaned_at_millis: 1659847292023, event: Some("replace:…8140:1659847292023"), … }):
[Pass, PreMark(Committed), Arrived, Stored, Fenced, Fenced]
```

To check the reader-grace half bites on its own, I disabled the per-pass and post-settle mark
assertions temporarily (an env-var probe, not shipped) and re-ran on the base: both tests fail on
`Legacy, Fault: GC reclaimed (2, FragmentId { chunk: 33088, index: 2 }) inside the supersede's grace,
before the drain marked it` and `Clean, Complete { delay_micros: 8500 }: GC reclaimed … inside the
supersede's grace`. The same probe with the fix: both green. The shipped file is the one without the
probe (restored from a copy; `git diff` shows no `PDCA_PROBE`).

## Existing tests touched

- `staged_repair.rs::a_fragment_lost_from_a_live_server_is_rebuilt_in_place` (`:2383`): the doc
  comment (`:2378-2381`, iteration 1) and the assertion **message** at `:2406` (iteration 2). The
  assertion expressions are byte-for-byte unchanged, including `fx.mark(2, 2).is_none()` and the
  `arrivals()` deadline `NOW + W_WRITE_MILLIS`.
- `crates/dst/tests/custodian.rs`: additions only — the new module, two `dst_campaign_test!`
  registrations, one line in `committed_regression_seeds_stay_green`. No existing property,
  helper or assertion changed.
- No other test file changed. `cargo test -p wyrd-custodian`: all green, including all 30
  `staged_repair.rs` legs and all `move_destination_marks.rs` legs.

## Demonstrated reds (one mutation each on the fixed `staged.rs`; reverted after each)

Run with `cargo test -p wyrd-custodian --test staged_in_place_marks --test staged_repair` and
`MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test custodian staged_` (cfg madsim).

| Mutation | `staged_in_place_marks.rs` red | DST red (50 seeds) |
|---|---|---|
| M1 in-place pre-mark restored (batch match on `false` instead of `dest.in_place(..)`, `staged.rs:569`) | 11: all six S1 (incl. (b) on the hook), all three S2, S3 mixed, S4(d) | both 17b tests |
| M2 stale mark left (`(Stamped, true) => batch`, `:574`) | S1(e) legacy, S1(e) another move | both 17b tests |
| M3 deletion unconditional (no `require` on an in-place stamped mark, `:567`) | S4(c) | 17b coverage leg (the batch no longer pins the position, so the tap sees no in-place batch: "Legacy: no landing fenced the session before the in-place batch") |
| M4 batch skipped when it neither puts nor deletes (`:579`) | S4(b) | 17b coverage leg ("Clean: no landing fenced the session before the in-place batch") |
| M5 no pre-mark at a new position (`(_, false) => batch`, `:570`) | S3 mixed, S3 swap, S4(a) | property 17's two existing tests (moved re-place) |
| M6 deadline from the pass's start (`now_millis` threaded from `reconstruction.rs:490` into `stamp`) | S4(d) | none (17b has no clock skew between pass start and batch) |
| M7 wrong-index `in_place` (`placement.contains(&self.dserver)`, `:211`) — the adversary's surviving mutant | S3 swap (`:1322`, the hook observation) | none (17b has no swap) |

M1 also turns S4(d) red, because the adoption no longer consumes an in-place mark, so a pre-mark is
left after `Changed`. M3's and M4's DST reds are shape reds (the coverage leg stops seeing the batch it
classifies), not correctness reds; their binding catches are S4(c) and S4(b). `staged_repair.rs`
stayed green under every mutant that let cargo reach it (cargo stops at the first failing test
binary). Every mutation was applied by a scratch script and the fixed file restored after each;
`cmp` against the saved fixed copy confirmed the restore.

## Refuting my own test

- **(a) Genuine red?** Yes. With `staged.rs` reverted to `be363db`: 10 of the 15 tests in
  `staged_in_place_marks.rs` fail (every S1, S2 and S3 case, on the assertions the brief names); the
  4 S4 legs and the swap leg are green on the base by design and go red under M2–M7. Both DST
  campaign tests fail on the base, on the per-pass rule and — with that disabled — on the GC
  reclaim inside the supersede's grace.
- **(b) Production path?** Yes. Every step is production `reconcile_step`; the re-place under test is
  production `staged::repair`, reached through the production assessment and `premark::choose`. Uploads,
  publication, supersede and abort are production `create_session`, `upload_part`,
  `complete_upload`, `abort_session` (DST: production Create and Complete over planted part
  records, as the reaper rows do). GC is production GC. The only doubles are the D servers (which
  enforce the real `WriteDeadlineExpired` rules) and the store wrappers, which only hold, fault,
  interleave or log commits and pass everything else through to redb / the simulated-TiKV model.
- **(c) Fixture includes the fault?** Yes. The fragment is really removed from a live server that
  stays in the fleet, so the real chooser picks it in place (and DST asserts every write landed in
  place). The interruptions are real: a production Complete or Abort committed between write and
  adoption (scripted in the custodian test, seed-timed and concurrent in DST), a real `Err` from the
  store on the adoption commit, and a step future dropped mid-adoption. The swap leg's servers are
  really live and really swapped by the selector. S2 and DST run real GC after a real supersede
  past twice the grace, and their base failure is the actual reclaim of the fragment.

## Alternatives ruled out

- **Keep the in-place pre-mark and clean it up in the full-redundancy drain** (`staged.rs:287-297`).
  Guards the symptom: the mark still stands between the lost adoption and the next pass, a stopped
  custodian leaves it for as long as it is stopped, and #1083's certify-once marker would still have
  a writer breaking its premise. Cost: a read and decode of the mark at every named position plus a
  conditional delete batch, about 30 lines and a new failure mode, against the 6-line match arm the
  fix is. The brief names C-1 as the invariant to restore. Rejected.
- **Pin the in-place position as absent in the adoption.** Not needed (see above) and not what
  `premark.rs` does. Rejected.
- **Skip the batch when it marks nothing.** Rejected by the brief (S4(b)); M4 shows both the
  custodian test and the DST coverage leg catch it.
- **DST: parametrize property 17's runner instead of a new module.** Property 17's tap recognises
  the pre-mark batch by its put of `orphan:2:<frag 2>` and its adopted branch asserts a moved
  placement and a vacated mark at server 3; an in-place mode would need conditionals in the
  detector and in both outcome branches (about 40 changed lines in a property that is green and
  calibrated). A separate module reuses its event log, `replace_run`, `DeadlineDServer` and
  fixtures without touching it, and adds the supersede/GC tail the security review asked for.
- **DST: a raw CAS fence (property 17's) instead of a production Complete.** A raw fence never
  publishes, so the reader-grace tail (supersede, then GC) could not run. The production Complete
  is the defect's real path.

## Not done / left for the human

- The adversary's "mutant left alone" (`require_absent(desired_key)` moved after the in-place
  `continue`, `staged.rs:659`) still survives. The base had no test for it either; it is existing
  debt this diff did not create, outside this brief's scope.
- Iteration 1's adversary noted `check-gates.json` overstated the C4-verify red count (14 vs 10).
  That is a harness reporting issue, not build work.

## Commit-readiness

- `cargo fmt --all -- --check`: clean (rustfmt also formats the `cfg(madsim)` DST file).
- `cargo clippy -p wyrd-custodian --all-targets -- -D warnings`: clean.
- `RUSTFLAGS="--cfg madsim" cargo clippy -p wyrd-dst --all-targets` (the `cargo xtask dst` lint
  leg): clean.
- `typos` on the five touched files: clean.
- Target commit hook (`.pre-commit-config.yaml`): secret scanning only (gitleaks, machine-local
  file guard). Nothing in the patch is a credential or a machine-local file.
- Project red→green gate, `PDCA_BUNDLE=… ./engine/scripts/run-verify.sh`: `PASS — red without
  the fix, green with it (15 test(s) ran red)`. 10 of those 15 failed on the red leg; the gate counts
  tests that ran, as the previous adversary noted. The gate runs only the added test file, so the DST
  red→green above is my own evidence, not the gate's.
- Not run here: the full `cargo xtask ci` (its `host-tikv`, docs-renderer rows). Check's gates run
  those. The madsim builds used a scratch target dir
  (`$PDCA_SCRATCH/pdca-builder-1175-madsim`), removed before hand-off.
