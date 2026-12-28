# Build notes: issue 1276, streaming PUT late-renewal check (iteration 2)

Built on worktree HEAD `eca8b98` (`e343dac` plus the folded #1191). The patch also applies to plain
`e343dac` (`git apply --cached --check`). Line numbers are **base** lines unless marked "new".

## What changed since iteration 1

The production code is the same as in iteration 1. The two carry-forward findings were a test gap and
a wrong comment:

1. **The partial-last-chunk call site had no late-renewal test.** `stream_late_renewal.rs` now runs
   both legs over two bodies: `AAAABBBBCCCC` (call site `write.rs:884`) and `AAAABB` (call site
   `write.rs:895`). I applied the reported mutant (`let t = now_fn();` and `move || t`, at the tail
   only). It now fails, and only on the new test
   `a_renewal_at_a_partial_last_chunk_that_lands_at_the_deadline_publishes_nothing`.
2. **"Sixteen" leases was wrong.** I printed the key count of every applied renewal in both fixed-seed
   sweeps: 24 in all 36 buffered renewals, 9 in all 44 streaming ones. The comment on
   `streaming_brink_run` (`crates/dst/tests/network.rs`, new) now says the buffered PUT holds the
   leases of all `PACED_CHUNKS`, by the constant's name. The print was temporary and is not in the patch.

I read `iteration-v1/patch.diff` and its build notes, which the brief points to. I did not work on the
two deferred findings; the brief leaves those to the human.

## The change

- `crates/core/src/write.rs:792-806`, `lease_write_chunk`: takes `now_fn` instead of a reading. It
  reads the clock once as the chunk arrives, then hands the same closure to `renew_if_due` as the
  second reading, where it used to pass `|| now_millis`. This mirrors the peer, `lease_and_write`
  (`write.rs:505`). The rule itself (`renew_if_due`, `:720-753`) is untouched and no guard was added.
- `write.rs:884, 895`: the two call sites pass `&mut now_fn`. The public signature of
  `stream_write_data` is unchanged.
- Text in `write.rs`: module doc `:19-20`, `InFlightLeases` doc `:679-681`, the "does not yet" comment
  `:802-805` (removed), `lease_write_chunk` doc `:784-788`, `stream_write_data` doc `:845-850`,
  `WriteError::LeaseLapsed` doc `:1038-1045`. The error's `Display` text is unchanged.
- `crates/server/src/lib.rs:691-693`: the gateway's comment on the clock also mentions the reading
  after a renewal. Comment only.
- `docs/design/architecture/06-runtime-view.md:22`: both "buffered only" statements now cover every
  PUT path. It also says the streaming PUT answers `WriteError::LeaseLapsed`, not a conflict.
- `crates/core/tests/stream_lease_renewal.rs:52-61, 138-143`: the two read-counting clocks now move
  when the source yields a piece. Instants and assertions are unchanged. `stream_lease_lapse.rs`
  passes unmodified.
- `crates/dst/tests/network.rs:1728` (`paced_put`): takes a `Path` (buffered or streaming). A
  streaming brink leg and its outcome sweep are added after `:2119`.

The chunk is still leased from its arrival instant, not from the reading after the renewal. That gives
it the shorter expiry, which is the conservative side, and leaves the healthy path as it was.

## Red and green

| Test | `write.rs` reverted to base | tail-only mutant | with fix |
|---|---|---|---|
| core, whole chunks, lands at the deadline | FAILED: commit `Committed`, object published | ok | ok |
| core, partial last chunk, lands at the deadline | FAILED, same | **FAILED**, same | ok |
| core, both bodies, lands 1 ms earlier (controls) | ok | ok | ok |
| DST `a_streaming_renewal_racing_gc_...` (50 seeds) | FAILED: "published after a renewal that landed at or past its deadline" | not run | ok |
| DST `the_streaming_brink_leg_reaches_every_outcome_of_the_race` | FAILED, same assertion, `(at, deadline) = (11037, 11036)` | not run | ok |

In the streaming sweep's fixed seeds, 16 renewals landed in time and 28 applied late. The sweep also
fails unless a commit after an in-time renewal and a GC-revoked-first refusal each happen at least once.
`brink()`'s delays work for streaming as they are, so it has no values of its own.

The DST body is whole chunks only, so the partial-last-chunk call site is covered by the core test and
not by the simulation.

## Refuting the test

- **(a) Genuine red?** Yes. I restored `write.rs` to base and re-ran both suites; see the table.
- **(b) Production path?** Yes. The tests call `write::stream_write_data` and `write::commit_create`
  over real redb and `FsChunkStore` (core), and over real gRPC and the real custodian GC (DST). The
  core double only advances the clock during the first renewal's commit; the commit itself is redb's.
- **(c) Fixture includes the fault?** Yes. The core test asserts that the slow renewal ran and that the
  clock read exactly `TTL` at the stop. The DST sweep fails unless a late renewal was actually
  **applied** at least once.

## Ruled out

- Reading the clock inside `renew_if_due`: that would move the clock into `InFlightLeases`, which by
  its doc owns none, and would change the buffered path's call at `write.rs:505`, which is out of scope.
- Keeping `now_millis` as a parameter and adding `now_fn` beside it: an eighth argument on a
  seven-argument function, over clippy's limit of seven, for the same behaviour.

## Seen, not changed

- `brink()`'s doc (`network.rs:2017-2020`) says "up to 60 ms" and "up to 40 ms", but the code draws
  0..=80 and 0..=160. This predates the patch.

## Gate

`engine/xtask.sh ci` on the final tree: exit 0, "all checks passed". That includes typos, the docs lint
and render, fmt, clippy, the workspace tests, cargo-deny, and the simulation tier at 50 seeds. The
repo's only commit hooks are a secret scan and a machine-local-file check; I did not run them, and the
patch adds no such file. No external dependency was missing.
