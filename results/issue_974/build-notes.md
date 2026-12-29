# Build notes: issue 974, zero `max_part_chunks` and the adopt wording

Line numbers are on the target branch, `origin/main` at `40298bb`, unless marked "patched".

## What changed

| Where | Change |
|---|---|
| `crates/core/src/multipart/stage.rs:305-343` (`StageRequest::check`) | New row: `max_part_chunks == 0` is `Stop::InvalidRequest`, reason `"max_part_chunks is 0, so no chunk could ever be staged"`. Both entry points already run this check before their first read (`reserve_slot`, and `stage_part` before `read_session`). |
| `stage.rs:289-292` (field doc) | The field now says "At least 1", as the other fields with a lower limit do. |
| `stage.rs:1483-1492` (public doc of `stage_part`) | The refused list gains the zero. The false promise is replaced; see below. |
| `stage.rs:2417-2418` (comment in `intent`) | Says that only this path refuses a batch that landed, what the others do, and why that is safe. |
| `crates/core/tests/multipart_stage_zero_chunk_bound.rs` (new) | Three tests for criterion (a). |
| `crates/core/tests/multipart_upload_part_stage.rs`, after E′2 (`:4123`) | E′3 and E′4 for criterion (b), one shared helper, and one line in the module header (`:26`). |

Behaviour changes only in the request check. As Plan decided, nothing about what is written after an
Abort changed.

## Iteration 1's finding

It said "nothing looks after the last chunk" was too strong: when the body is an exact multiple of
the chunk size, a renewal beside the read that finds the end of the body can still see the Abort.
The doc now says that a renewal can run until staging returns, that none has to follow the last
intent, and that staging makes no last check of its own before it answers.

## Iteration 2's finding (prior art)

The reviewer's copy had one synthetic commit and no remote, so it could not check this. I searched
the worktree's real history and the public GitHub API on 2026-12-29:

- **Merged history of `stage.rs`** (`git log origin/main -- crates/core/src/multipart/stage.rs`), 9
  commits: `6a85eaa` `666b8f6` `16c8d9e` `a110f57` `5e8aa24` `73891a5` `72000a9` `6a886cb` `d454a29`.
  Only `6a85eaa` (#932) and `16c8d9e` (#933) touched `check`. `6a85eaa` wrote the comment, and the
  comment's text has not been edited since.
- **Issues and PRs that mention 974**: only 974 itself, plus #211 and #1364, which are unrelated.
- **PRs that mention `stage.rs`**: #942, #965, #1041, #1051, #1144, #1293, #1316. All are merged, and
  none adds this check.
- **PRs closed without merging**: 11 since `stage.rs` was added on 2026-10-23, all dependency or CI
  bumps. The only one ever that mentions "multipart" is #647 (segmented chunk maps).
- **Open PRs**: #1399 and #1400, both dependency bumps.

So there is no duplicate and no rejected attempt. This was a text search plus file history; I did not
read the diff of every PR.

## Evidence

- **Red**, with `stage.rs` at the base and the new test kept: `stage_part` answered `Ok(Staged(…))`
  with `chunk_bound_exceeded: true`, and `reserve_slot` answered `Ok(Reserved { index: 0 })`. Two of
  three tests failed. The third (`max_part_chunks = 1`) passes before and after, by design.
- **Green** with the fix: 3 of 3, and 91 of 91 in `multipart_upload_part_stage`.
- **E′3 and E′4 are green before and after**, as the brief says. To show that each one binds its own
  path, I made two temporary changes to `stage.rs`:
  - ignoring the refusal where the session was found moved: only E′4 failed;
  - adding a session read before the adoption the slot read leads to: only E′3 failed.
- **Whole gate**, `engine/xtask.sh ci` on the final tree: exit 0, "all checks passed", 3877 tests passed and 0 failed.
  In this sandbox `cargo deny` ran offline, against the advisory database already on this machine.
  A first run failed on clippy's `result_large_err` in the new test only. The error is now boxed, as
  `refused_value_outcomes.rs` does it.

I ran the red and green legs with the `cargo test -p wyrd-core --test …` command that
`engine/scripts/run-verify.sh` issues, under `timeout`. I did not run the script itself, because it
resets the shared `wyrd-verify` worktree, which is outside my roots. Check will run it.

## Refuting my own test

- **(a) Genuine red? Yes.** See above: reverted and re-run, on the final version of the test.
- **(b) Production path? Yes.** The tests call the public `stage_part` and `reserve_slot`. The new
  file runs them over real in-memory redb, with a session made by the real `create_session`; its
  wrapper only counts calls and forwards them. The `max_part_chunks = 1` test shows that the counters
  count.
- **(c) Fixture includes the fault? Yes.** The session is `Open` and every other field is valid, so
  the base really does go on to reserve and stage. In E′3 and E′4 the held batch is released to the
  real store and must land, a real `abort_session` must fence the session, and the test then checks
  that the entry is durable and the session is `Aborting`.

## Ruled out

- **Another session read before adopting.** Plan ruled it out: it only narrows the window, since the
  ordinary `Committed` path does not look again either.
- **Adding the zero to `h_an_invalid_request_writes_nothing`.** The new file covers it and also counts
  reads, which that test does not.

## Left alone, for you to judge

- `stage.rs:1765`, the renewal path's comment, is correct as it stands: it covers only the case where
  the session was found moved.
- The module doc at `stage.rs:171-174` says that the reserve, the intent and the renewal "adopt the
  batch if it is there" after seeing the session move. For an intent under a session no longer `Open`
  that means recognised as landed, then refused. It is loose wording outside the brief's two places,
  so I did not change it.
