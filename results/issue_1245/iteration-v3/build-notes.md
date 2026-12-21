# Build notes — #1245 cli: chunk ids leave the inode (iteration 3)

Base: getwyrd/wyrd `origin/main` @ `41ef9cf12734018c5144e8cab2eaa8813e52ebb4`.
Line numbers below are on that base unless marked "patched".

## Result

- `patch.diff`: **24,912 bytes**, 11 files. The budget is "under 25 KB". Round 1 was 37,999 bytes
  and round 2 was 31,648.
- Test: `crates/server/tests/cli_chunk_ids_leave_the_inode.rs` (new, 217 lines, five tests).
- Red→green through the project's runner, `engine/scripts/run-verify.sh`. I ran it with
  `PDCA_BUNDLE` set to this bundle, `PDCA_LANE=b1245`, and `WYRD_VERIFY` pointed into
  `$PDCA_SCRATCH`, so it could not collide with a Check lane:
  - GREEN with the fix: `running 5 tests` → `5 passed; 0 failed`.
  - RED with production reverted and the test kept: `5 failed` (5 of 5). Every failure is an
    assertion. None is a build error, so the test uses only API that is public on the base.
    - (A) and (B): `` `a` read Ok(Some(3000)) (length), not its own bytes ``. `a` reads back 3000
      bytes, and they are B's.
    - (C): `c re-minted a's chunk ids [10000000000000000, 10000000000000001, 10000000000000002]`.
      In hex these are `(1 << 64) | seq`: inode 1's ids, minted again.
    - (D): `` `w1` read Ok(Some(3000)) (length), not its own bytes ``. W1 commits (that assert
      passes on the base too), but its fragments now hold W2's bytes.
    - (L): `` `a` read Ok(Some(3000)) (length), not its own bytes `` on the local-disk path.
  - Verdict: `run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran red).`
- Diff coverage, run the same way through `engine/scripts/run-diff-cov.sh` (`WYRD_COV` in
  scratch): **PASS, 100.0%, 5 of 5 instrumentable changed lines executed**. The other 21 changed
  lines are docs and `use` lines, so they are unscored.
- `cargo fmt --all -- --check`: clean. `cargo clippy -p wyrd-server -p wyrd-core --all-targets --
  -D warnings`: clean. `git diff --check`: clean. `typos` (the brief's external dependency, and it
  is installed) over every changed file: clean.
- `git grep chunk_id_minter`: empty. `git grep -i 'inode-derived\|inode << 64\|inode_id << 64'`:
  empty.

## The change, by file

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

Each CLI write gets its own `ChunkIds`, which means its own random epoch (`lib.rs:501-506`,
`:525-526`). The inode id now plays no part in any chunk id. This mirrors the gateway's peer
callsite: `|| self.mint_chunk_id()` at `lib.rs:608`, which goes to `self.chunk_ids.mint()` at
`:476`. All production minting now goes through `ChunkIds`:

- gateway put: `lib.rs:299`, `:608`
- multipart: `multipart.rs:1352`
- both CLI puts

I checked this with `git grep` over `crates/*/src`.

Docs corrected (the brief's list plus the two the round-1 review added):

- `lib.rs:480`: the `ChunkIds` doc now says it is the gateway's minter and, one per write, the
  minter of both CLI `put` paths. `:484`: "never repeats within a process" → "within a minter".
  Round 2's adversary noted the old wording is only true for one minter per process. `:488`:
  dropped "and of the cluster path's `(inode << 64) | seq` ids".
- `lib.rs:515`: "per-gateway" → "per-minter". `:522`: dropped the cluster-path clause.
- `crates/core/src/metadata/ops.rs:686-688`: the `chunk_id_minter` sentence becomes "The CLI
  `put` paths never needed it either: they mint through that same `ChunkIds` (#1245)."
- `crates/core/src/metadata/segmented_shape_invariants.rs:745`: one line. It keeps the #487
  history and says `ChunkIds` replaced the inode-derived minter in #1245.
- `store.rs:163-171`: the "Two facts bound it" passage named `chunk_id_minter` and is now false.
  Replaced with "every write path mints those from a random epoch, never the inode".
  `store.rs:175-179`: dropped the clause that said a re-issued id's orphan check "belongs to the
  minter that derives chunk ids from the inode".
- `store.rs:319-320`: the module comment now says `alloc_inode` + `crate::ChunkIds`.
- `store.rs:382-384`: the `cluster_store_put` doc now says chunk ids come from a random epoch, and
  "Persisting the ids" becomes "Persisting the inode ids" (round 2's adversary wording note).
- `crates/server/tests/gateway_cluster.rs:22`: "inode-derived chunk ids" → "random-epoch chunk
  ids, ADR-0019" (round-1 review finding).

Tests:

- `crates/server/src/cli/tests.rs:459-472`: deleted `chunk_id_minter_packs_inode_in_the_high_bits`.
- `crates/server/tests/s3_bucket_delete.rs:902-913`: the `Writer::LocalPut` mirror of
  `local_store_put` minted `(u128::from(inode_id) << 64) | seq` (round-1 Test fidelity finding).
  It now mints from a random epoch with the top bit set, as `ChunkIds` does. The comment now
  cites `put_get.rs:99-128`, which is `local_store_put` from its signature to the end of the
  `write_new_object` call. The old cite was `:99-120`.
- New `crates/server/tests/cli_chunk_ids_leave_the_inode.rs`, described below.

STOP rule: no new persisted key or record kind, and the write phases are not reordered
(`write.rs:401-402` is untouched). The invariant needed neither.

## The test, leg by leg

Every leg runs over redb on disk (`open_cluster_meta`) and `FsChunkStore` in a tempdir. Every
object is 3000 bytes in 1 KiB chunks with RS(2,1): three chunks, three fragments each.

- **(A)** and **(B)**, shared body `reused_live_id_leaves_a_intact(stale)`: put `a`, then delete
  `meta:next_inode` (A) or set it to `a`'s id (B). Put `b` without asserting its outcome, as the
  brief says: it is `Conflict` on this base, and #1247 makes it commit. Then `cluster_store_get a`
  must equal `A` byte for byte.
- **(C)**: put `a`, record its chunk ids from the inode record, `unlink` it (asserted
  `Committed`), set the counter to `a`'s id, put `c`. Then assert:
  - `c` is `Committed`
  - `c`'s dirent names `a`'s old id, which proves the fixture really reused the id
  - `c`'s chunk ids ∩ `a`'s = ∅
  - `c` reads back
- **(D)**: the `Gated` `MetadataStore` wrapper holds a commit whose `WriteBatch::puts` contain
  `dirent_key(ROOT, <key>)`, so it finds the create by content, not position. It reads the inode
  id from the batch's `inode:` key, signals "reached", and waits for release, bounded by a 30 s
  `timeout`. The sequence:
  1. W1 is spawned and held, and we get its id.
  2. The counter is set to that id.
  3. W2 is spawned and held. We assert it was handed W1's id.
  4. W1 is released: assert `Committed`. Then W2 is released: assert `Conflict`.
  5. Assert `get w1` = `P`, no `w2` dirent, and a scan of `dirent:0/` shows only `w1` bound to
     the id.

  Both holds are asserted reached: `held()` panics on timeout. A both-`Conflict` outcome fails the
  W1 assert.
- **(L)**: the local-disk path, driven from argv through `wyrd_server::cli::run` with
  `put <file> --key … --data-dir … --chunk-size 1024 --durability rs(2,1)
  --metadata-backend redb`. That runs `cmd_put` (`put_get.rs:37`) → `local_store_put`
  (`put_get.rs:99`). It is (A) on that path. It is a plain `#[test]` because the CLI builds its
  own tokio runtime and opens redb per command, so the test opens the store only between commands.

### Where (L) lives: a deliberate deviation from the brief

The brief says the `local_store_put` leg is "a unit test that can see it", in `put_get.rs` or in
`cli/tests.rs` with `pub(super)`. The reason given is that `local_store_put` is private. I kept
it in the integration file and drive it through `cli::run`, which is public on the base, as round
2 did. Reasons:

1. It runs the real production path (argv → `cmd_put` → `local_store_put`), not a call into a
   widened private function. Round 2's adversary confirmed this. They kept inode-derived ids in
   `local_store_put` only, and only leg L went red (`iteration-v2/check-advisory-adversary.md:8`).
2. `run-verify.sh` gives a co-located unit test a green-only check (its header says so), and
   `run-diff-cov.sh` runs only the added test target for `wyrd-server`. That run uses
   `-p wyrd-server --test cli_chunk_ids_leave_the_inode`, so it does not run `--lib` tests. As a
   unit test, the local path would get no red→green proof, and `put_get.rs:108` would score as a
   MISS.
3. `local_store_put` keeps its visibility, so `put_get.rs` changes by one line.

The brief also says this leg "replaces the deleted minter test". The minter test is deleted, and
its job (pin how the local path mints) is now done by leg L, red→green.

## Carry-forward from rounds 1–2

**T2 Shape (size).** Down from 31,648 to 24,912 bytes, with no leg dropped:

| Change | Saving |
|---|---|
| s3_bucket_delete fidelity fix: mirror re-mints from a random epoch instead of exposing `local_store_put` | round 2 spent 4,564 (s3_bucket_delete.rs) + 1,138 (cli.rs: `ChunkId` import + `local_store_put` re-export) = 5,702; this round spends 1,346 + 751 (cli.rs: the `ChunkId` import only) = 2,097 |
| `ChunkIds::minter()` | each call site becomes one changed line with `next_id,` untouched, saving one hunk per file (~470 bytes each; this change, the leg-C trim and one shorter `store.rs` sentence together took the draft from 25,689 to 25,074 bytes). It also keeps `put_get.rs` line-neutral, so the three existing `put_get.rs:109` cites in `s3_bucket_delete.rs` (`:23`, `:137`, `:722`) stay correct without edits |
| Shorter doc rewrites | `store.rs` 5,406 → 5,137; `ops.rs` and `segmented_shape_invariants.rs` are one- and two-line edits |
| Test file | 11,745 → 9,667. Same five legs, shorter docs, asserts kept under rustfmt's 60-char argument width so they stay on one line |
| Dropped from leg C | the extra "orphan ledger names `a`'s chunk ids" check, which the brief does not ask for |

Rejected alternative: a two-`let` form at the call sites (`let chunk_ids = …; let next_id = ||
chunk_ids.mint();`). It shifts `put_get.rs` by one line, which makes those three cites stale. Fixing
them is three more hunks, about 1.3 KB.

Trade-off, stated plainly: the `s3_bucket_delete` `LocalPut` arm is still a mirror of
`local_store_put`, not a call to it. It now mints the way production does, which is the first
remedy round 1 offered ("a random-epoch closure, since `ChunkIds` is crate-private"). Round 2 took
the second remedy (make `local_store_put` `pub` and call it) at ~4.5 KB more. The mirror draws its
epoch from `std::hash::RandomState`, which is OS-seeded per thread and runs through SipHash, not
from `random_u64`. That is fine for a test that only needs ids independent of the inode. If the
human prefers the mirror gone, the round-2 version of that hunk is in `iteration-v2/patch.diff`
(`cli.rs:62` re-export + `put_get.rs:99` `pub` + `s3_bucket_delete.rs`).

**C4 diff coverage (round 2: 71.4%, 5 of 7).** Now 100% (5 of 5). Round 2's two "misses" were
false. They came from a scorer bug in the harness, not from the patch:

- `engine/scripts/run-diff-cov.sh` `_score` matches an lcov `SF:` path to a changed file with
  `index(sf, "/" f) == length(sf) - length(f)`.
- When `sf` does not contain `f`, `index` returns 0. If `sf` and `f` also have the same length,
  the right side is 0 too, and the file matches.
- `crates/core/src/metadata/segmented_shape_invariants.rs` is 54 characters. Five absolute `SF:`
  paths in round 2's `lcov.info` are also 54 characters long, for example
  `/home/eddie/wyrd/wyrd-cov/crates/core/src/placement.rs`. Their `DA:744,0` / `DA:745,0` records
  were charged to the doc comment.
- Minimal repro: an lcov holding only `SF:…/crates/core/src/placement.rs`, `DA:745,0` scores
  `MISS crates/core/src/metadata/segmented_shape_invariants.rs:745`.

This round the line is unscored, but only because the other files' `DA:745` happened to be
absent or hit. The bug can still bite any patch that touches a file whose repo-relative path has
the same length as some absolute `SF:` path. It is a harness bug, so it belongs upstream in
eduralph/pdca-harness. I have not filed it.

**Round-2 adversary wording notes**, which were not blocking: "never repeats within a process" is
now "within a minter" (`lib.rs:484`), and "Persisting the ids" is now "the inode ids"
(`store.rs:384`).

Out of scope and not touched: the threat-model update round 1's security review asked for
(`docs/design/architecture/14-threat-model.md`), which the brief excludes. Also the allocator
(#1247), name binding (#1246) and recovery paging (#1248). There is no docs-currency trigger: no
port, API operation, RPC, CLI flag or persisted field changes, and no living architecture doc
describes the CLI's chunk ids (`git grep` over `docs/`).

## Self-refutation

- **(a) Genuine red? Yes.** `run-verify.sh` reverts the production change, keeps the test, and
  runs it: 5 of 5 tests fail on assertions (messages above), and 5 of 5 pass with the fix. Each
  leg binds its own path:
  - (A)–(D) reach only `cluster_store_put` (`store.rs:387`).
  - (L) reaches only `local_store_put`, through `cli::run`.

  I did not separately run a one-path revert this round. Round 2's adversary did that with the
  same structure, and only the matching leg went red.
- **(b) Production path? Yes.** The legs call the public `cluster_store_put`,
  `cluster_store_get` and `cli::run`. The real `RedbMetadataStore` is on disk (`open_cluster_meta`)
  and the real `FsChunkStore` is in a tempdir. `Gated` only forwards to the real redb store and
  delays one commit. It changes no answer.
- **(c) Fixture includes the fault? Yes.** Each leg asserts the fault really happened:
  - (A)/(B): the counter is really deleted or rewound (`set_counter` asserts `Committed`), and on
    the base `a` really reads `B`'s bytes, as shown by the red messages.
  - (C): `c` is asserted to hold `a`'s deleted id.
  - (D): W2 is asserted to be handed W1's id while W1 is held between fragments and commit, and
    both holds are asserted reached.
  - (L): it deletes the real counter the CLI reads.

## Scratch

All throwaway work is under `$PDCA_SCRATCH`: the verify and coverage worktrees
(`pdca-builder-1245-verify`, `pdca-builder-1245-cov`), their logs, and the scorer repro
(`pdca-builder-1245-scorebug`). The runners also registered git worktrees and the branches
`pdca-verify-lb1245` and `pdca-cov-lb1245` in the wyrd repo. I left all of these for the harness
to reclaim, per the filesystem rules.
