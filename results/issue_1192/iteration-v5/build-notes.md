# Build notes — #1192 (iteration 5): an aws-chunked body ends where its transport ends

## Read this first

**The patch and the test are the same bytes as iterations 3 and 4.** I did not change them, and
I am saying so up front because the carry-forward tells me not to re-submit unchanged.

- `patch.diff` sha256 `30326fc5…fccac0`, `cmp`-identical to `iteration-v4/patch.diff`.
- `s3_aws_chunked_body_end.rs` sha256 `6fd9f105…aaac20`, identical to the copy in the patch.

Why unchanged is the honest answer here:

- The round-3 and round-4 carry-forward blocks (`brief.md:146-154`) each name **one** finding,
  and it is the same one: the reviewer's *T4 Contribution* row. The reviewer says it cannot
  corroborate the brief's prior-art search because its checkout "has one synthetic commit, no
  remote and no PR records".
- That is a limit of the reviewer's sandbox. It is not a defect in the code or the test. No
  edit to either can give the reviewer a git history it is not shown.
- No approach was rejected in rounds 3 or 4. So there is no rejected approach to avoid, and
  inventing a code change to look busy would add risk to a patch that drew no code finding in
  two straight rounds.
- I looked for an honest way to hand the reviewer the evidence and found none. The only things
  the reviewer sees from me are the patch and the test. Prior-art search output does not belong
  in source comments. Writing a side file into the bundle to get around the withholding of
  these notes would defeat a control the harness sets on purpose. I did neither.

What I did do this round, from scratch rather than on trust:

1. Read the patched decoder and its two callers again as a reviewer would
   (`dispatch.rs:293-316`, `multipart.rs:300-308`). Found nothing to fix.
2. Re-proved red→green on the current base (counts below).
3. Re-ran the project gate, the formatter, the spell check and the commit hook's secret scan.
4. Ran the new test six more times to check its timed legs are stable.
5. Redid the prior-art search on the real history, so the human can clear the row in one read.

**For the human — this is a harness matter, not a patch matter.** The auto-iterate loop has
now rebuilt three times (rounds 3, 4, 5) for a finding the builder cannot act on. This is
attempt 5 of `max_auto_iters = 5`, so the bundle should stop for you after this Check. If the
reviewer raises the same row again, that is expected: nothing it can see has changed. The need
to raise upstream (eduralph/pdca-harness): a finding the reviewer itself says it cannot check
in its sandbox should go to the human, not trigger a rebuild. I have not filed anything.

I did **not** use the `NEEDS-HUMAN external dependency` marker for this. That marker is for
something the builder lacks to build or exercise the fix. I lack nothing: the fix builds, the
test runs, and I can reach the history. Using it would put a second, mislabelled item in §6.

## Base

- Cycle worktree: `f3bca219dcfb3ea62eccba925e7c4ef96b1b9a8a`
  (`pdca-integration/main-rc66e359f574e` = `origin/main` `20d7937` plus #668 `f69e011`).
- `git ls-remote origin refs/heads/main` on 2026-12-11: `20d793748778290c87711c521906f5e1ce4dae38`.
  `main` has not moved since the brief was written.
- The patch applies to both trees: `git apply --cached --check` against a scratch index of
  `20d7937` and of `f3bca21`, both clean. Nothing touches the decoder between them
  (`git log 20d7937..HEAD -- crates/gateway-s3/src/streaming.rs crates/gateway-s3/src/streaming/`
  is empty). #668 adds lines to two files this patch also touches (`error.rs` +9,
  `06-runtime-view.md` +4), in different places.
- Line cites below are on `f3bca219` with the patch applied, unless marked `base`.

## Prior-art check, redone on the real history (2026-12-11)

The evidence the reviewer could not reach. Run from the cycle worktree (it shares the target's
full object store) and with `gh` against `getwyrd/wyrd`.

1. **Every commit that touched the decoder** on `origin/main` `20d7937`
   (`git log 20d7937 -- crates/gateway-s3/src/streaming.rs crates/gateway-s3/src/streaming/`):
   - `fbc8e08` 2026-12-05, the module split (PR #1149)
   - `1a7eff0` 2026-10-16, single-PUT ceiling from headers (#671, PR #899)
   - `a6c03d6`, `e25e8eb`, `4e03e0a` 2026-07-18, trailer framings (#505, PR #595)
   - `47bd35c` 2026-07-06, the gateway itself (#448)

   None changes the no-trailer terminator (base `streaming.rs:421-431`) or who owns the reader
   (base `:196-223`, the spawn at `:204`). #505 added the trailing-bytes refusal for
   `-TRAILER` only (base `:563-573`). That is the rule this patch extends.
2. **Pull requests, every state** (`gh pr list --state all --search <term>`, terms
   `aws-chunked`, `streaming.rs`, `terminating chunk`, `IncompleteBody`, `chunked body`,
   `reader task`). The hits that touch the decoder are #448, #595, #899 and #1149, all merged
   and listed above. #1187 (open, #668) calls `decode` (`multipart.rs:302`) and does not change
   it. It is the only open PR on the repo.
3. **Closed without merging** — the half the reviewer asked about.
   `gh pr list --state closed --search "is:unmerged" --limit 1000` returns 26 PRs. I asked for
   each one's file list and filtered for any path under `crates/gateway-s3`: **none**. 23 of
   the 26 are dependabot dependency or CI bumps (I read all 23 titles). The other three are
   #647 (segmented chunk maps, 50 files), #400 (a proposal doc, 1 file) and #336 (an ADR, 3
   files).
4. **Issues** (`gh issue list --state all --search aws-chunked`): none closed as "not planned".
   Closed: #505 and #671 (both fixed, above), #852, #853, #956 (validation-client briefs).
   Open: this issue; its siblings #1193 (by the brief) and #1194; #1191 (the front-door
   deadline this patch defers to); #508 and #513 (the multipart parents); #912, #1188, #970,
   #741, #614 (none is about where a decoded body ends or who owns the reader).

Conclusion: no duplicate work and no previously rejected work on this path. This agrees with
the brief's Prior-art line (`brief.md:117`).

## The change

1. **End rule.** After the plain terminator the decoder reads the transport to its end
   (`crates/gateway-s3/src/streaming.rs:470-476`, the call at `:475`). It uses the same helper
   as the `-TRAILER` path (call at `:613`, helper at `:623`), which is the refusal the brief
   says to mirror (base `:563-573`), lifted into one function. A byte past the framing is
   `StreamingError::Framing` → `400 InvalidRequest`.
2. **Short transport.** A source error becomes `streaming::IncompleteBody` (type at `:156`,
   wrapped at `:361`). The source error is kept as its `source()` (`:165`), so the error log's
   cause chain (`error.rs:73-89`, used at `:144` and `:155`) still names the root cause.
   `crates/gateway-s3/src/error.rs:259-269` answers it `400 IncompleteBody`, the same code and
   words #668 uses for a body that did not arrive whole (`multipart.rs:282-289`).
3. **Reader owned by its consumer.** `decode` (`:249-266`) spawns no task. It returns
   `stream::unfold` over the `Decoder` (`:254`), so the decoded stream owns the source and
   dropping the stream drops the source at once. This replaces base `:196-223` (the `mpsc`
   channel at `:203`, the detached `tokio::spawn` at `:204`). `tokio-stream` leaves the
   gateway's manifest (`crates/gateway-s3/Cargo.toml:39-40`) and `Cargo.lock`.
4. **Deferral markers.** `deferred: #1191` at `:52`, `:474`, `:622`. The wait for the
   transport's end has no deadline here. The front door has none either
   (`crates/gateway-s3/src/lib.rs:303`, `axum::serve`). The brief puts that deadline out of
   scope and #1191 tracks it.
5. **Docs currency.** `docs/design/architecture/06-runtime-view.md:24`, one paragraph on where
   an aws-chunked body ends and how the decode is owned.

Size: `streaming.rs` +98/−41, `error.rs` +11, `Cargo.toml` +1/−2, `Cargo.lock` −1, docs +2,
the test +926 (`git apply --numstat patch.diff`).

Both callers get the fix because both call the one `decode`: PutObject (`dispatch.rs:305`) and
#668's multipart body check (`multipart.rs:302`). The brief's invariant asks for that.

## Alternatives, with their cost

- **Keep the spawned reader; abort it on drop and join it before reporting the end.** This was
  iteration 2. Cost, measured on `iteration-v2/patch.diff`: `streaming.rs` +126/−12 (net +114
  lines) against +98/−41 here (net +57). It also adds a new concurrent lifecycle (spawn, abort,
  join), for which the rubric asks seeded Tier-0 coverage. The DST build does not compile
  `wyrd-gateway-s3`, so that coverage could not be written there. Round 2 was rejected on
  exactly that. With no task there is no such lifecycle: the invariant "no task that reads a
  request body outlives its consumer" holds because there is no task.
  What the no-task form gives up: the base's read-ahead of up to 4 chunks (base `:203`). I did
  not measure throughput. Chunk verification is CPU work that ran on the same runtime either
  way.
- **Guard only the PutObject arm** (check for leftover bytes in `dispatch.rs` after the
  decode). Smaller, about 10 lines, but the brief rules it out by name: "Guarding the
  PutObject arm alone does not meet it." #668's body check would keep the fault.
- **A second entry point for strict callers** (what #669 iteration-v2 did). The brief rules it
  out: it "left PutObject on the old path".
- **Wrap source errors as `IncompleteBody` on the no-trailer framing only.** About 3 lines (a
  test of `self.ctx.trailer` at `:361`). It would keep a torn `-TRAILER` body at the base's
  `500`. But then one transport fault answers `400` on one framing and `500` on the other.
  This is a judgement call for the human; see the last section.

## The test — `crates/server/tests/s3_aws_chunked_body_end.rs` (new)

Seven tests. All use only the base's public API, so the red leg fails by assertion, not by a
build error.

| Brief leg | Test (line) | Drives |
|---|---|---|
| A | `bytes_after_the_terminating_chunk_are_refused_and_nothing_is_written` (`:340`) | real gateway over loopback TCP |
| B | `a_body_short_of_its_content_length_waits_then_is_refused_incomplete` (`:372`) | same |
| C | `a_well_formed_body_is_still_accepted_promptly` (`:428`) | same |
| D | `dropping_the_decoded_stream_releases_a_source_that_sends_nothing` (`:501`) | public `decode` |
| E | `the_decoded_stream_ends_only_when_its_transport_does` (`:561`) | public `decode` |
| (extra) F | `a_transport_that_dies_before_its_end_never_ends_the_stream_cleanly` (`:667`) | public `decode` |
| (extra) G | `seeded_orders_of_transport_and_consumer_keep_the_end_rule` (`:789`), 256 seeds | public `decode` |

F and G go beyond the brief. F came from round 1's finding (a source that panics must not look
like a clean end). G is the seeded coverage round 2 asked for.

### Runs this iteration

Command: `cargo test -p wyrd-server --test s3_aws_chunked_body_end`, under `timeout 580`, in
the cycle worktree.

- **GREEN, fix applied:** `test result: ok. 7 passed; 0 failed` (2.29 s). Six more runs
  afterwards: 7 passed each time (2.20 s to 2.37 s).
- **RED, production reverted, test kept** (`git apply -R` of the production hunks only):
  `test result: FAILED. 1 passed; 6 failed` (1.11 s). All six fail by assertion:
  - A `:357`: `left: (200, None)`, `right: (400, Some("InvalidRequest"))`.
  - B `:393`: "the PUT must not be answered while its declared bytes have not arrived (read
    Ok(Ok(1)))".
  - D `:541`: "the reader still holds the source 1 s after its decoded stream was dropped".
  - E `:583`: "must neither end nor fail while its transport is still open after the
    terminator: Ok(None)".
  - F `:697`: `left: "a clean end"`, `right: "an error"`.
  - G `:844`: "seed 0: End after 17 of 17 frames … must stay pending … Ended".
  - C passes. It is the guard, green on both trees, as the brief says.
- After the red run I re-applied the production hunks and checked `git diff` is byte-identical
  to `patch.diff`. I checked again after the gate run.

Why `cargo test` under `timeout` and not `engine/scripts/run-verify.sh`: that script adds a git
worktree beside the repo (`../wyrd-verify-<lane>`), outside the two roots I may write to. It
runs the same `cargo test` (`run-verify.sh:441`). `cargo xtask` has no single-test subcommand.
Check's C4-verify runs the script itself. The whole-gate run below uses the configured runner.

### Gate and commit hooks

- `./engine/xtask.sh ci` (the configured C4-ci runner) on the patched worktree, under
  `timeout 2700`: **`xtask ci: all checks passed`, exit 0.** No `FAILED` or `panicked` line in
  the log. The prose gates ran (`typos`, docs lint, docs render), not skipped. Inside it:
  - the new file: 7 passed;
  - the suites the brief says must pass unchanged: `s3_streaming_trailer` 11,
    `s3_http_wire` 19 (includes `streaming_interop`), `s3_put_object_ceiling` 11, the
    `wyrd-gateway-s3` unit tests 99 (19 of them `streaming::tests::`);
  - #668's `s3_multipart_sessions` 12 (its body check calls `decode`);
  - `cargo-machete` (so the dropped `tokio-stream` leaves nothing unused), `cargo deny`,
    `xtask statics`, and the `--cfg madsim` DST clippy and tests.
- `cargo fmt --all -- --check`: clean.
- `typos` 1.48.0 on the six touched files: clean. The brief's one external dependency is
  present.
- The target's commit hook (`.pre-commit-config.yaml`) is a secret guard. No touched path
  matches its machine-local-file pattern. `gitleaks stdin --no-banner --redact
  --ignore-gitleaks-allow` (8.30.1, the hook's pinned version) on each touched file: clean.
  That includes the test file, which uses the AWS documentation example keys as other server
  tests do.

## Refute-your-own-test (forced)

- **(a) Genuine red?** Yes. I reverted the production hunks and re-ran: 6 of 7 fail by
  assertion (A, B, D, E, F, G). C, the guard, passes as designed.
- **(b) Production path?** Yes. A to C drive the real `S3Gateway::serve` router, the SigV4
  verifier, `streaming::decode` and the PUT write path over real TCP, with the redb and fs
  stores (the brief's "only the stores are local"). D to G call the production
  `streaming::decode` directly. The only test-made part is the byte source, and controlling
  that source is the point of those legs.
- **(c) Fixture includes the fault?** Yes. A puts five real extra bytes on the wire, counted in
  `Content-Length`. B sends a real short body, holds the socket open for 1 s, then really shuts
  down its write half. D's source really stays pending. E's source really stays pending after
  the terminator, then really ends or really errors. F's source really panics. G's seeds cover
  end, extra bytes, fault and drop at seeded frame positions.

## Self-review against the target's review rubric

Read the diff once more against each point of `AGENTS.md` § Review rubric & protocol.

- *One clock per lifecycle:* production adds no clock read. The test reads wall time only for
  SigV4 request dates (its header comment says so, `:32-33`) and tokio time for its waits.
- *Narrow seams, dependency direction:* the change stays inside `gateway-s3`. No new seam.
- *No DST-reachable global state:* none added. `xtask statics` is clean.
- *`forbid(unsafe_code)`:* no new crate root. The test file carries it (`:31`).
- *Docs currency:* PutObject's answers change, so `06-runtime-view.md:24` is updated.
- *Protocol input:* this is the fix. A body is taken only when the transport delivered exactly
  its framing, with the declared `Content-Length` enforced through to the transport's end.
- *Await discipline:* no spawned task remains. One wait has no deadline (after the
  terminator). It is marked `deferred: #1191` at `:52`, `:474` and `:622`, which the reviewer
  protocol treats as settled.
- *Test fidelity:* the seeded campaign G covers the orders of transport events and consumer
  polls. The DST build does not compile `wyrd-gateway-s3`, so madsim cannot reach this code.
- *Grammar, serialization identity, transactions, probes, workflow edits:* not touched.

## Judgement calls the human should see

- **T4 Contribution (prior art).** The search above is the evidence. The reviewer cannot reach
  history in its sandbox, so this row needs your eye, not another build.
- **A torn `-TRAILER` body now answers `400 IncompleteBody`.** On the base it answered `500
  InternalError` (a source error fell to the last arm, base `error.rs` `_ =>`). The wrap at
  `streaming.rs:361` is shared by both framings. The brief lists "the `-TRAILER` framings'
  behaviour" as out of scope, and also asks that the invariant hold on every path that decodes
  aws-chunked. I read those as pulling in different directions on this one answer, so I left
  the uniform `400` and flag it. Narrowing it is the 3-line alternative above. A torn plain
  signed or `UNSIGNED-PAYLOAD` PUT still answers `500`: those arms hand the raw body straight
  to the write path (`dispatch.rs:319-343`) and never reach the decoder. The brief puts them
  out of scope.
- **Deferred findings.** `deferred-findings.json` is marked "not build work". I did not read it
  and did not act on it.
- **Decoder without a task.** In scope ("who owns the reader it starts"). It removes the
  base's read-ahead. Not measured.
- **Departure from #669's sign-off text, restated as the brief asks:** the "progress signal" in
  that text is not built. The brief's Scope excludes it, and the human accepted that exclusion
  in `results/issue_669/split-proposal.md` (child-1) on 2026-12-11.

## Left behind

- Scratch, under the harness's own root: `$PDCA_SCRATCH/pdca-builder-1192-redleg/` (three
  diffs, two scratch index files, `xtask-ci.log`), 548K in all. I did not `rm` it: the harness
  owns that root and reclaims it.
- The worktree holds the patch applied, with the new test file marked intent-to-add
  (`git add -N`) so `git diff` includes it.
