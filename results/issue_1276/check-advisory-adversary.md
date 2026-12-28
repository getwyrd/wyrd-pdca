# Adversarial review: issue 1276 / streaming-put-late-lease-renewal

**Result: I tried to refute the fix and could not.** There are no NEEDS-HUMAN findings. There is one
small wording note, which I am not escalating. I ran everything below myself, in a scratch copy of
the target.

## Refutation attempts that failed

- **The red→green evidence holds, on the production path.** With `crates/core/src/write.rs` put back
  to its pre-fix version, both at-the-deadline tests fail at
  `crates/core/tests/stream_late_renewal.rs:212` (`commit: Some(Committed)`), so the object really was
  published. With the fix, all 4 pass. The tests call the real `write::stream_write_data` and
  `write::commit_create`; the test store only delays one commit. The controls that land one
  millisecond earlier pass on both sides, so the red comes from the late landing alone.
- **The gap from iteration 1 is closed.** I restored the stale clock reading at one call site at a
  time. At the partial-last-chunk site (`crates/core/src/write.rs:898`), only the new partial-chunk
  test fails. At the whole-chunk site (`crates/core/src/write.rs:887`), only the whole-chunk test
  fails. Each site is now covered by its own test.
- **Four subtler mutants are all killed** by the lease tests: `>` for `>=` at
  `crates/core/src/write.rs:746`; not advancing `lapses_at` after a renewal; leasing the new chunk
  before the renewal is judged (`crates/core/src/write.rs:805`); and a second reading that is one
  millisecond early. The `C5-mutants` gate is still pending, so these hand-made mutants do not replace
  its sweep.
- **The simulation leg does reach the case.** Over its 64 fixed seeds
  (`crates/dst/tests/network.rs:2303`) I counted 16 in-time renewals that committed, 28 renewals that
  applied late, and 20 refused because GC had revoked first. None of the three `>= 1` assertions is
  close to failing. With the fix reverted, this sweep and the seeded test both fail with "published
  after a renewal that landed at or past its deadline".
- **No flake or failing seed found.** The seeded streaming test passed on 3,000 seeds; the gate runs 50.
- **The corrected comment is right.** I counted the leases in every applied brink renewal: 24 in all
  36 buffered ones and 9 in all 44 streaming ones, as `crates/dst/tests/network.rs:2263`'s doc says.
- **The edited clocks do not weaken the old tests.** In `crates/core/tests/stream_lease_renewal.rs`
  the instants and assertions are unchanged; only the way the clock advances differs.
  `stream_lease_lapse.rs` is untouched and passes. The body now arrives one chunk per buffer in two
  tests, but `create_commit_refuses_when_lease_swept` still splits one buffer into two chunks.
- **One clock per lifecycle is kept.** Both readings come from the caller's `now_fn`, and the
  gateway passes its single `now_millis` (`crates/server/src/lib.rs:695`).

## Minor note, not escalated

- `crates/core/src/write.rs:1073`: the text of `WriteError::LeaseLapsed` does not fit the new cause.
  It says the lease "could not be renewed" and that the upload is "refusing to resurrect a swept
  lease". After a late renewal, the store **did** apply the renewal: I read back `pending:101` with
  expiry 45000 (`TTL / 2 + TTL`), and nothing had been swept. The patch updated the variant's doc
  comment for this second cause but not its message, which an operator can meet in the gateway's
  error log. No behaviour or test depends on it, and the brief puts the wording of the gateway's
  `LeaseLapsed` answer out of scope, so I do not think it is worth another build round. If the file
  is opened again, "lapsed before its renewal landed, or could not be renewed" would cover both.

## Limits

- I did not re-run the full `cargo xtask ci`, the server crate's tests or the TiKV build. For those I
  relied on `gate-logs/C4-ci.log`, which ends in "all checks passed" and lists both new simulation
  tests as `ok`, and on the `host-tikv` row in `check-gates.json`.

<!-- pdca:leaf-complete -->
