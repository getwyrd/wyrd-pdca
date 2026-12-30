# Build notes — issue 1274 (iteration 2)

Line numbers: "base" is the worktree's starting commit `7cb030a` (`main` with bundles 1180 and 1181 already
integrated), "patched" is the tree with `patch.diff` applied.

## What was wrong

`lease_and_write` waited out its chunks when a renewal was *refused* (base `crates/core/src/write.rs:504-508`),
but a lease or a renewal that returned an `Err` left through `?` (base `:492`, `:504`) and dropped up to
eight chunks' writes. The doc promised the opposite (base `:466-471`).

## The change

`crates/core/src/write.rs` (patched):

- `:536` and `:551`: both metadata errors now go through `stop_on_fault` (`:565`). It sets a stop flag,
  waits for every chunk in flight whatever each one answers, and returns the metadata error.
- `:281-312`: `write_chunk_fragments_unless` is the old fan-out, except that **each fragment write** reads
  the flag as it begins. `write_chunk_fragments` (`:265`) calls it with a flag that is never set, so the
  streaming path and `write_fragments` behave as before.
- `:484-512`: the doc now lists the three ways the write can stop early, the two exceptions, and what is
  not promised about a D server.

`docs/design/architecture/06-runtime-view.md:24-30` (patched) says the same in section 6.1. The old sentence
about a refusal (base `:22`) now points to it.

`lease_and_write` keeps its signature. A refused renewal and a failing fragment write behave as before.

## The round-1 findings, one by one

| Finding | What I did |
|---|---|
| Stop flag read once per chunk; RS(16,16) started 210 more writes (C5, T4, code review, adversary) | The flag is read per fragment. Tests use RS(20,11), 31 fragments, one more than `try_join_all` polls in one pass. Putting the per-chunk flag back fails with 175 writes begun after the fault. |
| Docs said a refused renewal also starts no further fragment write | Wording fixed, code left alone as advised. Both texts now say that ending *begins* the leased writes not begun yet, and the metadata-error ending does not. `a_refused_renewal_still_writes_out_its_window` pins it. |
| No seeded DST run covers a metadata fault (T5, T4, code review, security review) | New fault leg of property 9 in the existing `crates/dst/tests/network.rs` (patched `:2612-2690`), so the brief's limit of one new test file holds. Details below. |
| T4: prior-art check could not be confirmed | Checked; see "Prior art". |

## The seeded leg

It runs the real gRPC fan-out, the simulated-TiKV metadata model and the real custodian GC. Each seed picks:

- the call that fails: a lease, the first lease taken while a chunk is partly begun, a renewal's read, or a
  renewal's commit;
- the fate of a failed commit: applied, lands after the PUT has answered, or never lands. The error is
  `CommitUnknownResult` with `may_still_commit: true`, as the TiKV adapter reports it;
- whether a D server refuses one of the writes being waited for.

Asserted at every seed: the PUT answers exactly the metadata error; no write is called for after the fault;
every call has answered on return, except in the refused write's own chunk; nothing is published; GC then
reclaims what was left; an object published earlier survives byte for byte.

A second test runs 64 fixed seeds and fails if any of these is never reached: each kind of failed call with
writes open, a partly begun chunk, a refused write beside other open ones, GC reclaiming mid-wait.

Two things I got wrong on the way, in case the design looks odd:

- Failing the *n*th lease met a partly begun chunk in about 1 of 64 seeds. The leg now fails the first lease
  that does meet one, which 7 of the 64 fixed seeds reached when I measured it.
- Making the client yield for the ordinary RS(6,3) chunks reordered the D servers' queues until the leases
  lapsed before the fault. Only the 31-fragment chunks yield.

## Ruled out

- **Setting the flag on a refused renewal too.** The brief wants that path unchanged, and round 1 found it
  breaks three existing tests.
- **Making a skipped write return an error.** `try_join_all` would then end the chunk and drop its open
  calls, which is the bug being fixed. A skipped write therefore returns `Ok`, and the function's doc says
  that `Ok` from a stopped chunk does not mean it was written. `stop_on_fault` discards those results.
- **A drain with no flag.** Shorter by the flag and its check (about 10 lines), but it begins chunks that
  were leased and not started, against (d).

## Refute your own test

**(a) Genuine red? Yes.** Each row is `write.rs` changed and the tests rerun:

| `write.rs` | `buffered_metadata_fault_drains.rs` | DST fault leg |
|---|---|---|
| original | 2 of 6 fail: 8 writes begun, 1 answered | both tests fail |
| flag per chunk (round 1) | 2 of 6 fail: 175 writes begun after the fault | both fail |
| wait stops at the first failed write | 1 of 6 fails: other chunks' writes dropped | both fail |
| wait with no stop flag | 3 of 6 fail: 7 writes begun after the fault with 1 fragment per chunk, 175 with 31 | not run |

`a_failed_metadata_call_begins_no_leased_chunk`, the two (e) tests and the no-fault control pass on the
original code. They guard the change; they do not reproduce the bug.

**(b) Production path? Yes.** The core tests call `write::lease_and_write`, the DST leg calls
`write::write_new_object`. Only the stores around them are test doubles.

**(c) Fixture includes the fault? Yes.** The core tests assert that all seven other chunks of the window
had writes open when the metadata call failed, and, in (c), that other chunks' writes were open when the
fragment write failed. The DST sweep fails if its seeds do not reach those states.

## Checks run

- `engine/xtask.sh ci` on the final tree: "all checks passed", exit 0. It covers fmt, clippy, the tests,
  DST at 50 seeds, deny, conformance, typos and docs.
- The seeded fault test over 6,000 seeds: green.
- For single tests I used `cargo test` under `timeout`, because xtask has no single-test command and the
  brief names the plain cargo runner. DST runs used the flags xtask sets.
- `patch.diff` applies to a clean copy of the base and gives exactly the tested tree.
- Not run: the `host-tikv` compile gate. The patch touches no feature-gated code.

## Prior art

`gh` has no credentials in this sandbox, so I used git history and GitHub's public search API:

- The latest changes to `write.rs` are `9607256` (#560, PR #1273) and `9784722` (#1276, streaming only).
- Searching for 1274 finds the open issue and three unrelated closed PRs (#908, #918, #931).
- Searching PRs for `lease_and_write` finds only #1273, merged.

I did not list every open PR by the files it touches, so an open PR that edits these files without
mentioning either term would not show up here.

## For sign-off

- After a metadata error, a chunk that was leased but never begun keeps its `pending:` entry, and GC does not
  retire an entry whose chunk has no fragment (#1301). That is existing behaviour and the brief puts leftover
  leases out of scope. The DST leg allows for exactly that case.
- The gateway's `put_object` doc (`crates/server/src/lib.rs:304-306`) still says a lost lease "waits out the
  writes already in flight". It is slightly loose, since leased chunks not yet begun are written too. The
  brief names two documents, so I left it.
