**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | Confirm that the approved DeleteObject scope also covers refusing \`x-amz-if-match-last-modified-time\` and \`x-amz-if-match-size\`, which are Plan's reading of the approval and are not named in #1300. | crates/gateway-s3/src/write\_condition.rs:27 | check-review \(C1 Spec NEEDS-HUMAN\) |
| HUMAN | P2 | With a PUT body of 3 MiB or more, a stock aws-sdk-s3 client usually gets the 501 without its S3 code or message, because the server closes the connection with the body unread. | crates/gateway-s3/src/dispatch.rs:331 | check-advisory-adversary |
| IMPL | P3 | The in-diff mutation scan leaves 4 survivors because it runs only the gateway package's tests, while the downstream s3\_write\_conditions suite catches all four. | crates/gateway-s3/src/write\_condition.rs:30 | C5-mutants gate \(non-gating\) / check-review C5 |
| IMPL | P3 | The documented ordering that a conditional Complete is refused before the reaper and restore gates has no test; moving the check after the gates still passes all 836 tests. | crates/gateway-s3/src/multipart.rs:305 | check-advisory-adversary |
| IMPL | P3 | The C4-verify gate reports '8 test\(s\) ran red', but 7 failed and the 8th is the control that is green by design. | — | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Include downstream wyrd-server suites in the in-diff mutants scan
* Add a test pinning Complete's 501 ahead of the multipart reaper/restore gates
* Make run-verify's red count exclude tests that pass pre-fix

Notes: Gating gates pass: CI, the T4 batch review \(3 clean passes\) and the TiKV compile check. The reviewer independently confirmed red→green \(7 fail pre-fix, the control passes, 8/8 post-fix\) and CopyObject compatibility. Two older §6 rows look stale and could be closed by the human. The row saying Complete's criterion does not test reject-before-body-read is answered: criterion \(e\) now includes the withheld-body Complete, and that is its own test, red on the base. The row questioning the DeleteObject approval is answered too: the brief now cites #1300, and the reviewer confirms #1300 records DeleteObject. What remains of it is the two-header question, listed as the C1 finding. The Validation row \(unconditional 501 as the temporary client contract\) is the standing human check and is left out. The one uncovered changed line is the DELETE gateway-error arm \(dispatch.rs:456\).
