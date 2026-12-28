# Brief — issue 561 / helpers-commit-instant (close)

> Close brief: the fix is already on `main`. Line numbers: `origin/main @ e343dac`.

- **Slug:** helpers-commit-instant-already-fixed
- **Track:** alpha
- **Defect:** none left. The issue says `write_new_object` and `write_new_object_placed` judge the
  commit's lease check against the time the call started, so an expired lease could never be seen. Both
  now take a clock closure and read it again for the commit: `commit_create(…, now_fn())` in
  `crates/core/src/write.rs:539` onward and `:609` onward.
- **Success criterion:** on `origin/main`, both helpers refuse a create whose lease lapsed by the commit
  instant. Pinned by tests already in the tree: `crates/core/tests/buffered_lease_lapse.rs`, and
  `a_lease_that_lapses_at_the_commit_instant_refuses_the_create` and
  `…_refuses_the_placed_create` in `crates/core/tests/buffered_lease_renewal.rs:758` and `:764`.
- **Repo + branch target:** getwyrd/wyrd @ main (no PR opens from this bundle)
- **Surfaces:** data
- **Difficulty:** low
- **External dependencies:** none
- **Ordering note:** none. A close brief is exempt from the intake cap (INTEGRATION §11).
- **Scope:** close the issue as completed / out of scope: the streaming path, which is #1276.
- **Prior-art check (triage cycles):** `3130b60` ("the buffered helpers evaluate the lease guard at the
  commit instant"), merged in PR #565 on 2026-07-15, is the fix the issue asks for. PR #1273 (#560)
  later added the tests at the exact commit instant.
- **Disposition hint:** likely-close

## STOP discipline

No code ships from this bundle. The decision is the human's, at sign-off.
