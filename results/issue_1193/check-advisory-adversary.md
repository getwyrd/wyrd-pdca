# Adversarial review — #1193 ListMultipartUploads (iteration 7: the empty-key fix)

**Verdict: could not refute.** I attacked the red→green evidence, this round's empty-key fix, the
paging round trip, the scan namespace and the gate rows. Every attempt failed to break the patch.
There are no NEEDS-HUMAN items. The toolchain was present, so every result below was re-run in a
scratch copy of `$PDCA_TARGET`, not taken from the gate logs.

## Attempts that failed

- **The red leg does not isolate this round's fix, so I tested the fix directly.** The C4-verify
  red leg (`gate-logs/C4-verify.log`) reverts to the #668 base, where every `?uploads` request
  answers `501`. So all 11 tests go red for the same reason, including
  `an_upload_on_the_empty_key_fails_the_listing_and_never_repeats_a_page`
  (`crates/server/tests/s3_multipart_uploads_listing.rs:1471`). That shows nothing about the
  empty-key guard. I re-ran the green leg (11/11 pass) and then two hand-made mutants of the guard
  at `crates/server/src/multipart.rs:249-251`:
  (a) guard disabled (`&& false`): the empty-key test fails with `left: (200, None)`,
  `right: (500, Some("InternalError"))`;
  (b) guard moved above `list_uploads_answer` (`:244`), so it also fires for `Completed` and
  `Aborting` sessions: the same test fails with `(500, InternalError)` vs `(200, None)`, at the
  "a Completed session on the empty key … fails nothing" leg (`:1482-1488`).
  So the test pins both halves of the rule: refuse a listed empty-key session, and ignore an
  unlisted one. Could not refute.

- **Mutation sweep over the patch's production lines.** The C5 gate is `pending` this round, so I
  ran `cargo mutants --in-diff` on `crates/gateway-s3/src/multipart_listing.rs`,
  `crates/gateway-s3/src/multipart.rs` and `crates/server/src/multipart.rs`. Tests used:
  `wyrd-gateway-s3 --lib`, `wyrd-server --lib`, `s3_multipart_uploads_listing`,
  `multipart_gateway_seam` and `s3_multipart_routing`. Result: 34 mutants, **13 caught, 0
  missed**, 21 unviable. I checked the unviable logs. They fail to compile for real reasons: the
  build runs with `--deny=warnings`, so for example `wants -> true` leaves `upload` unused
  (`multipart_listing.rs:253`), and `BoxError` has no `Default`. Every viable mutant of the marker
  logic was caught: `multipart_listing.rs:207`, `:210` (`&&`→`||`, `!` deleted), and `:266`
  (`>`→`>=`/`==`/`<`). So were both `!=` flips in `crates/server/src/multipart.rs:238` and `:255`.
  This is close to the C5 gate but is not the gate itself.

- **Is the empty key the only key a resume request reads back as "no marker"?** If another key
  failed the `NextKeyMarker` → `key-marker` round trip, the endless loop would come back.
  `percent_decode_utf8` (`crates/gateway-s3/src/routing.rs:343-361`) decodes once and never turns
  `+` into a space. `xml_escape` writes `\r` as `&#xD;` (`crates/gateway-s3/src/error.rs:31`), so
  XML line-end normalisation cannot turn a key holding `\r` into a `\n` marker that sorts before
  it. Under `encoding-type=url`, every byte outside the unreserved set is percent-encoded
  (`crates/gateway-s3/src/listing.rs:388-408`). A non-empty key never renders as an empty marker.
  Only `""` is dropped by `multipart_listing.rs:207`, and the composition root refuses that key
  before any page is cut. Could not refute.

- **Could a sibling record under the scanned prefix fail every listing?**
  `list_uploads` decodes every key under `MPU_PREFIX` and fails the listing on any key it cannot
  parse (`crates/server/src/multipart.rs:226-235`). If #1194's part records shared that prefix,
  every listing would answer `500` once a part was uploaded. They do not: `MPU_PREFIX = b"mpu:"`
  (`crates/core/src/multipart/keys.rs:361`) is disjoint from `mpuctl` (`:346`), `mpufence`
  (`:355`), `slot:` (`:363`) and `part:` (`:365`). Could not refute.

- **Migrated suite rows kept their protections.** `crates/gateway-s3/src/tests/routing.rs` keeps
  a "`501` names its selector" check on a row that still answers `501` (`POST /b/k?uploadId=U`)
  and adds the encoded `upload%73` spelling to the `503` rows. `multipart_gateway_seam.rs` moves
  the row to `Refused::Gated` with the seam counter still at zero. `s3_multipart_durability_gate.rs`
  now checks that the declared gateway lists exactly the upload Create opened. I found no row whose
  protection was dropped.

- **Were gates skipped and reported as passed?** `gate-logs/C4-ci.log:11-19` shows `typos`,
  `lint_docs` and `render_site --check` actually ran. The C4-diff-cov `fail` ("patch.diff does not
  apply on origin/main") comes from the brief's ordering note: #668 is not on `origin/main`. It is
  not evidence against the fix. The mutation sweep above partly covers what diff coverage would
  have shown.

## Notes (no action needed this round)

- The S3 side's "no endless page" guarantee depends on a rule the seam does not state.
  `ListedUpload::key` and `list_multipart_uploads` (`crates/gateway-core/src/lib.rs:607-614`,
  `:835-836`) say nothing about an empty key. Only the composition root refuses one
  (`crates/server/src/multipart.rs:249`), and `multipart_listing.rs:34-43` says so. Today that is
  the only implementation that lists (`crates/server/src/lib.rs:845`; every other impl in the tree
  uses the `NotImplemented` default), so there is no failing case now. The brief puts the trait out
  of scope and the human chose the refusal approach. If a second implementation ever lists uploads,
  a one-line rule on the trait doc would keep the guarantee. That belongs in a follow-up issue, not
  this patch.
- `docs/design/architecture/06-runtime-view.md:100` records the same-key upload-id ordering as an
  accepted deviation, as the human asked. It does not cite the tracking issue the human said would
  be filed separately. If that issue has a number by sign-off, adding it costs nothing. It is not a
  reason to rebuild.

<!-- pdca:leaf-complete -->
