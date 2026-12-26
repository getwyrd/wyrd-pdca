# Adversarial review: issue 1294 (refuse-unserved-write-conditions)

**Result: could not refute.** I re-ran the evidence in a scratch clone of the target and attacked
the fix. No finding needs a human or a rebuild beyond the T4 row that is already red. No bullet
below is tagged NEEDS-HUMAN.

## The evidence

- **Red to green reproduced.** With production reverted, 6 of the 7 tests in
  `crates/server/tests/s3_write_conditions.rs` fail by assertion or deadline, with the values the
  brief predicts: `200` for PUT and Complete, `204` for DELETE, and "no answer within 15s" for the
  withheld PUT body. With the patch, 7 of 7 pass. The tests drive the real listener, SigV4 and
  dispatch (`s3_write_conditions.rs:85-112`), not a copy of the logic.
- **One gate claim is overstated.** The C4-verify row says "7 test(s) ran red". Its own log says
  `1 passed; 6 failed`. The one that passes is the control
  (`crates/server/tests/s3_write_conditions.rs:630`), which the brief says is green on both sides.
  This does not weaken the proof.
- **The base run never reaches the withheld-body Complete.** That test stops at its first case, so the
  red leg says nothing about `crates/server/tests/s3_write_conditions.rs:584-586`. I checked it by
  mutation instead: draining the body before the refusal at `crates/gateway-s3/src/multipart.rs:306`
  fails the test at its deadline, on the withheld case.
- **Two more hand mutations were caught.** Draining the body before the PUT refusal
  (`crates/gateway-s3/src/dispatch.rs:331`) fails test (c). Letting the two `x-amz-if-match-*` headers
  through on DELETE (`dispatch.rs:450`) fails two tests. C5-mutants is still pending, so these three
  mutations do not replace its sweep.

## The fix

- **Other request forms, all refused.** I tried a Complete with an empty, unsigned condition for each
  common header, and a stock `aws-sdk-s3` `complete_multipart_upload().if_none_match("*")` and
  `delete_object().if_match(..)`. The patch's tests do not cover these. Each answered
  `501 NotImplemented`, and the upload still completed afterwards.
- **Bypass by route.** I read every object-write route in `dispatch.rs` and `multipart.rs`. A PUT
  reaches `put_object_streaming` only after the copy branch or the check at `dispatch.rs:331`, and
  Complete reaches the seam only after `multipart.rs:306`. CopyObject keeps its status, code and
  message (`crates/gateway-s3/src/copy.rs:107-114`). I found no route around the check.
- **Large SDK bodies can lose the S3 error code (not caused by this patch, for information).** The PUT
  is refused from the head while the client is still sending. With a stock Rust SDK
  `put_object().if_none_match("*")` over loopback:
  - up to 1 MiB, every call saw `501 NotImplemented`;
  - at 8 MiB, 16 of 20 saw the `501` status with no code;
  - at 64 MiB, 17 of 20 saw the status with no code, and 1 of 20 got a broken pipe and no response.

  Nothing was stored in any run. The existing `KeyTooLongError` refusal
  (`dispatch.rs:305-312`) also lost its code at 8 and 64 MiB, so this is how the gateway already
  refuses from the head, which criterion (c) requires. The SDK test uses a 15-byte body
  (`s3_write_conditions.rs:547`), so it does not show this. If it matters, it belongs in its own issue
  covering every refusal from the head.

## The verdict

- **The red T4 row is one finding reported three times, and it is not a product defect.** It concerns
  the discarded `JoinHandle` at `crates/server/tests/s3_write_conditions.rs:100`. Each
  `#[tokio::test]` drops its runtime when it ends, which cancels the server task, and every request
  has been awaited by then. The rig the brief told Do to mirror does the same
  (`crates/server/tests/s3_copy_object.rs:95`). Still, the rubric's text does say spawned helper tasks
  are aborted on drop, and newer rigs do it
  (`crates/server/tests/s3_multipart_complete.rs:564-568`,
  `crates/server/tests/s3_bucket_create_head.rs:273-277`). The gate already carries the finding, so I
  do not raise it again. Keeping the handle and adding that `Drop` clears it, as would a recorded
  rejection.
- **Docs and scope hold.** The paragraph at
  `docs/design/architecture/05-building-block-view.md:141` matches what I observed. Honouring the
  conditions is deferred to #1300, marked at `crates/gateway-s3/src/write_condition.rs:22-27`, so I
  treat it as settled.

<!-- pdca:leaf-complete -->
