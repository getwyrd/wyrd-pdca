# Brief — issue 972 / plain-get-accepts-only-200

- **Slug:** plain-get-accepts-only-200
- **Track:** alpha
- **Defect:** the validation client reports a plain GET answered with any 2xx status as the whole object.
  The response guard streams every `is_success()` answer (`crates/validate/src/s3/response.rs:356-364`),
  and `S3Client::get_object` returns it as the object (`crates/validate/src/s3.rs:370-395`). So a `206`
  carrying 100 of 3,000 bytes is a 100-byte "object", and a `204` is an empty one. The module promises
  the opposite: a response is never reported "as a shorter object" (`s3.rs:15-18`).
- **Success criterion:** `S3Client::get_object`, which never sends a `Range`, returns an object only for
  status `200`. Any other 2xx is `S3Error::Unreadable` carrying that status, the response's request id and
  a detail that names the status. A new test, `crates/validate/tests/s3_client_get_status.rs`, answers
  from a scripted loopback endpoint:
  (a) `206` with `Content-Range: bytes 0-99/3000` and 100 bytes, `203` with 100 bytes, `204` with
  `Content-Length: 0`, `204` with no framing header, and `201` with a body are each `Unreadable`;
  (b) `200` is still the whole object, with a `Content-Length` and chunked, the empty object included;
  (c) a ranged GET answered `206`, a DELETE answered `204` and a PUT answered `200` still succeed.
  `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner over loopback: on the base the three cases the issue
  lists return `Ok`. (b) and (c) are green before and after.
- **Invariant to restore:** the client reports a success only for the answer S3 defines for the request
  it sent, and never a part of an object as the object. Sources: the module contract
  (`crates/validate/src/s3.rs:15-30`); RFC 9110 §15.3.7 (a `206` answers a range request); wyrd
  `AGENTS.md`, *Protocol input*.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1105
- **Ordering note:** both edit how `crates/validate/src/s3.rs` and `s3/error.rs` classify an answer.
  Neither needs the other.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** the status rule for the plain GET of one object, and the doc text that states what
  `Unreadable` covers (`s3/error.rs:46-50`, the module doc of `s3.rs`). / out of scope: the verbs that
  report the answer whole and let the capability matrix judge its status (ranged and conditional GETs,
  `s3/verbs.rs`); which 2xx a PUT or a DELETE may answer; a `Content-Length` beside a
  `Transfer-Encoding` (#1165).
- **Repro instruction:** answer a GET from a scripted listener with
  `HTTP/1.1 206 Partial Content`, `Content-Range: bytes 0-99/3000`, `Content-Length: 100` and 100 bytes.
  `get_object` returns `Ok`.
- **External dependencies:** none
- **Test file:** `crates/validate/tests/s3_client_get_status.rs` (NEW). It must be the only file the patch
  adds under a `tests/` directory. Some GET cases of `a_204_with_body_framing_is_refused`
  (`crates/validate/tests/s3_client_nonconforming_responses.rs:1552-1615`) may now be refused for their
  status instead of their framing. Update those expectations; do not loosen them.
- **Citations expected:** path:line on the target branch for every change. Peer Do may open: the scripted
  endpoint in `crates/validate/tests/s3_client_nonconforming_responses.rs:400-660`.
- **Prior-art check (triage cycles):** by path. Follow-up of #853. No commit on `main` names #972, no open
  PR touches these files, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `docs/design/architecture/05-building-block-view.md:344` still states the old acceptance rule, and the patch does not touch it. It says: "A successful GET is outside the budget: its body streams, and is accepted with a correct `Content-Length` or with complete chunked framing, while a close-delimited body or chunked framing cut short is a body error."; `crates/validate/src/s3/response.rs:374`: The new 200-only rule changes the public `get_object` acceptance contract, but the required living architecture update is missing. `docs/design/architecture/05-building-block-view.md:344` still describes successful GET acceptance by framing without this status restriction. Update that description to distinguish plain GET's `200` requirement and `Unreadable` result for other 2xx from ranged/conditional GET behavior, satisfying the rubric's docs-currency MUST. The frozen T4 batch review's three entries identify this same omission.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_972/review-b. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_972/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — `crates/validate/tests/s3_client_nonconforming_responses.rs:1583-1590`: the patch removes the only test that a `204` framing a body is refused as `BodyError::Framing` on a GET. `get_object` now stops at the status, so its cases no longer reach the `204` arm of `Framing::of` (`crates/validate/src/s3/response.rs:143`). Ranged and conditional GETs still depend on that arm, and the patch documents the behaviour for them at `crates/validate/src/s3/error.rs:185-187`, with no test behind it.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
