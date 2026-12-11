# Build notes — #1192 (iteration 6): an aws-chunked body ends where its transport ends

## Read this first

**One code change this round.** The decoded stream no longer panics when it is polled after
it has ended. It reports its end again. This answers the one code finding in the round-5
carry-forward (`brief.md:157`).

- Production: `decode` now returns its stream fused
  (`crates/gateway-s3/src/streaming.rs:268`, `Box::pin(chunks.fuse())`), with the reason in a
  comment at `:267` and in the function's doc at `:250-252`.
- Test: leg E polls three more times after the clean end and after the first error
  (`crates/server/tests/s3_aws_chunked_body_end.rs:618`, `:646`, helper `:561`). The seeded
  campaign G does the same on every seed that ends or fails (`:935-947`).
- Everything else is the round-5 patch, byte for byte. Check: the two patches differ only in
  `streaming.rs` (+101/−41, was +98/−41) and the test (+960, was +926).

**The other carry-forward item is not build work.** The reviewer's *T4 Contribution* row says
it cannot confirm the brief's prior-art search because its checkout has one synthetic commit
and no remote. No edit to the patch can change what the reviewer's sandbox holds. I redid the
search on the real history (section below) so the human can clear the row in one read.

**For the human.** This is attempt 6. The auto-iterate budget (`max_auto_iters = 5`) is spent,
so the bundle should stop for you after this Check. If the T4 Contribution row shows up
again, that is expected: nothing the reviewer can see about git history has changed.

## Base

- Cycle worktree: `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`
  (`pdca-integration/main-rc66e359f574e` = `origin/main` `20d7937` plus #668 `f69e011`).
- `git ls-remote origin refs/heads/main` on 2026-12-11: `20d793748778290c87711c521906f5e1ce4dae38`.
  `main` has not moved since the brief was written.
- The patch applies to both trees: `git apply --cached --check` against a scratch index of
  `20d7937` and of `f3bca21`, both clean. No commit touches the decoder between them
  (`git log 20d7937..HEAD -- crates/gateway-s3/src/streaming.rs crates/gateway-s3/src/streaming/`
  is empty).
- Line cites below are on `f3bca219` with the patch applied, unless marked `base`.

## The finding and the fix

**The fault.** Round 5 built the decoded stream with `futures_util::stream::unfold`. That
stream panics if it is polled after it returned its end ("Unfold must not be polled after it
returned `Poll::Ready(None)`", futures-util 0.3.34 `src/stream/unfold.rs:108`). The same
happened one poll later after an error item. No caller on this tree polls past the end, but
`decode` is public and #1194 (UploadPart) adds a consumer. A consumer without its own
"finished" flag would panic the task serving its connection.

**The fix.** `.fuse()` on the `unfold` (`streaming.rs:258-268`). A fused stream remembers that
it ended and answers every later poll with the end, without touching the inner stream
(futures-util `src/stream/stream/fuse.rs:46-58`, read to confirm). The request body is still
dropped at the end or at the first error: `unfold` drops its state there, and `fuse` only adds
a flag on top.

**Alternatives, with their cost.**

- *`.fuse()`* (chosen): 3 more lines in `streaming.rs` than round 5, one of them the call. At
  run time, one boolean check per poll.
- *A hand-written stream type with its own "finished" flag.* About 40 lines: a struct, a
  three-state enum (idle with the decoder, busy with a boxed future, done) and a `poll_next`.
  It also costs one heap allocation per chunk for the boxed future, which `unfold` avoids.
  Same behaviour as `.fuse()`, so I did not build it.
- *Reject the finding with a recorded reason.* 0 lines. The reviewer said this was defensible
  because the `Stream` contract allows a panic there. I did not take it: a panic reachable
  from a public function costs more than the one call that removes it.

I did not run a poll-after-end probe on the base myself. The reviewer reports that the base
returns the end again, and the base code reads that way (a channel receiver inside
`once(..).flatten()`, base `streaming.rs:196-223`).

## The whole change (unchanged from round 5 except point 3's last sentence)

1. **End rule.** After the plain terminator the decoder reads the transport to its end
   (`streaming.rs:473-479`, the call at `:478`). It uses the same helper as the `-TRAILER`
   path (call at `:616`, helper at `:626`), which is the refusal the brief says to mirror
   (base `:563-573`), lifted into one function. A byte past the framing is
   `StreamingError::Framing` → `400 InvalidRequest`.
2. **Short transport.** A source error becomes `streaming::IncompleteBody` (type at `:156`,
   wrapped at `:364`). The source error is kept as its `source()` (`:165`), so the error
   log's cause chain (`error.rs:73`, used at `:144` and `:155`) still names the root cause.
   `crates/gateway-s3/src/error.rs:259-269` answers it `400 IncompleteBody`.
3. **Reader owned by its consumer.** `decode` (`:253-269`) spawns no task. It returns
   `stream::unfold` over the `Decoder`, so the decoded stream owns the source and dropping
   the stream drops the source at once. This replaces base `:196-223` (the channel at `:203`,
   the detached `tokio::spawn` at `:204`). `tokio-stream` leaves the gateway's manifest
   (`crates/gateway-s3/Cargo.toml:39-40`) and `Cargo.lock`. New this round: the stream is
   fused (`:268`).
4. **Deferral markers.** `deferred: #1191` at `:52`, `:477`, `:625`. The wait for the
   transport's end has no deadline here. The front door has none either
   (`crates/gateway-s3/src/lib.rs:303`, `axum::serve`). The brief puts that deadline out of
   scope and #1191 tracks it.
5. **Docs currency.** `docs/design/architecture/06-runtime-view.md:24`, one paragraph on where
   an aws-chunked body ends and how the decode is owned.

Size (`git apply --numstat patch.diff`): `streaming.rs` +101/−41, `error.rs` +11,
`Cargo.toml` +1/−2, `Cargo.lock` −1, docs +2, the test +960.

Both callers get the fix because both call the one `decode`: PutObject (`dispatch.rs:305`) and
#668's multipart body check (`multipart.rs:302`). The brief's invariant asks for that.

Earlier design choices, with their measured cost, are in `iteration-v5/build-notes.md`
("Alternatives, with their cost"): keeping a spawned reader with abort and join (net +114
lines against net +60 now, and a concurrent lifecycle the DST build cannot reach), guarding
only the PutObject arm (ruled out by the brief), a second entry point (ruled out by the
brief), and wrapping source errors on the no-trailer framing only (about 3 lines; see
"Judgement calls" below).

## The test — `crates/server/tests/s3_aws_chunked_body_end.rs` (new)

Seven tests. All use only the base's public API, so the red leg fails by assertion, not by a
build error.

| Brief leg | Test (line) | Drives |
|---|---|---|
| A | `bytes_after_the_terminating_chunk_are_refused_and_nothing_is_written` (`:341`) | real gateway over loopback TCP |
| B | `a_body_short_of_its_content_length_waits_then_is_refused_incomplete` (`:373`) | same |
| C | `a_well_formed_body_is_still_accepted_promptly` (`:429`) | same |
| D | `dropping_the_decoded_stream_releases_a_source_that_sends_nothing` (`:502`) | public `decode` |
| E | `the_decoded_stream_ends_only_when_its_transport_does` (`:578`) | public `decode` |
| (extra) F | `a_transport_that_dies_before_its_end_never_ends_the_stream_cleanly` (`:686`) | public `decode` |
| (extra) G | `seeded_orders_of_transport_and_consumer_keep_the_end_rule` (`:809`), 256 seeds | public `decode` |

F and G go beyond the brief. F came from round 1's finding (a source that panics must not
look like a clean end). G is the seeded coverage round 2 asked for.

New this round: "once ended, stays ended". E checks it after a clean end and after the first
error. G checks it on every seed whose transport ends, sends extra bytes or fails, and also
checks that no more bytes come out.

### Runs this iteration

Command: `cargo test -p wyrd-server --test s3_aws_chunked_body_end`, under `timeout 580`, in
the cycle worktree.

- **GREEN, fix applied:** `test result: ok. 7 passed; 0 failed` (2.30 s). Again after the two
  red legs: 7 passed (2.33 s). Again inside the gate run: 7 passed (2.39 s).
- **RED leg 1, only `.fuse()` removed** (this is round 5's production code):
  `test result: FAILED. 5 passed; 2 failed`. E and G fail, both with the panic the finding
  names: `futures-util-0.3.34/src/stream/unfold.rs:108:21: Unfold must not be polled after it
  returned Poll::Ready(None)`. This proves the new checks bind to the new line. The failure
  is a panic raised in the library, not an `assert!` message of the test, because the fault
  itself is a panic.
- **RED leg 2, all production hunks reverted, test kept** (`git apply -R` of the production
  hunks; this is the base, `f3bca219`): `test result: FAILED. 1 passed; 6 failed` (1.10 s).
  All six fail by assertion:
  - A `:358`: `left: (200, None)`, `right: (400, Some("InvalidRequest"))`.
  - B `:394`: "the PUT must not be answered while its declared bytes have not arrived (read
    Ok(Ok(1)))".
  - D `:542`: "the reader still holds the source 1 s after its decoded stream was dropped
    (ahead: false)".
  - E `:600`: "must neither end nor fail while its transport is still open after the
    terminator: Ok(None)".
  - F `:716`: `left: "a clean end"`, `right: "an error"`.
  - G `:864`: "seed 0: End after 17 of 17 frames … must stay pending … Ended".
  - C passes. It is the guard, green on both trees, as the brief says.
- The new stays-ended checks are not what goes red on the base. The base did not have that
  fault, and its E and G fail earlier. Red leg 1 is their proof.
- After each red leg I restored the production code and checked `git diff HEAD` was
  byte-identical to the tested diff (`cmp`). I checked again after the gate run. `patch.diff`
  is that same diff (sha256 `2bfd007a…fd3945`). The test file in the bundle is the copy in
  the patch (sha256 `ffad4edf…f05303`).

Why `cargo test` under `timeout` and not `engine/scripts/run-verify.sh`: that script adds a
git worktree beside the repo (`../wyrd-verify-<lane>`), outside the two roots I may write to.
It runs the same `cargo test` (`run-verify.sh:441`). `cargo xtask` has no single-test
subcommand. Check's C4-verify runs the script itself. The whole-gate run below uses the
configured runner.

### Gate and commit hooks

- `./engine/xtask.sh ci` (the configured C4-ci runner) on the patched worktree, under
  `timeout 2700`: **`xtask ci: all checks passed`, exit 0.** No `FAILED` or `panicked at` line
  in the log. The prose gates ran, not skipped (`typos`, `lint_docs.py`,
  `render_site.py --check`). Inside it:
  - the new file: 7 passed;
  - the suites the brief says must pass unchanged: `s3_streaming_trailer` 11,
    `s3_http_wire` 19 (includes `streaming_interop`), `s3_put_object_ceiling` 11, the
    `wyrd-gateway-s3` unit tests 99 (19 of them `streaming::tests::`);
  - #668's `s3_multipart_sessions` 12 (its body check calls `decode`);
  - `cargo-machete` (the dropped `tokio-stream` leaves nothing unused), the three
    `cargo deny` steps, `xtask statics`, and the `--cfg madsim` DST clippy and tests.
- `cargo fmt --all -- --check`: clean.
- `typos` 1.48.0 on the six touched files: clean. The brief's one external dependency is
  present.
- The target's commit hook (`.pre-commit-config.yaml`) is a secret guard. No touched path
  matches its machine-local-file pattern. `gitleaks stdin --no-banner --redact
  --ignore-gitleaks-allow` (8.30.1, the hook's pinned version) on each touched file and on
  the diff: clean. That includes the test file, which uses the AWS documentation example
  keys as other server tests do.

## Refute-your-own-test (forced)

- **(a) Genuine red?** Yes, twice. With all production hunks reverted, 6 of 7 fail by
  assertion (A, B, D, E, F, G); C, the guard, passes as designed. With only `.fuse()`
  removed, E and G fail with the panic this round fixes.
- **(b) Production path?** Yes. A to C drive the real `S3Gateway::serve` router, the SigV4
  verifier, `streaming::decode` and the PUT write path over real TCP, with the redb and fs
  stores (the brief's "only the stores are local"). D to G call the production
  `streaming::decode` directly. The only test-made part is the byte source, and controlling
  that source is the point of those legs.
- **(c) Fixture includes the fault?** Yes. A puts five real extra bytes on the wire, counted
  in `Content-Length`. B sends a real short body, holds the socket open for 1 s, then really
  shuts down its write half. D's source really stays pending. E's source really stays
  pending after the terminator, then really ends or really errors, and the stream is then
  really polled three more times. F's source really panics. G's seeds cover end, extra
  bytes, fault and drop at seeded frame positions, each followed by three more polls.

## Self-review against the target's review rubric

Read the diff once more against each point of `AGENTS.md` § Review rubric & protocol.

- *One clock per lifecycle:* production adds no clock read. The test reads wall time only for
  SigV4 request dates (its header comment says so, `:33-34`) and tokio time for its waits.
- *Narrow seams, dependency direction:* the change stays inside `gateway-s3`. No new seam.
- *No DST-reachable global state:* none added. `xtask statics` is clean.
- *`forbid(unsafe_code)`:* no new crate root. The test file carries it (`:32`).
- *Docs currency:* PutObject's answers change, so `06-runtime-view.md:24` is updated. The
  fused stream changes no port, operation, flag or persisted field, so it needs no doc line
  beyond the function's own.
- *Protocol input:* this is the fix. A body is taken only when the transport delivered
  exactly its framing, with the declared `Content-Length` enforced through to the
  transport's end.
- *Absent or unsupported entries:* a transport that fails is an explicit error with its
  cause kept, never a silent end.
- *Await discipline:* no spawned task remains. One wait has no deadline (after the
  terminator). It is marked `deferred: #1191` at `:52`, `:477` and `:625`, which the reviewer
  protocol treats as settled.
- *Test fidelity:* the seeded campaign G covers the orders of transport events and consumer
  polls. The DST build does not compile `wyrd-gateway-s3`, so madsim cannot reach this code.
- *Grammar, serialization identity, transactions, probes, workflow edits:* not touched.

## Prior-art check, redone on the real history (2026-12-11, this run)

The evidence the reviewer could not reach. Run from the cycle worktree (it shares the
target's full object store) and with `gh` against `getwyrd/wyrd`.

1. **Every commit that touched the decoder** on `origin/main` `20d7937`
   (`git log 20d7937 -- crates/gateway-s3/src/streaming.rs crates/gateway-s3/src/streaming/`):
   `fbc8e08` (2026-12-05, module split, PR #1149), `1a7eff0` (2026-10-16, #671, PR #899),
   `a6c03d6`, `e25e8eb`, `4e03e0a` (2026-07-18, #505, PR #595), `47bd35c` (2026-07-06, #448).
   None changes the no-trailer terminator (base `:421-431`) or who owns the reader (base
   `:196-223`). #505 added the trailing-bytes refusal for `-TRAILER` only (base `:563-573`),
   the rule this patch extends.
2. **Pull requests, every state** (`gh pr list --state all --search <term>`, terms
   `aws-chunked`, `streaming.rs`, `IncompleteBody`, `terminating chunk`). The hits that touch
   the decoder are #448, #595, #899 and #1149, all merged and listed above. #1187 (#668) is
   the only open PR on the repo. It calls `decode` and does not change it.
3. **Closed without merging.** `gh pr list --state closed --search "is:unmerged" --limit 1000
   --json number,title,files` returns 26 PRs. Filtered for any file under
   `crates/gateway-s3`: **0**. 23 of the 26 are dependency or CI version bumps. The other
   three are #647 (segmented chunk maps, 50 files), #400 (a proposal doc, 1 file) and #336
   (an ADR, 3 files).
4. **Issues** (`gh issue list --state all --search aws-chunked`): none closed as "not
   planned". Closed, all as completed: #505, #671, #852, #853, #956. Open: this issue, its
   sibling #1194, #1191 (the front-door deadline this patch defers to), #508, #513, #912,
   #1188, #970, #741, #614. None of the others is about where a decoded body ends or who
   owns the reader.

Conclusion: no duplicate work and no previously rejected work on this path. This agrees with
the brief's Prior-art line (`brief.md:117`).

## Judgement calls the human should see

- **T4 Contribution (prior art).** The search above is the evidence. The reviewer cannot
  reach history in its sandbox, so this row needs your eye, not another build. The need to
  raise upstream (eduralph/pdca-harness): a finding the reviewer itself says it cannot check
  in its sandbox should go to the human, not trigger a rebuild. I have not filed anything.
- **A torn `-TRAILER` body now answers `400 IncompleteBody`.** On the base it answered `500
  InternalError`. The wrap at `streaming.rs:364` is shared by both framings. The brief lists
  "the `-TRAILER` framings' behaviour" as out of scope, and also asks that the invariant hold
  on every path that decodes aws-chunked. I read those as pulling in different directions on
  this one answer, so I left the uniform `400` and flag it. Narrowing it is about 3 lines (a
  test of `self.ctx.trailer` at `:364`). A torn plain signed or `UNSIGNED-PAYLOAD` PUT still
  answers `500`; the brief puts those out of scope.
- **Decoder without a task.** In scope ("who owns the reader it starts"). It removes the
  base's read-ahead of up to 4 chunks. Not measured.
- **Departure from #669's sign-off text, restated as the brief asks:** the "progress signal"
  in that text is not built. The brief's Scope excludes it, and the human accepted that
  exclusion in `results/issue_669/split-proposal.md` (child-1) on 2026-12-11.
- **Deferred findings.** `deferred-findings.json` is marked "not build work". I did not read
  it and did not act on it.

## What I read besides `brief.md`

- `iteration-v5/patch.diff` and `iteration-v5/build-notes.md`: my own previous output, which
  the carry-forward block points at. I started from that patch rather than rebuild five
  rounds of settled work. I did not read `SUMMARY.md`, the `check-*` files or the reviewer
  logs.
- The decoder's two call sites, to check that each stops at the stream's end or first error:
  `crates/gateway-s3/src/dispatch.rs:292-316` and `crates/gateway-s3/src/multipart.rs:250-308`.
- futures-util 0.3.34 `unfold.rs` and `fuse.rs`, to confirm what each does at the end.
- `pdca.toml`, `engine/xtask.sh` and `.pre-commit-config.yaml`, for the runner and the hooks.

One tool refusal: the builder guard blocked a `gh pr` command that used a shell variable
(it cannot check such a command). I ran the same query again with literal arguments. Nothing
was skipped.

## Left behind

- Scratch, under the harness's own root: `$PDCA_SCRATCH/pdca-builder-1192-v6/` (the tested
  diff and three comparison copies, the production-only diff, two scratch index files,
  `xtask-ci.log`), 664K in all. The gate's docs render also left
  `$PDCA_SCRATCH/wyrd-docs-build-82518/`. I did not `rm` either: the harness owns that root
  and reclaims it.
- The worktree holds the patch applied, with the new test file marked intent-to-add
  (`git add -N`) so `git diff` includes it.
