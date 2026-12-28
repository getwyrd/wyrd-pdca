# Brief — issue 1209 / aws-chunked-trailing-bytes (close)

> Close brief: duplicate of #1192, fixed on `main`. Line numbers: `origin/main @ e343dac`.

- **Slug:** aws-chunked-trailing-bytes-duplicate
- **Track:** alpha
- **Defect:** none left. The issue says the `aws-chunked` decoder stops at the final chunk without
  looking for more bytes. It was filed against `2b91da2`, a branch that did not have #1192 yet. The
  decoder now reads the transport to its end after the final chunk and refuses any extra byte
  (`expect_transport_end`, `crates/gateway-s3/src/streaming.rs:474-480`).
- **Success criterion:** on `origin/main`, a signed `aws-chunked` body with bytes after its final chunk is
  answered `400 InvalidRequest` and commits nothing. Pinned for PutObject by
  `bytes_after_the_terminating_chunk_are_refused_and_nothing_is_written`
  (`crates/server/tests/s3_aws_chunked_body_end.rs:368`) and for UploadPart by
  `crates/server/tests/s3_multipart_parts.rs:1898-1930`. Create and Abort, the two verbs the issue
  names, run the same decoder over the buffered body (`verify_intact`,
  `crates/gateway-s3/src/multipart.rs`) before they call the store. They have no test of their own for
  this case.
- **Repo + branch target:** getwyrd/wyrd @ main (no PR opens from this bundle)
- **Surfaces:** data
- **Difficulty:** low
- **External dependencies:** none
- **Ordering note:** none. A close brief is exempt from the intake cap (INTEGRATION §11).
- **Scope:** close the issue as a duplicate / out of scope: a request-body deadline, which is #1191.
- **Prior-art check (triage cycles):** `c890217` (#1192), merged in PR #1195 on 2026-12-13.
- **Disposition hint:** duplicate
- **Duplicate of:** #1192
- **Close when:** now

## STOP discipline

No code ships from this bundle. The decision is the human's, at sign-off.
