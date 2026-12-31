# Build notes: issue 1288 / published-write-answers-success (iteration 4)

Line numbers: "base" is `4e912a7` (the worktree's HEAD), "patched" is the tree with `patch.diff`.

I started from iteration 3's `patch.diff`, since the carry-forward rejects one comment and not the
approach. From that attempt I read only the patch, the test and `build-notes.md`, not the review files or
`deferred-findings.json`.

## What changed since iteration 3

Only comments in `crates/core/src/write.rs`. No code changed, and the test is byte-identical.

| Where (patched) | What I did |
|---|---|
| `:1078-1082`, doc of `sweep_expired_leases` (base `:1022-1026`) | The finding. It said the module "has no `tracing` seam", which this patch makes false. It now speaks of the sweep only: it reports through its result, and "This sweep logs nothing". I checked that the functions it calls log nothing either. |
| `:24`, module header (base `:23`) | It said the sweep deletes the entries "of both" leftovers. The patch adds a third (a step 4 that answers an error), so it now says "of all three". |

I then searched `crates/`, `docs/design/architecture/` and `AGENTS.md` for other text the patch could make
false: claims about `tracing` or logging, about the release step, and about a crash between the two
commits. I found none.

## The fix

- **New `release_published`** (`crates/core/src/write.rs:482`, patched). It runs `release`, and if the
  store answers an error it logs one warning and returns nothing. It has no `Result`, so a caller cannot
  pass the failure on by accident. It carries `// deferred: #1301` (`:488`), the only place where a failed
  removal is reported.
- **Three callers** use it in place of `release(...).await?`: base `write.rs:643` and `:715` (patched
  `:698`, `:771`), and base `crates/server/src/lib.rs:480` (patched `:483`). The buffered PUT, the
  streaming PUT and CopyObject all go through the last one.
- **`release` still answers the store's error** (`write.rs:446`), as the brief allows.
- **Docs:** `05-building-block-view.md:309` and `06-runtime-view.md:36-38`.

Choices:

- **One helper, not three `if let Err` blocks.** Each block would be about 12 lines and need its own copy
  of the text about the leftovers, which is the text that was wrong in iteration 1.
- **An empty object is skipped.** It leased nothing, so a warning about its entries would be false.
- **A removal that answers `Conflict` is not handled, because it cannot happen.** The batch has no
  preconditions, and no backend may answer `Conflict` to such a batch. The conformance suite pins that
  (`crates/metadata-conformance/src/lib.rs:1390`).
- **No seeded DST added.** The patch adds no destructive or concurrent path. It makes the same store calls
  in the same order, minus an empty commit.

## Prior art

No commit in the base (1447) names #1288. Iteration 3 also went through closed and open pull requests on
GitHub and found nothing about #1288. I did not repeat that part.

## For the human at sign-off

- **This is a partial fix, as the brief says.** Nothing removes the leftovers until #1301 is done, and in
  a default deployment nothing ever does. The PR text must name #1301, and should name #1314.
- **#1288's symptom can still occur when the publishing commit itself answers "unknown" but landed.**
  Criterion (e) asks for exactly that. It is documented and tested.
- **The write still waits for the removal to answer.** If the store stalls right after the publishing
  commit, the success is delayed until the store gives up, and a client with a shorter timeout sees a
  failure. A shorter limit or a detached removal is a design choice, because `core::write` is
  runtime-agnostic. The docs state the wait.
- **Two statements in the brief's Scope do not hold with `--gc-expired-pending` on.** GC can delete an
  entry while its object lives (`crates/custodian/src/gc.rs:680-682`, after a repair or evacuation leaves
  an old copy). A leftover can also cost a named fragment, if a GC pass overlaps a move (`gc.rs:986-990`,
  `deferred: #1314`). The patch's text follows the code. I checked it by reading, not by a run.

## Refuting the test

`crates/server/tests/published_write_release_fault.rs`: 7 tests, naming no symbol the patch adds.

- **(a) Genuine red? Yes.** From the project's own `engine/scripts/run-verify.sh`, pointed at a scratch
  clone of the base by its documented overrides:

      PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix)

  The two (e) tests are green on both sides, as the brief predicts. The red messages read `the object is
  published, and the write answered "simulated store fault"`.

  I also reverted each of the three call sites alone, through the same script. Each one turns the test
  red: the two in core fail the whole-write test, the gateway's fails four tests. Iteration 3 ran six more
  mutants on the same code and test, all caught. I did not repeat those.
- **(b) Production path? Yes.** It drives the real `Gateway`, `S3Gateway`, `write_new_object` and
  `write_new_object_placed`. Only the store's answers to the two commits are scripted.
- **(c) Fixture includes the fault? Yes.** The wrapper records each removal commit, and the test asserts
  that the faulted one was sent with the expected number of entries, then counts what is left in the ledger.

## Gates

- `cargo xtask ci` through `engine/xtask.sh ci`: exit 0, "all checks passed", on exactly this patch. That
  includes `cargo fmt --check` and clippy.
- Commit hooks: `gitleaks` finds nothing in the five changed files, and `typos` is clean.
- No external dependency was missing.
