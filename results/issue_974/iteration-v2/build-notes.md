# Build notes: issue 974, iteration 2

Line numbers are on the target branch, `getwyrd/wyrd` main at `40298bb`, unless marked "patched".

## What changed

`crates/core/src/multipart/stage.rs`

- after `:327`, `StageRequest::check`: a new entry refuses `max_part_chunks == 0` with
  `Stop::InvalidRequest { reason: "max_part_chunks is 0, so no chunk of a body could ever be staged" }`.
  `reserve_slot` and `stage_part` both run this check first, so one entry covers both.
- `:289-292`, doc of the `max_part_chunks` field: "At least 1", as the other fields say.
- `:1483-1492`, doc of `stage_part`: the zero `max_part_chunks` joins the list of refused requests. The
  promise about a session that leaves `Open` moves to its own section and now says:
  - a move staging **observes** is `NoSuchUpload`, with the `WriteEffectUnknown` exception kept;
  - staging reads the session only when an intent or a renewal is not found landed by the first reads
    after it;
  - so an Abort it does not observe can still end `Staged`, with fragments written after the Abort;
  - what was staged stays for the reaper in both cases.
- `:2417-2418`, the comment at the adoption: it now says this holds only on this path, what the other
  adoption paths do, and why that is safe.

`crates/core/tests/multipart_stage_zero_chunk_bound.rs` (new, the only file added under `tests/`): a
counting store, chunk store and body. A bound of 0 is refused by both entry points with every counter at
0. A bound of 1 still works, and there the counters move, which shows that they count.

`crates/core/tests/multipart_upload_part_stage.rs` (after `:4142`): `e_prime_3` and `e_prime_4`, with one
shared helper. The hook `[ReleaseHeld, Abort]` fires after the first entry read (ends `Staged`, fragments
written) or after the slot read (ends `NoSuchUpload`, no fragment). The helper checks in both that the
owned entry is durable when the call returns.

## The carry-forward finding

The previous doc said that nothing looks at the session after the last chunk. That was wrong: with a body
that is an exact multiple of `chunk_size`, `run` stages the last full chunk (`:2131`) and then waits for
the body's end through `renewing` (`:2101-2113`), where a renewal can fall due, observe the Abort and end
the call `NoSuchUpload`. The doc now says there is no **unconditional** last check, and that a renewal can
observe the Abort until the call returns, "the wait for the body's end after the last chunk included".

No test pins that exact schedule. It rests on reading the code. The existing
`r4_a_renewal_after_the_session_left_open_resurrects_nothing` (`:5714`) drives the same branch of
`renewing` during a body read, but before any chunk is staged. I did not add a third test, because the
brief asks for two.

I built from the brief alone and did not open `iteration-v1/`.

## Ruled out

- **Reading the session again before adopting.** The brief decided against it. It would change behaviour
  and only narrow the window, since an Abort can land right after that read too.
- **The renewal comment at `:1765`.** Left alone, as the brief allows: it sits inside the branch where the
  session was read as moved, so it is true there, and it promises nothing about fragments.
- **The living architecture doc.** No port, API operation, RPC, CLI flag or persisted field changes. The
  shipped gateway passes `MAX_PART_CHUNKS`, so no deployed request can hit the new refusal.

## Red to green

All runs used the project's runners.

- `engine/scripts/run-verify.sh` on this `patch.diff`: PASS. With the fix, 4 of 4 pass. With production
  reverted, 4 run and 2 fail. The sandbox does not let me write `../wyrd-verify`, so I pointed the script
  at a scratch clone with its own `WYRD_REPO`, `WYRD_VERIFY` and `WYRD_VERIFY_BASE` overrides.
- `engine/xtask.sh ci` on the final tree: "all checks passed", exit 0. An earlier run failed on a borrow
  error in my new test, which I fixed.
- `cargo fmt --check`, `typos` and `gitleaks` are clean on the three files. I ran gitleaks directly, not
  through the pre-commit hook.

## Refuting my own tests

- **(a) Genuine red? Yes.** With the fix reverted, `stage_part` returns
  `Ok(Staged(.. chunks: [], chunk_bound_exceeded: true ..))` with a slot written, which is the brief's
  repro, and `reserve_slot` returns `Ok(Reserved ..)`. Both are assertion failures, not build errors.
  The two pinning tests are green on the unpatched code, as the brief says they must be, so I mutated the
  code instead:
  - the slot-read adoption made to look at the session: only `e_prime_3` fails (`Refused(NoSuchUpload)`);
  - the last adoption made to ignore the move: `e_prime_4` fails (`Staged`), and so does the existing
    `e_a_held_intent_landing_before_the_session_moves_is_adopted`.
- **(b) Production path? Yes.** The tests call the real `stage_part` and `reserve_slot`. The metadata
  store is the real in-memory redb behind a counting or scripted wrapper. The chunk store is a fake, as
  in the existing suite.
- **(c) Fixture includes the fault? Yes.** The request really carries `max_part_chunks: 0`. In the
  pinning tests a real `abort_session` fences the session, and the helper checks that the held intent was
  released, its entry is durable and the session is `Aborting`.

## External dependencies

None needed beyond the brief.
