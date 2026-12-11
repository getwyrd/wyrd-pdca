# Adversarial review — #668 multipart-session-verbs (iteration 2)

Bottom line: I could not break the fix's behaviour. Every leg I broke on purpose went red.
I found one real test hole (leg C), one inherited decoder gap, and two of the three T4 blocking
findings look like pre-existing debt or architecture calls rather than defects of this diff.
I re-ran everything locally (cargo 1.96) on a scratch copy of `$PDCA_TARGET`, since removed.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_sessions.rs:1343-1348`: leg C checks "the gateway sent exactly one commit, the fence" only at the moment the second Abort returns, and never again after the reaper loop (`:1373-1392`) or the final `404` Abort (`:1398-1402`). **Concrete failing case:** I changed the Abort task in `crates/server/src/multipart.rs:156` so that, after `Fenced`, it spawns a detached task that sleeps 300 ms and then commits through the store. All 12 tests in the file still pass. A spawned, detached post-Abort commit is exactly the shape attempt 1 was sent back for (its drain was spawned and its `JoinHandle` dropped). Fix: re-assert `served.store.commits_since(mark).len() == 1` after the reaper loop and again after the final Abort. `Watched` logs only gateway commits, because the reaper writes to `store.inner` directly, so any gateway commit made during the test's lifetime gets caught. This still can't prove absence past the end of the test without a fixed wait, which the brief allows only in E3.
- NEEDS-HUMAN [human] — `crates/gateway-s3/src/streaming.rs:421-430`: for the plain signed `STREAMING-AWS4-HMAC-SHA256-PAYLOAD` framing, the decoder returns at the terminal chunk without checking for leftover bytes. Only the `-TRAILER` branch does (`:563-573`). `intact_body` (`crates/gateway-s3/src/multipart.rs:300-308`) relies on this decoder for leg W's promise that nothing changes until the request "matches its signature". **Concrete case:** a valid signed empty `aws-chunked` body followed by 31 unsigned bytes. I ran it as a unit test against `streaming::decode` and it decoded with no error, so a Create/Abort carrying it is served `200`/`204`. Related: a streaming Create/Abort with no `x-amz-decoded-content-length` is accepted here, while the PUT arm refuses it `411` (`crates/gateway-s3/src/dispatch.rs:261-282`). The harm is nil for these two verbs, which ignore the body, and the same gap exists on PUT today. So this is a decoder issue to track separately (decline with an issue reference), not an in-PR fix.
- NEEDS-HUMAN [human] — T4 blocking finding ×3, "the body read has no deadline" (`crates/gateway-s3/src/multipart.rs:269`). It is true, but it is server-wide and pre-existing: the front door serves via `axum::serve(listener, self.router())` with no header, body or idle timeout (`crates/gateway-s3/src/lib.rs:302-303`). The object PUT body stream (`dispatch.rs:293-296`) and bulk delete's `buffer_capped` read with no deadline either. A slow client can already hold any route, so this read adds no new exposure, and a deadline on these two verbs alone would be inconsistent. I recommend declining it with an issue for a server-wide body-read deadline. A human has to rule because T4 gates.
- NEEDS-HUMAN [human] — T4 blocking finding ×2, "no seeded Tier-0 DST coverage for the detached-task path" (`crates/server/src/multipart.rs:98`, `:156`). `crates/server` is not built under madsim (the deterministic simulator). Only `chunkstore-grpc`, `coordination-etcd`, `custodian`, `dst` and `proto` list it in their `Cargo.toml`. Core's Create and Abort already have DST coverage (`crates/dst/tests/multipart_admission.rs`, `crates/dst/tests/multipart_abort.rs`). The adapter adds no protocol logic, only "run core to its end on its own task", and the H tests do prove that: both go red when core runs inline (below). Requiring seeded DST of the server adapter means bringing `crates/server` under madsim. That is an architecture decision, not something an iteration can fix.
- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:186`, `:213`: the brief's leg H requires an in-doubt Create or Abort to be "logged with the upload id", but no test asserts the log. `s3_multipart_sessions.rs:1800-1840` checks only the `500`, and the file installs no log capture, so deleting both `tracing::error!` calls leaves every test green. That log line is the only place an operator learns which upload is in doubt. Low priority. If it is covered, mind the #214 callsite-interest race that keeps log captures in their own binary.

## Attempted to refute, could not

- **Red→green evidence.** `C4-verify` reports only the durability-gate binary's red ("1 test(s) ran red"), because cargo stops at the first failing binary. I ran `s3_multipart_sessions` alone against the base (production reverted, both new test files kept): 12 of 12 fail. However, 10 of the 12 fail at the shared setup Create (`:473`, `:569`: `501` where `200` was expected) or in H's `select!`, not at their own leg's assertion. To fill that gap I broke the patch one piece at a time:
  - body check removed → W fails; W2, W3, W4 and W5 each fail when run alone (W2 and W3 get `HTTP/1.1 200 OK`);
  - core run inline instead of on a spawned task → both H drop tests fail (`:1687`, `:1758`);
  - Abort target check disabled → E fails (`204` where `404` was expected);
  - `\r` escape removed → D fails (`:1122`);
  - audit event moved inside the metrics dispatch (E1), alarm fired once only (E2), alarm also run when declared (E3), profile-skew alarm removed (P) → the durability-gate test fails each time.
- **Inputs that did not break it.**
  - A second or racing Abort: core's `lost` classification answers `AlreadyAborting`.
  - `/b%2Fa/k`: refused `400` before any read (`dispatch.rs:414-416`).
  - A 1,025-byte key: refused before the gate and before the body read.
  - Keys containing U+0001 or U+FFFE: the `<Key>` element is left out, never altered.
  - Every listing and bulk-delete field that echoes a client string goes through the patched `xml_escape` (`listing.rs:419-549`, `bulk_delete.rs:449-458`).
  - An in-doubt `CreateError` or `AbortError` boxed as an error reaches `classify` as a top-level type and answers `500`, never `409` or `503`.
  - The body cap counts bytes as they are read, not by trusting `Content-Length`.
<!-- pdca:leaf-complete -->
