# Adversarial review — #1193 ListMultipartUploads

**Verdict: could not refute the fix.** I rebuilt the patched tree in scratch (cargo 1.96) and ran
both new suites green (`wyrd-server --test s3_multipart_uploads_listing` 7/7,
`wyrd-gateway-s3 --lib multipart_listing` 7/7). The gate's red→green is honest but shallow: all
7 tests go red at their **first** listing request (the base's `501`, `gate-logs/C4-verify.log`),
so the red leg alone does not show that the deeper assertions bite. To check that, I broke the
production code on purpose (hand-made mutants), one change at a time. The listing's key
properties are all defended. The only survivors are in the echoed XML fields, listed below.

## Attempted and failed (the fix held)

- `crates/server/src/multipart.rs:208-209`: changing either `map_err(..)?` (undecodable value, unparsable `mpu:` key) to `continue` is caught by `a_session_record_the_listing_cannot_read_fails_it` (`s3_multipart_uploads_listing.rs:740`). The round-1 "error, never skip" gap is closed.
- `crates/server/src/multipart.rs` sort (upload ids reversed within a key): caught by the paging and prefix legs (`:844`, `:890`).
- `crates/gateway-s3/src/multipart_listing.rs:138`: `IsTruncated` made count-based (`entries.len() == max`): caught (unit test, plus `page_through`'s "a page holds 1..n" check at `:602`).
- `multipart_listing.rs:250-253`: the equal-key arm forced to `false` (the upload-id-marker ignored): caught by the paging legs. The `true` variant (key-marker repeats its key's uploads, #508 v7) is caught by `:852-863`.
- `multipart_listing.rs:313-318`: `NextKeyMarker` emitted unencoded under `encoding-type=url`: caught at `:641`. Dropping `<Initiated>` is caught at `:691`.
- Round-1 findings: a repeated empty `delimiter` now goes through `single()` (`multipart_listing.rs:173`), with unit and wire tests (`:442-444`, `s3_multipart_uploads_listing.rs:976-984`). `05-building-block-view.md` now limits "a task of its own" to create and abort.
- Scan bound: `count` in `mpuctl` covers `mpu:` records "in any state" (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:348`), Completed tombstones and Aborting included, so the module-doc bound (`crates/server/src/multipart.rs:67-69`) holds. The `mpu:` prefix holds only session records (`mpuctl`/`mpufence` have no colon, `crates/core/src/multipart/keys.rs:346-361`).
- A CR in a key cannot make a resumed page repeat: `xml_escape` emits `&#xD;` (`crates/gateway-s3/src/error.rs:31`), so `NextKeyMarker` reads back exactly.
- Cross-bucket: `b` vs `b2` is filtered on `"{container}/"`, and the same-key case is tested (`:665`, `:694-701`).

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_listing.rs:307-310`, `:321`, `:322`: no test reads the echoed `<KeyMarker>`, `<UploadIdMarker>` or `<MaxUploads>`, and `<Prefix>` is checked only in the plain case (`s3_multipart_uploads_listing.rs:892`). Three mutants survive both suites. (1) Swapping the two marker echoes. (2) Hard-coding `<MaxUploads>1000`. (3) Emitting the raw prefix under `encoding-type=url`. Mutant (3) breaks a promise the module doc makes (`multipart_listing.rs:31-32`, "the values the answer echoes … are held to the same rule"): `GET /b?uploads&encoding-type=url&prefix=k%01` would send a raw U+0001 inside `<Prefix>`, which is malformed XML, and every test still passes. The unit test at `:541-543` checks the `Echoed` struct, not the document. The first two only died in a plain build through `dead_code`, not through any test. Fix: one wire assertion of `KeyMarker`/`UploadIdMarker`/`MaxUploads`/`Prefix` on a resumed, clamped (`max-uploads=5000`) page, and one with `encoding-type=url&prefix=k%01` that expects `<Prefix>k%01</Prefix>`.
- NEEDS-HUMAN [human] — `crates/server/src/multipart.rs:222` (rendered at `crates/gateway-s3/src/multipart_listing.rs:332`): `initiated` is `created_at_millis()` whatever the session's `clock_source()`. Core treats a session under another clock name as a real case: the reaper "never judges" it (`crates/core/src/multipart/session.rs:199-208`), and `wyrd mpu expire` exists for it (`session.rs:105-111`). The listing still shows its stamp as wall time, so a session stamped by a logical clock would list `<Initiated>1970-01-01T…`. The rubric's *serialization identity* class says timestamps are never fabricated as epoch-1970 or sent unvalidated. Today the only production writer stamps `WALL_CLOCK_SOURCE` (`multipart.rs:130`), so it is low severity. Tagged [human] because the clean fix is not inside this brief: `ListedUpload::initiated` is a plain `u64` in the seam (`crates/gateway-core/src/lib.rs:613`), so leaving the time out for a foreign clock means making it optional, a seam change the brief keeps out of scope ("the trait … no new arm"). Decide whether to file a follow-up, or accept wall-only stamping as the stated invariant (the module doc already states it, `multipart.rs:71-73`).
- Evidence note (not a refutation): for the second round running, C4 diff coverage was **not measured** ("patch.diff does not apply on origin/main", `gate-logs/C4-diff-cov.log`), and C5 mutants are deferred. This is expected, because the patch stacks on unmerged #668 (PR #1187), which the brief's ordering note already settles. So the `pass` in `check-gates.json` rests on the red→green gate plus the 3× clean T4 review, with no coverage number. The hand-made mutants above partly fill that gap. Everything they did not reach is unmeasured, apart from the echo fields named above.

<!-- pdca:leaf-complete -->
