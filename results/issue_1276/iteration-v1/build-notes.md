# Build notes: issue 1276, streaming PUT late-renewal check

Built on worktree HEAD `eca8b98` (`e343dac` plus the folded #1191). The patch also applies cleanly to
plain `e343dac` (checked with `git apply --cached --check`). Line numbers below are **base** lines
unless marked "new".

## The change

- `crates/core/src/write.rs:792-806`, `lease_write_chunk`: takes `now_fn` instead of a reading. It
  reads the clock once as the chunk arrives, then hands the same closure to `renew_if_due` as the
  second reading, where it used to pass `|| now_millis`. This mirrors the peer,
  `lease_and_write` (`write.rs:505`). The rule itself (`renew_if_due`, `:720-753`) is untouched,
  and no guard was added.
- `write.rs:884, 895`: the two call sites pass `&mut now_fn`. The public signature of
  `stream_write_data` is unchanged.
- Text: module doc `:19-20`, `InFlightLeases` doc `:679-681`, the comment at `:802-805` (removed),
  `lease_write_chunk` doc `:784-788`, `stream_write_data` doc `:845-850`, `WriteError::LeaseLapsed`
  doc `:1038-1046`. Its `Display` text is unchanged (wording is out of scope).
- `crates/server/src/lib.rs:691-693`: the gateway's comment said the clock is read per chunk. It now
  also mentions the reading after a renewal. Comment only.
- `docs/design/architecture/06-runtime-view.md:22`: both "buffered only" statements now cover every
  PUT path. It also says the streaming PUT answers with `WriteError::LeaseLapsed`, not a conflict.
- `crates/core/tests/stream_lease_renewal.rs:52-61, 138-143`: the two read-counting clocks now move
  when the source yields a piece (`arriving_at`). Instants and assertions are unchanged.
  `stream_lease_lapse.rs` passes unmodified.
- `crates/dst/tests/network.rs`: `paced_put` takes a `Path` (buffered or streaming); a streaming
  brink leg and an outcome sweep are added.

The chunk is still leased from its arrival instant, not from the reading after the renewal. That
gives it the shorter expiry, the conservative side, and leaves the healthy path as it was.

## Tests

`cargo test` through the repo's own targets, each run under `timeout`.

| Test | `write.rs` reverted | with fix |
|---|---|---|
| `stream_late_renewal`: lands at the deadline | FAILED: the plan came back `Ok`, commit `Committed`, object published | ok |
| `stream_late_renewal`: lands 1 ms earlier | ok (control) | ok |
| DST `a_streaming_renewal_racing_gc_...` (50 seeds) | FAILED: "published after a renewal that landed at or past its deadline" | ok |
| DST `the_streaming_brink_leg_reaches_every_outcome_of_the_race` | FAILED, same assertion, `(at, deadline) = (11037, 11036)` | ok |

Outcomes over the sweep's 64 fixed seeds, with the fix: **16** committed after an in-time renewal,
**28** applied late, **20** refused because GC had revoked first. The brief expected `brink()`'s
delays might need separate values for streaming. They do not, so the buffered values are reused.

My first version of the core test was red for the wrong reason: the third chunk arrived so late that
the unfixed code hit an ordinary lapse on its next renewal and never published. The third chunk now
arrives a quarter TTL after the second, so on the unfixed code nothing else stops the upload.

## Refuting the test

- **(a) Genuine red?** Yes. `write.rs` was restored to base and both suites re-run; see the table.
- **(b) Production path?** Yes. The tests call `write::stream_write_data` and `write::commit_create`
  over real redb and `FsChunkStore` (core), and over real gRPC and the real custodian GC (DST). The
  core double only advances the clock during a renewal commit; the commit itself is redb's.
- **(c) Fixture includes the fault?** Yes. The core test asserts the slow renewal ran and that the
  clock read exactly `TTL` at the stop. The DST sweep fails unless a late renewal was actually
  **applied** at least once.

## Ruled out

- Reading the clock inside `renew_if_due`: it would move the clock into `InFlightLeases`, which by
  its doc owns none, and would touch the buffered path, which is out of scope.
- Keeping `now_millis` as a parameter and adding `now_fn` beside it: one more argument on a
  seven-argument function (clippy's limit), for the same behaviour.

## Seen, not changed

- `brink()`'s doc (`network.rs:2017-2020`) says "up to 60 ms" and "up to 40 ms", but the code draws
  0..=80 and 0..=160. This predates the patch.

## Gate

`engine/xtask.sh ci` on the final tree: "all checks passed". An earlier run failed on two clippy
lints in the new test code (`err_expect`, `unusual_byte_groupings`), both fixed before the final run.
`rustfmt` is clean. No external dependency was missing.
