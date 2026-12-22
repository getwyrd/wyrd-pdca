# Build notes: issue 766 / s3-copy-object

Base `00f4f49` (`origin/main`). "base `path:line`" is the target branch before the patch; a plain
`path:line` is after it. 23 files; `patch.diff` applies cleanly to an export of the base.

## For the human first

1. **#1284 alone will not make `aws s3 mv` work at 8 MiB and above.** The brief names UploadPartCopy
   as the one gap. With a default aws-cli 2.31.35 the first refusal is earlier: it reads the source's
   tags (`GetObjectTagging`), which this gateway answers `501`. UploadPartCopy is refused only once
   `--copy-props none` or `metadata-directive` turns the tag read off. Both runs are below. The docs
   in the patch name both. I found no issue for the tag read, so #1284 probably needs that added, or
   a sibling.
2. **For the PR text** (the brief asks for both):
   - The issue asks for the matrix row to be `required`. It is `supported, not checked (#735)`:
     `required` needs a check inside the tool that copies and reads back, which is #735's work.
   - `mv` and s3-to-s3 `cp` still fail for objects of 8 MiB or more (#1284, and the tag read), unless
     aws-cli's `multipart_threshold` is raised; then they work up to the ceiling, 158 MiB at the
     default chunk size. The source is not lost: `mv` deletes it only after the copy succeeds.
3. **Behaviour I decided that the brief does not spell out.** Each has a test:
   - An unsigned copy header is refused `403` on **any** object PUT that carries one, not only on a
     copy: a lone unsigned `x-amz-metadata-directive` on an ordinary PUT is now `403` where it was
     ignored. This is the literal reading of §4.
   - A copy header sent **twice** is `403` too. SigV4 signs only the first value
     (`sigv4.rs:541`), so the second is as unsigned as a header left out.
   - Any other `x-amz-copy-source-*` header (`-range`, the SSE-C trio) is `501`, not ignored: it
     would answer `200` for a different copy than the one asked for.
   - In the source: a bare `?` that is not `versionId`, a broken `%` escape, bytes that are not
     UTF-8, and raw whitespace are `400 InvalidArgument`. Whitespace because SigV4 folds a run to
     one space, so the signature does not pin which key was meant. aws-cli encodes it (run below,
     key `a dir/copié +1.bin`).

## What changed and why

| Change | Where |
|---|---|
| The copy itself | `crates/gateway-s3/src/copy.rs` (new); entry `copy_object` `:81` |
| PUT arm: signed-header check, then bucket name, key length, then the copy | `dispatch.rs:268`, `:316`; replaces base `:260-279` |
| Is a header covered by the signature | `sigv4.rs:541` |
| Seam method answering what was committed, with a default body | `gateway-core/src/lib.rs:143`, `:416` |
| The commit's stored time handed back | `server/src/lib.rs:399` (base `:393`), `:682` (base `:639`) |
| The ordering rule as a pure function | `core/src/metadata/ops.rs:465`; `overwrite_modified` now calls it (base `:453`) |
| Same four conditions under other header names | `object.rs:503` |
| Strict percent-decoding beside the lossy one | `routing.rs:417`, sharing `:429` |
| `read_intact_body` split so a copy can check a body it already read | `multipart.rs:574` (base `:569`) |
| Matrix row | `validate/src/matrix.rs:294` (base `:302`) |

- **§1, rewrite.** The source stream goes into the ordinary PUT, so leases, ceiling, bucket fence and
  the compare-and-set commit are the PUT's own. The comment suggesting a shared chunk map is gone.
- **§2, one resolve.** Only `get_object_streaming`. The gateway double panics on `head_object`.
- **§3, stored time.** `commit_written` derives it from the exact prior record the winning commit
  required. `ordered_modified` is pure, so the more-than-a-day-ahead warning is logged once, by the
  commit; the rule test asserts that it logs nothing itself.
- **A source that reads back at another length is `500`** (`copy.rs:324`). The PUT path calls that
  the client's `400`, but here no client sent the bytes.
- **The clock** is read once after the commit and used for both `LastModified` and `Date`, by the
  shown-time rule of `05-building-block-view.md`.
- **No new DST leg.** The copy adds no commit path, record or stored state: it is a GET and a PUT that
  the existing seeded coverage already drives.

### The validator (§8)

`CopyObject` was the last `unsupported` row, so I looked for every loop that would now run over
nothing, not only for the failures.

- `capability_matrix.rs`: refusals are judged against the file's own `CHECKED` profile;
  `declared_refusals` now panics on a profile that declares none.
- `capability_matrix_required.rs:367`: a test-local `REFUSING` profile for the "replace one exercise"
  legs. The shipped profile keeps its own full-run test.
- `smoke/sim.rs:749`: the seeded sweep runs against the shipped profile **and** a test-local
  `REFUSING` one (`CopyObject`, `CreateBucket`). That also restores the `CreateBucket` probe-bucket
  path, unsearched since #1221. Cost: the sweep went from about 7.5 s to 15 s. The one named run the
  brief asks for is `:1046`; `:1056` keeps the oracle/protocol facts of the removed loopback legs.
- The sweep's fault-shape floor was one `>= 15`. It is now the complete count for each profile, 12
  for the shipped one (four of the sixteen shapes belong to a probe alone) and 16 for the other.
- `smoke_loopback.rs`: five legs removed, all needing the real binary to probe a refused CopyObject,
  as `218dd48` did. `probed >= 1` (base `:1849`) and the two loops that became empty (base `:1589`,
  `:1793`) are replaced by one assertion that can fail (`:1589`): every request the relay saw is an
  operation the profile *requires*.

### Docs (§9)

`05-building-block-view.md:139` and the shown-time paragraph; proposal 0017 `:215`, `:231`, `:236`.
Two more passages of 0017 had become false and are fixed: the MinIO fixture (`:787` on the base) and
graduation criterion 2 (`:1034` on the base).

## Alternatives rejected

- **Changing `put_object_streaming`'s return type** instead of a new seam method: 11 implementations
  in 6 files and 5 callers on the base. The new method is 44 lines with a default body and touches
  no test gateway.
- **Carrying the stored time out in `CommitOutcome`**: 990 mentions of it in 156 files, and the trait's
  enum would describe a field only inode records have. Deriving it is 17 lines in core plus the
  return value in `commit_written`.
- **Reading the time back after the commit**: wrong, not just costly. The unit test overtakes each
  commit with a rival writer and requires the rival's time not to be the one answered.
- **Dropping the loopback legs with nothing in their place**: smaller, but it would leave the refused
  probe with no run anywhere.

## Evidence

**Gate.** `engine/xtask.sh ci` (`cargo xtask ci`): exit 0, 3373 passed, 16 ignored, no leg skipped
(typos, docs lint and link audit, guards, fmt, clippy, workspace tests, machete, deny both ways,
conformance, statics, deploy-guard, DST). Two edits came after that run, both in tests:
a re-wrapped doc comment in `smoke_loopback.rs`, and one more case (a lone unsigned directive on an
ordinary PUT) in `s3_copy_object.rs`. fmt, typos and both targets were run again and pass (45 and 13),
clippy too on the second. The repo's
gitleaks hook command is clean on every changed file.

**Red to green, same test file (byte-identical):**

| `cargo test -p wyrd-server --test s3_copy_object` | Result |
|---|---|
| unpatched export of `00f4f49` | 0 passed, **13 failed**, each on the `501 NotImplemented` answer |
| patched | **13 passed** |

### Refuting my own tests

- **(a) Genuine red? Yes.** The table above, run on an unpatched base export. Since the base fails
  everything on one answer, I also broke one rule at a time in a scratch copy of the patched tree.
  The unmutated control passes 13 of 13, and each mutation is red (the control and mutations ran before
  that last case was added; the red and green legs above are from the final file):

  | Mutation | Red test |
  |---|---|
  | unsigned copy headers not checked | `a_copy_header_outside_the_signature_is_refused` |
  | a repeated signed header counts as covered | the same |
  | self-copy compares the raw spelling | `a_copy_onto_itself_needs_replace_however_it_is_spelled` |
  | COPY takes the request's Content-Type | `the_metadata_directive_decides_the_content_type` |
  | conditions ignored | `the_source_conditions_are_honoured_and_fail_as_412` |
  | a body dropped instead of refused | `a_refused_copy_leaves_the_destination_as_it_was` |
  | `versionId` ignored | the same |
  | declared length off by one | 8 of the 13 |
  | a short source blamed on the client | unit: `a_source_shorter_than_its_size_is_500_never_the_clients_fault` |
  | a HEAD before the read | 6 unit tests, `a_copy_uses_one_resolve_...` among them |
  | validator: a 2xx to an unsupported row is no finding | `a_refused_operation_answered_200_is_unexpected_support` |
  | the proposed time answered, not the stored one | server unit: `a_published_object_answers_the_time_its_own_commit_stored` |

- **(b) Production path? Yes.** The wire test runs a loopback listener, `sigv4::verify`, the PUT arm,
  and the real `Gateway` over redb and the fs chunk store; one leg uses the stock `aws_sdk_s3`
  client. The stored-time test drives the real `Gateway::publish_object_streaming`. The S3 crate's
  unit tests use a gateway double, but only for what the wire cannot show (one resolve, a source of
  the wrong length, a time not reported).
- **(c) Fixture includes the fault? Yes.** For the partial failure all nine fragments of the source's
  last chunk are deleted from disk, after checking there are nine (RS(6,3) repairs up to three). The
  test first shows that a plain GET delivers the first chunk whole and then ends short, then requires
  the copy's `500`, and checks that chunks had been written before it failed.

**Limits.** The partial-failure leg loses fragments of a local fs store, not a D server. No run here
uses TiKV or FDB metadata.

### Real aws-cli runs

aws-cli 2.31.35 against `target/debug/wyrd s3`, redb and fs store, throwaway credentials, isolated
config (`AWS_CONFIG_FILE` a bare `[default]`, no credentials file), server and client in one command.

```
WYRD_S3_MULTIPART_REAPER_DEPLOYED=true wyrd s3 --access-key … --secret-key … \
    --s3-listen 127.0.0.1:18766 --data-dir … --region us-east-1 &
alias a='aws --endpoint-url http://127.0.0.1:18766'

# five: 5 MiB random, sha256 35f5b57a17c821254caee48b1179bf58ae24c189f7d57bb1903df55e658e090c
a s3 mb s3://alpha ; a s3 mb s3://beta                                  # exit 0, 0
a s3 cp five s3://alpha/src.bin --content-type application/x-wyrd       # exit 0

# cp between two keys, and between two buckets
a s3 cp s3://alpha/src.bin s3://alpha/copy.bin                          # copy: …   exit 0
a s3 cp s3://alpha/src.bin "s3://beta/a dir/copié +1.bin"               # copy: …   exit 0
a s3 cp s3://alpha/copy.bin - | sha256sum                               # 35f5b57a… (equal)
a s3 cp "s3://beta/a dir/copié +1.bin" - | sha256sum                    # 35f5b57a… (equal)
a s3api head-object --bucket beta --key "a dir/copié +1.bin"            # 5242880, application/x-wyrd

# mv between two keys, and between two buckets
a s3 mv s3://alpha/src.bin s3://alpha/moved.bin                         # move: …   exit 0
a s3 ls s3://alpha                                                      # copy.bin moved.bin (src gone)
a s3 cp s3://alpha/moved.bin - | sha256sum                              # 35f5b57a… (equal)
a s3 mv s3://alpha/moved.bin s3://beta/moved.bin                        # move: …   exit 0
a s3 ls s3://alpha                                                      # copy.bin (moved gone)
a s3 cp s3://beta/moved.bin - | sha256sum                               # 35f5b57a… (equal)

# onto itself
a s3api copy-object --copy-source beta/moved.bin --bucket beta --key moved.bin
    # InvalidRequest, exit 254
a s3api copy-object … --metadata-directive REPLACE --content-type text/plain
    # CopyObjectResult with ETag and LastModified, exit 0; bytes unchanged
```

The limits, same setup:

```
a s3 mv s3://alpha/under.bin s3://beta/under.bin                        # 8 MiB - 1: exit 0
a s3 mv s3://alpha/nine.bin s3://beta/nine.bin                          # 9 MiB: exit 1
    # NotImplemented … GetObjectTagging: the `tagging` S3 subresource/operation is not supported
a s3 mv s3://alpha/nine.bin s3://beta/nine.bin --copy-props none        # exit 1
    # NotImplemented … UploadPartCopy … is not implemented   (the same with metadata-directive)
a s3 ls s3://alpha                                                      # nine.bin still there
# with `s3 = multipart_threshold = 150MB` (200MB for the last one)
a s3 mv s3://alpha/nine.bin s3://beta/nine.bin                          # exit 0, sha256 equal, source gone
a s3 mv s3://alpha/over.bin s3://beta/over.bin                          # 159 MiB: exit 1, source still there
    # EntityTooLarge … the object exceeds this gateway's 165675008-byte limit for a single PUT
```

## Self-review against the target's rubric

- *One clock*: `copy_result` reads the wall clock for display only; the stored stamp is the PUT's.
- *Narrow seams*: `copy.rs` uses `ObjectGateway` alone.
- *Protocol input*: the copy's body is capped at 4096 wire bytes, de-framed, and checked against its
  signature before the seam is asked anything.
- *Grammar strictness*: the shared decoder and conditional evaluator are extended, not duplicated.
- *Absent entries*: a time or ETag that is not reported or cannot be rendered is left out.
- *Await discipline*: the body read has no deadline, marked `// deferred: #1191` as the brief says.
- *Docs currency*: done in the patch.

External dependencies: none beyond the `aws cli` the brief lists.
