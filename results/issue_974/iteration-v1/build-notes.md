# Build notes: issue 974

Line numbers marked *base* are on `main` at 40298bb; *patched* means after the patch.

## What changed

**(a) `max_part_chunks = 0` is refused** (`crates/core/src/multipart/stage.rs`)
- New row in `StageRequest::check` (base `:328`, patched `:328-331`), giving `Stop::InvalidRequest`
  with a reason that starts "max_part_chunks is 0". Both `reserve_slot` and `stage_part` run this
  check first, before any read, so one row covers both.
- Field doc (base `:289-292`) now says "At least 1"; the refused-request list in the `stage_part`
  doc (base `:1483-1485`) gains the zero.

**(b) Wording only, no behaviour change**
- Comment at base `:2417-2418`: says the refusal belongs to that path only, that an intent answered
  `Committed` or found by the entry or slot read is adopted without a look at the session, and why
  that is safe. A short pointer to it sits at the entry-read adoption (base `:2371`).
- `stage_part` doc (base `:1489-1492`): only a move staging **observes** is `NoSuchUpload` (the
  unsettled-write exception stays), an unobserved Abort can still end `Staged`, and what was staged
  stays for the reaper.
- Two tests in `crates/core/tests/multipart_upload_part_stage.rs`, sharing one helper (patched
  `:4148`): `e_prime_3_…` (`:4185`, landing and Abort after the entry read: `Staged`, all six
  fragments stored) and `e_prime_4_…` (`:4208`, after the slot read: `NoSuchUpload`, no fragment).
  The helper checks in both that the owned entry is durable, the session is `Aborting`, and the
  intent was sent once with an unknown outcome.

## Considered and left alone

- **Reading the session again before adopting.** Ruled out in the brief: the ordinary `Committed`
  path does not either, and it would only narrow the window.
- **Renewal comment (base `:1765`).** Not wrong in the same way: it sits inside `if let Some(moved)`,
  so it speaks only of the path that read the session as moved, and it promises nothing about
  fragments.
- **Architecture doc** (`05-building-block-view.md:272`): makes neither false promise, and no port,
  RPC, flag or persisted field changes, so it is not edited.

## Evidence

- Red: with `stage.rs` reverted to base, `stage_part_refuses_…` fails on
  `Ok(Staged(.. chunks: [], chunk_bound_exceeded: true ..))` and `reserve_slot_refuses_…` on
  `Ok(Reserved ..)`. The bound-of-1 test passes, as do all 91 tests of
  `multipart_upload_part_stage.rs`, E′3 and E′4 included (as the brief expects for (b)).
- Green: `engine/xtask.sh ci` on the final tree: "xtask ci: all checks passed", exit 0. An earlier
  run also passed, but a doc-wording edit landed while it ran, so it was repeated.
- `cargo fmt --all --check` and `typos` are clean. The gitleaks pre-commit hook was not run here.
- `cargo xtask` has no single-test command, so the red leg and quick checks used
  `timeout … cargo test -p wyrd-core --test …`, time-limited. The full gate is the real runner.
- A few small working files (edit scripts, a copy of `stage.rs`, two gate logs) are left in
  `$PDCA_SCRATCH`; the removal command was refused.

## Refuting the test

- **(a) Genuine red? Yes.** Production file reverted and re-run: 2 of 3 fail, on the defect itself
  and not on a build error.
- **(b) Production path? Yes.** The tests call the real `stage_part` and `reserve_slot` over a real
  in-memory `RedbMetadataStore`; the session comes from the real `create_session`. Only the
  chunk store, the clock and the logging wrapper are test code. E′3 and E′4 run a real
  `abort_session`.
- **(c) Fixture includes the fault? Yes.** The request has the zero bound over an `Open` session
  that would otherwise stage. The log of store calls, fragment writes and body polls must be empty,
  and the bound-of-1 test shows the same log does record each of those kinds. In E′3 and E′4 the
  held intent really lands and the Abort really fences.

External dependencies: none beyond the brief.
