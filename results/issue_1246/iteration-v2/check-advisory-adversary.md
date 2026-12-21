# Adversarial review — issue #1246 (name resolution holds its binding), round 2

I re-ran the proof myself in a scratch copy of `$PDCA_TARGET`: `cargo test -p wyrd-server --test name_binding_across_id_reuse` passes 23/23. Then I swapped in two weaker binding checks to see whether the tests catch them:

- **Mutation M1:** empty-object roots confirmed by two separate reads instead of the one commit. Result: the 3 (G) tests fail.
- **Mutation M2:** the lookup checks only that the dirent bytes are unchanged, for every root. Result: 8 tests fail ((E), (F), (G)).

So the main read-side tests do discriminate, and the core lookup held up against every interleaving I tried (list at the end). The findings below are about the edges around it.

- NEEDS-HUMAN [impl] — **The #686 "move, not copy" guard on the named path tests a copy of production code, not production code.** `crates/core/src/metadata/named_resolution.rs:52-56` calls `resolve_named` with its own closure. That closure mirrors the one at `crates/core/src/metadata/resolve.rs:821`. The test records buffer pointers *inside* that closure, so it only sees the record after `resolve_named` hands it over. I verified this: changing `serve(record, root_key.clone())` to `serve(record.clone(), root_key.clone())` at `resolve.rs:853` adds a full deep copy of the chunk list to every streamed GET, and `the_named_lookup_moves_a_flat_chunk_list_out_of_the_record_it_decoded` still passes. A `.clone()` added inside `resolve_named_chunk_map`'s own closure (`resolve.rs:821`) is also invisible, because the test never calls `resolve_named_chunk_map`. Fix: give the test an observation point at the decode inside `resolve_named` (a `cfg(test)` hook on the decoded record), and route the test through `resolve_named_chunk_map`, or through a named fn that both production and the test call.

- NEEDS-HUMAN [impl] — **The PUT still decides two of its outcomes by comparing dirent bytes alone, the check brief (E) rejects** (this backs up the gating T4 finding). At `crates/server/src/lib.rs:390-392`, the "no record" and "record will not decode" arms ask `name.holds`, which re-reads only the dirent.
  - Concrete case: the PUT reads `bkt/a → N`. `bkt/a` is unlinked, so `read_inode` at `:373` returns `Ok(None)`. Then a new `bkt/a` is written at N (`write_new_object`, exactly as the test fixture does). `holds` is now true, so the PUT answers `DanglingDirent` (500), although no entry ever dangled.
  - Same shape with an undecodable `bkt/x` record in between: the PUT answers with `bkt/x`'s decode error.
  - The (H′) test (`crates/server/tests/name_binding_across_id_reuse.rs:1372`, `:1398`) only unlinks, so it cannot see either case.
  - Fix: settle both arms with one commit that carries only preconditions, the way `NamePin::binds` does. For `Ok(None)`, require the dirent bytes as read plus `require_absent(inode_key(N))`. For the decode arm, read the raw bytes and use `binds(raw)`.

- NEEDS-HUMAN [impl] — **The threat-model row claims more than the code does.** `docs/design/architecture/14-threat-model.md:108` says an error or refusal about the record read is reported only while the name still binds it, and names only the object listing (#1244) as not covered. CompleteMultipartUpload is also a write by name, and it does not do this. Its `read_target` (`crates/core/src/multipart/complete.rs:1966-1990`) reads dirent → id → record and stops with `Stop::Target("the dirent names inode N, which has no record")`, or `Stop::Unretirable` about whatever N now holds, without re-checking the name. That stop then reaches the client (`complete.rs:1589-1591`, `:1771-1776`).
  - Concrete case: `bkt/a` is deleted and N re-issued to a segmented `bkt/x` that cannot be retired, between those two reads. CompleteMultipartUpload of `bkt/a` then fails with `bkt/x`'s refusal.
  - The overwrite itself is safe, because the flip pins the dirent (`staged_publication.rs:1063-1064`). Only the error attribution is wrong.
  - Fix: name multipart complete as not yet covered in the row, with a tracking issue, or apply the same re-check in `read_target`.

- NEEDS-HUMAN [human] — **GET and HEAD now write to the metadata store for every zero-byte object.** `resolve.rs:861-862` calls `NamePin::binds` (`resolve.rs:727`), which is a real commit.
  - On redb that is a serialized write transaction plus commit (`crates/metadata-redb/src/lib.rs:299`, `:323`).
  - On TiKV it is a pessimistic transaction that takes `get_for_update` locks on the object's dirent and root (`crates/metadata-tikv/src/lib.rs:1391`). A HEAD can therefore make a concurrent PUT or DELETE of that object lose with `Conflict` (409), and the reader can lose to the writer and use up its attempts. The commit can also end in `CommitUnknownResult`, which turns the GET into a 500.
  - S3 clients HEAD zero-byte `dir/` marker objects constantly, so this is likely a busy path, not a rare one.
  - The patch documents the cost. Whether a read that writes is acceptable is a design call, not a builder fix.

- NEEDS-HUMAN [human] — **Flat-object GET/HEAD can now fail when the same key is overwritten often.**
  - On the base, a flat GET served whatever committed generation its one root read found, so a concurrent overwrite could never fail it.
  - Now each attempt fails if the root changes between its read and the re-read (`resolve.rs:864`). After four failed attempts the lookup returns `NameBindingUnstable` (`resolve.rs:882`), which the S3 layer answers as 500 InternalError (default arm, `crates/gateway-s3/src/error.rs:333-337`).
  - Concrete case: a hot key whose concurrent writers land an overwrite in each of four back-to-back windows of about two metadata round trips. The GET or HEAD returns 500 where the base returned 200.
  - Decision 7(h) says an overwrite met mid-resolve is *served*. The DST run counts `unstable` (`crates/dst/tests/concurrency.rs:344`, `:615`) but never bounds it.
  - Avoiding this probably needs a persisted per-object id, which the STOP rule forbids. So this is a human call: accept it, or change the budget or the status code (503 SlowDown).

- **A gate summary is wrong (harness counting, not a patch defect).** The C4-verify row in `check-gates.json` says "23 test(s) ran red", but `gate-logs/C4-verify.log` shows 20 failed and 3 passed on the base. The 3 that pass are the controls (D′ streamed, D′ ranged, G′), which are meant to pass on the base. The proof is still valid; the count is just inflated.

**Attacks I tried that did not break the fix:**

- Id re-issued twice so the dirent reads back byte-equal (mutation M2 is caught).
- An empty object written back byte for byte (mutation M1 is caught).
- A segmented restart after a delete, and after an overwrite (D/D′): the restart goes through the name, and a deleted root answers not-found.
- An error about another object on the read path: re-checked atomically before it is reported.
- Whether a non-empty root's bytes can come back at the same id: every production writer uses the coordination-free minter (`crates/server/src/lib.rs:298`, `cli/store.rs:375`, `cli/put_get.rs:108`), and segment groups get a random nonce. I found no online writer that restores a deleted non-empty root's exact bytes.
- Whether a commit with only preconditions is checked atomically on every backend: redb checks them in one write transaction, FDB with non-snapshot reads at one read version, TiKV with locking reads.
- The ListObjects deferral marker is present (`crates/server/src/lib.rs:1161`).

<!-- pdca:leaf-complete -->
