# Build notes — issue 1274 (iteration 3)

**One decision is yours: the wait after a metadata error has no time limit on `wyrd put --endpoints`.** See
"For sign-off". The T4 batch review will probably raise it again, and it will stay red until you decide.

Line numbers: "base" is the worktree's starting commit `7cb030a` (`main` with bundles 1180 and 1181 already
integrated). "Patched" is the tree with `patch.diff` applied.

## What was wrong

`lease_and_write` waited out its chunks when a renewal was *refused* (base `crates/core/src/write.rs:504-508`).
A lease or a renewal that returned an `Err` left through `?` instead (base `:492`, `:504`) and dropped up to
eight chunks' writes. The doc promised the opposite (base `:466-471`).

## The change

I started from the iteration-2 patch, which the brief points to. Its production code was accepted in
review, so the code in `write.rs` is the same; only comments and docs changed there.

`crates/core/src/write.rs` (patched):

- `:544` and `:559`: both metadata errors go through `stop_on_fault` (`:573`). It sets a stop flag, waits for
  every chunk in flight whatever each one answers, and returns the metadata error.
- `:281-312`: each fragment write reads the flag as it begins, so a partly begun chunk stops too.
  `write_chunk_fragments` (`:265`) passes a flag that is never set, so the streaming path and
  `write_fragments` behave as before.
- `:485-520`: the function's doc.

`docs/design/architecture/06-runtime-view.md:24-34` (patched) says the same in section 6.1.

The signature of `lease_and_write` is unchanged. So are a refused renewal and a failing fragment write.

## The round-2 findings, one by one

| Finding | What I did |
|---|---|
| The docs say the wait is bounded, and for the CLI's client it is not | Fixed in both documents. The wait lasts as long as the chunk store lets a write last. Over a client dialed without a request timeout, a D server that stays connected and never answers keeps the PUT from answering. |
| "Returned at once" is false above 30 fragments, and the tests left that out without saying why | Fixed in both documents: a larger chunk ends only when every fragment numbered below the failed one has answered. The tests now cover it instead of excluding it: fragment 1 fails while fragment 0 is open, and the call for fragment 0 must be dropped with 3 fragments and answered with 31 (test file `:124`, used at `:456` and `:498`). |
| The seeded GC check would pass with up to three of the earlier object's fragments gone | Fixed. `assert_whole` (`crates/dst/tests/network.rs:2372`) requires every fragment the committed map names, then the byte-identical read. The object published by a PUT that succeeds uses the same check (`:2235`, `:2322`). |
| Unbounded wait on the CLI path (T3, T4, adversary, security review) | **Not built.** The brief puts "a deadline on these writes" out of scope, and the driver deferred the question to you. See "For sign-off". |
| Prior art could not be confirmed (T4) | Checked by file this time. See "Prior art". |

## Ruled out

- **A timeout on the CLI's client, or inside `lease_and_write`.** Out of scope per the brief. The second would
  also drop the open calls when it fired, which is the bug being fixed.
- **Setting the stop flag on a refused renewal too.** The brief wants that path unchanged.
- **Making a skipped write return an error.** `try_join_all` would then end the chunk and drop its open calls.
  A skipped write returns `Ok` instead, and `stop_on_fault` discards those results.
- **Making chunks of more than 30 fragments fail at once.** The brief leaves how one chunk ends out of scope.

## Refute your own test

**(a) Genuine red? Yes.** Each row is `write.rs` changed and both test sets rerun on this iteration's tests:

| `write.rs` | `buffered_metadata_fault_drains.rs` | Seeded fault leg |
|---|---|---|
| original | 2 of 6 fail: 8 writes begun, 1 answered | both tests fail |
| flag read once per chunk | 2 of 6 fail: 175 writes begun after the fault | both fail |
| wait with no stop flag | 3 of 6 fail | both fail |
| wait ends at the first failed write | 1 of 6 fails | both fail |
| a refused renewal also stops | 1 of 6 fails | pass (it does not cover refusals) |
| a failed write waits for other chunks | 1 of 6 fails | pass (it does not cover that either) |

The other four tests pass on the original code. They guard (d) and (e) and the no-fault case.

For the GC check, I deleted one fragment of the earlier object just before it: the old check passed, the new
one failed.

**(b) Production path? Yes.** The core tests call `write::lease_and_write`; the seeded leg calls
`write::write_new_object`. Only the stores around them are test doubles.

**(c) Fixture includes the fault? Yes.** The core tests assert that all seven other chunks of the window had
writes open when the metadata call failed. The 64-seed sweep fails if its seeds never reach each kind of failed
call with writes open, a partly begun chunk, a refused write beside open ones, and GC reclaiming mid-wait.

## Checks run

- `engine/xtask.sh ci` on the final tree: "all checks passed", exit 0. It covers fmt, clippy, the tests, DST at
  50 seeds, deny, conformance, typos and docs.
- The seeded fault test over 6,000 seeds: green.
- `patch.diff` applied to a clean copy of the base gives exactly the tested files.
- The repo's commit hook is a secret scan. `gitleaks` finds nothing in the four files.
- For single tests I used `cargo test` under `timeout`, because xtask has no single-test command and the brief
  names the plain cargo runner. The seeded runs used the flags xtask sets.
- Not run: the `host-tikv` compile gate. The patch touches no feature-gated code.

## Prior art

Checked on 2026-12-30 through GitHub's public API:

- Of the 10 open PRs, none touches `write.rs` or `network.rs`. Three touch `06-runtime-view.md` (#1409, #1411,
  #1414), all outside section 6.1.
- Of the 30 PRs closed without merging, 27 are dependency or CI bumps. By title, the other three (#647, #400,
  #336) are about something else. I did not read their diffs.
- The latest change to `write.rs` is `9784722` (#1276, streaming path only). The buffered data phase came in with
  `9607256` (#560, PR #1273).

## For sign-off

**1. Should the wait have a time limit?** `wyrd put --endpoints` dials its D servers with no request timeout
(`crates/server/src/cli/store.rs:151`). If a D server stays connected but never answers and a metadata call
fails, the PUT now hangs, where before it returned the metadata error at once. The adversary measured this in
round 2: 4 ms before the fix, still pending at 20 s with it, 2.0 s with a 2 s client timeout. Without a metadata
error such a PUT already hung, and so did the wait after a refused renewal.

- **Accept it and open a follow-up issue (my recommendation).** The docs now state the limit. I found no
  existing issue for it. To clear the gate, add a line like this to `review-rejected.md` (I may not write there):
  `crates/core/src/write.rs:581 | BUG | no timeout | brief.md Scope puts a deadline on these writes out of scope; tracked in #<new issue>`
- **Fix it here.** The code is small, but it widens the brief:

  ```diff
  -        let client = GrpcChunkStore::connect(endpoint.clone())
  +        let client = GrpcChunkStore::connect_with_timeout(endpoint.clone(), D_SERVER_REQUEST_TIMEOUT)
  ```

  plus the constant and a stalled-server test. The timeout would apply to every call made through
  `connect_fanout`: `wyrd put`, `wyrd get` (`cli/put_get.rs:227`, `:275`) and the S3 role
  (`cli/s3_role.rs:180`). So its value needs choosing for slow links, which is why I would not add it here.

**2. Known and left alone.**

- After a metadata error, a chunk that was leased but never begun keeps its `pending:` entry, and GC does not
  retire an entry whose chunk has no fragment (#1301). The brief puts leftover leases out of scope.
- The gateway's `put_object` doc (`crates/server/src/lib.rs:304-306`) says a lost lease "waits out the writes
  already in flight". Leased chunks not yet begun are written too, so it is slightly loose. The brief names two
  documents, and this is neither.
