# Brief — issue 1021 / bulk-delete-slash-bucket-already-refused

> **This bundle ships no code.** The defect #1021 reports is already fixed on `main`: PR #1233
> (commit `384a44a`, "Fixes #1223", merged 2026-12-15) added the refusal and a test that sends
> exactly the request #1021 describes. This brief records that evidence so sign-off can close the
> tracker issue. `likely-close` is a close disposition, so the driver skips the builder and
> reviewer leaves and routes straight to sign-off.

- **Slug:** bulk-delete-slash-bucket-already-refused
- **Track:** alpha
- **Defect:** none left on `main`. #1021 reported that `POST /b%2Fa?delete` with a `<Delete>`
  body naming `k` answered `200` and deleted `b/a/k`, because the bulk route never checked the
  decoded bucket for `/`. On `origin/main @ 6f1e868` the bulk route refuses that request with
  `400 InvalidBucketName` before reading the body:
  `crates/gateway-s3/src/dispatch.rs:142-148` (`if bucket_name.contains('/') { return
  invalid_bucket_name(request_id); }`, placed before `delete_objects(...)` at `:149`), with the
  helper at `dispatch.rs:526-534`.
- **Success criterion:** the human confirms at sign-off that (a) `dispatch.rs:142-148` refuses
  a decoded bucket containing `/` on the bulk route before `delete_objects` runs, for every
  spelling of the marker, and (b) `crates/server/tests/s3_bucket_existence.rs:1101-1145`
  (`e_a_slash_in_the_decoded_bucket_is_refused_by_every_object_verb`) asserts
  `POST /photos%2Fsub?delete` → `400 InvalidBucketName` and that `photos/sub/k` survives. Then
  the tracker issue is closed with a comment naming PR #1233.
- **Falsifiability:** this goes RED if either citation does not hold on `origin/main` (the
  check is missing, sits after the body read, or matches only the plain `?delete` spelling),
  or if the test no longer sends the bulk request. All three were checked at Plan:
  - The check runs inside `if method == Method::POST && is_delete_subresource(&decoded)`
    (`dispatch.rs:129`). `decoded` is `DecodedQuery::decode(&query)` (`dispatch.rs:100`), and
    `is_delete_subresource` matches the decoded key `delete`
    (`crates/gateway-s3/src/routing.rs:317-325`, whose doc names `?d%65lete`). So the encoded
    spelling reaches the same branch and the same check.
  - The `/` check is the second statement in that branch, after the foreign-subresource
    refusal and before `delete_objects`.
  - The test sends the bulk request at `s3_bucket_existence.rs:1130-1134`.

  A close-disposition bundle runs no gates, so this is a sign-off check, declared below.
- **Invariant to restore:** none here; no code ships. The invariant #1021 asked for ("a decoded
  bucket containing `/` names no bucket, on every object verb and on bulk DeleteObjects") is
  what #1233 already enforces (`dispatch.rs:526-527` doc comment).
- **Repo + branch target:** getwyrd/wyrd @ main   (no PR opens from this bundle; the tracker
  action is the human's at sign-off)
- **Ordering note:** no `Depends on` / `Conflicts with`. This bundle touches no file.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** record that #1021 is fixed on `main` by PR #1233 and close the issue at sign-off. /
  out of scope: any code or test change. No test sends the encoded spelling
  `POST /b%2Fa?d%65lete` end to end. That is the only gap #1021's wording leaves, and it is not
  a defect: the encoded marker decodes into the same branch before the check. A test for it
  would be green before and after any change, so it cannot be a regression test. File it as a
  separate test-only issue if the maintainer wants it pinned.
- **Repro instruction:** on `origin/main`, run
  `cargo test -p wyrd-server --test s3_bucket_existence e_a_slash_in_the_decoded_bucket`. It
  passes, and its bulk-delete assertion is the #1021 repro.
- **External dependencies:** none
- **Test file:** none (close disposition). The existing coverage is
  `crates/server/tests/s3_bucket_existence.rs:1101-1145`.
- **Verification posture:** close disposition. No patch, no gate. The sign-off check is the two
  citations in the success criterion.
- **Citations expected:** none from Do (no Do). The citations above are on `origin/main @ 6f1e868`.
- **Prior-art check (triage cycles):** searched by file path. `git log -L140,149:crates/gateway-s3/src/dispatch.rs`
  shows the check landed in `384a44a` "s3: answer NoSuchBucket for object requests on a missing
  bucket" (PR #1233, Fixes #1223, merged 2026-12-15). Its message says: "A bucket name that
  decodes to contain "/" (/b%2Fa/k) is now refused with 400 InvalidBucketName on every object
  request." #667 (which #1021 depended on) is CLOSED, fixed by PR #1033 (merged 2026-11-02). No
  open PR touches `dispatch.rs`.
- **Disposition hint:** likely-close

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.
