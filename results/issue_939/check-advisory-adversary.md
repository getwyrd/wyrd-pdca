# Adversarial review — #939 smoke (round 7: R1–R4)

I rebuilt the target in scratch and re-ran the proof: `smoke_loopback` 45/45 green, the
`wyrd-validate` lib tests 20/20, and `cli_surface` 21/21 unmodified. The C4-verify log shows all 45
legs failing by assertion before the fix (exit 3 where 0 or 4 was expected), not by a compile error.
I then reverted each of R1–R4 on its own. R1, R2 and R3 each turn a test red. R4 is pinned only by
unit tests. One new ownership hole holds up on the wire.

- NEEDS-HUMAN [impl] — **A `--run-id` with an empty, `.` or `..` path segment writes outside the prefix the guard checked.**
  The prefix is `format!("{}/", run_id)` (`crates/validate/src/smoke.rs:278`). The guard lists it as a
  query value (`:287`), but the keys go into the request path (`:601`, `:668`), and nothing refuses
  such a run id. I ran the built binary against a fake endpoint and recorded these requests:
  - `--run-id ..` → guard `GET /validate/?list-type=2&max-keys=1&prefix=..%2F`, then `PUT /validate/../s1/0`
  - `--run-id 123/` → guard `prefix=123%2F%2F`, then `PUT /validate/123//s1/0`
  - `--run-id /123` → guard `prefix=%2F123%2F`, then `PUT /validate//123/s1/0`

  Wyrd's gateway reads the raw path (`crates/gateway-s3/src/lib.rs:281`, an axum fallback with no
  path cleanup), so a direct connection is safe. Proposal 0017 §10, though, puts a TLS terminator in
  front, and a hop that removes dot segments or merges slashes changes where these writes land
  (Traefik v3 path sanitising, Istio's default path normalisation, or nginx `proxy_pass` with a URI
  part; those proxy behaviours are from memory, the wire paths above are measured):
  - `..` → `/s1/0`, an object in another bucket.
  - `123/` → `/validate/123/s1/0`, the key space of run `123`, which the guard never checked. If run
    `123` had FAILed, it left `123/s1/65536` in place as `integrity` evidence, and this run's PUT
    overwrites it.

  The report then lists `left in place: "123//s1/0"`, a key that was never stored.
  Neither stated assumption (`smoke.rs:11-30`) covers this. Fix: before any connection, refuse with
  exit 2, naming `--run-id`, any run id with an empty, `.` or `..` segment (leading or trailing `/`,
  `//`, `.`, `..`). Add one leg per form showing that no request is sent.

- NEEDS-HUMAN [human] — **The R4 relay leg does not pin R4.** The R4 sign-off asked for a relay that
  "answers the PUT early … then stalls -> exit 4". `d_a_put_answered_before_its_upload_was_read_never_passes`
  (`crates/validate/tests/smoke_loopback.rs:3255`) does not stall. It also accepts either outcome
  (`:3311-3326`): `protocol on PutObject` or `oracle on GetObject`. I forced smoke's PUT wiring to
  claim the upload had ended (`crates/validate/src/smoke.rs:686`, `request_body_ended: ended || true`,
  and separately `crates/validate/src/smoke/observe.rs:170` always true). All 45 relay legs stayed
  green both times. Only the unit tests `observe.rs:659` and `:712` went red, and they call
  `observe::put` directly, not `Smoke::object`. The builder's reason holds up: a 64 KiB upload is in
  the socket before any answer, and the binary's operation deadline is 15 min. You decide: accept the
  unit-level substitute, or ask for a test that drives `Smoke::object` against observe.rs's
  `answering_early`/`stalling` stubs with a 1 s client deadline.

- Note (no action required): `docs/design/architecture/05-building-block-view.md:307` is rewritten
  although the brief said not to rewrite that line. The diff replaces the whole line (15,748 →
  15,811 bytes) to insert one phrase, "carries bytes that are not chunk framing where framing is
  due", at byte 10,633. The phrase is accurate, since R1 changed the behaviour it describes, but the
  replaced line costs about 31 KB of diff. Diff size was already overridden at sign-off.

- **Attacks that failed:**
  - **R1:** Mapping `InvalidInput` to cut at `crates/validate/src/s3/response.rs:299` turns
    `b_bytes_that_are_not_chunk_framing_are_protocol_however_the_body_is_read` and
    `d_a_put_answer_with_bytes_that_are_wrong_stays_protocol` red. Mapping `InvalidData` to cut turns
    the second red. Making `Budgeted` (`:458`) record a cut only when an `io::Error` is present turns
    its unit test red. I looked for an `InvalidInput`/`InvalidData` error that is not a byte the
    endpoint sent:
    - hyper 1.12 `decode.rs` raises those kinds only for bytes it received.
    - The connector (`s3/wire.rs`) raises neither kind.
    - There is no TLS.
    - The SDK's `ContentLengthError` has no I/O error under it, so it reads as a cut, and
      `refused_by_the_sdks_length_check` still sees it.
  - **R2:** A single-line `Content-Length` read at `observe.rs:38` turns
    `a_a_head_stating_its_length_in_copies_of_one_value_still_passes` red.
  - **R3:** Replacing `shutdown_background()` with a plain drop of the runtime (`smoke.rs:227`)
    turns the stalled-lookup leg red: the binary exited at 60.02 s.
  - **R4 core:** Treating a timed-out PUT as "upload ended" (`observe.rs:170`) turns
    `a_put_answered_200_early_whose_body_never_comes_is_still_early` red. `ResponseArrival`
    (`s3.rs:694`) and `HeadSeen` record on the same hook (`read_after_transmit`), so a head can't be
    recorded without the upload state beside it, and an on-time 200 can't be misread as early.

<!-- pdca:leaf-complete -->
