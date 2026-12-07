# build-notes — #939 smoke scenario, iteration 6 (carry-forward from iteration 5)

Base: `origin/main` = `359fbbe78ffd1ebb6724c8b4f94818f5e5105e71` (the worktree's HEAD, detached).
The slices this one builds on (#955, #956, #744, #853) are on `main` now, so there is no
integration branch under it any more. I applied `iteration-v5/patch.diff` to that commit first
(it applies; one docs hunk lands 2 lines lower) and changed only what the iteration-5
carry-forward names. `patch.diff` is `git diff HEAD` of the worktree, so it applies to
`359fbbe` with no offset. That also answers the advisory gate line "patch.diff does not apply
on origin/main". Every `path:line` below is on the worktree with the patch applied.

What I read: `brief.md`, and three of my own earlier artifacts for this issue —
`iteration-v5/patch.diff` (the starting point), `iteration-v5/build-notes.md`, and
`iteration-v4/build-notes.md:185-241` (how reds (1)–(13) were staged). I did not open any
`check-*` file, `SUMMARY.md`, or `deferred-findings.json`.

## What the carry-forward asked, and what changed

The finding (`crates/validate/src/smoke/observe.rs:99` in iteration 5): an endpoint reads the
whole upload, answers `200` with a valid strong `ETag` and `Transfer-Encoding: chunked`, and the
connection is lost before the empty body's terminal chunk. Nothing that arrived is wrong. The
SDK's body-read error became `S3Error::Unreadable`, the adapter mapped every `Unreadable` to
`Body::Unreadable`, and the matrix reported FAIL `protocol on PutObject` (exit 4) where the
honest verdict is INCONCLUSIVE (exit 3).

Why it happened: `S3Error::Unreadable` carries a status and a sentence. By the time the adapter
sees it, "the connection ended the body" and "the body's bytes are wrong" look the same. The
one place that can tell them apart is where the client reads the body the SDK is buffering.

The fix records the cut there, as a typed fact beside the call's outcome, and the adapter maps
it to `Body::Cut` with the count of bytes that had arrived. The matrix is untouched: its
`no_body` rule already reads a cut after 0 bytes as unproved and a cut after any byte as
`protocol` (`matrix.rs:1316-1323`, read only).

Production:

- `crates/validate/src/s3/response.rs:227-249` — new `BodyCut { received, detail }` and its
  `Display`.
- `response.rs:251-272` — `cut_by_the_connection(e)`: true when the failed read has an
  `io::Error` in its source chain whose kind is not `InvalidInput` or `InvalidData`. hyper
  1.12.0 (the version in `Cargo.lock`) reports a connection that closed before the body's end
  as `UnexpectedEof` (`proto/h1/decode.rs:160-164`, `:255-259`, `:491-497`) and chunk framing
  it received and cannot read as `InvalidInput` / `InvalidData` (`:266-283`, `:366-679`). A
  failure with no `io::Error` under it is not a cut: the guard's own refusals (`Refusal`,
  `response.rs:186-225`: unusable framing, over budget, a body byte on a PUT/DELETE success)
  and the connector's findings after the body ended (`s3/wire.rs:244-276`).
- `response.rs:276-303` — `ResponseGuard` gains `cut: Option<Arc<OnceLock<BodyCut>>>`;
  `buffered(cut)` takes the slot (was `buffered()`), `streaming_success()` sets `None` (a GET
  reports its body another way and is unchanged).
- `response.rs:392-438` — `Budgeted` (the wrapper that counts the SDK-buffered body) carries
  the slot and, when a frame is an error that `cut_by_the_connection` accepts, stores
  `BodyCut { received: this.received, detail }` (`:426-435`). The error itself is passed on
  unchanged.
- `response.rs:23-27` (module doc), `:33`, `:35`, `:48` (imports; `error_chain` and
  `source_of` already exist at `s3/body.rs:354`, `:366`).
- `crates/validate/src/s3.rs:98` — `pub(crate) use response::BodyCut`.
- `s3.rs:697-727` — `Seen { head, cut }` (what a PUT or a DELETE saw of its response) and the
  private `Recorded` pair of slots with `seen()`.
- `s3.rs:282-318` — `put_object_seen` now returns `(Result<PutOutcome, S3Error>, Seen)` (was
  `(…, Option<Head>)`); `put_recording` takes `&Recorded` and attaches both interceptors
  (`:316-317`). `s3.rs:388-403` — `delete_object_seen` the same. The public `put_object` and
  `delete_object` are unchanged in signature and in what they return: a cut is still
  `S3Error::Unreadable` there, which the sibling test file
  `tests/s3_client_nonconforming_responses.rs` pins and which passes unmodified (28 passed).
- `s3.rs:47-48` — module doc sentence.
- `crates/validate/src/smoke/observe.rs:99-122` — `of_error(e, seen)`: the `Unreadable` arm
  (`:110-116`) is `Body::Cut` when `seen.cut` is set, `Body::Unreadable` otherwise.
  `:124-133` — `of_cut`: `Body::Cut { arrived: Arrived::Count(cut.received), why }`.
  `:161`, `:179` — `put(result, seen)` and `deleted(result, seen)`. `:80`, `:202`, `:421` — the
  three callers with nothing seen pass `&Seen::default()`. `:7-9`, `:84-98`, `:150-160` — doc
  comments.
- `crates/validate/src/smoke.rs:663-669`, `:789-790` — the two call sites. `:47-51` — the
  module doc's "Stopping" paragraph. `:18` — a doc link to a private function, written by the
  iteration-5 patch, is now plain backticks (see "Commit-readiness").
- `docs/design/architecture/05-building-block-view.md:309` — the #939 paragraph: "a head that
  arrived is an answer even when a deadline, or its connection closing, then cuts its body,
  and such a cut is never itself a fatal fact: only what arrived before it can be".

Not touched: `matrix.rs`, `capability_matrix.rs`, `cli_surface.rs`, `Cargo.toml` beyond
iteration 5's one line, any gateway or `wyrd-*` crate.

What a PUT's answer now reads as (status 200, strong `ETag`, upload read whole):

| after the head | client records | matrix body | verdict | exit |
|---|---|---|---|---|
| chunked, connection closes before any chunk | cut, 0 bytes | `Cut{Count(0)}` | unproved | 3 |
| chunked, `zz\r\n` (size line not hex), close | no cut | `Unreadable` | `protocol` | 4 |
| chunked, a size past `u64`, close | no cut | `Unreadable` | `protocol` | 4 |
| chunked, `1\r\nx\r\n` (one body byte), close | no cut (the guard refuses the byte) | `Unreadable` | `protocol` | 4 |

A DELETE gets the same record through the same guard. Its verdicts do not change: a `204` has
no body to cut, and any other status is fatal by its status (unit test at `observe.rs:780`).

Test (`crates/validate/tests/smoke_loopback.rs`, the brief's file, 40 legs, was 38):

- `:659-663` `Edit::Rechunked(after)` and its arm at `:1168-1182`: the relay takes the
  gateway's own answer, asserts it has no body, drops `Content-Length`, adds
  `Transfer-Encoding: chunked`, appends `after`, and closes.
- `:856-866` `hex_size` / `chunk_size`, `:919` `unchunked`: the relay's own reader of chunked
  bodies no longer panics on a size line that is not hex (the relay now sends one).
- `:2864-2907` `put_answer_rechunked(after, run_id, case)`: one run against the real gateway.
  It asserts, whatever `after` is: the PUT is the run's last request; the gateway answered it
  `200` with a strong `ETag`; the answer the client got is chunked with no `Content-Length`;
  the key is on the gateway with the bytes the run sent, and the report lists it as left in
  place (`assert_still_there_and_listed`).
- `:2910` `d_a_put_answer_its_connection_cut_is_inconclusive_and_its_key_is_kept` — `after`
  is empty. Exit 3; stderr holds `smoke INCONCLUSIVE — PutObject not proved: 200 cut off after
  the head: the connection ended the response body after 0 bytes, before its framing did`
  (the client's own sentence for the cut, `:2917-2925`); stdout holds `unproved: PutObject:
  200 cut off after the head`; no `fatal:` line.
- `:2935` `d_a_put_answer_with_bytes_that_are_wrong_stays_protocol` — the three contrast rows
  of the table. Exit 4 and `fatal: protocol on PutObject:` each.
- `:57-61` — the module doc's (D) bullet.

Unit tests in `observe.rs` (`mod tests`, real `S3Client` against a loopback socket, no relay):
`:672` cut on a 200 → unsettled; `:704` bad chunk framing → no cut recorded, `protocol`; `:733`
a 503 whose 10-byte body is cut after 4 → `received == 4`, `Cut{Count(4)}`, fatal by status;
`:780` a DELETE's 200 cut mid-body → still fatal as a 200. The three earlier unit tests moved
to the `(result, seen)` shape with no change in what they assert.

## Decisions, and what was ruled out

- **Record the cut where the body is read, not where the error is named.** `Budgeted` sees the
  raw read error before the SDK wraps it, and it is the only place that has the byte count.
  This removes the cause (the fact was dropped) rather than guessing it back later.
- **"Any I/O error except the two decoder kinds" rather than a list of cut kinds.** Both are
  one line. With a list (`UnexpectedEof | ConnectionReset | ConnectionAborted | BrokenPipe |
  TimedOut`), an OS error I did not think of (`HostUnreachable`, `NetworkDown`, `Other`) would
  be FAIL `protocol`, which is the same defect again for a rarer error. With the exclusion, a
  hyper release that used a third kind for bad framing would read as INCONCLUSIVE, which
  claims less. Reds 17 and 18 pin both excluded kinds.
- **Ruled out: a new `S3Error` variant** (say `S3Error::Cut { status, received, detail }`).
  `S3Error` is the crate's public error enum, so that is a public API change, and
  `tests/s3_client_nonconforming_responses.rs` names `Unreadable` at 21 places, some of them
  for a body its connection closes early (`:1241`, `:1417`, `:1430` there). Those would have to be
  edited, in a test file that belongs to #853. The chosen change adds no public item and
  leaves that file as it is.
- **Ruled out: looking for the `io::Error` inside the `SdkError` in `classify`**
  (`s3.rs:431-467`). About 6 lines and no new type, so smaller than the 86 lines added to
  `response.rs`. But it has no byte count (the SDK does not keep one), so a cut could only ever
  be `Count(0)`, and it rests on how `aws-smithy-runtime` wraps a body-read error, which is
  not a documented contract and would change without a compile error.
- **Ruled out: mapping every guard refusal through `BodyFailure`** as the verbs the client
  reads itself do. It would turn "over the budget" into a cut too, and has no variant for "a
  body byte on a PUT success". Both must stay fatal.
- **The count.** For a PUT's or a DELETE's 2xx the count is always 0 when a cut is recorded,
  because the guard refuses the first body byte before any cut can follow it. It is non-zero
  only for error statuses, where the status already decides the row. I kept it because it is
  the client's own measurement and costs one field; an assumed 0 would be a claim.
- **Same answer, same verdict, whether the connection stalls or closes.** Iteration 5 already
  read "head, then a deadline" as a cut with count 0 (`observe.rs:135-148`). A close now reads
  the same way. The head's own facts (its status, its `ETag`, a length it declares) are judged
  by the matrix exactly as before in both cases; only the body's reading changed.

## Items for the human

- ⚑ **One path still ends FAIL without proof, and I left it.** After a response's framing is
  complete, the connector checks the socket for stray bytes. A reset or abort there already
  counts as "nothing followed" (`s3/wire.rs:216-221`). Any other local socket error becomes
  `State::Lost` (`wire.rs:273-276`, `:340-349`), a plain string with no `io::Error` under it,
  so for a PUT or a DELETE it still maps to `Body::Unreadable` and FAIL `protocol`. Making it
  a cut needs a small typed error in `wire.rs` (about 12 lines) plus one `||` in
  `cut_by_the_connection`. I did not add it because no test can stage it: it needs `peek` on
  the client's own socket to fail with an unusual error after a complete response. It would
  be an untested line in a file from #853.
- ⚑ **The verbs the client reads itself are more lenient than this fix.** `read_whole`
  (`s3/answer.rs:558-612`, from #955) reports every failed read that is not an overrun as
  `BodyFailure::Transport`, bad chunk framing included, and the adapter maps that to a cut.
  So a GET whose chunk-size line is not hex is INCONCLUSIVE, while the same bytes on a PUT are
  FAIL. That is outside this carry-forward (and outside this slice's files), so I did not
  change it. `cut_by_the_connection` could be reused there if you want one rule.
- `cargo doc -p wyrd-validate --no-deps` fails on `main` itself at `crates/validate/src/sizes.rs:340`
  (a public doc links the private `Tuning::check`). Not from this patch, and neither `xtask`
  nor the workflows run `cargo doc`. The same check showed one such link from the iteration-5
  patch at `smoke.rs:18`; that one is fixed here.
- The advisory C5 line (14 missed mutants) is not addressed as such; the sign-off text did not
  ask for it. This round's new production lines each have a red below (14–19).
- Carried from iteration 5, unchanged: the `301 PermanentRedirect` reading and the #745 note
  (`iteration-v5/build-notes.md:80-89`).
- None of the brief's stop conditions arose on today's `main`: (A) passes, there is no
  `unexpected-support` from the multipart rows, and the ranged-GET flip shows no other fatal
  class.
- No external dependency beyond the brief's two was needed. `typos` and the docs renderer's
  Python modules are both installed here.

## Demonstrated reds

**Full red→green through the project's runner** (`engine/scripts/run-verify.sh`, the
C4-verify gate, `PDCA_BUNDLE=results/issue_939`, base `origin/main`, under `timeout 3000`):

```
run-verify.sh: GREEN — cargo test -p wyrd-validate --test smoke_loopback (fix applied)
test result: ok. 40 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.32s
run-verify.sh: RED — cargo test -p wyrd-validate --test smoke_loopback (production reverted, test kept)
test result: FAILED. 0 passed; 40 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s
run-verify.sh: PASS — red without the fix, green with it (40 test(s) ran red).
```

The red half fails by assertion, with no compile error in the log: the base binary prints
"configuration resolved; no requests were issued … INCONCLUSIVE" and exits 3, so every leg
that expects 0, 2 or 4 fails on the exit status, and every leg that expects 3 (the new cut
leg included) fails on what the relay recorded or on the outcome line.

**One mutation of production at a time**, each compiled warning-free under the workspace's
`warnings = "deny"`, the named legs run with `timeout 900 cargo test -p wyrd-validate --test
smoke_loopback -- --exact <leg>` (the command `run-verify.sh` itself runs; `--lib` in place
of `--test smoke_loopback` for the one unit leg, 16), the file then written back and its sha256 compared. All 19 went red (14, 15 and 19 were run again after
the last edit to the test file; the others ran on the file as it was one assertion earlier):

| # | mutation | leg that failed | how it failed |
|---|---|---|---|
| 1 | bulk-deleted keys dropped from the record on the `<DeleteResult>` alone | `d_a_bulk_delete_acknowledged_and_not_done_is_oracle_and_leaves_the_keys_listed` | `left in place: "smoke-d-ack/s1/1"` not in the output |
| 2 | bucket probes name a valid derived name (`wyrd-validate-probe-…`) | `d_create_bucket_…` and `d_delete_bucket_answered_2xx_is_unexpected_support_on_a_forbidden_name` | the probe named a bucket "which S3's bucket-naming rules allow" |
| 3 | a `*` ETag accepted and reused (the PUT's verdict ignored) | `d_a_malformed_etag_is_protocol_on_put_and_never_sent_back` | "the malformed tag was sent back: If-None-Match `*`" |
| 4 | the 2xx head dropped on a cut body | `b_a_get_bucket_location_200_cut_mid_body_is_still_unexpected_support` | exit status |
| 5 | the `--scenario` check removed | `e_workers_scenario_and_duration_are_typed_before_any_request` | "(E) --scenario endurance: exit status" |
| 6 | a day computed as `24 + 60 * 60` seconds | same (E) leg | "--duration 1d is not echoed as 86400 s" |
| 7 | `+git.unknown` accepted as a version | `c_the_release_comes_from_the_server_header_or_the_flag_and_an_unknown_one_writes_nothing` | exit status for `Server "0.0.0+git.unknown"` |
| 8 | the occupied-prefix check removed | `d_an_occupied_run_prefix_refuses_the_run_and_writes_nothing` | exit status |
| 9 | `--duration` ignored (one sweep, then PASS) | `e_smoke_repeats_its_sweep_until_the_duration_has_passed` | "the run stated 0.259 s of the 2 s asked" |
| 10 | the whole-GET check compares length only | `b_one_wrong_byte_in_a_whole_get_is_integrity_and_stops_the_run` | exit status |
| 11 | the single-object DELETE left out of the sweep | `a_smoke_run_passes_against_loopback_and_leaves_nothing_but_what_was_there` | "(A): exit status" |
| 12 | the ranged-GET check compares length only | `b_one_wrong_byte_in_a_range_is_integrity_and_stops_the_run` | exit status |
| 13 | the probe-bucket absence check removed | `d_a_probe_bucket_listing_answered_200_stops_the_run_before_any_write` | "the run listed no probe bucket" |
| 14 | **iteration 5's defect**: `cut_by_the_connection` always `false` | `d_a_put_answer_its_connection_cut_is_inconclusive_and_its_key_is_kept` | exit 4 where 3 is expected |
| 15 | the over-correction: `cut_by_the_connection` always `true` | `d_a_put_answer_with_bytes_that_are_wrong_stays_protocol` | exit 3 where 4 is expected (size line not hex) |
| 16 | the count before a cut dropped (`received` forced to 0) | unit `smoke::observe::tests::a_put_answered_503_whose_body_the_connection_cuts_keeps_its_count_and_its_status` | "the cut the client recorded" differs |
| 17 | only `InvalidInput` excluded | `d_a_put_answer_with_bytes_that_are_wrong_stays_protocol` | exit status on "a chunk size past u64" |
| 18 | only `InvalidData` excluded | same | exit status on "a chunk-size line that is not hex" |
| 19 | `BodyCut`'s sentence drops its count | `d_a_put_answer_its_connection_cut_is_inconclusive_and_its_key_is_kept` | "the outcome does not say why" |

Reds (1)–(13) are the brief's list, in its order and numbering. Also checked before the fix
was written: the new cut leg run against the iteration-5 production failed with
`wyrd-validate: smoke FAIL — protocol on PutObject: answered 200 with a body`, exit 4 against
3. That is the reviewer's finding reproduced through the real binary.

## Refuting my own test

- **(a) Genuine red?** Yes, at three depths. With production reverted, all 40 legs fail by
  assertion, not by a compile error (run-verify above). With only this round's rule reverted
  (red 14), the new cut leg fails on the exit status. With the rule over-applied (red 15), the
  contrast leg fails. So the pair of new legs holds the rule from both sides.
- **(b) Production path?** Yes. Every relay leg runs `env!("CARGO_BIN_EXE_wyrd-validate")`,
  the shipped binary, against the in-process Wyrd gateway. In the new legs the gateway itself
  reads the upload, stores the object and writes the `200` and the `ETag`; the relay changes
  only how that answer is framed and then closes. The cut is detected by the production
  connector, hyper, the production guard and the production adapter. The four new unit tests
  drive the real `S3Client` over a real loopback socket; none of them builds an `S3Error` or a
  `Seen` by hand to feed the adapter.
- **(c) Fixture includes the fault?** Yes. The truncated answer is really sent: the leg reads
  the relay's record and asserts the client got `200`, a strong `ETag`, `transfer-encoding:
  chunked`, no `content-length`, from the gateway, and that this PUT is the last request of
  the run. The "fully consumed PUT" half is checked on the gateway: the key holds the bytes
  the run sent. The "key retained" half is checked twice: on the gateway and in the report's
  `left in place` list.

## Commit-readiness

- `cargo fmt -p wyrd-validate -- --check`: clean.
- `cargo clippy -p wyrd-validate --all-targets -- -D warnings`: clean.
- `timeout 1500 cargo test -p wyrd-validate`: every target green, 283 tests. `cli_surface.rs`
  is unmodified (21 passed); `s3_client_nonconforming_responses.rs` is unmodified (28 passed);
  `smoke_loopback.rs` 40 passed; the lib's unit tests 14 passed (7 of them in `smoke::observe`).
- `typos` over the 11 touched files: clean.
- The target's commit hook is a secret guard (`.pre-commit-config.yaml`): it refuses
  machine-local files and runs gitleaks 8.30.1 with its built-in rules and
  `--ignore-gitleaks-allow` over each staged file. I ran that same scan (`gitleaks stdin
  --no-banner --redact --ignore-gitleaks-allow`, same version, built-in rules) over each of
  the 11 files: clean. The patch adds no machine-local file. The test credentials in
  `smoke_loopback.rs` do not trip it.
- The project gate, `./engine/xtask.sh ci` (`cargo xtask ci` in the worktree, under `timeout
  5400`): `xtask ci: all checks passed`, exit 0, on the final tree (240 test binaries
  reported `ok`, none `FAILED`; `smoke_loopback` 40 passed inside it; the `statics`,
  `unsafe-guard`, `blackbox-guard` and `deploy-guard` steps passed, as did the simulation
  tests). It was run twice: once before the last test-only assertion was added, once after.
  Both passed.
- `git diff HEAD --check`: no whitespace errors. `git apply --check -R patch.diff` in the
  worktree passes, so the bundle's patch is exactly the worktree's diff against `359fbbe`.
- Size: 11 files, +5893 −58 (iteration 5: 10 files, +5408 −52). This round adds
  `s3/response.rs` (+86), about +40 in `s3.rs`, +234 in `observe.rs` (most of it unit
  tests), +3 in `smoke.rs`, and +128 in the test file.

Self-review against `AGENTS.md` "Review rubric & protocol" (`:137-206`):

- *Protocol input* ("torn, truncated, or oversize input is indeterminate or an error — never
  silently accepted"): this is the rule the fix restores for a truncated PUT answer. Truncated
  → indeterminate (exit 3). Malformed → error (exit 4). Neither is accepted: a PUT whose answer
  was cut does not pass its row, and the run stops there.
- *Await discipline*: no new await on the network. The cut is recorded inside an existing
  `poll_frame`; both calls stay under the SDK's operation deadline. The relay's new edit adds
  no wait.
- *No shared mutable global state*: the two `OnceLock` slots are per call, built in
  `put_object_seen` / `delete_object_seen` and dropped with the call. No new `static`.
  `xtask statics` passes.
- *Docs currency*: no port, operation, flag or persisted field changes this round; the
  behaviour change is stated in the #939 paragraph of the architecture doc.
- *Test fidelity*: the relay legs use the real gateway's answer, not a hand-written one.
- Clock, trait seams, metadata validation, `forbid(unsafe_code)`: not touched.

## Housekeeping

- `git add -N` was used on the three new files to produce `patch.diff`; the worktree's index
  carries those intent-to-add entries and nothing else. Nothing was committed or pushed, and
  no PR was opened.
- The bundle's test copy is at `results/issue_939/smoke_loopback.rs` and at
  `results/issue_939/crates/validate/tests/smoke_loopback.rs`; both match the worktree file
  byte for byte (sha256 `60ab13c3…65e67d`).
- Scratch: one directory, `$PDCA_SCRATCH/pdca-builder-939-red/` (the mutation script
  `reds.py`, a two-line gitleaks config, and the logs of the runs above; a few hundred KB, no
  build cache). It is **still there**: the sandbox refused my `rm -rf` of it, and I did not
  try another way round that refusal. It sits inside the harness's own scratch root for this
  issue, so the harness's sweep of that root takes it. `run-verify.sh` used its own
  `../wyrd-verify` worktree, which is the harness's. No file was created anywhere else.
