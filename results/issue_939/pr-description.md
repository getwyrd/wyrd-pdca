## Summary
**User impact:** an operator who points `wyrd-validate` at a deployed Wyrd S3 endpoint gets
nothing back but "INCONCLUSIVE": the tool reads its settings and stops, so there is no way to
check that a running deployment stores and returns data correctly, or that it refuses the
operations it is supposed to refuse.

This PR makes the tool actually run its first check, `smoke`: it writes a few small objects,
reads, lists and deletes them, tries every operation the deployment should refuse, and reports
PASS, FAIL or INCONCLUSIVE. Because this is the first time the tool writes and deletes on
someone else's storage, it is built so that it never touches anything it did not write in this
run.

Third part of #743, after the capability matrix and the S3 client verbs.

## What to look at
- **The safety rules** come first. The run refuses to start if its run prefix (`<run-id>/`)
  already holds something. It keeps a record of every key it writes, deletes only from that
  record, and drops a key from the record only when a follow-up HEAD shows it is gone. On any
  failure it lists what it left behind and leaves it there as evidence. The bucket create and
  delete probes use a name that S3 does not allow for a real bucket, and only after checking
  that no bucket by that name exists.
- **The exit statuses.** 0 PASS, 2 usage error (including credentials or a bucket the endpoint
  refuses), 3 INCONCLUSIVE (nothing proved either way), and a new 4 for FAIL (the endpoint's
  answers prove it wrong).
- **Try it** against a local gateway:
  `wyrd-validate --scenario smoke --workers 1 --duration 1s --run-id try-1 …` with the usual
  endpoint, bucket and credential flags. Run it a second time with the same `--run-id` after
  planting an object under `try-1/` to see the refusal. The test file below drives the real
  binary through a recording relay (a small proxy that can rewrite answers) to show each FAIL
  case.

## Root cause
`run` resolved the configuration and returned INCONCLUSIVE unconditionally; no scenario existed.
The matrix and client verbs it needs were already in place, but nothing connected them to the
binary or protected the user's storage from a run that writes.

## Fix
- `crates/validate/src/smoke.rs` (new): the scenario. Order of a run: refuse what can be refused
  offline (`--workers` ≠ 1, unknown `--scenario`, bad `--duration` / `--server-version`, a
  `--bucket` equal to the probe name); list the run prefix with `max-keys=1`, which checks it is
  empty and reads the `Server` header; list the probe bucket name, which must answer
  `404 NoSuchBucket` or `400 InvalidBucketName`; only then write. Sweeps repeat until
  `--duration` has passed.
- `crates/validate/src/smoke/observe.rs` (new): turns each client answer into what the matrix
  judges, without inventing facts the wire did not give (for example, a cut connection proves
  nothing; bytes that are not valid chunk framing are a protocol failure).
- `crates/validate/src/s3/*`: one function, `failed_read`, now decides whether a failed body
  read means "the endpoint sent wrong bytes" or "the connection ended early", for every verb;
  HEAD reads `Content-Length` by the same rule as the rest of the client; a PUT keeps the
  record of whether its upload had ended when the answer arrived.
- `crates/validate/src/lib.rs`, `args.rs`: `EXIT_FAIL = 4`, `--server-version`, typed
  `--duration` / `--workers` / `--scenario`.
- `docs/design/architecture/05-building-block-view.md`: a new paragraph on the matrix, `smoke`,
  the ownership rules with both stated assumptions, and the exit statuses. The existing client
  paragraph gains one phrase about malformed framing.

No gateway change, no new dependency, and the matrix itself (`matrix.rs`,
`tests/capability_matrix.rs`) is not edited. `tests/cli_surface.rs` passes unmodified.

## Verification
- **Claim:** against Wyrd's own gateway, `smoke` passes, exercises every required row in each
  wire form it covers and every unsupported operation, and leaves nothing behind.
  **Checked:** `crates/validate/tests/smoke_loopback.rs:1524` asserts each form from the relay's
  own record (PUT, whole and ranged GET, both conditional GETs, HEAD, single and bulk DELETE each
  followed by a 404 HEAD, v1 and v2 listings), not from the summary.
- **Claim:** a wrong success or wrong bytes fail the run (exit 4) and stop it with the evidence
  kept. **Checked:** `CopyObject` answered 200 (`:1849`), `GetBucketLocation` 200 cut mid-body
  (`:1889`), one flipped byte in a whole GET (`:1918`) and in a range (`:1939`), malformed chunk
  framing on GET, range GET and listing pages (`:2093`); a merely cut body stays INCONCLUSIVE
  (`:2117`).
- **Claim:** the run touches only what it wrote. **Checked:** occupied prefix refused with
  nothing written (`:2561`); a bulk delete acknowledged but not done is FAIL with the keys listed
  as left in place (`:2872`, `:2922`); bucket probes faked as succeeding, one verb per run, used a
  forbidden name and left the test's buckets intact (`:3384`, `:3389`); a probe-name listing that
  answers 200 stops the run before any write (`:3417`, `:3454`); a malformed `ETag` is never sent
  back (`:3506`).
- **Claim:** operator mistakes are usage errors, not endpoint failures. **Checked:** wrong secret
  key, unknown access key and a missing bucket exit 2 after the first listing alone (`:2681`,
  `:2745`, `:2785`). Logic: `misconfiguration`, `crates/validate/src/smoke.rs:462`.
- **Claim:** the version source and the arguments behave as documented. **Checked:** `Server`
  header vs `--server-version`, unknown builds INCONCLUSIVE with no write (`:2484`); duration,
  workers and scenario typed before any request (`:3633`); sweeps repeat for the full duration
  (`:3568`); a stalled DNS lookup does not hold the report past the connect deadline (`:3741`).
- **Test:** `crates/validate/tests/smoke_loopback.rs` (new, 45 tests). With the production change
  reverted and the test kept, all 45 fail by assertion (the old binary exits 3 where 0 or 4 is
  expected); with the change, all 45 pass. `cargo xtask ci` passes on the branch. Each of the
  key safety checks was also removed one at a time to confirm the matching test goes red.

## Known limits (follow-ups to file)
- A wrong `--region` against Wyrd's gateway answers `AuthorizationHeaderMalformed`, which this PR
  still reports as FAIL (exit 4) rather than a usage error. A 301 `PermanentRedirect` is treated
  as a usage error (exit 2).
- A `--run-id` with an empty, `.` or `..` path segment (`..`, `123/`, `/123`) is not refused yet.
  Behind a proxy that normalizes paths, writes could land outside the checked prefix. The fix is
  to refuse such ids with exit 2 before connecting.
- The "PUT answered before its upload finished, then stalled" case is covered by unit tests in
  `crates/validate/src/smoke/observe.rs` rather than through the binary: a 64 KiB upload is
  always fully sent before any answer, and the binary's operation deadline is 15 minutes.
- The stalled-lookup test (`:3741`, Linux/glibc only) builds a small preload shim with `cc`, so
  it needs a C compiler at test time. It fails by name if one is missing.
- One worker and objects up to 64 KiB only; larger size classes and worker pools are separate
  work.

Fixes #939
