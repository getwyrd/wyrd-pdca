# Build notes: issue 1288 / published-write-answers-success (iteration 6)

Line numbers: "base" is `4e912a7` (the worktree's HEAD), "patched" is the tree with `patch.diff`.

I started from iteration 5's patch. Its reviews found no defect in the approach, only one stale comment.
To see what the carry-forward referred to, I read that attempt's patch, notes and reviews.

## What changed since iteration 5

Only two texts. No line of code and no line of the test differs from iteration 5.

| Text | Change |
|---|---|
| Doc of `stream_write_data`, base `crates/core/src/write.rs:912`: told the caller to drive phase 4 with `release`. **This is the carry-forward finding.** | It now says: once the commit has answered `Committed`, phase 4 with `release_published` (patched `:972-975`). |
| `docs/design/architecture/diagrams/write-path-sequence.mermaid:22`: "Crash 3→4 → custodian sweep". The round 5 adversary mentioned it, but not as a finding. | It now says that after a crash between 3 and 4, or an error in 4, the file exists and its ledger entries may stay. Section 6.1 points to this diagram, and this patch's own text there says that by default nothing removes such an entry. |

Rounds 3 and 5 each found one more comment that the patch had made false. So I searched every `.rs`, `.md`
and `.mermaid` file for the release step, the pending ledger, "phase 4" and errors after the commit. Beyond
these two I found nothing that needs changing. The closest ones, which still hold: `crates/server/src/cli.rs:97`
(speaks only of a release that happened), `crates/core/src/metadata/pending.rs:16`,
`crates/core/src/metadata/ops.rs:34`, and `docs/design/architecture/05-building-block-view.md:92`.

## The fix

- **New `release_published`** (patched `crates/core/src/write.rs:483`). It runs `release`. If the store
  answers an error, it logs one warning and returns nothing. It has no `Result`, so a caller cannot pass
  the failure on by accident. It carries `// deferred: #1301` (`:492`), the only place where a failed
  removal is reported.
- **Three callers** use it instead of `release(...).await?`: base `write.rs:643` and `:715` (patched
  `:703`, `:776`), and base `crates/server/src/lib.rs:480` (patched `:483`). The buffered PUT, the
  streaming PUT and CopyObject all go through the last one.
- **`release` still answers the store's error** (patched `write.rs:446`), as the brief allows.
- **Docs:** `05-building-block-view.md:309`, `06-runtime-view.md:36-38` and the diagram above.

Choices, unchanged since earlier rounds:

- **An empty object is skipped.** It leased nothing, so a warning about its entries would be false.
- **A removal that answers `Conflict` is not handled.** The batch has no preconditions, and the store
  contract forbids `Conflict` for such a batch (`crates/metadata-conformance/src/lib.rs:1390`).
- **The causes are written out in core** instead of reusing the front door's `CauseChain`. That type is
  private to `gateway-s3`, and core may not depend on a gateway.
- **No seeded DST added.** The patch adds no destructive or concurrent path. It makes the same store
  calls in the same order, minus an empty commit.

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
  a named fragment, if a GC pass overlaps a move (#1314). The patch's text follows the code. This round I
  read the code again (`crates/custodian/src/gc.rs:674-684`, `:847-1032`, `:1408-1423`) and it agrees; no
  run shows it.
- **Not changed, not part of this issue:** the sentence I edited in the doc of `stream_write_data` still
  names `commit_overwrite`. A caller that found the object by name should use `commit_named_overwrite`, as
  the doc of `commit_overwrite` says. The base has the same wording.

## Prior art

- **Checked this round:** no commit in this base names #1288, and no pull request on GitHub, open or closed,
  names it or `release_published`. #1288, #1301 and #1314 are open. The same number of pull requests is
  open as in round 5 (11).
- **From iteration 5, not repeated:** the path-by-path check of the history, of all 31 closed and unmerged
  pull requests, and of the open ones. The round 5 reviewer confirmed the first two.
- **The brief's "no open PR touches these files" no longer holds.** #1416 (issue 1274, already in this base)
  touches `write.rs`.

## Refuting the test

`crates/server/tests/published_write_release_fault.rs`: 7 tests, naming no symbol the patch adds.

- **(a) Genuine red? Yes.** From the project's own `engine/scripts/run-verify.sh`, run this round on a
  scratch clone of the base:

      PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix)

  The two (e) tests are green on both sides, as the brief predicts. All five red ones fail because the
  write answered the injected error (the copy, over the wire: a 500) although its object is there.
- **(b) Production path? Yes.** It drives the real `Gateway`, `S3Gateway`, `write_new_object` and
  `write_new_object_placed`. Only the store's answers to the two commits are scripted.
- **(c) Fixture includes the fault? Yes.** The wrapper records each removal commit. The test asserts that
  the faulted one was sent with the expected number of entries, then counts what is left in the ledger.

## Gates

- **`cargo xtask ci`** through `engine/xtask.sh ci`: "all checks passed", on exactly this patch. That
  includes `cargo fmt --check`, clippy, the docs lint and the docs link audit. Nothing in it parses the
  diagram's Mermaid syntax, and I did not render it. The new text is still one
  `Note` line, without a `;` or `#`, which Mermaid would read as syntax.
- **Commit hooks:** `gitleaks` finds nothing in the six changed files, and `typos` is clean.
- **Not run this round:** the mutants gate and the TiKV clippy gate. In iteration 5 the
  TiKV gate passed on the same code, and the builder's own run of the mutants script had 6 caught, 2
  unviable and 0 missed; the harness's mutants row was still pending then. The mutants gate
  failed in round 4 when its unmutated baseline ran out of time. That was never reproduced, so it could
  happen again.
- No external dependency was missing.
