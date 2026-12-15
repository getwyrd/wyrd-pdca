# Adversarial review — #1194 (S3 UploadPart and ListParts)

**Bottom line:** I tried to break the fix on 15 fronts and could not break the production
path. The red→green evidence holds, and a mutation run shows the new tests check the specific
behaviour each leg asks for, not just "it no longer answers 501". I found one real test gap (a
surviving mutant), and I have notes on the three T4 blockers, one parity question and the stale
diff-coverage gate.

## Evidence I re-ran

- Copied the post-fix tree (`$PDCA_TARGET`) into scratch, built it, and ran
  `cargo test -p wyrd-server --test s3_multipart_parts`: 21/21 green in 39 s, matching
  `gate-logs/C4-verify.log`. That log's RED leg fails by assertion (`501 NotImplemented`), not by
  a build error, as the brief requires.
- The RED leg alone is weak evidence: every test goes red on the base because both verbs answer
  `501` there. So I applied one production mutant at a time and ran the leg that should catch it:

| Mutant (production change) | Caught by |
|---|---|
| m1: ListParts ignores the session read it takes after the scan (`crates/server/src/multipart.rs:487-490`) | F `an_upload_aborted_while_its_parts_are_read_lists_no_part_set` |
| m2: aws-chunked part stores the raw framing (`crates/gateway-s3/src/multipart.rs:419`), i.e. #669 v1's mutant | both C tests |
| m3: signed digest passed as `Unverified` (`crates/gateway-s3/src/multipart.rs:431-441`) | B |
| m4: copy-source refusal switched off (`crates/gateway-s3/src/multipart.rs:277`) | D |
| m5: target check always passes (`crates/server/src/multipart.rs:587`) | G |
| m6: clock check moved before the state check (`crates/server/src/multipart.rs:389`) | H |
| m7: the part task is aborted when the request drops (`crates/server/src/multipart.rs:397`) | J (drop) |
| m8: quiet-client bound raised to 1 day (`crates/gateway-s3/src/multipart.rs:409`) | E (stall) |
| m9: staging's per-read bound cut to 30 s (`crates/server/src/multipart.rs:232`) | E (slow body) |
| m11: the body's own error no longer handed back as itself (`upload_part_outcome`) | B and both C tests |
| **m10: delete the direct `PartBodyError` match (`crates/gateway-s3/src/error.rs:341-343`)** | **nothing: all 21 pass** |

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/error.rs:341-343` is untested. Leg E's stall
  test sends only an aws-chunked body (`crates/server/tests/s3_multipart_parts.rs:2002`). That
  error reaches `classify` wrapped in `streaming::IncompleteBody`, so it takes the branch at
  `:344-345`. A signed single-shot body or an `UNSIGNED-PAYLOAD` body reaches `classify` with
  `PartBodyError` on top, so it needs `:341-343`. If those lines are deleted, a stalled or
  cut-off signed or unsigned part answers `500 InternalError` and is logged at `error`. That is
  #669 v1's defect ("a stalled client answered 500"), and all 21 tests still pass. The production
  code is right today. In a scratch copy I added three probe tests: a signed body half-sent then
  silent, the same with `UNSIGNED-PAYLOAD`, and an `UNSIGNED-PAYLOAD` body cut short with the
  write half closed. On the real fix they answer `400 RequestTimeout`, `400 RequestTimeout` and
  `400 IncompleteBody`, with no part commit. All three fail under m10. Add at least the signed and
  unsigned stall cases. They run in parallel with the existing E test, so the file still takes
  about 40 s. They pin the claim at `error.rs:260-263` that a quiet client gets `RequestTimeout`
  "in every payload mode".
- NEEDS-HUMAN [impl] — T4 blocker 2 (`crates/gateway-s3/src/multipart_body.rs:114-119`: an
  endless run of empty pieces never reaches the idle-timer arm) cannot happen from the wire today.
  The S3 listener is axum built with only the `http1` feature (`Cargo.toml:114`). hyper 1.13's
  HTTP/1 reader never passes an empty data frame to the body (hyper `src/proto/h1/conn.rs:381-392`).
  So `PartBody` sees empty pieces only in its own unit test. The builder should either record the
  finding as rejected for that reason, or add the one-line hardening: poll the armed `stall` timer
  when an empty piece arrives too. That keeps the bound from depending on hyper's framing if
  HTTP/2 is ever turned on.
- NEEDS-HUMAN [impl] — T4 blocker 1 (`crates/server/src/multipart.rs:606`: `store_topology`
  builds the fleet from `placement(k+m)`, so a drained server cannot be replaced by a spare) is
  exactly what the brief puts out of scope: "the placement topology staging is given, drain
  records included (#1189)". Under the rubric's "Deferrals are settled" rule it should be
  recorded as rejected, citing #1189, not fixed here. The T4 gate shows `0 recorded-rejected`, so
  it stays red until someone records that.
- NEEDS-HUMAN [impl] — T4 blocker 3 (`crates/server/tests/s3_multipart_parts.rs:829`): the SDK
  client turns off stalled-stream protection and sets no operation timeout. The finding is real
  but affects only the test. If the gateway hangs, the SDK-driven tests in A and F hang until
  the CI job's timeout instead of failing at a deadline. The raw-socket helpers are already
  bounded (`HTTP_TIMEOUT`, `PACED_TIMEOUT`). Fix: add an operation timeout of `HTTP_TIMEOUT`
  through `timeout_config` on the SDK config.
- NEEDS-HUMAN [human] — UploadPart never reads the request's declared length. The PUT arm answers
  `411 MissingContentLength` when no length is declared, and `400 EntityTooLarge` before reading
  the body when the declared length is past the ceiling (`crates/gateway-s3/src/dispatch.rs:259-298`).
  The UploadPart arm streams straight into staging (`crates/gateway-s3/src/multipart.rs:391-450`).
  Concrete case: `PUT /b/k?partNumber=1&uploadId=U` with `Content-Length: 5368709120` (a legal
  5 GiB part on AWS) is refused `EntityTooLarge` only after staging has written
  `MAX_PART_CHUNKS` (158) chunks. That is 158 MiB at 1 MiB chunks and about 2.47 GiB at 16 MiB,
  plus erasure overhead, and any signed client can trigger it. A chunked body with no length is
  accepted where PUT answers `411`. This is not a correctness defect: staging still refuses, and
  leg A deliberately tests the staged refusal. But it is a gap against #671's PUT behaviour, and
  the brief does not ask for it. Decide whether it gets a follow-up issue.
- NEEDS-HUMAN [human] — C4-diff-cov is red only because `patch.diff` does not apply on
  `origin/main` (`gate-logs/C4-diff-cov.log`). The bundle sits on #668 (PR #1187, still open) and
  on #1192/#1193, and `main` lacks them. That is a merge-order problem, not evidence against the
  fix, but it means changed-line coverage was never measured. Re-run the gate once those land,
  or point it at the bundle's own base.

## Attacks that did not land

- **The detached part task reads a cut-off body as a clean end** (the server drops the
  connection while the task still owns the body): hyper 1.13 sends an `incomplete` error when its
  dispatcher drops (`SenderDropGuard`, hyper `src/proto/h1/dispatch.rs:575-581`), so `PartBody`
  sees `Torn`, not a clean end. Under `UNSIGNED-PAYLOAD` this would otherwise have committed a
  truncated part.
- **Uppercase hex in `x-amz-content-sha256`**: refused as a mismatch, but PUT compares the same
  way (`crates/server/src/lib.rs:496-497`), so this matches PUT and is not a regression.
- **aws-chunked body whose de-framed length is not `x-amz-decoded-content-length`**: the shared
  decoder enforces the declared length (`crates/gateway-s3/src/streaming.rs:415`, `:642`).
- **A 10,000-part ListParts**: one scan of `psum:` is far below `SCAN_CAP` = 2^20
  (`crates/traits/src/lib.rs:286`).
- **ListParts after the move to `Aborting`**: m1 shows the F test depends on what the post-scan
  read returns, not just on that read happening.
- **Bucket alias and cross-bucket ids**: refused before any store call (G; m5 caught).
- **A slow aws-chunked chunk cut off by staging's own bound**: that bound is `W_SESSION_MILLIS`
  (30 days), and m9 shows the test catches a 30 s value.

No claim in `check-gates.json` is wrong. The only overstatement is the C4-verify line "21
test(s) ran red": it is true but trivially so (everything is `501` on the base). The mutation
table above is the evidence that the legs are specific.

<!-- pdca:leaf-complete -->
