# Adversarial review: issue 1294

I could not refute the fix. No conditional PUT, Complete or DELETE that I sent stored or removed anything. One finding about how the refusal reaches a real client needs a human decision. The other bullets are notes and ask for no rebuild.

I re-ran the proof in a scratch copy of `$PDCA_TARGET`.

- NEEDS-HUMAN [human] — **For a PUT body of 3 MiB or more, a stock SDK usually gets the refusal without its S3 code or message.** `crates/gateway-s3/src/dispatch.rs:331` answers from the head, as the brief asks. The server then closes the connection with the body unread, and the client loses the error XML.
  - **Failing case:** stock `aws-sdk-s3` `put_object().if_none_match("*")` over loopback. The table counts PUTs that came back with no S3 code (`e.code() == None`), out of 10.

    | Body size | Retries off | Default retries |
    |---|---|---|
    | 1 KiB to 1 MiB | 0 | 0 |
    | 3 MiB | 8 | 6 |
    | 8 MiB | 7 | 7 |
    | 32 MiB | 10 | 8 |

  - **What the client sees:** status `501` with a body-read `connection error`, so the message naming the header is lost. The SDK also treats this as retryable: in a separate 8 MiB run with default retries, some single PUTs reached the server as 2 or 3 requests.
  - **Why the suite misses it:** the SDK test sends 15 bytes (`crates/server/tests/s3_write_conditions.rs:558`). The raw client's comment at `:313` says a small body in one write avoids the reset. So criterion (d), "a stock `aws-sdk-s3` … refused" with a named header, is shown for small bodies only.
  - **Why this is not a refutation:** the object was unchanged after every run. The behaviour also predates this patch: the `KeyTooLongError` refusal in the same PUT arm lost its code in 15 of 20 PUTs at 3 MiB and 20 of 20 at 8 MiB.
  - **Decision:** accept it and file a follow-up for all head refusals (for example, a bounded drain before close), or require it here. A fix belongs in the serving layer, outside this brief's scope.

- **Note: one documented ordering has no test.** `docs/design/architecture/05-building-block-view.md:141` says a conditional Complete "is refused before the two gates below". I moved the check at `crates/gateway-s3/src/multipart.rs:305` to after both the reaper and restore gates, and all 836 tests in `wyrd-gateway-s3` and `wyrd-server` still passed. The code is correct today. The brief only requires the refusal before the body read and before any gateway call, and tests do cover the body read. With the order swapped, an undeclared deployment would answer `503` instead of `501`, and still publish nothing.

- **Note: the red count in `check-gates.json` is loose.** The `C4-verify` row says "8 test(s) ran red". Seven failed and one passed, in `gate-logs/C4-verify.log` and in my re-run. The one that passed is `the_same_writes_without_a_condition_are_served` (`crates/server/tests/s3_write_conditions.rs`), the control the brief says is green on both sides. The red-to-green result stands.

## Tried and could not refute

- **Red to green:** 8 of 8 pass with the fix. With production reverted, the test still compiles and 7 of 8 fail. Five fail on `200`/`204` answers, and the two withheld-body tests fail on the 15 s deadline.
- **Production path:** the tests use a real loopback listener, SigV4 verification, the S3 dispatch, and redb with the fs chunk store. Nothing is mocked.
- **Bypass routes:** by reading `crates/gateway-s3/src/dispatch.rs`, all three payload forms pass the PUT check before the body is taken. A copy is answered by the same shared list in `crates/gateway-s3/src/copy.rs`, with its message unchanged. Presigned-query requests are not supported, so a condition cannot arrive as a query parameter.
- **DELETE:** the check at `crates/gateway-s3/src/dispatch.rs:450` runs before the only `delete_object` call in that arm, and covers the two DELETE-only headers.
- **Round 1 carry-forward:** the fixture now keeps the server's `JoinHandle` and aborts it on drop. Its claim that the aborted task is never polled again holds, because these tests run on a single-threaded runtime.

**Not checked:** `C5-mutants` is still pending in `check-gates.json`. I ran only the one hand-made mutant above, not a sweep.

<!-- pdca:leaf-complete -->
