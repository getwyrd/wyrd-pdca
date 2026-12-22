- **Slug:** oversized-value-error-and-core-readers
- **Track:** alpha
- **Defect:** no caller can tell "this one row's value is too large to read" from "the store is
  failing". There is no type for it, and `wyrd-core`'s readers `?` every read error. So when a store
  starts refusing oversized values (#674, the last sibling of this split), one bad row would stop
  gateway startup, the lease sweep and every pass that resolves a segmented object. Today each of
  those contains and names such a row.
- **Success criterion:** `crates/core/tests/oversized_value_readers.rs` passes on **two** stores: a
  test-local wrapper over `RedbMetadataStore::in_memory()` that refuses values over 100,000 bytes
  with the new typed error (Design §1), and plain in-memory redb. On both, for a value of 100,001
  bytes that does not decode:
  (a) an oversized `inode:<id>` with the highest id still sets the recovered floor to that id and is
  named, with healthy rows on both sides of it handled;
  (b) `sweep_expired_leases` lists an oversized `pending:` row as skipped and still reclaims the
  expired leases on both sides of it;
  (c) an oversized `seg:` row under a live root is `ChunkMapError::SegmentValueOverCeiling`, from a
  resolve and from `repoint_chunk`; under a root that has moved on, the resolve restarts;
  (d) an oversized root met on a re-read is `ChunkMapError::RootRecordUndecodable`.
  `cargo xtask ci` is green.
- **Falsifiability:** the wrapper store produces the red: with the new type present and the reader
  edits removed, the `?` lets the typed error escape and (a)-(d) fail on the wrapper legs. The
  plain-redb legs are green on `origin/main` by design. They pin today's behaviour and become the
  live path when the sibling that makes redb refuse lands.
- **Verification posture:** net-new type. The test must name it, so C4-verify's red leg cannot
  compile and scores UNVERIFIABLE. That is expected here, not a defect. Do captures the red by hand:
  apply only the `wyrd-traits` and constant changes plus the test, run it, and paste the failing
  output into `build-notes.md`.
- **Production reach:** no shipped store raises the error yet; only the test wrapper does. The
  sibling that adds the contract clause wires in every store. Production behaviour is unchanged by
  this child.
- **Invariant to restore:** a fault confined to one stored row is attributed to that row and never
  stops the work on healthy rows (`docs/principles.md` §5 C-1; ADR-0045 decision 3), over every
  reader in `wyrd-core`, including when the store itself reports the fault.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** `n/a` on a shipped store. On the wrapper store: seed `inode:1`, an oversized
  `inode:9` and `inode:3`, then call `metadata::high_water_marks`. It returns the store's error, not
  `9`.
- **Scope:** the typed error, the one ceiling constant, and `wyrd-core`'s handling of that error
  (Design §1-§4). / out of scope: any store raising it, the `MetadataStore` contract text and the
  conformance suite (sibling); any `wyrd-custodian` file (sibling); changing `get` / `scan` /
  `scan_page` return types; moving a reader between `scan` and `scan_page`; any write-side change.
- **External dependencies:** none
- **Test file:** `crates/core/tests/oversized_value_readers.rs` (NEW, the patch's only added
  `*/tests/*.rs`)
- **Difficulty:** medium
- **Do model:** opus
- **Citations expected:** path:line on the target branch for every change. Peer for the type:
  `ScanCapExceeded`, `crates/traits/src/lib.rs:288-324`.
- **Ordering note:** first of three. PR #1273 (issue 560) edits the buffered PUT paths in
  `crates/core/src/write.rs`; this child edits only `sweep_expired_leases` there, so no conflict is
  declared.
- **Disposition hint:** new-feature

## Design

**§1. The type and the constant, in `wyrd-traits`.** A public constant of 100,000 bytes. Exactly the
ceiling is admissible; one byte over is not. `wyrd_core::metadata::MAX_VALUE_BYTES`
(`crates/core/src/metadata.rs:510`) becomes that constant, so the two cannot drift.

The typed error is defined once and is downcastable, like `ScanCapExceeded`. It carries:

- every oversized key the read met, as full key bytes in key order, each with its value's length,
  and the ceiling;
- for `scan` and `scan_page`, every admissible row of the same read, in key order. These are the
  rows the read would have returned had the oversized keys been absent;
- for `scan_page`, the page's `next`. An oversized row **counts as a row of the page**: it uses a
  slot of `limit`, and `next` is what the page would have carried had the value been small. If it
  did not count, a short page would wrongly say the prefix was exhausted.

`Display` names the first oversized key, rendered injectively (as `escape_ascii` does in
`paging.rs:36-42`), and how many there were. The oversized value itself is never carried.

**§2. The rule for readers.** An oversized row takes the branch an undecodable value under the same
key takes today. Every admissible row of the read is handled as before. A reader that stops on both
keeps stopping.

**§3. The readers found at Plan.**

- `checked_page` (`crates/core/src/metadata/paging.rs:26-45`) passes the store's error straight up.
  It must hand oversized keys to its caller in their place in the walk, and hold the page contract
  over the **merged** key sequence. Logging and skipping is not enough: the caller needs the key.
- `high_water_marks` (`ops.rs:791-850`) reads the key "first and unconditionally" into the floor. An
  oversized row must still raise it, then be attributed as an undecodable record is.
- `sweep_expired_leases` (`write.rs:752-784`): into `skipped`. The reclaim of the others still
  commits.
- `read_group_range` (`resolve.rs:244-296`): an oversized `seg:` row becomes the `GroupRange::Anomaly`
  that `:277` already builds, with the length from the error. The checks on key grammar, group and
  claim that run before it keep their order. `retired_or` still decides retired or corrupt.
- `repoint_chunk` (`resolve.rs:1155-1169`): the same fault from the `get`.
- Root re-reads by id (`resolve.rs:140`, `:624`): `RootRecordUndecodable`, through the
  same arm a decode failure takes. GC contains an object only if the resolver answers a
  `ChunkMapError` (`crates/custodian/src/gc.rs:1431`), so an untranslated error ends the pass.
- Named reads (`resolve.rs:749-767` and the error arm after `:914`) report a fault in a record only
  once one commit shows the name still binds that record's exact bytes. A refused read has no bytes,
  so that check cannot be made. The architecture settles this case: "a check that cannot be made
  reports its own failure, never the error it could not confirm" (`06-runtime-view.md:31`). Default:
  if the name's dirent has changed, restart or answer `Moved` as today; otherwise return the store's
  typed error unchanged, never `RootRecordUndecodable`.

**§4. Architecture document.** `docs/design/architecture/06-runtime-view.md:31` describes the
resolver and the named reads. Say there how both answer for a value the store refuses. `AGENTS.md`
("Docs currency") requires it in the same PR.

**§5. Audit.** `build-notes.md` lists every `get`, `scan` and `scan_page` caller in
`crates/core/src` and `crates/server/src` that does anything with an unreadable value other than
`?`, and how it now handles the error. Include `staged_publication.rs:1131`,
`multipart/complete.rs:1253` and the `Stop::Record` / `Stop::Store` split in `multipart/`: where a
stop would now be reported as a store fault instead of a damaged record, say so. A reader that fits
no rule is a NEEDS-HUMAN item there, never a silent choice.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.
