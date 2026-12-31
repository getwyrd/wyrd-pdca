# Build notes: issue 1288 / published-write-answers-success (iteration 5)

Line numbers: "base" is `4e912a7` (the worktree's HEAD), "patched" is the tree with `patch.diff`.

I started from iteration 4's patch, because its reviews found no defect in the approach. To see what the
carry-forward referred to, I read that attempt's patch, notes, gate logs, finding triage and three reviews.

## What changed since iteration 4

| Finding from round 4 | What I did |
|---|---|
| The new warning logged only the error's top line. On the base, the S3 front door logged this failure with every cause under it (`crates/gateway-s3/src/error.rs:145`), so the patch lost a diagnostic. | Fixed. `release_published` now logs `cause_chain` too (patched `crates/core/src/write.rs:489-491`, `:499`), under the field name the front door uses. The test's store error now has two nested causes, and the test requires both in the warning. |
| Prior art could not be confirmed from the review bundle. | Checked again, evidence below. No patch can fix this one: the reviewer's copy has a single commit. |
| The mutants gate (C5) timed out on its unmutated baseline and gave no verdict. | Not a patch defect. The same script passes on this patch, see below. |

The docs diff is unchanged.

I wrote the causes out in five lines in core instead of reusing the front door's `CauseChain`. That type
is private to `gateway-s3`, and core may not depend on a gateway. Sharing it would mean a new public item
in `wyrd-traits` and edits to two more crates.

## The fix

- **New `release_published`** (patched `crates/core/src/write.rs:483`). It runs `release`. If the store
  answers an error, it logs one warning and returns nothing. It has no `Result`, so a caller cannot pass
  the failure on by accident. It carries `// deferred: #1301` (`:492`), the only place where a failed
  removal is reported.
- **Three callers** use it instead of `release(...).await?`: base `write.rs:643` and `:715` (patched
  `:703`, `:776`), and base `crates/server/src/lib.rs:480` (patched `:483`). The buffered PUT, the
  streaming PUT and CopyObject all go through the last one.
- **`release` still answers the store's error** (patched `write.rs:446`), as the brief allows.
- **Comments the patch would have made false**: the module header (`write.rs:22-24`) and the doc of
  `sweep_expired_leases` (`:1085`).
- **Docs:** `05-building-block-view.md:309` and `06-runtime-view.md:36-38`.

Choices:

- **An empty object is skipped.** It leased nothing, so a warning about its entries would be false.
- **A removal that answers `Conflict` is not handled.** The batch has no preconditions, and the store
  contract forbids `Conflict` for such a batch (`crates/metadata-conformance/src/lib.rs:1390`).
- **No seeded DST added.** The patch adds no destructive or concurrent path. It makes the same store
  calls in the same order, minus an empty commit.

## Prior art

- **Merged history:** none of the base's 1447 commits names #1288, nor does any other local ref. Five
  commits on `write.rs` or `server/src/lib.rs` ever changed a release call (`f0cfeea`, `ee431d9`,
  `17cfb91`, `47bd35c`, `f69e011`). Each only adds or rewrites `release(...).await?`, so none tried this
  fix.
- **Closed, unmerged pull requests on GitHub:** 31. All but three are dependency or CI bumps. Of those
  three (#336, #400, #647), only #647 touches these files, and its listed diff changes no release call.
- **Open pull requests:** 11. Two are dependency bumps, which I did not open. None of the other nine
  changes a release call. **The brief's "no open PR touches these files" no longer holds:** #1416 (issue
  1274, already in this base) touches `write.rs`. Of the five files here, six others touch only the two docs.

## The mutants gate

I ran `scripts/mutants-in-diff` unchanged, with its default 300 s test timeout, on a scratch copy with this patch:

    ok  Unmutated baseline in 38s build + 167s test
    8 mutants tested in 5m: 6 caught, 2 unviable

None was missed. The two unviable ones do not compile. In iteration 4 the baseline ran out of its 300 s
while still compiling: its log has no test result at all. `cargo-mutants` copies the tree without `.git`,
which makes `crates/server/build.rs` recompile the server crate at the start of the test phase.

I could not reproduce the stall. The known difference is that this sandbox has no systemd scope, so my
run had no 8G memory limit. That limit is my best guess at the cause, not a finding. If it recurs, setting
`WYRD_VERSION` in the script skips the recompile (measured: baseline 159 s instead of 167 s), and
`MUTANTS_MEMORY_HIGH` raises the limit.

## For the human at sign-off

- **This is a partial fix, as the brief says.** Nothing removes the leftovers until #1301 is done, and in
  a default deployment nothing ever does. The PR text must name #1301, and should name #1314.
- **#1288's symptom can still occur when the publishing commit itself answers "unknown" but landed.**
  Criterion (e) asks for exactly that. It is documented and tested.
- **The write still waits for the removal to answer.** If the store stalls right after the publishing
  commit, the success is delayed until the store gives up, and a client with a shorter timeout sees a
  failure. The base waited just as long. Whether to bound the wait is a design choice I left open. The
  docs state the wait.
- **Two statements in the brief's Scope do not hold with `--gc-expired-pending` on.** GC can delete an
  entry while its object lives, after a repair or evacuation leaves an old copy. A leftover can also cost
  a named fragment, if a GC pass overlaps a move (#1314). The patch's text follows the code. Iteration 4
  established this by reading `crates/custodian/src/gc.rs`, not by a run, and I did not re-check it.

## Refuting the test

`crates/server/tests/published_write_release_fault.rs`: 7 tests, naming no symbol the patch adds.

- **(a) Genuine red? Yes.** From the project's own `engine/scripts/run-verify.sh`, pointed at a scratch
  clone of the base:

      PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix)

  The two (e) tests are green on both sides, as the brief predicts. A red message reads `the object is
  published, and the write answered Fault("simulated store fault", ...)`.

  The new assertion binds as well. With `cause_chain` replaced by a count of the causes, or cut to the
  first cause, 3 of the 7 tests fail.
- **(b) Production path? Yes.** It drives the real `Gateway`, `S3Gateway`, `write_new_object` and
  `write_new_object_placed`. Only the store's answers to the two commits are scripted.
- **(c) Fixture includes the fault? Yes.** The wrapper records each removal commit. The test asserts that
  the faulted one was sent with the expected number of entries, then counts what is left in the ledger.

## Gates

- `cargo xtask ci` through `engine/xtask.sh ci`: exit 0, "all checks passed", on exactly this patch,
  including `cargo fmt --check`, clippy and the docs link audit. A first run failed two checks (the docs
  renderer and the advisory database) only because my sandbox blocked their downloads. The rerun with
  those hosts allowed is the one reported here.
- Commit hooks: `gitleaks` finds nothing in the five changed files, and `typos` is clean.
- No external dependency was missing.
