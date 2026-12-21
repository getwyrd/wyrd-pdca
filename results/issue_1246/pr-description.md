# core,server: serve a resolved id only while its name binds it

## Summary
**User impact:** After a file is deleted, its internal number can be given to a
different file. A download or a size/type lookup of the deleted file's name that
was already under way could then return the other file's contents, size and
version tag. That leaks one object's data under another name. An upload to the
old name could also silently overwrite the other file.

This PR makes a name serve, or overwrite, only the object it was bound to when
it was read. If the name has moved on, the request answers "no such object" or a
retryable conflict.

The report is tracker issue #1246. No link is formed because no issue URL
pattern is configured.

## What to look at
There is now one lookup in core that turns a name into the object it serves.
Every GET, ranged GET, streamed GET and HEAD goes through it. The upload path
now ties its commit to the name as well.

To try it: the new test file creates container `bkt` and writes `bkt/a`. It then
pauses a read of `bkt/a` at the exact point where the number is looked up,
deletes `bkt/a`, and writes `bkt/x` under the same number. On `main` the read
answers with `bkt/x`'s data. With this change it does not.

Run `cargo test -p wyrd-server --test name_binding_across_id_reuse`.

## Root cause
A name is resolved to an inode id in one read and the id is used in later reads
with nothing checking that the name still binds it. The flat overwrite commits
requiring only the record's bytes, not the dirent (`crates/server/src/lib.rs:368-374`
on `main`). The reads (`read::read_path`, `read::committed_inode`) serve whatever
record the id holds. The resolver's restart after a mid-resolve retirement
re-reads by inode key alone (`crates/core/src/metadata/resolve.rs:605-640`).

## Fix
- `resolve_named_chunk_map` and `resolve_named_record` (new, in
  `crates/core/src/metadata/resolve.rs`) read the dirent, then the root, then
  confirm the name still binds that root. A moved binding or a retired
  generation restarts from the name, not the id. A binding that will not settle
  ends with a typed `NameBindingUnstable` error after four attempts.
- A root that names no chunk (an empty object) can repeat byte for byte, so it
  is confirmed by one precondition-only commit (`NamePin::binds`) instead of
  two reads.
- Errors about the record at the id (decode, segment, retirement, absent record)
  are reported under the key only once that atomic check shows the key bound
  the record. If the check itself fails, its own error is returned.
- `commit_named_overwrite` carries the name's dirent in the same batch, the way
  the staged supersede flip does (`crates/core/src/staged_publication.rs:1062-1064`).
- `read_path`, the gateway's GET, ranged GET, streamed GET and HEAD use the new
  lookup. `committed_inode` is removed. The streamed path still moves a flat
  chunk list rather than copying it (#686).
- The ListObjects site is marked `// deferred: #1244`. The custodian's
  inode-keyed resolves are unchanged on purpose.
- Docs: `docs/design/architecture/06-runtime-view.md` and `14-threat-model.md`
  describe the guarantee and its limits.

Known limits, tracked separately:
- #1260: confirming a name's binding costs a commit for empty objects, and
  overwrite churn can surface as errors.
- #1261: smaller leftovers (reader retries under collision, one error message,
  how the simulation proves the empty-object case, a mutation run).
- #1262: DELETE and CompleteMultipartUpload can still report an error about a
  re-issued id's record. Their commits pin the dirent, so neither can write
  over another object.

## Verification
- **Claim:** a read or overwrite of a name never acts on another name's object,
  on every path including the resolver restart.
- **Checked:** `crates/server/src/lib.rs:368-374`, `:471`, `:647`, `:743`, `:855`
  on `main`. These are the call sites that read by id after resolving a name,
  and all now use the named lookup.
- **Checked:** `crates/core/src/metadata/resolve.rs:605-640` on `main`. This
  restart re-read by id alone, and the named lookup restarts from the name
  instead.
- **Checked:** `crates/core/src/staged_publication.rs:1062-1064` on `main`. The
  model for pinning the dirent with the record.
- **Test:** `crates/server/tests/name_binding_across_id_reuse.rs` (39 tests).
  They cover flat overwrite, whole, streamed and ranged GET, HEAD, a segmented
  restart with a control, an id re-issued twice in one lookup (including after
  the second record read), a binding that never settles, empty objects,
  errors about the other object, and a binding check that fails. With the
  production code reverted to the base, 33 fail and 6 pass; the 6 are the
  controls. With the fix, all 39 pass.
- **Test:** `crates/dst/tests/concurrency.rs` races named reads and overwrites
  against a churner that re-issues the id, over simulated TiKV and FDB models.
  A by-id twin of the same race does reach the other object, so a zero on the
  named side is not a run that never got going.
- **Test:** `crates/core/src/metadata/named_resolution.rs` checks that the
  named lookup moves a flat chunk list instead of copying it.
- **Gate:** `cargo xtask ci` passed on the tree before a final comment-only
  edit. `cargo fmt`, `clippy` and `typos` were re-run after it.

Fixes #1246
