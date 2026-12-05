## Summary
**User impact:** none at runtime apart from one log target name (below). This is a
maintainer-facing change: metadata records no longer live in one 5,914-line file, so changes to
them are cheaper to review.

`crates/core/src/metadata.rs` is split into modules by record kind and operation. Behaviour and
every public path are unchanged: the root re-exports each child with `pub use`.

Reported in [#1141](https://github.com/getwyrd/wyrd/issues/1141). Part of #1139, which splits
the four largest source files one PR at a time.

## What to look at
- **`crates/core/src/metadata.rs`** (now 267 lines): the module docs and imports, `InodeId`,
  the key helpers, the store-wide value ceiling (`MAX_ROOT_SEGMENTS`, `MAX_VALUE_BYTES`,
  `MAX_ROOT_VALUE_BYTES` and their compile-time assert), encode/decode, then the `mod` and
  `pub use` declarations.
- **The value-ceiling constants stay in the root on purpose.** The test
  `crates/core/tests/segmented_map_record.rs:369` reads `src/metadata.rs` with `include_str!`
  and looks for those three constants. They are also store-wide limits, not specific to the
  segmented layout.
- **Read the diff with moves highlighted:**
  `git diff --color-moved=plain --color-moved-ws=allow-indentation-change origin/main...`.
  Apart from moved blocks you'll see `mod`/`use` lines, `pub(super)` visibility and a few
  rustfmt reflows of moved lines.
- **One log target changes.** The `recovery_unaccounted_inode_row` warning
  (`metadata/ops.rs:557`, was `metadata.rs:2692`) has no explicit `target:`, so it defaults to
  the module path and becomes `wyrd_core::metadata::ops` instead of `wyrd_core::metadata`.
  `EnvFilter` matches by prefix, so a directive on `wyrd_core::metadata` still selects it. The
  metrics layer doesn't filter on target.

| File | Lines | Holds |
|---|---:|---|
| `metadata/orphan.rs` | 222 | `OrphanMark` and its codec |
| `metadata/inode.rs` | 257 | `InodeState`, `ObjectMeta`, `InodeRecord`, `DirentRecord` |
| `metadata/chunk_map.rs` | 607 | `EcScheme`, `ChunkRef`, `ChunkMap` and its errors |
| `metadata/segmented.rs` | 563 | the `seg:` key format, `SegmentGroup`, `SegmentedMap`, `SegmentRecord` |
| `metadata/pending.rs` | 282 | the pending-chunk ledger |
| `metadata/ops.rs` | 676 | `create` … `commit_chunk_map_superseding_leased`, high-water marks |
| `metadata/resolve.rs` | 890 | chunk-map resolution and `repoint_chunk` |
| `metadata/tests.rs` and four more | 78–800 | the five former inline test modules |

## Verification
- **No caller changed.** The diff touches only `crates/core/src/metadata.rs` and
  `crates/core/src/metadata/`.
- **Behaviour unchanged.** `cargo xtask ci` is green on the patched tree, with no test edited
  except in location. Each moved test module is still a direct child of `metadata` and still
  opens with `use super::*;`, so it resolves every name as before.
- **The move is exact.** One script checked that every base line is kept, moved or a blank
  separator. A second compared the multiset of lines before and after, and the only
  differences are the `mod`/`use`, visibility and reflow lines listed above.
- **Sizes.** The largest file is now `metadata/resolve.rs` at 890 lines. No inline test module
  is left in a production file.

Fixes #1141
