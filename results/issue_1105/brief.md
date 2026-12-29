# Brief — issue 1105 / refused-reply-is-not-no-response

- **Slug:** refused-reply-is-not-no-response
- **Track:** alpha
- **Defect:** when an endpoint answers with something that is not HTTP, the validation client says it did
  not answer. The client's connector turns every failure of `send_request` that is not the caller's into
  the same I/O error (`crates/validate/src/s3/wire.rs:131-137`), so a reply that the HTTP parser refuses (a
  malformed status line or header) ends as `S3Error::NoResponse`, "no response from the endpoint"
  (`crates/validate/src/s3.rs:479-491`, `s3/error.rs:40-45`, `:185`). That is the same error as for a
  refused connection.
- **Success criterion:** a reply that arrived and was refused by the HTTP parser is reported as that, apart
  from `NoResponse`. A new test, `crates/validate/tests/s3_client_refused_reply.rs`, answers from a
  scripted loopback endpoint, on GET, PUT, DELETE, HEAD and one listing page:
  (a) `NOT HTTP` and a blank line, a status line whose status is not a number, and a header line with an
  invalid name each give an error that is **not** `NoResponse`, `RequestNotBuilt` or `Timeout`, and whose
  text says that the endpoint answered and why the parser refused it. This is judged on the **whole**
  public error as the caller prints it: for a listing page, the `ListingError`. Nowhere may that text
  also say "no answer" or "no response";
  (b) a refused connection, a connection closed or reset before any byte, and one closed part-way through
  a response head stay `NoResponse`;
  (c) an ordinary answer is unaffected.
  A leg in `crates/validate/tests/smoke_loopback.rs` shows the same through the binary: a sweep listing
  answered `NOT HTTP` stays INCONCLUSIVE, and the printed reason says that the endpoint answered and does
  not say "no answer" or "no response".
  The docs of `NoResponse` (`s3/error.rs:40`), of the hooks (`s3/answer.rs:36-49`) and of
  `NoResult::NoAnswer` (`s3/answer.rs:355`, "No answer arrived") state the distinction.
  `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner over loopback: on the base every case in (a) is
  `NoResponse`. (b) and (c) are green before and after.
- **Invariant to restore:** every fact in an error is the server's or the client's own measurement, and
  "no response" is said only when none arrived. Sources: the module contract
  (`crates/validate/src/s3.rs:11-14`); wyrd `AGENTS.md`, *Protocol input*.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 972, 1173
- **Ordering note:** shares `s3.rs` and `s3/error.rs` with 972, and may share `s3/verbs.rs` and
  `smoke/observe.rs` with 1173. None needs another. Intake cap: the human overrode the cap for this id on
  2026-12-28; it is bundle 12 of 6 in track alpha.
- **Surfaces:** data
- **Difficulty:** medium
- **Scope:** how the client reports a reply its HTTP parser refused, for every verb. No status can be
  claimed for such a reply: none was parsed. The places that wrap the error are in scope, because each
  adds its own claim that nothing answered: `NoResult`'s text (`s3/answer.rs:367`, "no answer: {e}", which
  `ListingError` passes on, `s3/document.rs:62`), and in `smoke` the report line (`smoke.rs:1590`), the
  probe listing (`:604`), the follow-up HEAD (`:1306`) and the matrix's own (`matrix.rs:1417`). For every
  other cause those texts stay as they are: `smoke_loopback.rs:2417` pins one. / out of scope: `smoke`'s verdict, which stays INCONCLUSIVE
  for a reply with no readable head, with a reason that now says the endpoint answered (making it a FAIL
  needs a rule for an answer without a status, which the capability matrix does not have); a bad
  `--endpoint` (#873); a `Content-Length` beside a `Transfer-Encoding` (#1165).
- **Repro instruction:** a loopback listener that reads the request and writes `NOT HTTP\r\n\r\n`.
  `get_object` returns `NoResponse`.
- **External dependencies:** none
- **Test file:** `crates/validate/tests/s3_client_refused_reply.rs` (NEW). It must be the only file the
  patch adds under a `tests/` directory. It must not name a variant the patch adds, or the red leg will not
  compile: assert what the error is not, and its text.
- **Citations expected:** path:line on the target branch for every change. hyper tells the cases apart:
  `Error::is_parse` and `is_incomplete_message` (`hyper` 1.13.1 `src/error.rs:181`, `:271`). Peers Do may
  open: the lost-connection cases in `crates/validate/tests/s3_client_smoke_verbs.rs:1812-1866`, and how an
  error with no head reaches `smoke`, `crates/validate/src/smoke/observe.rs:104-126`.
- **Prior-art check (triage cycles):** by path. Follow-up of #955 (PR #1034). The later changes to
  `wire.rs` do not touch this. No open PR touches these files, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): the finding holds; brief revised. A listing page wraps the error as "no answer: ...", so fixing
only the inner error would have left the false claim in what the user reads. The criterion now judges the
whole public error, and the wrappers are in scope. The same prefix is added in `smoke`'s report, which the
review did not name, so that is covered too. The verdict of `smoke` does not change. Difficulty goes from
low to medium for the extra files.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — **A PUT answered with garbage is still reported as "no response" when the endpoint hangs up without reading the whole request.** `crates/validate/src/s3/wire.rs:160` turns every error that is neither a parse error nor a cancellation into a plain I/O error, and so into `NoResponse`. When the endpoint closes early, hyper's body write fails first (`BodyWrite`, broken pipe or reset) and hyper never parses the reply.; **A valid HTTP reply that arrives before the request is sent is reported as not being HTTP.** `Unparsed::Unasked` (`crates/validate/src/s3/wire.rs:152-155`) covers bytes that no parser looked at, but `crates/validate/src/s3/error.rs:195-199` prefixes every `Unparsed` with "what it sent could not be read as an HTTP response".. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage 43.5% — 27 of 62 instrumentable changed lines executed (below the 80% floor); 62 of 240 changed lines were
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
