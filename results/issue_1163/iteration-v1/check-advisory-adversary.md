# Adversarial review — issue 1163 (hyper 1.13: `Transfer-Encoding` overrides `Content-Length`)

**Bottom line:** I could not break the behaviour change. The red→green proof holds both ways and runs through the production path. I am filing two doc defects the builder can fix (`[impl]`) and two scope questions for the human (`[human]`).

**Red→green, re-run by hand.** I used a scratch clone of `$PDCA_TARGET` (base `368682f` = `359fbbe`), with `cargo --offline` and one target dir; the clone has since been removed.
- **RED (b):** full patch, then `Cargo.lock` reset to hyper 1.12.0. Five tests fail, and only the rewritten ones:
  - In nonconforming: `chunked-and-length-*` gets `Body(Framing{chunked, Some(..)})` or `Unreadable` instead of `Accepted`/`Service`.
  - In smoke-verbs: the bodiless test, the GET-2xx test and the listing/403 test.
- **GREEN:** full patch on hyper 1.13.0. `cargo test -p wyrd-validate --no-fail-fast` passes every binary: 28 nonconforming, 55 smoke-verbs, 15 roundtrip, 12 upload-peers and the rest.
- **RED (a):** only the hyper 1.13.0 lock change, original tests. Exactly 12 `RED` lines at `s3_client_nonconforming_responses.rs:728`, plus the three smoke-verbs tests. No other test moves, so hyper #4270 and the new bare-LF trailer error in hyper 1.13 do not touch any existing case.

The tests drive the real client against a scripted socket (`Endpoint`), not a copy of the client. `assert_body_cut` checks the exact `Transport { declared: None, received == held }` error, and `Expect::Service` checks the request id (`s3_client_nonconforming_responses.rs:740-756`). So no assertion is a tautology.

## Findings

- NEEDS-HUMAN [impl] — **The inserted sentences break what "So are …" refers to, and the living architecture doc now says the opposite of what it means.**
  - `crates/validate/src/s3.rs:26-31` now reads "…so the response is framed by its `Transfer-Encoding` alone. So are bytes after the end the framing marks, a success of the PUT or DELETE of one object that carries a body, and a success the SDK cannot read…". "So are" used to point back to "is refused"; it now points to "framed by its `Transfer-Encoding` alone", which makes no sense.
  - `docs/design/architecture/05-building-block-view.md:307` is worse: "A `Content-Length` beside a `Transfer-Encoding` is **not refused**: … **So is** anything the endpoint sends after the end the framing marks (a body longer than its `Content-Length`, a second document …)". Read literally, the overrun rule is now "not refused".
  - Fix: move the new sentence after the "So is/So are …" sentence, or repeat "refused" in it ("Bytes after the end the framing marks are refused too").

- NEEDS-HUMAN [impl] — **The documented reported-head contract is now false, and the patch's doc sweep missed it.** I probed it: in `an_answer_whose_framing_cannot_mark_its_end_is_refused_beside_its_status` (`s3_client_smoke_verbs.rs:4001`), every `both` 403 (Range, IfNoneMatch, ListV2, ListV1) is sent `Content-Length: 72`. Under the patch it reports `fields=["x-amz-request-id", "transfer-encoding"]`, with `header_lines("content-length").count() == 0`.
  - The cause: `Head::of` (`crates/validate/src/s3/answer.rs:84-93`) reads hyper's `HeaderMap`, from which hyper 1.13 removes the length (`hyper-1.13.0 proto/h1/role.rs:1171-1173`).
  - These docs still promise more:
    - the module invariant "what the client reports is what the server sent … nothing is filled in" (`answer.rs:1-4`);
    - "every header field line as sent" (`answer.rs:13`, `:71`, `:76-77`, `:125`);
    - "(H) … keeps its status, every header line" (`s3_client_smoke_verbs.rs:47`);
    - "Each reports its answer whole: the status, every header field line as sent" (`05-building-block-view.md:307`).
  - Fix: qualify each of these: a `Content-Length` sent beside a `Transfer-Encoding` is not in the head, because hyper drops it. Ideally also pin it in the `both` case with `assert!(answer.head.header_lines("content-length").next().is_none())`, so a future hyper change shows up as a test change rather than a silent one.

- NEEDS-HUMAN [human] — **The validator has quietly lost a server-conformance check, and no tracking issue records it.**
  - Before this patch, a gateway that sends both headers (RFC 9112 §6.2: a sender MUST NOT) was flagged as untrusted framing. Now it is reported as a clean `Service`/`AccessDenied`, a successful `Listing` (`s3_client_smoke_verbs.rs:4059-4087`) or an `Accepted` object. Yet `s3.rs:18-20` and `05-building-block-view.md:307` still say a response that is not "correctly framed" is never reported as a clean S3 error or a success.
  - The patch also deletes the old doc's "§6.3 says to treat it as an error" (old `response.rs:216-217`). It now cites §6.3 only for "`Transfer-Encoding` overrides it", although §6.3 rule 3 goes on to say such a message "ought to be handled as an error" (a sign of request smuggling or response splitting).
  - The brief puts restoring this check out of scope ("File it separately if wanted"), but nothing in the diff references an issue. The rubric's out-of-scope rule asks for a decline with an issue reference. Decide whether to file it (raw-head inspection below hyper) and cite it as `deferred: #N` next to `Framing::Untrusted` (`crates/validate/src/s3/response.rs:73-80`).

- NEEDS-HUMAN [human] — **The validator's documented framing now depends on hyper ≥ 1.13, but the version requirement still admits 1.10.1** (`Cargo.toml:104`). The workspace's own convention, at `Cargo.toml:102`, is "Floors: the versions Cargo.lock resolves".
  - With hyper 1.10–1.12 (for example a `cargo update --precise 1.12.0`), the docs edited here (`answer.rs:527-533`, `body.rs:473-478`, `response.rs:77-80`) become false. My RED (b) run shows the tests catch that, so the risk is low.
  - The brief told Do to leave `Cargo.toml` alone. Low priority: decide whether to raise the floor to `1.13.0` now that it carries meaning.

## Attempted to refute, could not

- **The claim that hyper strips the length:** read in the `hyper-1.13.0` source. `role.rs:1169-1173` removes every `Content-Length` whenever any `Transfer-Encoding` is present, whatever its coding or order. `:1311-1316` gives a HEAD, `204` or `304` no body before framing is looked at. The cited lines are accurate.
- **Edge inputs I reasoned through** (none breaks the fix):
  - `gzip`+CL → still refused, now with `content_length: None`.
  - `chunked`+`chunked`+CL → still refused.
  - `chunked`+CL `five` → chunked, as §6.3 says.
  - TE+CL on a `304` to a PUT, or on a `204` → still refused.
  - HTTP/1.0 with TE → hyper errors, unchanged.
- **The no-body guard:** `framing_of_no_body`'s `content_length: None` (`answer.rs:543`) can no longer fail, because hyper never leaves a length beside a TE. It is now pure defence, harmless, and the tests would catch the hyper behaviour changing back. Not dead refusal code.
- **Fixture discipline:**
  - ListV1 is now served a `listing_v1` page (`s3_client_smoke_verbs.rs:4007-4010`), as the brief requires.
  - The `both` 200 goes through `list_objects_v1`/`v2` and asserts the keys, size, status and request id. `error_answer` was not widened.
  - The `Cargo.lock` hunk touches hyper only.
- **Gate rows:**
  - C5-mutants "fail" is one TIMEOUT: `ObjectBody::read` mutated to `Ok(Some(Default::default()))` loops forever. That is a caught mutant, not a survivor, and the diff only touched comments in that function.
  - C4-diff-cov is a missing tool, not evidence against the fix.
  - C4-verify green-only was decided by the human. Both REDs reproduce by hand, as above.

## Notes (not for routing)

- Three test names now host cases that contradict them:
  - `a_get_2xx_whose_framing_cannot_mark_the_objects_end_keeps_its_status_and_is_not_streamed` (`s3_client_smoke_verbs.rs:4154`) holds two streamed cases;
  - `a_get_whose_length_disagrees_with_its_declaration_is_a_body_error` holds `Accepted` cases;
  - `an_error_body_whose_length_disagrees_with_its_declaration_is_unreadable` holds `Service` cases.

  The brief required the cases kept under their names and only allowed renaming names that say "refused", so this is settled by the brief, not a finding.
- Under 1.12, each rewritten test stops at its first failing case, so the HEAD-`200` `both` expectation and the well-formed-chunks sibling are never shown red on their own. From the code, both would be red (refused under 1.12), so the proof still holds.

<!-- pdca:leaf-complete -->
