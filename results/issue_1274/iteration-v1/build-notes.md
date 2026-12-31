# Build notes: issue 1274

## Change (line numbers are the patched tree; pre-fix lines in brackets)

- `crates/core/src/write.rs:494-545` [`:472-511`], `lease_and_write`: an `Err` from
  `leases.lease` (`:509` [`:492`]) or `leases.renew_if_due` (`:537` [`:504`]) no longer returns
  through `?`. Both break to one exit that polls `writing` until it is empty, ignores the chunks'
  results, and returns the metadata error (`:540-544`). The signature is unchanged.
- The refused-renewal wait and the immediate return of a failing fragment write are unchanged.
- The function's doc [`:466-471`] and `docs/design/architecture/06-runtime-view.md` section 6.1 (a
  new paragraph after "Steps 1-2") state the new contract, both exceptions, and that a write
  which was dropped, or which timed out or lost its transport, may still land.
- New test: `crates/core/tests/buffered_metadata_fault_drains.rs`.

## A decision to look at: the `faulted` flag (`write.rs:499`, `:512-518`, `:542`)

`FuturesUnordered` does not poll a chunk when it is pushed. At a fault, some leased chunks may
therefore not have made a call yet: chunks 1-3 when the lease of chunk 4 fails, or chunks 2-8 when
the store answers chunk 1 on its first poll. A plain drain would *start* those writes after the
fault, which breaks criterion (d) and uploads up to eight chunks of garbage during a metadata
outage. The flag makes such a chunk finish without a call.
It is an atomic, not a `Cell`, so the future stays `Send` for the gateway. It is a local, not a
global, so ADR-0035 does not apply.

The refused-renewal wait still starts such chunks. The brief says that path is unchanged, and
`buffered_lease_renewal.rs` asserts that every leased chunk is written there.

## Ruled out

- Plain drain, no flag (about 8 lines fewer): fails (d), shown by the mutation run below.
- Waiting for a failed chunk's own other fragments: out of scope in the brief.

## Refute your own test

- **(a) Genuine red? Yes.** With `write.rs` reverted to HEAD, 2 of 5 tests fail:
  `a_metadata_fault_waits_for_every_write_in_flight` (8 writes started, 1 answered) and
  `a_write_failing_in_the_wait_neither_ends_it_nor_replaces_the_error`. The other three pass
  before the fix by design. They guard the change (criteria (d) and (e)).
  Mutations of the fix: removing the flag's `store` fails
  `a_chunk_not_yet_begun_is_not_begun_after_the_fault`; making the drain stop at a failed write
  fails `a_write_failing_in_the_wait_...`.
- **(b) Production path? Yes.** The tests call `write::lease_and_write` and `write::plan_write`.
  Only the two stores behind the trait seams are test code, and the metadata one wraps real redb.
- **(c) Fixture includes the fault? Yes.** The metadata store returns `Err` from the renewal's
  read, the renewal's commit, or a chunk's lease, with writes that are really pending in between.
  Each case runs with one fragment per chunk and with RS(2,1).

## Runs

- `engine/xtask.sh ci` on the final source: "all checks passed", exit 0.
- The red, green and mutation runs used `cargo test -p wyrd-core --test
  buffered_metadata_fault_drains` under `timeout`, not a project wrapper: `cargo xtask` has no
  single-test entry, and `run-verify.sh` needs a bundle patch and the `wyrd-verify` worktree,
  which Do may not write. C4-verify repeats red/green in Check.
- `cargo fmt --all --check` is clean, and gitleaks (the commit hook) was run on the three files.

No external dependency was missing.
