## Summary
**User impact:** Uploading a new object could fail, and keep failing, because
of one damaged internal counter. If the counter was missing, out of date or
corrupted, a new object could be given an id that was already taken, so the
upload was refused with a conflict, or every upload failed until someone
repaired the counter by hand. When the counter reached its largest value, a
debug build crashed and a release build quietly handed out id 0, which is the
root.

The allocator no longer trusts the counter. It checks that an id is free
before handing it out, repairs a damaged counter, and always finishes in
bounded time. This is the third part of #687.

Reported in the tracker as #1247.

## What to look at
- Start with the new module `crates/core/src/inode_alloc.rs`. Its module doc
  states the guarantees, and `allocate` is the whole algorithm.
- The old allocator in `crates/server/src/cli/store.rs` is now a thin
  delegate with the same signature.
- To reproduce on the old code: put an object `a`, delete the key
  `meta:next_inode`, then put `b`. `b` answers Conflict. With the fix it
  commits, and both objects read back.
- The new test file is `crates/server/tests/inode_allocator_safety.rs`. It has
  one test per failure mode: absent, stale, outstanding retirement, no
  successor, unparsable, bounded seed, and retry budget.

## Root cause
`alloc_inode` returned whatever `meta:next_inode` said. An absent counter
answered 1, a stale one answered an id below a live or deleted object,
unparsable bytes failed every allocation, and at `u64::MAX` the `id + 1`
overflowed. It also never looked at `retire:bytes:g:<id>:` obligations, so a
re-issued deleted id could collide with the old object's pending retirement.
The startup seed retried a lost compare-and-set with no bound.

## Fix
- **One owner.** `allocate` and `seed_floor` move into
  `crates/core/src/inode_alloc.rs`, so every write of `meta:next_inode` is in
  one place. Core has no runtime, so the caller supplies the clock and the
  wait through `AllocRuntime`, the same shape as `CreateRuntime`.
  `wyrd_server::cli::{alloc_inode, seed_next_inode_floor}` delegate with
  unchanged signatures. The gateway PUT and multipart Complete call core.
- **Free ids only.** The walk starts at the counter and skips any id that has
  an `inode:` record or an outstanding `retire:bytes:g:<id>:` obligation. The
  claim commit pins the exact counter bytes it read and requires the inode key
  to be absent. The obligation range is read before that commit, because a
  store precondition covers one key and not a range.
- **No wrap, no root.** Ids run from 1 to `u64::MAX - 1`. A counter at
  `u64::MAX` means "start again from 1", so one stray `inode:<u64::MAX>`
  record no longer closes the id space (maintainer decision on #687). This
  replaces the old plan, in the comment in `crates/core/src/metadata/ops.rs`,
  to fail closed.
- **Progress is kept in the counter.** A walk that runs long writes the
  counter forward past the occupied ids it passed, so the next allocation does
  not walk them again. No new record kind or key namespace.
- **Damaged counter.** Unparsable bytes are replaced under a compare-and-set
  on the exact bytes, and the replacement is attributed on
  `wyrd.metadata.recovery.audit`. The event is still sent when the commit
  result is unknown or the request is dropped mid-commit.
- **Retry budget.** The 2 s budget is not a deadline: no store call (read or
  commit) starts once it is spent, and a call in flight runs to the backend's
  own deadline.
- **Bounded seed.** `seed_floor` makes at most 8 compare-and-sets, then
  returns `Ok` and leaves the counter to the allocator.
- **Docs and markers.** The allocator paragraph of
  `docs/design/architecture/m4-first-deployment-blueprint.md` is rewritten.
  The old `deferred: getwyrd/wyrd#687` markers are discharged. The one open
  case carries `deferred: #1249`.

**Known limit, on purpose.** After the counter is damaged, a writer that was
handed an id earlier can create and then unlink it between the allocator's
obligation read and its commit. The id is then handed out over a fresh
obligation. No data is lost: the reused object's later retirement answers
Conflict until the custodian drains the old obligation. Closing this needs a
range precondition in the metadata store, tracked in #1249.

## Verification
- **Claim:** An absent, stale, unparsable or `u64::MAX` counter never makes a
  new-key write fail, and never yields an id with durable state keyed by it.
  - **Checked:** `crates/core/src/inode_alloc.rs:202-267` (`allocate`: claim
    commit with counter compare-and-set plus `require_absent(inode_key(id))`),
    `:311-333` (`is_free`: inode read plus obligation scan), `:168-185`
    (`start_of` and `after`: no 0, no `u64::MAX`, wrap to 1).
  - **Test:** `crates/server/tests/inode_allocator_safety.rs`. 17 tests pass
    with the fix. With the production change reverted, 16 fail and 1 passes.
    Legs A and B (`b` answers Conflict), C (a retired id is handed out),
    D (overflow panic) and E (every allocation fails) each fail on the old
    code on a named assertion.
- **Claim:** The startup seed always returns, and reports "left in place" only
  after a re-read confirms it.
  - **Checked:** `crates/core/src/inode_alloc.rs:363-399` (`seed_floor`, 8
    attempts), `:509-523` (`settle`).
  - **Test:** leg F in the same file. On the old code the seed never returns
    within the 20 s test limit.
- **Claim:** No store call starts after the retry budget is spent, and one
  already in flight may finish.
  - **Checked:** `crates/core/src/inode_alloc.rs:269-273` (`spent`, checked
    before every read and commit), `:213`, `:233`, `:317-325`.
  - **Test:** leg G, under paused time. The commit-start case also passes on
    the old code, which checked its budget before each backoff. It stays to
    guard the moved allocator, whose walk and progress writes add commits.
- **Claim:** Counter repairs are always attributed, including when the request
  is dropped mid-commit.
  - **Checked:** `crates/core/src/inode_alloc.rs:455-562` (`DamageWitness`,
    with attribution in `Drop`).
  - **Test:** the two "in flight when ... dropped" tests in
    `inode_allocator_safety.rs`.
- **Claim:** Concurrent writers over a damaged counter, with commit ambiguity,
  never get an occupied id, and every acknowledged object reads back.
  - **Checked:** `crates/dst/tests/concurrency.rs:811-1479` (seeded
    simulation: counter deleted, lowered, or made unparsable while a writer
    is in flight, over a run of 512 or more obligated ids so progress writes
    run on every seed).
  - **Test:** `cargo xtask dst` passes, and the allocator leg passes at 2000
    seeds. This leg is new coverage, so it has no pre-fix run. Instead,
    mutants of the core allocator each fail it on a named assertion: no
    progress compare-and-set, a progress write that skips an id, no
    obligation refusal, and a commit that starts after the budget.
- **Existing tests:** `gateway_lease_expiry.rs` forced a losing PUT by
  occupying `inode:1`, which the allocator now walks past. It now makes the
  store refuse the create commit instead, and its lease assertions are
  unchanged. `s3_http_wire.rs` had a leg that asserted the old collision. That
  PUT now commits, and the test checks that both objects read back. No
  assertion was weakened.

Fixes #1247
