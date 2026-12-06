# Build notes — issue 1141 / core-metadata-split

Target: getwyrd/wyrd @ `main`, base **c4644a2** (`git rev-parse HEAD` in `$PDCA_WORKTREE` =
`c4644a2d92a3a4058684ecf9b65172e86ca5b54b`). Every `metadata.rs:N` below is a line of
`crates/core/src/metadata.rs` at that commit. Every destination `file:N` is a line in the patched
worktree.

## What the patch does

`crates/core/src/metadata.rs` (5,914 lines) becomes a 267-line module root plus 12 files under
`crates/core/src/metadata/`: 7 production files split by record kind, and the 5 inline test
modules moved out. Nothing else in the workspace is edited (`patch.diff` touches exactly those 13
paths: `git diff --name-only`). No public path changes, because the root glob re-exports every
child (`pub use <child>::*;`). No module path of any test changes either: each moved test module
is still a direct child of `metadata` (`#[cfg(test)] mod NAME;` in the root), still opens with
`use super::*;`, and so resolves every name exactly as it did inline.

| File | Lines | Holds |
|---|---:|---|
| `metadata.rs` | 267 | module doc, imports, `mod`/`pub use`, `InodeId`, `VERSION_KEY`, the key helpers (`inode_key` … `parse_desired_dserver_key`), the store-wide value-ceiling block (`MAX_ROOT_SEGMENTS`, `MAX_VALUE_BYTES`, `MAX_ROOT_VALUE_BYTES`, their const assert, `flat_value_ceiling_crossed`; see "The `include_str!` test" below for why it stays), `encode`/`decode`, the test-module declarations with their outer docs |
| `metadata/orphan.rs` | 222 | `MAX_ORPHAN_EVENT_LEN`, `OrphanMark`, its wire form and codec |
| `metadata/inode.rs` | 257 | `InodeState`, `ObjectMeta`, `InodeRecord` (+ `InodeRecordWire`), `DirentRecord` |
| `metadata/chunk_map.rs` | 607 | `EcScheme`, `ChunkRef`, `MalformedPlacement`, `ChunkMapError`, `ChunkMap` |
| `metadata/segmented.rs` | 563 | segmentation banner, the `seg:` key-format consts (`SEG_INDEX_WIDTH` … `SEGGRP_MARKER`), `SegmentNonce`, `SegmentGroup`, `SegmentRef`, `SegmentedMap`, `SegmentRecord`, `seg:`/`seggrp:` key helpers |
| `metadata/pending.rs` | 282 | the pending-chunk ledger: `PendingEntry` (+ wire), `decode_pending_entry`, `put_pending`, `sweep_pending`, `renew_pending`, `live_lease_guards` |
| `metadata/ops.rs` | 676 | `create` … `commit_chunk_map_superseding_leased`, `high_water_marks` and its helpers |
| `metadata/resolve.rs` | 890 | chunk-map resolution (`resolve_chunk_map*`) and the placement move (`repoint_chunk`) |
| `metadata/tests.rs` | 78 | test body of `mod tests` |
| `metadata/segmented_shape_invariants.rs` | 775 | test body |
| `metadata/orphan_mark_codec.rs` | 182 | test body |
| `metadata/placement_move.rs` | 800 | test body |
| `metadata/overwrite_modified_rule.rs` | 323 | test body |

Largest file: 890 lines (the limit is 2,500). No inline `#[cfg(test)]` module is left anywhere
in a production file.

**The brief's named test files** are the moved test modules themselves, shipped in
`patch.diff` at the target's own location:
- `crates/core/src/metadata/tests.rs`
- `crates/core/src/metadata/segmented_shape_invariants.rs`
- `crates/core/src/metadata/orphan_mark_codec.rs`
- `crates/core/src/metadata/placement_move.rs`
- `crates/core/src/metadata/overwrite_modified_rule.rs`

Each holds its original test body verbatim. The only differences are the dropped module
indentation and the four rustfmt reflows listed below.

## Moved blocks: source span → destination (citations the brief asks for)

| `metadata.rs` @ c4644a2 | Content | Destination |
|---|---|---|
| `:1-25` | module doc + imports | stays, `metadata.rs:1-25` |
| `:26-115` | `InodeId` … `parse_desired_dserver_key` | stays, `metadata.rs:42-131` |
| `:116-335` | `MAX_ORPHAN_EVENT_LEN`, `OrphanMark` (`:176`), `OrphanMarkWire`, `checked_orphan_event`, `encode_orphan_mark`, `decode_orphan_mark` | `metadata/orphan.rs:3-222` |
| `:337-344` | `InodeState` | `metadata/inode.rs:3-10` |
| `:346-493` | `EcScheme`, `ChunkRef` (`:392`), `MalformedPlacement` | `metadata/chunk_map.rs:3-150` |
| `:495-550` | "Chunk-map segmentation" banner, `SEG_INDEX_WIDTH`, `MAX_SEGMENT_INDEX`, `SEG_NONCE_HEX_LEN`, `SEG_PREFIX`, `SEGGRP_PREFIX`, `SEGGRP_MARKER` | `metadata/segmented.rs:3-58` |
| `:552-636` | `MAX_ROOT_SEGMENTS`, `MAX_VALUE_BYTES`, `MAX_ROOT_VALUE_BYTES`, `const _: () = assert!(…)`, `flat_value_ceiling_crossed` | **stays**, `metadata.rs:132-216` (see "The `include_str!` test") |
| `:637-992` | `ChunkMapError` + `Display` (`:875`) + `Error` | `metadata/chunk_map.rs:152-507` |
| `:994-1262` | `SegmentNonce` (`:1019`), `SegmentGroup` (`:1057`), `SegmentRef`, `SegmentedMap` (`:1130`) + wire/serde impls | `metadata/segmented.rs:60-328` |
| `:1264-1362` | `ChunkMap` (`:1285`) + `Default`/`From`/serde impls | `metadata/chunk_map.rs:509-607` |
| `:1364-1597` | `SegmentRecord` (+ wire), `checked_chunk_bytes`, `seg_key`, `checked_segment_index`, `seg_range_prefix`, `seg_group_prefix`, `seggrp_key`, `parse_seg_key`, `parse_canonical_u64` | `metadata/segmented.rs:330-563` |
| `:1599-1844` | `ObjectMeta`, `InodeRecord` + `InodeRecordWire`, `DirentRecord` | `metadata/inode.rs:12-257` |
| `:1846-2000` | `PendingEntry`, `PendingEntryWire`, `de_present_ownership`, `decode_pending_entry` | `metadata/pending.rs:3-157` |
| `:2002-2012` | `encode`, `decode` | stays, `metadata.rs:217-227` |
| `:2013-2515` | `create` … `commit_chunk_map_superseding_leased` | `metadata/ops.rs:3-505` |
| `:2517-2640` | `put_pending`, `sweep_pending`, `renew_pending`, `live_lease_guards` | `metadata/pending.rs:159-282` |
| `:2642-2811` | `parse_inode_key`, attribution consts, `attribute_unaccounted_inode_row`, `high_water_marks` | `metadata/ops.rs:507-676` |
| `:2813-3700` | "Chunk-map RESOLUTION" section + "The placement move" section | `metadata/resolve.rs:3-890` |
| `:3702-3782` | `mod tests` | declaration `metadata.rs:228-229`; body `:3704-3781` → `metadata/tests.rs:1-78` |
| `:3784-4573` | `segmented_shape_invariants` (docs `:3784-3795`) | docs + declaration `metadata.rs:231-244`; body `:3798-4572` → `metadata/segmented_shape_invariants.rs:1-775` |
| `:4575-4763` | `orphan_mark_codec` (docs `:4575-4578`) | `metadata.rs:246-251`; body `:4581-4762` → `metadata/orphan_mark_codec.rs:1-182` |
| `:4765-5577` | `placement_move` (docs `:4765-4768`) | `metadata.rs:253-258`; body `:4771-5576` → `metadata/placement_move.rs:1-800` |
| `:5579-5914` | `overwrite_modified_rule` (docs `:5579-5584`) | `metadata.rs:260-267`; body `:5587-5913` → `metadata/overwrite_modified_rule.rs:1-323` |

The only lines no span claims are the blank lines between blocks. The script asserts that.

## Every non-moved hunk, with its reason (Verification posture iii)

`git diff --color-moved=plain --color-moved-ws=allow-indentation-change` over the patch marks
every other `+`/`-` line as moved. Running it and listing the non-blank lines it does NOT mark
gives exactly the items below and nothing else. An independent multiset comparison of all lines
(leading whitespace ignored), original vs. the 13 files, gives the same list (script below).

1. **`mod` declarations, permitted** (`metadata.rs:26-32`): `mod chunk_map; mod inode; mod ops;
   mod orphan; mod pending; mod resolve; mod segmented;`.
2. **`pub use` re-exports, permitted** (`metadata.rs:34-40`): `pub use <child>::*;` for each.
3. **`use` declarations, permitted**: `use super::*;` at line 1 of each of the 7 production
   files. The 5 test files keep their original `use super::*;` as a moved line.
4. **Test-module declarations, permitted**: at `metadata.rs:229,244,251,258,267`, each
   `mod NAME {` (`:3703,:3797,:4580,:4770,:5586`) becomes `mod NAME;`, and its closing `}`
   (`:3782,:4573,:4763,:5577,:5914`) is dropped. The outer `///` docs and `#[cfg(test)]` stay on
   the declaration unchanged.
5. **Visibility widened to `pub(super)`, permitted.** Each item is reached from a sibling file
   after the split:

   | Original | New location | Reached by |
   |---|---|---|
   | `metadata.rs:1423` `fn from_wire` (`SegmentRecord`) | `segmented.rs:389` | `segmented_shape_invariants` (`:3868`, `:4210`) |
   | `metadata.rs:1462` `fn checked_chunk_bytes` | `segmented.rs:428` | `placement_move` (`:4840`) |
   | `metadata.rs:1718` `struct InodeRecordWire` | `inode.rs:131` | intra-doc links in `PendingEntry`'s docs (`:1878`, `:1904`), now `pending.rs`. Without it, rustdoc reports two new *unresolved* links |
   | `metadata.rs:1794` `fn checked_for_publication` | `inode.rs:207` | `create` / `create_leased` (`:2026`, `:2061`), now `ops.rs` |
   | `metadata.rs:2622` `async fn live_lease_guards` | `pending.rs:264` | `create_leased` (`:2062`) / `commit_chunk_map_superseding_leased` (`:2480`), now `ops.rs` |
   | `metadata.rs:3675` `fn segment_may_hold` | `resolve.rs:865` | `placement_move` (`:5313`) |
   | `metadata.rs:3688` `fn chunk_at` | `resolve.rs:878` | `placement_move` (`:5321-5338`) |

6. **rustfmt reflows forced by the de-indent.** Brief: no reformatting. Unavoidable, because
   the target's `cargo fmt --check` gate and its commit hook require them. Moving a test module's
   body out of `mod NAME { … }` removes one level (4 columns) of indentation. rustfmt then joins
   four constructs that had been wrapped only because they overflowed 100 columns at the deeper
   indent. Tokens are identical, only the line breaks differ:
   - `metadata.rs:5156-5160` `fn padded(` signature → `placement_move.rs:386` (one line)
   - `metadata.rs:5459-5460` `let mut ready: Vec<usize> = …` → `placement_move.rs:685`
   - `metadata.rs:5513-5514` `let prepared = repoint(…)` → `placement_move.rs:738`
   - `metadata.rs:5606-5610` `fn seed(` signature → `overwrite_modified_rule.rs:20`

   The other removed indentation (4 spaces on every test-body line) is the indentation change
   `--color-moved-ws=allow-indentation-change` already allows. All multi-line string literals in
   the test bodies continue with `\` (`metadata.rs:3927, 4160, 4213, 4235, 4436, 4570, 5677-5678`,
   found by a lexer scan), so the compiler skips the continued line's leading whitespace and
   de-indenting cannot change any literal's value.

Nothing else: no renames, no signature changes, no comment edits, no reordering inside a block.
Blocks keep their original relative order inside each destination file.

## The mechanical split (replayable)

This is how Check replays it. From a checkout of c4644a2:

```sh
git show c4644a2:crates/core/src/metadata.rs > /path/orig.rs
python3 -I split_metadata.py /path/orig.rs crates/core/src
cargo fmt --all          # applies exactly the four reflows in item 6
git diff                 # == patch.diff
```

I verified the replay. `split_metadata.py` + `rustfmt +1.96.0 --edition 2021 metadata.rs` in a
scratch copy reproduces the patched tree byte for byte. Forward-applying `patch.diff` to a pristine
c4644a2 `metadata.rs` also reproduces it byte for byte.

`split_metadata.py`, verbatim (the exact file that produced the patch):

```python
#!/usr/bin/env python3
"""Mechanically split crates/core/src/metadata.rs (getwyrd/wyrd origin/main c4644a2) into a
module root plus crates/core/src/metadata/*.rs — issue #1141 (part of #1139).

Usage:  git show c4644a2:crates/core/src/metadata.rs > /path/orig.rs
        python3 -I split_metadata.py /path/orig.rs <worktree>/crates/core/src

Every moved line is copied verbatim from an exact 1-based line span of the original. The only
other edits the script makes are the ones the brief's Scope permits, each listed below:

  * `mod` declarations and `pub use` glob re-exports in the root (ROOT_DECLS);
  * `use super::*;` at the head of every new production file (CHILD_HEADER);
  * an inline `mod NAME {` → `mod NAME;` for each moved test module, whose body is moved to
    metadata/NAME.rs with its one level of module indentation (4 spaces) removed;
  * `pub(super)` on the items in WIDEN, each reached from a sibling file after the split.

The script asserts that (a) every line it drops between blocks is blank, (b) every original
line 1..=EOF is accounted for exactly once, and (c) each WIDEN line holds the exact text it
replaces — so a drifted base fails loudly instead of producing a wrong split.
"""

import sys
from pathlib import Path

# ---- production spans: destination file -> ordered list of (first, last) inclusive lines ----
CHILDREN = {
    # OrphanMark + its wire form and codec (MAX_ORPHAN_EVENT_LEN .. decode_orphan_mark).
    "orphan": [(116, 335)],
    # InodeState; ObjectMeta, InodeRecord (+ wire), DirentRecord.
    "inode": [(337, 344), (1599, 1844)],
    # EcScheme, ChunkRef, MalformedPlacement; ChunkMapError (+ Display/Error); ChunkMap.
    "chunk_map": [(346, 493), (637, 992), (1264, 1362)],
    # Segmentation banner, SEG_* key-format consts (SEG_INDEX_WIDTH .. SEGGRP_MARKER);
    # SegmentNonce, SegmentGroup, SegmentRef, SegmentedMap (+ wire);
    # SegmentRecord (+ wire), seg:/seggrp: key helpers, parse_canonical_u64.
    "segmented": [(495, 550), (994, 1262), (1364, 1597)],
    # The pending-chunk ledger: PendingEntry (+ wire), de_present_ownership,
    # decode_pending_entry; put_pending, sweep_pending, renew_pending, live_lease_guards.
    "pending": [(1846, 2000), (2517, 2640)],
    # The store operations: create .. commit_chunk_map_superseding_leased;
    # parse_inode_key .. high_water_marks.
    "ops": [(2013, 2515), (2642, 2811)],
    # Chunk-map resolution and the placement move (repoint_chunk), which goes through the
    # resolver's private arbiter (`retired_or`, `decode_segment_record`).
    "resolve": [(2813, 3700)],
}

# Lines that stay in metadata.rs, in order, around the inserted declarations.
ROOT_HEAD = (1, 25)  # module doc + imports + trailing blank
# InodeId .. key helpers; the value-ceiling block MAX_ROOT_SEGMENTS .. flat_value_ceiling_crossed
# (+ its trailing blank) — kept in the root because crates/core/tests/segmented_map_record.rs:369
# reads `pub const MAX_ROOT_SEGMENTS / MAX_VALUE_BYTES / MAX_ROOT_VALUE_BYTES` out of the TEXT of
# crates/core/src/metadata.rs (`include_str!`); encode / decode.
ROOT_KEEP = [(26, 115), (552, 636), (2002, 2012)]

# ---- inline test modules: (name, `#[cfg(test)]` line, `mod NAME {` line, closing `}` line,
#      outer-doc span kept on the declaration in the root or None) ----
TESTS = [
    ("tests", 3702, 3703, 3782, None),
    ("segmented_shape_invariants", 3796, 3797, 4573, (3784, 3795)),
    ("orphan_mark_codec", 4579, 4580, 4763, (4575, 4578)),
    ("placement_move", 4769, 4770, 5577, (4765, 4768)),
    ("overwrite_modified_rule", 5585, 5586, 5914, (5579, 5584)),
]

# ---- visibility widened to pub(super): original line -> (exact old prefix, new prefix, why) ----
WIDEN = {
    1423: ("    fn from_wire(", "    pub(super) fn from_wire(",
           "SegmentRecord::from_wire — called by segmented_shape_invariants (:3868, :4210)"),
    1462: ("fn checked_chunk_bytes(", "pub(super) fn checked_chunk_bytes(",
           "called by placement_move (:4840)"),
    1718: ("struct InodeRecordWire {", "pub(super) struct InodeRecordWire {",
           "intra-doc link target from PendingEntry's docs (:1878, :1904), now in pending.rs"),
    1794: ("    fn checked_for_publication(", "    pub(super) fn checked_for_publication(",
           "InodeRecord method called by create / create_leased (:2026, :2061), now in ops.rs"),
    2622: ("async fn live_lease_guards(", "pub(super) async fn live_lease_guards(",
           "called by create_leased (:2062) / commit_chunk_map_superseding_leased (:2480), "
           "now in ops.rs"),
    3675: ("fn segment_may_hold(", "pub(super) fn segment_may_hold(",
           "called by placement_move (:5313)"),
    3688: ("fn chunk_at(", "pub(super) fn chunk_at(",
           "called by placement_move (:5321-:5338)"),
}

CHILD_HEADER = ["use super::*;", ""]


def root_decls():
    names = sorted(CHILDREN)
    return [f"mod {n};" for n in names] + [""] + [f"pub use {n}::*;" for n in names] + [""]


def main(orig_path, src_dir):
    lines = Path(orig_path).read_text(encoding="utf-8").split("\n")
    assert lines[-1] == "", "original must end with a newline"
    lines = lines[:-1]
    total = len(lines)
    assert total == 5914, f"base drifted: {total} lines, expected 5914 (c4644a2)"

    def at(n):
        return lines[n - 1]

    for n, (old, new, _why) in WIDEN.items():
        assert at(n).startswith(old), f"WIDEN :{n} expected {old!r}, found {at(n)!r}"
        lines[n - 1] = new + at(n)[len(old):]

    owner = {}

    def claim(first, last, who):
        for n in range(first, last + 1):
            assert n not in owner, f"line {n} claimed by {owner[n]} and {who}"
            owner[n] = who

    def span(first, last):
        return [at(n) for n in range(first, last + 1)]

    out = {}
    # production children
    for name, spans in CHILDREN.items():
        body = list(CHILD_HEADER)
        for i, (a, b) in enumerate(spans):
            claim(a, b, name)
            if i:
                body.append("")
            body += span(a, b)
        out[f"metadata/{name}.rs"] = body

    # root
    root = span(*ROOT_HEAD)
    claim(*ROOT_HEAD, "root")
    assert at(ROOT_HEAD[1]) == ""
    root += root_decls()
    for a, b in ROOT_KEEP:
        claim(a, b, "root")
        root += span(a, b)

    # test modules: declaration (and its outer docs) stay in the root, the body moves
    for idx, (name, cfg, modl, close, docs) in enumerate(TESTS):
        assert at(cfg) == "#[cfg(test)]", (name, at(cfg))
        assert at(modl) == f"mod {name} {{", (name, at(modl))
        assert at(close) == "}", (name, at(close))
        if docs:
            claim(*docs, "root")
            assert docs[1] + 1 == cfg
            root += span(*docs)
        claim(cfg, cfg, "root")
        claim(modl, modl, "root")
        root += [at(cfg), f"mod {name};"]
        claim(modl + 1, close, f"test:{name}")
        body = []
        for n in range(modl + 1, close):
            text = at(n)
            if text == "":
                body.append(text)
            else:
                assert text.startswith("    "), f"{name}:{n} not indented: {text!r}"
                body.append(text[4:])
        out[f"metadata/{name}.rs"] = body
        if idx + 1 < len(TESTS):
            root.append("")  # the blank line that separated the inline modules

    out["metadata.rs"] = root

    # every line accounted for; any line no span claims must be a blank separator
    for n in range(1, total + 1):
        if n not in owner:
            assert at(n) == "", f"unclaimed non-blank line {n}: {at(n)!r}"

    src = Path(src_dir)
    (src / "metadata").mkdir(exist_ok=True)
    for rel, body in out.items():
        (src / rel).write_text("\n".join(body) + "\n", encoding="utf-8")
        print(f"{rel}: {len(body)} lines")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
```

## Why this shape — decisions and what I ruled out

**`use super::*;` in each production child, not explicit import lists.** A move-only refactor
has to keep each moved line resolving to the same item it resolved to before. That includes
`Result` (the root imports `wyrd_traits::Result`, which shadows the prelude's), the serde derive
macros, and every intra-doc link: rustdoc resolves links in the item's own module scope, and
`broken_intra_doc_links = "deny"` is a workspace lint (`Cargo.toml:289-291`). Globbing the parent
gives each child exactly the root's scope, so all of that holds by construction. Explicit lists
would add new lines for review that the move doesn't need. Each child names 10-30 distinct
root/sibling/std items, some only in doc links, which `unused_imports` handles poorly. A reviewer
may prefer explicit imports on style grounds. That would be a follow-up, not part of a move-only
PR.

**Glob `pub use child::*;` re-exports, not explicit lists.** The repo's other crate roots use
explicit `pub use m::{…}` lists (e.g. `crates/custodian/src/lib.rs:36-44`). I deviated on
purpose. The 7 children carry **55** `pub` items, so an explicit list would need 55 names kept in
sync by hand. One omitted name that no other workspace crate happens to use (e.g. a `pub const`
used only by external callers) would silently drop out of the public API, and no compile error
would catch it. That breaks the brief's invariant "every public path of the crate resolves as
before". The glob keeps the item's own `pub` as the single source of truth, exactly as when
everything lived in one file. The glob also carries the `pub(super)` helpers into the root's
scope at their restricted visibility, so siblings and the test modules (through `use super::*`)
reach them with no extra `#[cfg(test)] use` lines. Before relying on this, I confirmed it in a
throwaway crate: a `pub(super)` item reached a sibling and a `#[cfg(test)]` child through
`pub use a::*` + `use super::*`, under `warnings = deny` and rustdoc.

**Grouping chosen to minimise widenings.** Each `pub(super)` is a non-moved hunk, so where a
grouping was equally coherent I took the one that needed fewer:
- `resolve.rs` keeps the placement move (`:3432-3700`) together with the resolver
  (`:2813-3431`). `repoint_chunk` calls the resolver's private `retired_or` (`:3653`) and
  `decode_segment_record` (`:3623`); its own doc calls `retired_or` "the resolver's own arbiter".
  A separate `repoint.rs` would cost 2 more widenings.
- `pending.rs` holds the ledger record *and* its operations (`:2517-2640`). In my first cut,
  `put_pending`/`renew_pending` sat in `ops.rs`, which forced `pub(super)` onto
  `PendingEntry::checked_ordinary_lease`. That pushed `metadata.rs:1963` to 111 columns, and
  rustfmt then broke the signature over 4 lines: one widening plus one extra non-moved reflow
  hunk. Moving the ledger ops next to their record removes both. `live_lease_guards` needs
  `pub(super)` either way: `create_leased` and `commit_chunk_map_superseding_leased` stay in
  `ops.rs`.
- The orphan **key** helpers (`:56-86`) stay in the root beside the other key helpers, and only
  the mark codec moves to `orphan.rs`. If the keys moved instead, `orphan_key`'s "Defined here
  beside [`pending_key`]" and the desired-dserver keys' "Defined here, beside [`orphan_key`]"
  would both go stale. Keeping them leaves one adjacency phrase stale (see Known prose drift).
- `inode.rs` / `pending.rs` stay separate at the cost of one widening (`InodeRecordWire`, for
  doc links only). I preferred that to a grab-bag `records.rs`, because the brief's seam is "by
  record kind".

**The `include_str!` test: why the value-ceiling block (`:552-636`) stays in the root.** My
first full gate run was **red**, on exactly one test:
`crates/core/tests/segmented_map_record.rs::segmented_root_at_max_root_segments_stays_inside_the_value_ceiling`.
It panicked with "`pub const MAX_ROOT_SEGMENTS` is not declared in crates/core/src/metadata.rs".
That integration test does not `use` the constants. It reads the **source text**:
`const METADATA_SOURCE: &str = include_str!("../src/metadata.rs");`
(`segmented_map_record.rs:369`), and `production_constant` (`:374-394`) scans that text for
`pub const MAX_ROOT_SEGMENTS:`, `MAX_VALUE_BYTES:` and `MAX_ROOT_VALUE_BYTES:` (`:550-557`).
In that first cut, all three had moved to `segmented.rs`. Repointing the test at the new file
would edit a file outside `crates/core/src/metadata*`, and change a test beyond its location,
both of which the Success criterion forbids. So the fix is to **not move** that block: lines
`:552-636` (the three constants, the `const _: () = assert!(MAX_ROOT_VALUE_BYTES * 2 <=
MAX_VALUE_BYTES)` that ties them, and `flat_value_ceiling_crossed`, which checks against
`MAX_VALUE_BYTES`) stay in `metadata.rs:132-216`, in their original order between the key helpers
and `encode`/`decode`. They are also the store-wide value ceiling every backend inherits, not a
segmented-shape detail, so the root is a natural home anyway. Only the `seg:` key-format constants
(`:495-550`) go to `segmented.rs`. I searched the workspace for any other `include_str!` /
`read_to_string` of `src/metadata.rs` (`grep -rnE 'include_str!\("\.\./src|read_to_string\(.*src/'
crates xtask`). This is the only one, and the gate's xtask source guards (statics, deploy-guard,
unsafe-guard) passed on the first run. Note: `cargo test` stops at the first failing test binary,
so that red run did not exercise the binaries after `segmented_map_record`. The second, full run
is the one that counts (Gate result below).

**The fifth test module.** The brief's Test-file field lists four inline modules, but the
base has five `#[cfg(test)]` modules (`grep -n 'cfg(test)'`: `:3702,:3796,:4579,:4769,:5585`).
`overwrite_modified_rule` (`:5585-5914`) is **330** lines, over the 300-line inline limit in the
Success criterion, so I moved it too. Without that, the criterion stays red. This is a small
brief gap, not a scope change.

**Outer docs of the test modules stay on the `mod NAME;` declaration** in the root, unchanged.
Turning them into `//!` inner docs in the new files would be a comment rewrite.

## Verification

- **Success criterion red → green.** Checked with `check_criterion.py` (below), which counts
  file sizes and each inline `#[cfg(test)] mod … { … }` from attribute to closing brace.
  - base c4644a2: `metadata.rs` 5,914 lines **RED**; inline `segmented_shape_invariants` 778,
    `placement_move` 809 and `overwrite_modified_rule` 330 lines **RED**; criterion RED
    (exit 1).
  - patched: all 13 files ≤ 890 lines, no inline test module; criterion GREEN (exit 0).
- **Whole gate:** `./engine/xtask.sh ci` (the project's runner, which `cargo xtask ci`s in
  `$PDCA_WORKTREE`) → see "Gate result" below.
- **Moved tests:** all 46 `#[test]`s of the five modules ran in that gate's `cargo test
  --workspace` under their original paths (`metadata::tests::…`,
  `metadata::segmented_shape_invariants::…`, `metadata::orphan_mark_codec::…`,
  `metadata::placement_move::…`, `metadata::overwrite_modified_rule::…`) and passed. I compared
  the name list against the 46 `#[test]` fns extracted from the original spans: identical.
- **Formatter / commit hook:** `cargo fmt --all -- --check` → clean. Clippy (inside the gate,
  `--all-targets`, `clippy::all = deny`, `warnings = deny`) → clean.
- **rustdoc:** `cargo doc -p wyrd-core --no-deps`, plain and with `--document-private-items`,
  already fails on base c4644a2 with pre-existing errors (`unresolved link to
  sweep_expired_leases`, `ChunkStore`, several `private_intra_doc_links`). It is not part of
  `cargo xtask ci`. After the split, the sorted set of error messages is **identical** to the
  base's in both modes. The three `sweep_expired_leases` errors now point into `ops.rs:125`,
  `pending.rs:203` and `pending.rs:258`. The split adds no broken link.
- **Over-100-column lines:** 23 before, 23 after (pre-existing long literals and doc tables,
  moved unchanged).

## Refute-your-own-test (forced)

- **(a) Genuine red?** Partly, and honestly so: the brief's Verification posture (a) says a
  move-only refactor has no failing assertion to flip. What does go red → green is the Success
  criterion itself, checked mechanically by `check_criterion.py`: exit 1 on base c4644a2 (one
  5,914-line file; three inline test modules over 300 lines), exit 0 on the patch. The moved
  tests are the regression net, not a red test. They pass before and after by design, and the
  gate shows them passing in their new location. The gates do bind the moved shape, as two real
  reds during this build showed. My first cut was red on `cargo fmt -- --check` (5 diffs). My
  first full gate run was red on `segmented_map_record`'s source-text scan, when the
  value-ceiling constants had left `metadata.rs` (see "The `include_str!` test"). Separately,
  dropping any `pub(super)` would break compilation of the test module that reaches it. That
  last one is a Rust privacy fact, not a run I repeated: rustc reports E0603 for a private item
  reached from a sibling module.
- **(b) Production path?** Yes. The moved tests are the original test code, still
  `use super::*;` children of `metadata`, and they call the production items in their new files.
  Each helper they reach has exactly one definition in the crate: `chunk_at` (`resolve.rs:878`),
  `segment_may_hold` (`resolve.rs:865`), `checked_chunk_bytes` (`segmented.rs:428`),
  `SegmentRecord::from_wire` (`segmented.rs:389`). There is no copy, mock or shim. The gate's
  `cargo test --workspace` compiled and ran them against that code.
- **(c) Fixture includes the fault?** Not applicable in the nemesis sense, since there is no
  fault to inject. The fixtures are unchanged (moved verbatim). The relevant "fault" is a broken
  public path or a behaviour change. A broken path is covered by building every dependent crate
  (`cargo build/clippy --workspace --all-targets` in the gate, which compiles every external
  `wyrd_core::metadata::…` user). A behaviour change is ruled out because the move is mechanical
  and replayable, and the multiset check shows no token changed beyond the listed edits.

## Known prose drift (not fixable here: comment rewrites are out of Scope)

- `metadata/orphan.rs:20`: `OrphanMark`'s "defined here beside [`orphan_key`]". `orphan_key`
  now lives in the module root, still the same module path `metadata::orphan_key`.
- `metadata/resolve.rs:8`: "every pre-existing `.chunk_map` site above". Those sites now live
  in `ops.rs` / `inode.rs`.
- **59 `core/src/metadata.rs:N` line anchors elsewhere in the repo** (e.g.
  `crates/core/src/multipart.rs`, `crates/core/tests/*.rs`, `crates/custodian/src/*.rs`, the
  0016 proposal, ADR-0047) now point at the 267-line root rather than the moved code. Many were
  already stale before this change, and the brief forbids touching files outside `metadata*`
  (ADRs are also immutable under the `adr-immutability` gate). Suggested follow-up issue:
  re-anchor the non-ADR references to the new files.

## Replay helpers (scratch, not in the patch)

- `verify_move.py`: compares `Counter(line.strip())` of `orig.rs` against all 13 new files and
  prints the lines found on only one side. Output: exactly the items in "Every non-moved hunk"
  (31 lines only in the original = 5 `mod NAME {`, 5 `}`, 7 pre-widening lines, 14 pre-reflow
  fragments; 37 only after = 14 `mod`, 7 `pub use`, 7 `use super::*;`, 7 widened, 4 reflowed).
- `check_criterion.py`: the Success-criterion check above.

`verify_move.py`, verbatim:

```python
#!/usr/bin/env python3
"""Independent move check for the #1141 split: compare the multiset of lines (leading
whitespace ignored, so a test body's removed module indentation still matches) of the original
metadata.rs against the union of metadata.rs + metadata/*.rs after the split, and print every
line that exists on only one side. A pure move prints nothing; each printed line must be one of
the permitted edits.

Usage: python3 -I verify_move.py <orig.rs> <crates/core/src>
"""
import sys
from collections import Counter
from pathlib import Path

orig = Path(sys.argv[1]).read_text(encoding="utf-8").splitlines()
src = Path(sys.argv[2])
new = []
for p in [src / "metadata.rs", *sorted((src / "metadata").glob("*.rs"))]:
    new += p.read_text(encoding="utf-8").splitlines()


def norm(lines):
    return Counter(l.strip() for l in lines if l.strip())


a, b = norm(orig), norm(new)
gone, added = a - b, b - a
print(f"original non-blank lines: {sum(a.values())}; after: {sum(b.values())}")
print(f"-- only in the original ({sum(gone.values())}):")
for line, k in sorted(gone.items()):
    print(f"  {k}x  {line}")
print(f"-- only after the split ({sum(added.values())}):")
for line, k in sorted(added.items()):
    print(f"  {k}x  {line}")
```

`check_criterion.py`, verbatim:

```python
#!/usr/bin/env python3
"""The #1141 structural success criterion, as a replayable check. Exit 0 = green, 1 = red.

  * no file in crates/core/src/metadata* is over 2,500 lines;
  * no inline `#[cfg(test)] mod NAME { ... }` over 300 lines is left in a production file
    (counted from the `#[cfg(test)]` line to the module's closing brace at the same indent).

Usage: python3 -I check_criterion.py <crates/core/src>
"""
import re
import sys
from pathlib import Path

FILE_LIMIT, INLINE_TEST_LIMIT = 2500, 300
src = Path(sys.argv[1])
files = [src / "metadata.rs", *sorted((src / "metadata").glob("*.rs"))] if (src / "metadata").is_dir() \
    else [src / "metadata.rs"]
red = False
for path in files:
    lines = path.read_text(encoding="utf-8").splitlines()
    status = "ok" if len(lines) <= FILE_LIMIT else "RED (over 2500)"
    red |= len(lines) > FILE_LIMIT
    print(f"{path.relative_to(src.parent.parent)}: {len(lines)} lines {status}")
    for i, line in enumerate(lines):
        if line.strip() != "#[cfg(test)]" or i + 1 >= len(lines):
            continue
        m = re.match(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*\{\s*$", lines[i + 1])
        if not m:
            continue
        indent, name = m.group(1), m.group(2)
        end = next(j for j in range(i + 2, len(lines)) if lines[j] == indent + "}")
        size = end - i + 1
        over = size > INLINE_TEST_LIMIT
        red |= over
        print(f"    inline #[cfg(test)] mod {name}: {size} lines {'RED (over 300)' if over else 'ok'}")
print("criterion:", "RED" if red else "GREEN")
sys.exit(1 if red else 0)
```

## Gate result

**GREEN.** `PDCA_WORKTREE=<worktree> ./engine/xtask.sh ci` on the final tree (base c4644a2 +
this `patch.diff`) ended `xtask ci: all checks passed`, exit 0. Every step ran, and none was
skipped:
- typos, `lint_docs: OK`, `render_site: link audit OK`;
- gitlink / unsafe / blackbox guards;
- `cargo fmt --all -- --check`;
- `cargo clippy --workspace --exclude wyrd-dst --all-targets`;
- `cargo build --workspace --exclude wyrd-dst --all-targets`;
- `cargo test --workspace --exclude wyrd-dst`: 226 `test result: ok`, 0 failed, including all
  46 moved tests under their original paths and the formerly red
  `segmented_map_record::segmented_root_at_max_root_segments_stays_inside_the_value_ceiling`;
- cargo-machete, the three `cargo deny` walls (incl. the all-features advisories);
- conformance (5 valid + 6 invalid vectors), statics (ADR-0035), deploy-guard;
- `cargo clippy` and `cargo test -p wyrd-dst` under `--cfg madsim`.

The first full run (before the `include_str!` fix) was red on exactly the one test described
above. That run is superseded.

rustdoc was re-checked on the final tree: same error set as base in both modes (see
Verification).

No external dependency was missing: no NEEDS-HUMAN item.
