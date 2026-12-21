# Adversarial review: #1246 (name resolution holds its binding), round 6

The fix holds up against every correctness attack I tried. One test-fidelity gap and two design-cost questions remain.

## What I re-ran

- **Red→green.** I rebuilt the patched tree in scratch and got `name_binding_across_id_reuse` 39/39 green. The frozen `gate-logs/C4-verify.log:304` shows 33 red and 6 green on the base. The 6 green are the controls (D′ ×2, G′, and the three "its name binds" controls), which matches the brief. The legs go through production entry points (`ObjectGateway` methods, `Gateway::get_object`, `cluster_store_get`), not copies of them.
- **Integration-suite mutants (all caught).** Each mutant was applied to the scratch copy, then reverted:
  - empty roots confirmed by two reads (`crates/core/src/metadata/resolve.rs:923`): the (G) legs fail
  - root re-read moved before the dirent re-read (`:935`): the (E′) legs fail
  - GET error check by dirent only (`:949`): 6 legs fail
  - `NamePin::prior` by dirent only (`:758`): 3 legs fail
  - PUT refusal check by dirent only (`crates/core/src/metadata/ops.rs:581`): 2 legs fail
  - `NAMED_ATTEMPTS = 1` (`resolve.rs:809`): (D), (D′) and (H) fail
  - `serve(record.clone(), …)` (`resolve.rs:924`): the #686 ownership test fails
- **DST mutants.** The seeded DST (deterministic simulation) race catches the order swap, a dirent-only confirmation, and a PUT without the name pin (`ops.rs:565`).

## Findings

- NEEDS-HUMAN [impl] — **The seeded DST has no real coverage of the empty-object case. Its "non-vacuous" proof is a count of code-path runs, not a check that the hazard was reached.** `crates/dst/tests/concurrency.rs:438` says the empty `x` generations are told apart "only by an atomic check", and `:757-761` / `:791` treat `atomic_confirms > 0` as proof the empty case was met.
  - **Concrete failing case:** at `crates/core/src/metadata/resolve.rs:933`, keep sending `pin.binds(..)` but ignore its answer and confirm with the two plain reads (`pin.holds && root re-read`). All three DST tests then pass: `named_reads_…_sim_tikv` and `…_sim_fdb` at `MADSIM_TEST_NUM=50`, plus the 32-seed twin sweep, with `foreign_answers: 0`. Only the integration (G) legs catch it.
  - With the atomic check removed outright (`root_can_repeat(..) && false`), the DST's property checks also stay at zero. The run fails only because `atomic_confirms` drops to 0, so the count measures whether the code ran, not whether the property held. That is the rubric's "count-based assertion that can pass while the property fails", on a path the rubric says needs seeded Tier-0 coverage.
  - **Fix:** add a demonstrated-red twin that confirms empty roots by two reads and must reach `foreign_answers > 0` on the same seeds. To get there, tune the churn so the hazard is reachable: consecutive empty `x` rounds, and holds that can be near zero. Then replace the `atomic_confirms > 0` gate with that twin.

- NEEDS-HUMAN [human] — **A GET or HEAD of an empty object now does a durable write.** `resolve.rs:932-933` → `NamePin::binds` (`:728`) commits a batch that only has preconditions.
  - **redb:** that commit is `begin_write` + `txn.commit()` (`crates/metadata-redb/src/lib.rs:298-325`). redb 4.6 has no shortcut for an empty commit: it writes the header and fsyncs anyway (`redb-4.6.0/src/tree_store/page_store/page_manager.rs:1850-1915`). Measured on a file-backed store on local NVMe, `resolve_named_record` takes **242 µs for an empty object against 28 µs for a non-empty one (about 8.6×)**. It also now waits behind every PUT for redb's single write lock.
  - **TiKV:** the same check runs `get_for_update` on the dirent and inode keys (`crates/metadata-tikv/src/lib.rs:1386-1394`). So a HEAD takes pessimistic locks (locks held until the transaction ends) that writers of that key then wait on. I did not measure this on a live cluster.
  - **Why it matters:** zero-byte objects are common in S3 use. Folder markers such as `photos/` are an example, and clients HEAD them often. `resolve.rs:726` accepts the cost because it is "spent only there".
  - **Root cause:** the `MetadataStore` seam has no atomic multi-key read. The options are a snapshot multi-get on the trait (a seam change at ADR level), making empty roots non-repeatable (a persisted field, which hits the STOP rule), or accepting the cost. That is a fitness-to-purpose call for a human.

- NEEDS-HUMAN [human] — **A flat object that stays bound but is overwritten often now fails reads where the base served them.** The non-empty confirmation (`resolve.rs:935`) cannot tell an overwrite from an id re-issue, so every overwrite inside the window forces a restart.
  - **Probe** (scratch-only test using the suite's `Hooked` wrapper): before every record read, overwrite `bkt/a`'s record in place (version + 1, dirent untouched). HEAD of `bkt/a` then returns `Err("the name's binding kept changing under the read after 4 attempts")` after 8 hook firings. The S3 layer maps that to a 500. The base `committed_inode` served the record it read, which is a version the name really bound.
  - Segmented objects already behaved this way through `MapResolutionUnstable`. For flat objects it is new, and it softens decision 7(h) ("an overwrite met mid-resolve is served").
  - The error text (`resolve.rs:797`) is wrong for this case: the binding never changed, only the record did.
  - This has the same root cause as the bullet above (no atomic pair read), so it is the same decision.

- NEEDS-HUMAN [human] — **Two uncovered paths are named in the docs with no tracking issue.** `docs/design/architecture/06-runtime-view.md:31` and `docs/design/architecture/14-threat-model.md:108` say DELETE and CompleteMultipartUpload still report errors about whatever record sits at the name's id, without checking the name bound it. For example, a DELETE of `bkt/a` racing an id re-issue can return `x`'s typed `UnretirableGeneration`. Unlike the listing (`// deferred: #1244`), these carry no issue number. Under the rubric, only "Deferred — tracked in #N" settles a deferral. Someone needs to file an issue and cite it here, unless this is already one of the held deferred findings.

## Attempted and could not refute

- **Two-read confirmation for non-empty roots** (`resolve.rs:935`). It relies on a non-empty root never coming back at the same id for another object. I checked:
  - chunk ids are a random per-minter epoch plus a sequence (`crates/server/src/lib.rs:516-534`)
  - CopyObject is refused (`crates/server/tests/s3_copy_object_guard.rs`)
  - the staged supersede flip keeps the id (`crates/core/src/staged_publication.rs:1062-1064`)
  - `rename` needs the target name absent (`crates/core/src/metadata/ops.rs:80-96`)

  None of these lets another object's non-empty root come back at the id.
- **The `Gone` arm** (`resolve.rs:942`, which diff-cov lists as never run) answers "no such object" without going back to the name. This would be wrong only if some commit moved a name to a new id and deleted the old record in one step. None does (same paths as above), so not-found always falls at a moment when the name was unbound.
- **PUT error → `Conflict`** (`ops.rs:576-586`). Nothing inside `superseding_leased_batch` commits (`crates/core/src/metadata/retirement.rs:255-337`), so a write with an unknown result can never be reported as a clean `Conflict`. Errors from `binds` itself pass through with `?`.
- **Reviewer verdict.** I found no gate row in `check-gates.json` that the evidence fails to back up. The one overclaim is the DST "not vacuous" text, covered by the first bullet.

Scratch work (the tree copy, build caches, and probe files) was under `$PDCA_SCRATCH/pdca-adversary-1246-work` and was removed afterwards. `$PDCA_TARGET` was not modified.

<!-- pdca:leaf-complete -->
