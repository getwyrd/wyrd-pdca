# Build notes — #1245 cli: chunk ids leave the inode (iteration 4)

Base: getwyrd/wyrd `origin/main` @ `41ef9cf12734018c5144e8cab2eaa8813e52ebb4`.
Line numbers below are on that base unless marked "patched".

## What changed this round

Only leg C of the test changed. Production code, docs and every other test hunk are byte-for-byte
round 3's (`iteration-v3/patch.diff`). `diff` of the two patches shows only the leg-C lines and the
new file's blob hash and hunk length.

Round 3's finding: leg C gave the deleted inode id to a **different key** (`c`). So a minter that
hashes `(inode_id, key)` still passed every leg, even though it derives chunk ids from the inode and
re-mints a deleted object's ids when the same key is put again.

The fix goes one step past the reviewer's suggestion (`"c"` → `"a"`). Leg C's second write now
repeats `a`'s write exactly: the same inode id, the same key `a`, and the same bytes `A`
(`crates/server/tests/cli_chunk_ids_leave_the_inode.rs:95-109`, patched). The comment at `:102`
says why. With every input equal, any minter that is a function of the write (id, key, bytes, chunk
size, durability) mints the same ids twice, and the `shared.is_empty()` assert at `:108` goes red.
Only a minter with fresh state passes, and `ChunkIds` is one (a random epoch per minter,
`lib.rs:501-506`, `:525-526`).

Why also the bytes: with the reviewer's exact fix (key `a`, bytes `C`), a minter that hashes
`(inode_id, key, data)` still passes all five legs. I ran it (table below). That minter is still
inode-derived, and it hits the common real case: delete a file, upload the same file again, and GC
reclaims the new copy's fragments. Using `a`'s own bytes closes that gap, and it lets
`let (a, c) = (payload(1), payload(3));` become `let a = payload(1);`, which saves 19 bytes.

The brief's labels stay: the second write is still "`c`" in the comment and in the assert messages
(`:105`, `:108`). The brief's (C) asks that "`c` commits, and none of `c`'s chunk ids equals any of
`a`'s". Both are asserted (`:104`, `:108`). `:105` asserts the fixture really handed `c` the deleted
id. The readback at `:109` can no longer tell the old object from the new one by content, but that
is not its job: `:108` already proves the record at `a_id` is a new one with new chunk ids, and
`:109` proves those new fragments read back.

## Mutant evidence for leg C

Each row is a scratch bundle run through the project's gate, `engine/scripts/run-verify.sh`.
The mutants replace both call sites (`put_get.rs:108`, `store.rs:375`, patched) with
`epoch = DefaultHasher(<inputs>) | 1 << 63` over a sequence from 0, and add
`#[allow(dead_code)]` to `ChunkIds::minter` (the runner builds with `-D warnings`).

| Production minter | Leg C's second write | Result with that production |
|---|---|---|
| shipped fix, `ChunkIds::new().minter()` | key `a`, bytes `A` (shipped) | 5 passed. With the fix reverted, 5 failed. Gate: `PASS — red without the fix, green with it (5 test(s) ran red)` |
| `hash(inode_id, key)` (the reviewer's) | key `c`, bytes `C` (round 3) | 5 passed. Gate said PASS: the hole the reviewer found |
| `hash(inode_id, key)` | key `a`, bytes `A` (shipped) | 4 passed, leg C failed: `c re-minted a's chunk ids [80903a464d365419…00, …01, …02]`, the ids the reviewer reported |
| `hash(inode_id, key, data)` | key `a`, bytes `C` (the reviewer's exact fix) | 5 passed. Gate said PASS: the gap this round also closes |
| `hash(inode_id, key, data)` | key `a`, bytes `A` (shipped) | 4 passed, leg C failed: `c re-minted a's chunk ids [eb57e4e91b8cb9ce…00, …01, …02]` |

What the suite still cannot catch: a minter that mixes the inode id with something that changes on
every write (a clock, a process counter, OS randomness). Such a minter does not re-mint, so the
hazard the brief names cannot happen, and no black-box test can see the inode inside it. Pinning
that would mean asserting on the minter's internals, which `ChunkIds` being crate-private rules
out for an integration test. I judged that out of reach and not worth a seam.

## Result

- `patch.diff`: **24,984 bytes**, 11 files, 249 insertions and 67 deletions. The budget is "under
  25 KB". Earlier rounds: 37,999, 31,648, 24,912. This round adds 72 bytes: leg C's new comment
  line (91 bytes in the diff) less the 19 the shorter `let` saves. A first draft (the reviewer's
  exact fix plus a longer comment) came to 25,007 and was trimmed.
- Test: `crates/server/tests/cli_chunk_ids_leave_the_inode.rs` (new, 218 lines, five tests).
- Red→green through the project's runner, `engine/scripts/run-verify.sh`, with
  `PDCA_BUNDLE` set to this bundle, `PDCA_LANE=b1245`, `WYRD_VERIFY_BASE=origin/main` (it is
  `41ef9cf`), and `WYRD_VERIFY` pointed into `$PDCA_SCRATCH`, so it could not collide with a
  Check lane:
  - GREEN with the fix: `running 5 tests` → `5 passed; 0 failed`.
  - RED with production reverted and the test kept: **5 failed of 5**. Every failure is an
    assertion, not a build error, so the test uses only API that is public on the base:
    - (A) and (B): `` `a` read Ok(Some(3000)) (length), not its own bytes ``. `a` reads 3000 bytes,
      and they are B's.
    - (C): `c re-minted a's chunk ids [10000000000000000, 10000000000000001, 10000000000000002]`.
      In hex these are `(1 << 64) | seq`: inode 1's ids, minted again.
    - (D): `` `w1` read Ok(Some(3000)) (length), not its own bytes ``. W1 commits (that assert
      passes on the base too), but its fragments now hold W2's bytes.
    - (L): `` `a` read Ok(Some(3000)) (length), not its own bytes `` on the local-disk path.
  - Verdict: `run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran red).`
- Diff coverage: not re-run. Production lines are identical to round 3, which scored 100.0% (5 of 5
  instrumentable changed lines) through `engine/scripts/run-diff-cov.sh`. Only test lines changed.
- Commit-readiness, all on the patched worktree:
  - `cargo fmt --all -- --check`: clean
  - `cargo clippy -p wyrd-server --all-targets -- -D warnings`: clean
  - `git diff --check`: clean
  - `typos` (the brief's external dependency, installed) over every changed file: clean
  - The target's pre-commit hooks are a secret guard only (`.pre-commit-config.yaml`: a
    machine-local-file block and gitleaks). The patch touches no such file, and
    `gitleaks stdin` over `patch.diff` reports `no leaks found`.
- `git grep chunk_id_minter`: empty. `git grep -i 'inode-derived\|inode << 64\|inode_id << 64' --
  crates docs`: empty.

## The change, by file (unchanged since round 3)

Production:

- `crates/server/src/cli/put_get.rs:108`: `chunk_id_minter(inode_id)` →
  `crate::ChunkIds::new().minter()`. This is the local-disk `put` (`local_store_put`, `:99`).
- `crates/server/src/cli/store.rs:396`: the same change for `cluster_store_put` (`:387`). Patched
  line: `:375`.
- `crates/server/src/cli/store.rs:299-308`: deleted `chunk_id_minter`.
- `crates/server/src/cli.rs:36-38`: dropped the `ChunkId` import, which is now unused. rustfmt then
  joins the `use` onto one line.
- `crates/server/src/lib.rs:512` (patched `:515-518`): new `ChunkIds::minter(self) -> impl
  FnMut() -> ChunkId`, which returns `move || self.mint()`. It is crate-private.
- `.cargo/mutants.toml:31-34`: removed the `chunk_id_minter` equivalent-mutant exclusion. Its
  target no longer exists.

Each CLI write gets its own `ChunkIds`, so its own random epoch (`lib.rs:501-506`, `:525-526`).
The inode id plays no part in any chunk id. This mirrors the gateway's peer callsite:
`|| self.mint_chunk_id()` at `lib.rs:608`, which goes to `self.chunk_ids.mint()` at `:476`. All
production minting now goes through `ChunkIds`: gateway put (`lib.rs:299`, `:608`), multipart
(`multipart.rs:1352`), and both CLI puts.

Docs corrected (the brief's list plus the one round 1's review added):

- `lib.rs:480`: the `ChunkIds` doc says it is the gateway's minter and, one per write, the minter of
  both CLI `put` paths. `:484`: "never repeats within a process" → "within a minter". `:488`:
  dropped "and of the cluster path's `(inode << 64) | seq` ids".
- `lib.rs:515`: "per-gateway" → "per-minter". `:522`: dropped the cluster-path clause.
- `crates/core/src/metadata/ops.rs:686-688`: the `chunk_id_minter` sentence becomes "The CLI
  `put` paths never needed it either: they mint through that same `ChunkIds` (#1245)."
- `crates/core/src/metadata/segmented_shape_invariants.rs:745`: keeps the #487 history and says
  `ChunkIds` replaced the inode-derived minter in #1245.
- `store.rs:163-171`: the "Two facts bound it" passage named `chunk_id_minter` and is now false.
  Replaced with "every write path mints those from a random epoch, never the inode".
  `store.rs:175-179`: dropped the clause that said a re-issued id's orphan check "belongs to the
  minter that derives chunk ids from the inode".
- `store.rs:319-320`: the module comment now says `alloc_inode` + `crate::ChunkIds`.
- `store.rs:382-384`: the `cluster_store_put` doc says chunk ids come from a random epoch, and
  "Persisting the ids" becomes "Persisting the inode ids".
- `crates/server/tests/gateway_cluster.rs:22`: "inode-derived chunk ids" → "random-epoch chunk
  ids, ADR-0019".

Tests:

- `crates/server/src/cli/tests.rs:459-472`: deleted `chunk_id_minter_packs_inode_in_the_high_bits`.
- `crates/server/tests/s3_bucket_delete.rs:902-913`: the `Writer::LocalPut` mirror of
  `local_store_put` minted `(u128::from(inode_id) << 64) | seq`. It now mints from a random epoch
  with the top bit set, as `ChunkIds` does, and its comment cites `put_get.rs:99-128`.
- New `crates/server/tests/cli_chunk_ids_leave_the_inode.rs`.

STOP rule: no new persisted key or record kind, and the write phases are not reordered
(`write.rs:401-402` is untouched). The invariant needed neither.

## The test, leg by leg

Every leg runs over redb on disk (`open_cluster_meta`) and `FsChunkStore` in a tempdir. Every
object is 3000 bytes in 1 KiB chunks with RS(2,1): three chunks, three fragments each.

- **(A)** and **(B)**, shared body `reused_live_id_leaves_a_intact(stale)` (`:72-80`): put `a`,
  then delete `meta:next_inode` (A) or set it to `a`'s id (B). Put `b` without asserting its
  outcome, as the brief says: it is `Conflict` on this base, and #1247 makes it commit. Then
  `cluster_store_get a` must equal `A` byte for byte.
- **(C)** (`:93-110`): put `a`, record its chunk ids from the inode record, `unlink` it (asserted
  `Committed`), set the counter to `a`'s id, then put `c`, which is `a`'s write again: key `a`,
  bytes `A`. Assert `c` is `Committed`, `a`'s dirent names `a`'s old id (proves the fixture reused
  the id), `c`'s chunk ids ∩ `a`'s = ∅, and `c` reads back.
- **(D)** (`:112-195`): the `Gated` `MetadataStore` wrapper holds a commit whose `WriteBatch::puts`
  contain `dirent_key(ROOT, <key>)`, so it finds the create by content, not position. It reads the
  inode id from the batch's `inode:` key, signals "reached", and waits for release, bounded by a
  30 s `timeout`. W1 is held; the counter is set to its id; W2 is held and asserted to have W1's
  id; W1 is released (assert `Committed`), then W2 (assert `Conflict`). Then `get w1` = `P`, no
  `w2` dirent, and a scan of `dirent:0/` shows only `w1` bound to the id. Both holds are asserted
  reached (`held()` panics on timeout). A both-`Conflict` outcome fails the W1 assert. The keys
  differ here because the brief fixes them (`w1`, `w2`) and W2 must lose on the inode.
- **(L)** (`:197-218`): the local-disk path, driven from argv through `wyrd_server::cli::run`
  (`put <file> --key … --data-dir … --chunk-size 1024 --durability rs(2,1) --metadata-backend
  redb`), which runs `cmd_put` (`put_get.rs:37`) → `local_store_put` (`put_get.rs:99`). It is (A)
  on that path.

### Where (L) lives: a deliberate deviation from the brief (unchanged since round 2)

The brief says the `local_store_put` leg is "a unit test that can see it", in `put_get.rs` or in
`cli/tests.rs` with `pub(super)`, because `local_store_put` is private. I kept it in the
integration file and drive it through `cli::run`, which is public on the base:

1. It runs the real production path (argv → `cmd_put` → `local_store_put`), not a call into a
   widened private function. Round 2's adversary kept inode-derived ids in `local_store_put` only,
   and only leg L went red (`iteration-v2/check-advisory-adversary.md:8`).
2. `run-verify.sh` gives a co-located unit test a green-only check (its header says so), and
   `run-diff-cov.sh` runs only the added test target. As a unit test, the local path would get no
   red→green proof, and `put_get.rs:108` would score as a coverage miss.
3. `local_store_put` keeps its visibility, so `put_get.rs` changes by one line.

The deleted minter test's job (pin how the local path mints) is now done by leg L, red→green.

## Earlier carry-forwards (rounds 1–3), status

- Round 1: `s3_bucket_delete` mirror and `gateway_cluster.rs` doc: fixed since round 2/3, kept.
- Rounds 1–2, size: 24,984 bytes now, under 25,000.
- Round 2, C4 diff coverage: round 3 scored 100% (5 of 5). Round 2's two misses came from a scorer
  bug in `engine/scripts/run-diff-cov.sh` `_score` (an `index()` of 0 matching when the lcov
  `SF:` path and the changed file have the same length). That is a harness bug for
  eduralph/pdca-harness; I have not filed it.
- Round 3, leg C: addressed above.

Out of scope and not touched: the threat-model update round 1's security review asked for
(`docs/design/architecture/14-threat-model.md`), which the brief excludes; the allocator (#1247),
name binding (#1246) and recovery paging (#1248). No docs-currency trigger: no port, API
operation, RPC, CLI flag or persisted field changes.

## Self-refutation

- **(a) Genuine red? Yes.** `run-verify.sh` reverts the production change, keeps the test, and
  runs it: 5 of 5 fail on assertions (messages above), and 5 of 5 pass with the fix. Leg C also
  goes red on the two deterministic mutants in the table, which round 3's leg C did not.
- **(b) Production path? Yes.** The legs call the public `cluster_store_put`, `cluster_store_get`
  and `cli::run` over the real `RedbMetadataStore` on disk and the real `FsChunkStore` in a
  tempdir. `Gated` only forwards to the real redb store and delays one commit; it changes no
  answer.
- **(c) Fixture includes the fault? Yes.** Each leg asserts the fault really happened: (A)/(B) the
  counter is really deleted or rewound (`set_counter` asserts `Committed`); (C) the re-put is
  asserted to hold `a`'s deleted id, and now repeats `a`'s key and bytes too; (D) W2 is asserted
  to hold W1's id while W1 is held between fragments and commit, and both holds are asserted
  reached; (L) deletes the real counter the CLI reads.

## Scratch

All throwaway work is under `$PDCA_SCRATCH` (`/var/tmp/pdca/wyrd-pdca-9c587031/issue_1245`):
the verify worktree `pdca-builder-1245-verify`, the mutant bundles `pdca-builder-1245-mut-*` and
`pdca-builder-1245-mutant-*`, their logs, the string-swap helper `pdca-builder-1245-tools/`, and
saved copies of the test variants and `lib.rs`. The runner also registered a git worktree and the
branch `pdca-verify-lb1245` in the wyrd repo. I left all of these for the harness to reclaim, per
the filesystem rules. The cycle worktree holds exactly the shipped patch (`git diff` = `patch.diff`).
