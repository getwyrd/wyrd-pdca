# Build notes — #1192 (iteration 4): an aws-chunked body ends where its transport ends

Base: the cycle worktree at `f3bca219` (`pdca-integration/main-rc66e359f574e`: `origin/main`
`20d79374` plus #668 `f69e011`). `git ls-remote origin refs/heads/main` still answers
`20d793748778290c87711c521906f5e1ce4dae38` on 2026-12-11. Line cites are on `f3bca219` with the
patch applied unless marked `base`. `crates/gateway-s3/src/streaming.rs` is byte-identical on
`20d7937` and `f3bca21`; #668 adds lines only to `error.rs` and `06-runtime-view.md`, and the
patch applies to both trees (`git apply --cached --check` against a scratch index of each).

## What this iteration changes: nothing in the patch, on purpose

`patch.diff` is **byte-identical to iteration 3's** (`cmp` against `iteration-v3/patch.diff`).
The test file is unchanged too. Here is why that is the right call and not a re-submit of a
rejected approach:

- Iteration 3 passed every gate (`iteration-v3/check-gates.md`): C4-ci pass, C4-verify pass,
  diff coverage 35/35, **T4 batch review 0 blocking**, host-tikv pass. The reviewer wrote "No
  builder-fixable defect was identified" (`iteration-v3/check-review.md`), the adversary "could
  not refute the fix", and the code and security lenses had no findings.
- The one item that triggered this rebuild is the reviewer's **T4 Contribution NEEDS-HUMAN**:
  "corroborate the affected-path prior-art disposition across merged and closed/rejected
  work … this artifact-only target exposes one synthetic commit and no remote". That is a
  limit of the review sandbox (no git history, no network), not a defect in the patch. No
  change to code or test can give the reviewer history it is not shown. Changing the patch
  to "do something" would only add risk to a change every lens has passed.
- So the work this round is: (1) re-prove red→green on the same base, (2) re-run the project
  gate and the commit hooks, and (3) do the prior-art search myself on the real history and
  record it below, so the human can clear T4 Contribution at sign-off in one read.

**For the human (harness, not this patch):** the auto-iterate loop treats an evidence-only
NEEDS-HUMAN (one the reviewer marks as "not an implementation defect") as build work and
rebuilds. Unless the reviewer is given the target's history or a remote, it will raise the
same item again on this unchanged patch. That looks like a harness issue for
eduralph/pdca-harness: the auto-iterate trigger should skip T4 rows whose evidence the
reviewer sandbox cannot reach.

## Prior-art check, redone on the real history (2026-12-11)

This is the evidence the reviewer could not reach. Every command below ran from the cycle
worktree, which shares the target's full git object store, and `gh` against
`getwyrd/wyrd`.

1. **Every commit that ever touched the decoder**, on `origin/main` `20d7937`
   (`git log 20d7937 -- crates/gateway-s3/src/streaming.rs crates/gateway-s3/src/streaming/`):
   - `fbc8e08` 2026-12-05 module split (#1149)
   - `1a7eff0` 2026-10-16 single-PUT ceiling from headers (#671, PR #899)
   - `a6c03d6`, `e25e8eb`, `4e03e0a` 2026-07-18 trailer framings (#505, PR #595)
   - `47bd35c` 2026-07-06 the gateway itself (#448)

   None of them changes the no-trailer terminator (base `streaming.rs:421-431`) or who owns
   the reader (base `:196-223`, spawn at `:204`). #505 added the trailing-bytes refusal for
   `-TRAILER` only (base `:563-573`), which is the rule this patch extends. Nothing touches
   the decoder between `20d7937` and `f3bca21`.
2. **Open and merged PRs**, `gh pr list --state all --search <term>` for `aws-chunked`,
   `streaming.rs`, `terminating chunk`, `IncompleteBody`, `chunked body`, `reader task` and
   `ReceiverStream`. The only hits that touch the decoder are #448, #595, #899 and #1149
   (all merged, above). #1187 (open, #668) calls `decode` (`multipart.rs:302`) and does not
   change it. `ReceiverStream` gets no hits.
3. **Closed without merging**, the half the reviewer asked about:
   `gh pr list --state closed --search "is:unmerged" --limit 1000` returns 26 PRs. 23 are
   dependency or CI bumps (#1159, the hyper 1.13 bump, changes only `Cargo.lock`). The other
   three are #647 (segmented chunk maps: 50 files, none under `crates/gateway-s3`), #400
   (proposal docs) and #336 (an ADR). **No rejected or abandoned PR touches the decoder.**
4. **Issues**, `gh issue list --state all --search aws-chunked`: no issue closed as "not
   planned". Closed ones are #505, #671 (both fixed, above), #852, #853 and #956 (validation
   client briefs). The open ones are this issue, its siblings #1193/#1194 (#1193 by the
   brief), #1191 (the deferred front-door deadline), and unrelated validate/docs items.

Conclusion: no duplicate and no previously rejected work on this path. This matches the
brief's Prior-art line and iterations 2 and 3.

## The change (unchanged from iteration 3, re-cited)

1. **End rule.** After the plain terminator the decoder reads the transport to its end
   (`crates/gateway-s3/src/streaming.rs:470-476`, the call at `:475`). It uses the same helper as the `-TRAILER`
   path (`:613`, the helper at `:623`), which mirrors the refusal the brief cites (base
   `:563-573`). A byte past the framing is `StreamingError::Framing` (→ `400
   InvalidRequest`).
2. **Short transport.** A source error is wrapped as `streaming::IncompleteBody` (`:156`,
   wrapped at `:361`). The source error is kept as its `source()` (`:165`), so the error
   log's cause chain still names the root cause. `error.rs:263-269` answers it `400
   IncompleteBody`.
3. **Reader owned by its consumer.** `decode` (`:249-266`) spawns no task. It returns
   `stream::unfold` over the `Decoder` (`:254`), so the decoded stream owns the source and
   dropping the stream drops it at once. This replaces base `:196-223` (`mpsc` channel at
   `:203`, detached `tokio::spawn` at `:204`). `tokio-stream` leaves the gateway's manifest
   and `Cargo.lock`; `Cargo.toml:39` now says the gateway's tokio hosts only the listener.
4. **Deferral markers.** `deferred: #1191` at `:52`, `:474`, `:622`: the wait for the
   transport's end has no deadline here. The front door has none either (`lib.rs:303`,
   `axum::serve`), and #1191 tracks it.
5. **Docs currency.** `docs/design/architecture/06-runtime-view.md:24`, a new paragraph on
   where an aws-chunked body ends and how the decode is owned.

The cost of removing the task (no read-ahead overlap between verifying a chunk and storing
the previous one; a source panic closes the connection instead of answering `500`) and the
rejected madsim alternative are costed in `iteration-v3/build-notes.md`. Neither has changed.

## The test — `crates/server/tests/s3_aws_chunked_body_end.rs` (new, unchanged)

Seven legs, all through the base's public API, so the RED leg fails by assertion, not a
build error. A `:340`, B `:372`, C `:428` over the real loopback gateway. D `:501`, E `:561`,
F `:667` and the seeded campaign G `:789` (256 seeds) at the public `decode`.

### Runs this iteration

Each run used `cargo test -p wyrd-server --test s3_aws_chunked_body_end` under
`timeout 900`, in the cycle worktree.

- **GREEN, fix applied:** `test result: ok. 7 passed; 0 failed` (2.28 s).
- **RED, production reverted** (`git checkout -- Cargo.lock crates/gateway-s3 docs`, test
  file kept): `test result: FAILED. 1 passed; 6 failed` (1.10 s), all by assertion:
  - A `:357`: `left: (200, None)`, five bytes after the terminator accepted.
  - B `:393`: "the PUT must not be answered while its declared bytes have not arrived (read
    Ok(Ok(1)))".
  - D `:541`: the source is still held after the decoded stream was dropped.
  - E `:583`: "must neither end nor fail while its transport is still open after the
    terminator: Ok(None)".
  - F `:697`: `left: "a clean end"`.
  - G `:844`: "seed 0: End after 17 of 17 frames … must stay pending … Ended".
  - C passed: it is the guard, green on both trees as the brief predicts.
- After the RED run I re-applied the patch and regenerated `patch.diff` from the worktree.
  It is byte-identical to the one tested.

Why `cargo test` under `timeout` and not `engine/scripts/run-verify.sh`: run-verify adds a
git worktree beside the repo (`../wyrd-verify-<lane>`), outside the two roots I may write to.
`cargo xtask` has no single-test subcommand (`./engine/xtask.sh help` lists `ci`, `dst`,
`statics` and so on). Check's C4-verify runs `run-verify.sh` itself. The whole-gate run
below uses the configured runner.

### Gate and commit hooks

- `cargo fmt --all -- --check`: clean.
- `typos` 1.48.0 on all five touched text files: clean (the brief's one external
  dependency is present).
- The target's commit hook (`.pre-commit-config.yaml`) is a secret guard. No touched path
  matches its machine-local-file pattern. `gitleaks stdin --redact --ignore-gitleaks-allow`
  (8.30.1, the hook's pinned version) on each touched file: clean. That includes the test
  file with the AWS documentation example keys, which other server tests also use.
- `./engine/xtask.sh ci` (the configured C4-ci runner) on the patched worktree, under
  `timeout 2400`: **`xtask ci: all checks passed`, exit 0**, no `FAILED` line in the log.
  Inside it: the new file 7 passed; the suites the brief says must pass unchanged,
  `s3_streaming_trailer` 11, `s3_http_wire` 19 (it includes `streaming_interop`),
  `s3_put_object_ceiling` 11, and the `wyrd-gateway-s3` unit tests 99 (they include
  `streaming/tests.rs`); #668's `s3_multipart_sessions` 12 (its body check calls `decode`,
  `multipart.rs:302`); `xtask statics` clean; the `--cfg madsim` DST clippy and tests
  passed. The DST build still does not compile `wyrd-gateway-s3`, so madsim does not reach
  this decoder. G is the seeded coverage for it.

## Refute-your-own-test (forced)

- **(a) Genuine red?** Yes. With the production diff reverted this iteration, 6 of 7 fail
  by assertion (A, B, D, E, F, G) and C, the guard, passes as designed. Iteration 3 also
  showed each half of the fix going red on its own (end rule kept with the spawned reader
  back: D, F and G fail; no task with the end rule removed: A, B, E, F, G fail).
- **(b) Production path?** Yes. A–C drive the real `S3Gateway::serve` router, SigV4
  verifier, `streaming::decode`, `DeclaredLengthSource` and `Gateway::put_object_streaming`
  over real TCP with the redb and fs stores. D–G call the production `streaming::decode`
  directly. The only test-made part is the byte source, and controlling it is the point.
- **(c) Fixture includes the fault?** Yes. A puts real extra bytes on the wire inside
  `Content-Length`. B sends a real short body, holds the socket open, then really
  half-closes. D's source really stays pending, mid-header and with chunks queued ahead. E's
  source really stays pending after the terminator, then really ends or errors. F's source
  really panics. G's 256 seeds cover all four resolutions at every frame position.

## Judgement calls the human should see (carried, unchanged)

- **T4 Contribution (prior art).** Cleared by the search above, if the human accepts it.
  The reviewer cannot reach history in its sandbox, so this needs the human's eye.
- **Deferred findings** in `deferred-findings.json` are not build work and are untouched.
  The live one: every source error now becomes `400 IncompleteBody`, including the
  `-TRAILER` framings, where the base answered `500 InternalError`. A torn plain signed or
  `UNSIGNED-PAYLOAD` PUT still answers `500` (those arms pass the raw body, built at
  `dispatch.rs:293-296`, straight to the write path at `:319-342` and never reach the
  decoder). The human should accept that or narrow it. If accepted, a
  `-TRAILER` torn-body leg would pin it. I did not add one, because that would fix in place
  an answer the human has not yet approved.
- **Decoder without a task** (iteration 3's change). This is in scope ("who owns the reader
  it starts") and removes the base's 4-chunk read-ahead. I did not measure throughput.
- **Departure from the sign-off text (restate at sign-off, as the brief asks):** the
  "progress signal" from #669's sign-off is not built. The brief's Scope excludes it, and the
  human accepted that exclusion in `results/issue_669/split-proposal.md` (child-1) on
  2026-12-11.
