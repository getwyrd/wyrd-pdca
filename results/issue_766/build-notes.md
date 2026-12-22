# Build notes: issue 766 / s3-copy-object, iteration 2

Base `00f4f49` (`origin/main`). "base `path:line`" is the target branch before the patch; a plain
`path:line` is after it. 23 files; `patch.diff` applies cleanly to a fresh export of the base, and
the result equals the tree the gate ran on.

This round starts from the previous patch and changes only what the carry-forward lists. The design
is as signed off: rewrite through the ordinary PUT, one source resolve, the stored time, signed copy
headers.

## For the human first

1. **C4-verify and C4-diff-cov will fail again for the same reason.** `run-verify.sh:144` takes any
   added `*/tests/*.rs` for an integration target, so it runs `--test copy` for the unit module
   `crates/gateway-s3/src/tests/copy.rs`, and cargo has no such target. The file sits where this
   crate keeps its unit tests (`src/tests/routing.rs`, `src/tests/responses.rs`), so I left it. My
   own red and green runs are below.
2. **The T4 review may raise these again.** You put them out of scope and I did not touch them:
   destination `If-Match` / `If-None-Match`, server-side-encryption headers, and seeded DST of the
   copy path. I know of no issue numbers for them, so the code carries no `deferred:` marker.
3. **`#1284` alone will not make `aws s3 mv` work at 8 MiB and above.** aws-cli 2.31.35 reads the
   source's tags first (`GetObjectTagging`), which this gateway answers `501`; UploadPartCopy comes
   after it. Rerun this round, same result. The docs in the patch name both. I found no issue for
   the tag read.
4. **For the PR text** (the brief asks for both):
   - The issue asks for the matrix row to be `required`. It is `supported, not checked (#735)`:
     `required` needs a check inside the tool that copies and reads back, which is #735's work.
   - `mv` and s3-to-s3 `cp` still fail for objects of 8 MiB or more (#1284, and the tag read), unless
     aws-cli's `multipart_threshold` is raised; then they work up to the ceiling, 158 MiB at the
     default chunk size. The source is not lost: `mv` deletes it only after the copy succeeds.
5. **One reading of your date rule to confirm.** A malformed date is `400` even when a matching ETag
   condition would outrank it. "Either date header present but not parsed" has no exception, and I
   read "the existing precedence stays" as being about dates that can be read. Both halves are tested.
6. **Seen, not changed:** the shared evaluator compares an ETag condition as one value, so
   `x-amz-copy-source-if-none-match: "a", "b"` matches neither and the copy is served. Its own doc
   puts lists out of scope (`object.rs`, `evaluate_conditionals`), and GET behaves the same.

## The six items

| # | Change | Test |
|---|---|---|
| 1 | `unreadable_date_condition` (`copy.rs:208`), called before the body is read and before the source is resolved: `400 InvalidArgument`. `undated` (`copy.rs:158`): `412` for a source with no stored time and a date that would be consulted. | below |
| 2 | Wire: seven malformed values for each header, and a signed date re-spaced three ways (first space doubled, all doubled, a tab), into a held and an absent destination | `s3_copy_object.rs:869` |
|   | Unit: no stored time, with every pairing of ETag and date conditions; a value that is not text; `400` before any resolve | `tests/copy.rs:305`, `:367`, `:338` |
| 3 | After the DELETE the source's three chunk directories are removed, then the copy is read back whole | `s3_copy_object.rs:611` |
| 4 | `dechunk` requires the CRLF after every data chunk and exactly the final CRLF after the zero chunk; a size must be plain hex digits | `s3_copy_object.rs:440`, pinned at `:469` |
| 5 | A source stamped two days ahead, with a date one day ahead: `if-modified-since` answers `412`, `if-unmodified-since` is served | `tests/copy.rs:286` |
| 6 | The ETag goes through `xml10_text` after `etag_header` (`copy.rs:398`) | `tests/copy.rs:433` |

- **GET and HEAD are untouched.** `evaluate_conditionals` changed only in its doc comment, which now
  points to the copy path (`object.rs:535`).
- **"Would be consulted"** follows the evaluator: `if-match` outranks only `if-unmodified-since`, and
  `if-none-match` only `if-modified-since` (`DATE_CONDITIONS`, `copy.rs:60`).
- **A date that is not text cannot arrive over the wire**: `sigv4::verify` refuses a signed header it
  cannot read, and an unsigned one is `403`. The check does not rely on that. For the same reason an
  unreadable *ETag* condition cannot be dropped silently, so I added nothing for it.
- **Item 6 keeps the `etag_header` check too**, so the answer shows an ETag only where a HEAD would.
- **Docs**: one sentence on the date rule in the CopyObject paragraph
  (`05-building-block-view.md:139`).

**Rejected for item 1:** doing the whole check after the resolve, in one place. It is about five lines
shorter, but a malformed date on a missing source would then answer `404`, and the rule has no such
exception.

## What the rest of the patch does (unchanged from the last round)

| Change | Where |
|---|---|
| The copy itself | `crates/gateway-s3/src/copy.rs` (new); entry `copy_object` `:92` |
| PUT arm: signed-header check, bucket name, key length, then the copy | `dispatch.rs:268`, `:316`; replaces base `:260-279` |
| Is a header covered by the signature | `sigv4.rs:541` |
| Seam method answering what was committed, with a default body | `gateway-core/src/lib.rs:143`, `:416` |
| The commit's stored time handed back | `server/src/lib.rs:399` (base `:393`), `:682` (base `:639`) |
| The ordering rule as a pure function | `core/src/metadata/ops.rs:465` |
| Same four conditions under other header names | `object.rs:503` |
| Strict percent-decoding beside the lossy one | `routing.rs:417` |
| `read_intact_body` split so a copy can check a body it already read | `multipart.rs:574` |
| Matrix row, and the validator tests that looped over the last `unsupported` row | `validate/src/matrix.rs`, `smoke/sim.rs`, four test files |
| Docs | `05-building-block-view.md:139`, proposal 0017 |

Behaviour the brief does not spell out, each tested:

- An unsigned copy header is `403` on **any** object PUT, so a lone unsigned
  `x-amz-metadata-directive` on an ordinary PUT is now `403` where it was ignored. A copy header sent
  twice is `403` too, since SigV4 signs only the first value.
- Any other `x-amz-copy-source-*` header (`-range`, the SSE-C trio) is `501`.
- In the source, a bare `?` that is not `versionId`, a broken `%` escape, bytes that are not UTF-8 and
  raw whitespace are `400`.
- A source that reads back at another length is `500`, not the client's `400`.
- The validator's seeded sweep takes about 15 s, up from 7.5 s: it also runs a profile that still
  refuses something.

Alternatives rejected last round, with their cost: changing `put_object_streaming`'s return type (11
implementations in 6 files and 5 callers, against 44 lines for a new method with a default body);
carrying the stored time in `CommitOutcome` (990 mentions in 156 files, against 17 lines in core);
reading the time back after the commit (wrong: another writer's object may be there).

## Evidence

**Gate.** `engine/xtask.sh ci` (`cargo xtask ci`) on the final tree: exit 0, 3380 passed, 0 failed, 16
ignored. The commit hook's gitleaks command and `typos` are clean on every changed file.

**Red to green, same test file (byte-identical), fresh exports of the base:**

| `cargo test -p wyrd-server --test s3_copy_object` | Result |
|---|---|
| base | 1 passed, **14 failed**, each on the `501 NotImplemented` answer |
| base + `patch.diff` | **15 passed** |

The one that passes on the base is `a_chunked_body_is_whole_only_with_every_terminator`: it pins the
test's own response reader (item 4), not the gateway.

### Refuting my own tests

- **(a) Genuine red? Yes.** The table above. For this round's items I also broke one rule at a time in
  a scratch copy; the unbroken control passes 12 unit and 15 wire tests.

  | Mutation | Red test |
  |---|---|
  | unreadable dates ignored (last round's behaviour) | `a_date_condition_that_cannot_be_read_refuses_the_copy` (wire), and the unit test beside it |
  | only `if-modified-since` checked | the same two, and the text test |
  | a date that is not text passes | `a_date_condition_is_readable_only_as_an_http_date_in_text` |
  | a source without a time passes | `a_date_condition_on_a_source_without_a_time_is_412_unless_an_etag_outranks_it` |
  | the ETag condition does not outrank the date | the same |
  | any ETag condition outranks any date | the same |
  | raw `read.modified` judged | `the_date_conditions_judge_the_time_a_head_of_the_source_shows` |
  | ETag escaped but not checked for XML | `an_etag_the_answer_cannot_carry_is_left_out` |
  | ETag not checked for the header grammar | the same |
  | the copy writes its chunks, then publishes the **source's** | `a_copy_outlives_its_source` |
  | `dechunk`: the zero chunk alone ends the body | `a_chunked_body_is_whole_only_with_every_terminator` |
  | `dechunk`: a data chunk's terminator skipped | the same |

  The chunk-sharing one is the case the reviewers described. **Last round's version of
  `a_copy_outlives_its_source` stays green under it**, so the finding was right.

  Last round's 12 mutations (signature coverage, self-copy spelling, directive, body, `versionId`,
  length, one resolve, stored time and others) were red then. I did not rerun them: the code they
  break is unchanged.
- **(b) Production path? Yes.** The wire test runs a loopback listener, `sigv4::verify`, the PUT arm,
  and the real `Gateway` over redb and the fs chunk store; one leg uses the stock `aws_sdk_s3` client.
  The stored-time test drives the real `Gateway::publish_object_streaming`. The unit tests use a
  gateway double, for what the wire cannot show: a source with no stored time or one in the future, an
  ETag no real gateway mints, one resolve.
- **(c) Fixture includes the fault? Yes.** The re-spaced dates are sent under a signature that stays
  valid: the answer is `400 InvalidArgument`, not a signature error. Each date is first shown to answer
  `412` as signed, so ignoring it would have made a wrong copy. The source's chunks are really gone
  from disk before the copy is read. For the partial failure all nine fragments of the source's last
  chunk are deleted, and a plain GET is shown to end short before the copy's `500` is required.

**Limits.** The faults are injected into a local fs store, not a D server. No run here uses TiKV or FDB
metadata. The reclamation in item 3 is done by the test, not by the custodian.

### Real aws-cli runs, on this round's code

aws-cli 2.31.35 against a debug `wyrd s3`, redb and fs store, throwaway credentials, isolated config
(`AWS_CONFIG_FILE` a bare `[default]`, empty credentials file), server and client in one command.

```
WYRD_S3_MULTIPART_REAPER_DEPLOYED=true wyrd s3 --access-key … --secret-key … \
    --s3-listen 127.0.0.1:18766 --data-dir … --region us-east-1 &
alias a='aws --endpoint-url http://127.0.0.1:18766'

# five: 5 MiB random, sha256 5e350df0384a1a03…
a s3 mb s3://alpha ; a s3 mb s3://beta                                  # exit 0, 0
a s3 cp five s3://alpha/src.bin --content-type application/x-wyrd       # exit 0

# cp between two keys, and between two buckets
a s3 cp s3://alpha/src.bin s3://alpha/copy.bin                          # copy: …   exit 0
a s3 cp s3://alpha/src.bin "s3://beta/a dir/copié +1.bin"               # copy: …   exit 0
a s3 cp s3://alpha/copy.bin - | sha256sum                               # 5e350df0… (equal)
a s3 cp "s3://beta/a dir/copié +1.bin" - | sha256sum                    # 5e350df0… (equal)
a s3api head-object --bucket beta --key "a dir/copié +1.bin"            # 5242880, application/x-wyrd

# mv between two keys, and between two buckets
a s3 mv s3://alpha/src.bin s3://alpha/moved.bin                         # move: …   exit 0
a s3 ls s3://alpha                                                      # copy.bin moved.bin (src gone)
a s3 cp s3://alpha/moved.bin - | sha256sum                              # 5e350df0… (equal)
a s3 mv s3://alpha/moved.bin s3://beta/moved.bin                        # move: …   exit 0
a s3 ls s3://alpha                                                      # copy.bin (moved gone)
a s3 cp s3://beta/moved.bin - | sha256sum                               # 5e350df0… (equal)

# onto itself
a s3api copy-object --copy-source beta/moved.bin --bucket beta --key moved.bin
    # InvalidRequest, exit 254
a s3api copy-object … --metadata-directive REPLACE --content-type text/plain
    # CopyObjectResult with ETag and LastModified, exit 0; bytes unchanged
```

The date conditions from a stock client. aws-cli takes an ISO time on its command line and sends an
HTTP date, so the new `400` does not reach it:

```
a s3api copy-object --copy-source beta/moved.bin --bucket beta --key guarded \
    --copy-source-if-unmodified-since 1994-11-06T08:49:37Z              # PreconditionFailed, exit 254
a s3 cp s3://beta/guarded -                                             # "earlier": unchanged
a s3api copy-object … --copy-source-if-modified-since 2100-01-01T00:00:00Z   # PreconditionFailed
a s3api copy-object … --copy-source-if-modified-since 1994-11-06T08:49:37Z   # exit 0, bytes equal
```

At 8 MiB and above:

```
a s3 mv s3://alpha/nine.bin s3://beta/nine.bin                          # 9 MiB: exit 1
    # NotImplemented … GetObjectTagging: the `tagging` S3 subresource/operation is not supported
a s3 ls s3://alpha                                                      # nine.bin still there
# with `s3 = multipart_threshold = 150MB`
a s3 mv s3://alpha/nine.bin s3://beta/nine.bin                          # exit 0, sha256 equal, source gone
```

Run last round and not repeated: 8 MiB less one byte moves (exit 0); 9 MiB with `--copy-props none` is
refused at UploadPartCopy; 159 MiB with a raised threshold is `EntityTooLarge`, source still there.

## Self-review against the target's rubric

- *One clock*: the wall clock is read to parse a two-digit year, to cap shown times and to render
  `Date`. The stored stamp is the PUT's own.
- *Narrow seams*: `copy.rs` uses `ObjectGateway` alone.
- *Protocol input*: the copy's body is capped at 4096 wire bytes, de-framed, and checked against its
  signature before the seam is asked anything.
- *Grammar strictness*: dates go through the shared `parse_http_date`; no new parser.
- *Absent entries*: a condition that cannot be judged is refused. A time or ETag that is not reported or
  cannot be rendered is left out.
- *Await discipline*: the body read has no deadline, marked `// deferred: #1191` as the brief says.
- *Docs currency*: done in the patch.

External dependencies: none beyond the `aws cli` the brief lists.
