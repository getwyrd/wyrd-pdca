# Build notes — issue 1143 / core-multipart-split

Target: getwyrd/wyrd @ main, base `c4644a2` (the worktree HEAD). Every `multipart.rs:N`
below is a line on that base; every `multipart/<file>.rs:N` is a line in the patched tree.

## What the patch does

`crates/core/src/multipart.rs` (6,773 lines) is split along **its own numbered section
banners** into eleven private child modules. `multipart.rs` stays the module root: its header
docs, its import block and its six existing `pub mod`s (`multipart.rs:1-179`) are untouched,
followed by `mod x;` and `pub use x::*;` for each new module. The four inline test modules
move, byte for byte, into the file that now holds the code they test.

**Where the tests are.** The brief's "Test file" is the moved test modules themselves. They
live in `multipart/session.rs` (open_teardown, flip_records, segment_cursor),
`multipart/admission.rs` (admission_release) and `multipart/stage/tests.rs`, all inside
`patch.diff`. Byte-identical copies of those three patched files sit in this bundle under
`crates/core/src/multipart/` for convenience; `patch.diff` is authoritative.

`crates/core/src/multipart/stage.rs` was **already over the limit at base** (2,617 lines). The
brief's Defect does not mention it, but the Success criterion covers "no file in
`crates/core/src/multipart*`", so Check's `wc -l` would be red on it whatever happened to
`multipart.rs`. Its inline `mod tests` (`stage.rs:2420-2617`, 198 lines) moves out to
`stage/tests.rs`. That alone brings it to 2,421, and it keeps the test path
`multipart::stage::tests::*`.

### Source span → destination (all verified line-for-line by `verify_spans.py`, below)

| Base span (`c4644a2`) | Section | Destination |
|---|---|---|
| `multipart.rs:1-179` | header docs, imports, six `pub mod`s | stays, `multipart.rs:1-179` |
| `multipart.rs:181-959` | 1. Errors (`RecordError`, `malformed_key`) | `multipart/error.rs:3-781` |
| `multipart.rs:961-1700` | 2. validated components (`UploadId` `:999`, `AttemptId` `:1030`, `PartNumber`, `SlotIndex`, `Digest`), 3. keys + parsers, 4. `retire:` token grammar | `multipart/keys.rs:3-742` |
| `multipart.rs:1702-2169` | 5. admission ledger (`Budget`, `AdmissionRecord`) | `multipart/admission.rs:3-470` |
| `multipart.rs:2171-2283` | 5b. restore-fence generation (`FenceGeneration`, `require_canonical`) | `multipart/fence.rs:3-115` |
| `multipart.rs:2285-3093` | 6. session record | `multipart/session.rs:3-811` |
| `multipart.rs:3095-3220` | 7. slot record | `multipart/slot.rs:3-128` |
| `multipart.rs:3222-3533` | 8. part record + summary | `multipart/part.rs:3-314` |
| `multipart.rs:3535-4882` | 9. retirement obligation | `multipart/retire.rs:3-1350` |
| `multipart.rs:4884-5171` | 10. owned staging entry | `multipart/owned.rs:3-290` |
| `multipart.rs:5173-5797` | 11. multipart ETag + Complete fingerprint, 12. typed outcomes, 13. verb × state answer table | `multipart/answers.rs:3-627` |
| `multipart.rs:5799-6439` | 14. the protocol's numbers (knobs) | `multipart/knobs.rs:3-643` |
| `multipart.rs:6441-6545` | `#[cfg(test)] mod open_teardown` (+ its doc) | `multipart/session.rs:813-917` |
| `multipart.rs:6547-6679` | `#[cfg(test)] mod flip_records` (+ its doc) | `multipart/session.rs:919-1051` |
| `multipart.rs:6681-6742` | `#[cfg(test)] mod segment_cursor` (+ its doc) | `multipart/session.rs:1053-1114` |
| `multipart.rs:6744-6773` | `#[cfg(test)] mod admission_release` | `multipart/admission.rs:472-501` |
| `stage.rs:1-2420` | everything above the test module | stays, `stage.rs:1-2420` |
| `stage.rs:2422-2616` | body of `mod tests` | `multipart/stage/tests.rs:1-195` (dedented 4 spaces) |

The base lines that are not carried over are the single blank separators between moved
spans (asserted blank by the script) and `stage.rs:2617`, the closing `}` of `mod tests`.

### Resulting sizes (`wc -l`, limit 2,500)

```
  203 multipart.rs            501 admission.rs     627 answers.rs     781 error.rs
  115 fence.rs                742 keys.rs          643 knobs.rs       290 owned.rs
  314 part.rs                1350 retire.rs       1114 session.rs     128 slot.rs
 2421 stage.rs                195 stage/tests.rs
  687 abort.rs  1786 commit.rs  2038 complete.rs  706 create.rs  489 expire.rs   (untouched)
```

Largest: `stage.rs` at 2,421. Inline `#[cfg(test)]` modules left in production files:
`session.rs` open_teardown 105 / flip_records 133 / segment_cursor 62 lines, `admission.rs`
admission_release 30, `commit.rs` tests 64 (untouched). All are under 300.

## Every non-moved hunk, with its reason (brief Verification (iii))

All of these are in Scope's permitted list (`mod` / `use` declarations, `pub use` re-exports,
visibility widened to `pub(super)`). There is nothing else: no rename, signature change,
reformat, comment edit or reorder.

1. **`multipart.rs:180-203`**: a blank line, 11 `mod <x>;`, a blank line, then 11
   `pub use <x>::*;`. The `mod`s are private. Glob re-exports keep every existing public
   path compiling (see "Why glob re-exports" below). rustfmt keeps them alphabetical.
2. **`multipart/<x>.rs:1-2`** in each of the 11 new files: `use super::*;` and a blank line.
   Git's `--color-moved=plain` paints some of these as moved, because the removed test
   modules contain identical `use super::*;` lines. They are listed here anyway, because
   they are authored lines, not moved ones.
3. **Blank separators** between spans that share a destination: `session.rs:812, 918, 1052`
   and `admission.rs:471`. Each one stands in for the single blank line that preceded the
   span at base.
4. **22 visibility widenings to `pub(super)`.** Each is a moved item that some module outside
   its new file still reaches. rustc named every one, in two `cargo check -p wyrd-core
   --all-targets` rounds. The first, right after the move, gave E0425/E0624/E0432 errors for
   the 15 items. Once those were widened, the second gave E0451 for the 7 struct fields.
   After that the check was clean. No other error appeared in either round.

   | New location | Base line | Item | Reached from |
   |---|---|---|---|
   | `admission.rs:19` | `multipart.rs:1718` | `const SCAN_HALF` | `error.rs:558`, `knobs.rs:628` |
   | `admission.rs:42-46` | `multipart.rs:1741-1745` | `Budget`'s 5 fields | `knobs.rs:305` (`SHIPPED_PROFILE`), `knobs.rs:505` (`KnobSet::profile`) |
   | `admission.rs:100` | `multipart.rs:1799` | `Budget::inflight_owned_refs` | `knobs.rs:341` |
   | `admission.rs:212` | `multipart.rs:1911` | `Budget::checked_rules` | `knobs.rs:605` |
   | `answers.rs:50-51` | `multipart.rs:5220-5221` | `MultipartEtag`'s 2 fields | `session.rs:394` (widest-`Completed` sizing literal) |
   | `error.rs:776` | `multipart.rs:954` | `fn malformed_key` | `keys.rs` (10 call sites) |
   | `fence.rs:105` | `multipart.rs:2273` | `fn require_canonical` | `admission.rs`, `session.rs`, `slot.rs`, `part.rs` ×2, `retire.rs`, `owned.rs` |
   | `keys.rs:230` | `multipart.rs:1188` | `Digest::sha256` | `answers.rs:137`, `:168` |
   | `keys.rs:414` | `multipart.rs:1372` | `fn is_canonical_decimal` | `answers.rs:70` |
   | `knobs.rs:196` | `multipart.rs:5992` | `const E_TX_MILLIS` | `commit.rs:377` (existing phase child, `use super::{…, E_TX_MILLIS}`) |
   | `knobs.rs:304` | `multipart.rs:6100` | `const SHIPPED_PROFILE` | `admission.rs:58` |
   | `part.rs:14` | `multipart.rs:3233` | `fn checked_chunk_scheme` | `knobs.rs:595`, `retire.rs` ×3 |
   | `part.rs:75` | `multipart.rs:3294` | `struct ChunkRefWire` | `retire.rs` ×3 |
   | `part.rs:108` | `multipart.rs:3327` | `enum EcSchemeWire` | `owned.rs:52` |
   | `retire.rs:135` | `multipart.rs:3667` | `const ALL_PARTS` | `error.rs:648` |
   | `retire.rs:1178` | `multipart.rs:4710` | `RetireObligation::session_teardown` | `session.rs:528`, `:552` |
   | `retire.rs:1199` | `multipart.rs:4731` | `RetireObligation::attempt_segments` | `session.rs:553`, `complete.rs:1315` (existing phase child) |

   **None of these widens reach.** An item that was private in the single-file `multipart`
   was visible to `multipart` and all of its descendants. `pub(super)` on an item in
   `multipart::<x>` is `pub(in crate::multipart)`, which is exactly that set of modules. The
   glob `pub use <x>::*` re-exports such an item at `pub(in crate::multipart)`, not `pub`
   (rustc caps a glob re-export at the item's own visibility). So no item becomes reachable
   anywhere it was not before, and no new public API appears (evidence under Verification).
5. **`stage.rs:2421`**: `mod tests {` became `mod tests;`. The closing `}` (`stage.rs:2617`)
   is dropped, and the body moves to `stage/tests.rs` with exactly its 4-space module indent
   removed. `--color-moved-ws=allow-indentation-change` reports the body as moved. The body
   has no multi-line string literal, so the dedent cannot change a value. I ran rustfmt over
   the dedented body before committing to this approach: it changes nothing (no reflow), and
   `cargo fmt --all -- --check` is clean on the patched tree.

## Why this layout, and what I ruled out

- **Seams follow the file's own table of contents.** Each new module is one or more whole
  numbered sections, cut at the `// =====` banners, so each file opens with its section
  banner. The only merges are ones the header already groups. Sections 2-4 are the key
  *grammar*: the header's "This file is the key **grammar** plus the record **shapes**",
  `multipart.rs:104`. Sections 11-13 are what the header calls the protocol's **answers**:
  "decision 3's verb × state table ([`answer`]) …, the object's identity
  ([`multipart_etag`]) …, and the request identity … ([`complete_fingerprint`])",
  `multipart.rs:25-29`. The brief's seam hint is covered: `RecordError` → `error.rs`,
  `UploadId`/`AttemptId` → `keys.rs`, the record structs → one file per record section. The
  file is `answers.rs`, not `answer.rs`, because `multipart::answer` is already a function
  (`multipart.rs:5783`). A module of the same name would make the header's [`answer`] doc
  link ambiguous.
- **No phase logic moved into abort/commit/complete/create/expire/stage, because there is
  none.** The header says "This file is deliberately **pure**: no
  [`wyrd_traits::MetadataStore`] call, no `WriteBatch`, no `async fn`" (`multipart.rs:5-7`).
  `grep -nE 'async|MetadataStore|WriteBatch|\.await'` over the base file matches only comment
  lines: 0 matches outside `//` comments. The closest candidates are the
  typed outcomes (`CreateOutcome` `multipart.rs:5514`, `CompleteOutcome` `:5561`,
  `AbortOutcome` `:5574`, …) and the record transitions (`SessionRecord::open_teardown`,
  `completed`, …), and I ruled both out:
  - The outcomes are a shared vocabulary. All five are named in
    `crates/core/tests/multipart_state_machine.rs`. Four of them (all but `ReserveOutcome`)
    are also named in `crates/gateway-core/src/lib.rs`, and most appear in custodian and DST
    tests too. They are also covered by one section comment (`multipart.rs:5346-5354`, "No
    enum in this section or the next is `#[non_exhaustive]` …"). That comment spans §12 and
    §13, which is a second reason the two share `answers.rs`. Scattering the outcomes across
    phase modules would orphan the comment, and fixing it would be a comment rewrite.
  - The transitions are methods inside one `impl SessionRecord` block. Moving one into a
    phase file needs a new `impl SessionRecord {` line there, which Scope does not permit.
- **Glob re-exports (`pub use x::*`) rather than hand-listed ones.** The new modules hold 135
  top-level `pub`/`pub(crate)` items. An explicit list would be ≥135 hand-typed names in 11
  `pub use` statements, plus a private `use` for each of the 10 top-level `pub(super)` items.
  It would also fail silently: a public item nothing in the workspace uses would drop out of
  the API with a green build. A glob keeps every path by construction. Cost actually paid:
  11 lines.
- **`use super::*;` in each child rather than per-file import lists.** The root's import
  block (`multipart.rs:156-172`) stays byte-identical, and each child resolves `fmt`,
  `metadata`, `Serialize`, sibling types and so on through it, just as the code did when it
  was one file. rustc counts that use, so there is no `unused_imports` (clippy
  `-D warnings` clean). Explicit lists would mean another 11 hand-authored import blocks,
  each a non-moved hunk, against 11 lines here.
- **Private `mod`s, not `pub mod`.** `pub mod` would add new public paths
  (`multipart::session::SessionRecord`, …). The brief's invariant is that "every public path
  resolves as before", so I add none.
- **Test modules colocated rather than one file each.** The alternative was
  `#[cfg(test)] mod open_teardown;` at the root plus `multipart/open_teardown.rs` and three
  more files like it. That keeps the exact test paths but strands each module's doc comment
  in the root, dedents all four bodies, and adds four test-only files with production-looking
  names. I probed rustfmt over the four dedented bodies and none reflows, so both options
  were clean. I chose colocation: no dedent at all, and each test sits beside the code it
  drives. The cost is a test-path change, e.g. `multipart::open_teardown::…` →
  `multipart::session::open_teardown::…`. The bodies are byte-identical, and their
  `use super::*;` now resolves through `session` → `multipart`, which sees a superset of
  what it saw before.
- **Not merging §5 with §14** to avoid widening `Budget`'s fields. That would save 8 of the
  22 widenings, but it would mix the `mpuctl` record with the knob table, and widening
  restores the original reach exactly anyway.
- **Not `include!`**: it is not a `mod` declaration, and it is non-idiomatic.

## The split script (replayable; Check can rerun it)

Run from a checkout that has `c4644a2`: `python3 split.py c4644a2 <repo> [<output-root>]`. Run `verify_spans.py` from the root of the patched tree; it also needs `c4644a2` reachable by `git show`.
The output root must hold the base `crates/core/src`, e.g. `git archive c4644a2 crates/core/src | tar -x -C <out>`.
Replaying it into a fresh extract of the base gives a tree that `diff -r` finds
**identical** to the patched worktree, and `git apply patch.diff` onto the base gives the
same tree. Both checks were run.

```python
#!/usr/bin/env python3
"""Mechanical split of crates/core/src/multipart.rs (issue 1143).

Reads the two source files from the base commit (never the working tree), so a
replay is idempotent. Every destination is a concatenation of exact, inclusive,
1-based line spans of the base file; the only lines this script writes itself are
the `use super::*;` line at the top of each new module, the `mod` / `pub use`
declarations in the root, and stage.rs's `mod tests {` -> `mod tests;`.
Moved text is copied byte-for-byte, except (1) stage.rs's test-module body, which
loses exactly its four-space module indentation (it becomes a file), and (2) the
22 lines in WIDEN, each of which gains exactly a `pub(super) ` prefix.

Usage: python3 split.py <base-rev> <git-repo> [<output-root>]
"""
import subprocess
import sys
from pathlib import Path

BASE = sys.argv[1] if len(sys.argv) > 1 else "c4644a2"
REPO = Path(sys.argv[2] if len(sys.argv) > 2 else ".")  # where `git show` reads the base
ROOT = Path(sys.argv[3] if len(sys.argv) > 3 else REPO)  # where the split is written
SRC = "crates/core/src/multipart.rs"
STAGE = "crates/core/src/multipart/stage.rs"


def lines(path):
    text = subprocess.run(
        ["git", "-C", str(REPO), "show", f"{BASE}:{path}"],
        check=True, capture_output=True, text=True,
    ).stdout
    assert text.endswith("\n")
    return text.split("\n")[:-1]  # 1-based: lines[n - 1]


def span(src, first, last):
    return src[first - 1:last]


mp = lines(SRC)
assert len(mp) == 6773, len(mp)

# destination module -> the base spans it receives, in file order. Each span is a
# whole numbered section of the base file (banner to last line before the blank
# line that precedes the next banner) or a whole `#[cfg(test)]` module with its
# outer doc comment. Spans that share a destination are joined by one blank line,
# the separator they had in the base file.
MOVES = {
    "error":      [(181, 959)],                    # 1. Errors
    "keys":       [(961, 1700)],                   # 2. components, 3. keys, 4. retire: tokens
    "admission":  [(1702, 2169), (6744, 6773)],    # 5. mpuctl + test mod admission_release
    "fence":      [(2171, 2283)],                  # 5b. mpufence (+ require_canonical)
    "session":    [(2285, 3093),                   # 6. mpu: session record
                   (6441, 6545),                   #    test mod open_teardown
                   (6547, 6679),                   #    test mod flip_records
                   (6681, 6742)],                  #    test mod segment_cursor
    "slot":       [(3095, 3220)],                  # 7. slot:
    "part":       [(3222, 3533)],                  # 8. part: / psum:
    "retire":     [(3535, 4882)],                  # 9. retire: obligation value
    "owned":      [(4884, 5171)],                  # 10. sidx: owned staging entry
    "answers":    [(5173, 5797)],                  # 11. ETag, 12. outcomes, 13. answer table
    "knobs":      [(5799, 6439)],                  # 14. the protocol's numbers
}

# Every base line is either kept in the root (1..180) or moved exactly once; the
# only lines dropped are the single blank separators between moved spans.
covered = set(range(1, 181))
for spans in MOVES.values():
    for first, last in spans:
        rng = set(range(first, last + 1))
        assert not (covered & rng), (first, last)
        covered |= rng
dropped = sorted(set(range(1, len(mp) + 1)) - covered)
assert all(mp[n - 1] == "" for n in dropped), [n for n in dropped if mp[n - 1] != ""]

out = ROOT / "crates/core/src/multipart"
for module, spans in MOVES.items():
    body = ["use super::*;", ""]
    for i, (first, last) in enumerate(spans):
        if i:
            body.append("")
        body.extend(span(mp, first, last))
    (out / f"{module}.rs").write_text("\n".join(body) + "\n")

root = span(mp, 1, 179)  # header docs, imports, the six existing `pub mod`s
assert root[-1] == "pub mod stage;", root[-1]
mods = sorted(MOVES)
root += [""] + [f"mod {m};" for m in mods] + [""] + [f"pub use {m}::*;" for m in mods]
(ROOT / SRC).write_text("\n".join(root) + "\n")

# stage.rs: its inline test module (base 2420-2617) becomes stage/tests.rs.
st = lines(STAGE)
assert len(st) == 2617 and st[2419] == "#[cfg(test)]" and st[2420] == "mod tests {"
assert st[2616] == "}"
body = span(st, 2422, 2616)
assert all(l == "" or l.startswith("    ") for l in body)
(out / "stage").mkdir(exist_ok=True)
(out / "stage/tests.rs").write_text("\n".join(l[4:] for l in body) + "\n")
(ROOT / STAGE).write_text("\n".join(span(st, 1, 2420) + ["mod tests;"]) + "\n")

# Visibility widened to `pub(super)` on moved items a sibling (or an existing phase
# child) still reaches -- the only edit to moved lines. `pub(super)` from a child of
# `multipart` is `pub(in crate::multipart)`: exactly the reach a private item of the
# old single-file module had, so no item becomes visible anywhere it was not before.
# (file, line in the split file, exact old prefix, exact new prefix)
WIDEN = [
    ("admission", 19, "const SCAN_HALF", "pub(super) const SCAN_HALF"),
    ("admission", 42, "    w_ref:", "    pub(super) w_ref:"),
    ("admission", 43, "    max_part_chunks:", "    pub(super) max_part_chunks:"),
    ("admission", 44, "    max_parts_per_session:", "    pub(super) max_parts_per_session:"),
    ("admission", 45, "    max_inflight_parts:", "    pub(super) max_inflight_parts:"),
    ("admission", 46, "    max_staged_chunks:", "    pub(super) max_staged_chunks:"),
    ("admission", 100, "    const fn inflight_owned_refs", "    pub(super) const fn inflight_owned_refs"),
    ("admission", 212, "    fn checked_rules", "    pub(super) fn checked_rules"),
    ("answers", 50, "    composed:", "    pub(super) composed:"),
    ("answers", 51, "    parts:", "    pub(super) parts:"),
    ("error", 776, "fn malformed_key", "pub(super) fn malformed_key"),
    ("fence", 105, "fn require_canonical", "pub(super) fn require_canonical"),
    ("keys", 230, "    fn sha256", "    pub(super) fn sha256"),
    ("keys", 414, "fn is_canonical_decimal", "pub(super) fn is_canonical_decimal"),
    ("knobs", 196, "const E_TX_MILLIS", "pub(super) const E_TX_MILLIS"),
    ("knobs", 304, "const SHIPPED_PROFILE", "pub(super) const SHIPPED_PROFILE"),
    ("part", 14, "fn checked_chunk_scheme", "pub(super) fn checked_chunk_scheme"),
    ("part", 75, "struct ChunkRefWire", "pub(super) struct ChunkRefWire"),
    ("part", 108, "enum EcSchemeWire", "pub(super) enum EcSchemeWire"),
    ("retire", 135, "const ALL_PARTS", "pub(super) const ALL_PARTS"),
    ("retire", 1178, "    fn session_teardown", "    pub(super) fn session_teardown"),
    ("retire", 1199, "    fn attempt_segments", "    pub(super) fn attempt_segments"),
]
for module, n, old, new in WIDEN:
    path = out / f"{module}.rs"
    text = path.read_text().split("\n")
    assert text[n - 1].startswith(old), (module, n, text[n - 1])
    text[n - 1] = new + text[n - 1][len(old):]
    path.write_text("\n".join(text))

print("split ok:", ", ".join(f"{m}.rs" for m in mods), "+ stage/tests.rs")
```

`verify_spans.py` reads both base files with `git show` and asserts four things. Every
destination span equals its base span line-for-line, ignoring a leading `pub(super) ` on
exactly 22 lines. Each new file's only other lines are `use super::*;` and blank lines.
`multipart.rs:1-179` and `stage.rs:1-2420` are unchanged. Finally, `stage/tests.rs` plus a
4-space re-indent equals `stage.rs:2422-2616`.

```python
import re, subprocess, sys
base = subprocess.run(["git","show","c4644a2:crates/core/src/multipart.rs"],capture_output=True,text=True,check=True).stdout.split("\n")[:-1]
stage = subprocess.run(["git","show","c4644a2:crates/core/src/multipart/stage.rs"],capture_output=True,text=True,check=True).stdout.split("\n")[:-1]
def rd(p): return open(p).read().split("\n")[:-1]
norm = lambda l: l.replace("pub(super) ", "", 1)
# (dest file, dest first line, base first, base last)
CIT = [
 ("error",3,181,959),("keys",3,961,1700),("admission",3,1702,2169),("admission",472,6744,6773),
 ("fence",3,2171,2283),("session",3,2285,3093),("session",813,6441,6545),("session",919,6547,6679),
 ("session",1053,6681,6742),("slot",3,3095,3220),("part",3,3222,3533),("retire",3,3535,4882),
 ("owned",3,4884,5171),("answers",3,5173,5797),("knobs",3,5799,6439)]
widened = 0
for mod, d, a, b in CIT:
    dest = rd(f"crates/core/src/multipart/{mod}.rs")
    for i in range(b - a + 1):
        got, want = dest[d - 1 + i], base[a - 1 + i]
        if got != want:
            assert norm(got) == want, (mod, d + i, got, want)
            widened += 1
    print(f"multipart.rs:{a}-{b} -> multipart/{mod}.rs:{d}-{d + b - a}")
for mod in sorted({c[0] for c in CIT}):
    dest = rd(f"crates/core/src/multipart/{mod}.rs")
    spans = sorted((d, d + b - a) for m, d, a, b in CIT if m == mod)
    inside = set(n for s, e in spans for n in range(s, e + 1))
    extra = [(n, dest[n - 1]) for n in range(1, len(dest) + 1) if n not in inside]
    assert extra[0] == (1, "use super::*;") and all(t == "" for _, t in extra[1:]), (mod, extra)
root = rd("crates/core/src/multipart.rs")
assert root[:179] == base[:179]
st = rd("crates/core/src/multipart/stage.rs"); tt = rd("crates/core/src/multipart/stage/tests.rs")
assert st[:2420] == stage[:2420] and st[2420:] == ["mod tests;"]
assert [("    " + l if l else l) for l in tt] == stage[2421:2616]
print("widened lines:", widened)
print("multipart.rs:1-179 unchanged; stage.rs:1-2420 unchanged; stage.rs:2422-2616 -> stage/tests.rs:1-195 (dedent 4)")
```

## Verification

All checks ran through the project's gate runner, `./engine/xtask.sh ci` from the PDCA root
with `PDCA_WORKTREE` set; it `exec`s `cargo xtask ci` in the worktree. No ad-hoc test command
was used.

- **`cargo xtask ci` on the patched tree: `xtask ci: all checks passed`, exit 0.** Every step
  ran, none warn-skipped: typos, `lint_docs.py`, `render_site.py --check`, the
  gitlink/unsafe/blackbox guards, `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets` (warnings deny), `cargo build --workspace --all-targets`, `cargo test
  --workspace`, cargo-machete, the three cargo-deny legs, `xtask statics` (ADR-0035
  global-state gate), `xtask deploy-guard`, then `cargo clippy` and `cargo test -p wyrd-dst`
  under `--cfg madsim`. Totals: 239 `test result: ok`, 0 `FAILED`.
- **All 9 moved tests ran and passed at their new paths** (ci log):
  - `multipart::session::open_teardown::only_an_open_session_has_a_teardown_and_its_obligation_matches_its_key`
  - `multipart::session::open_teardown::only_a_completing_session_has_one_and_both_obligations_match_their_keys`
  - `multipart::session::flip_records::only_a_completing_session_completes_one_epoch_on_with_its_attempts_kept`
  - `multipart::session::flip_records::the_flips_obligations_decode_against_their_keys`
  - `multipart::session::segment_cursor::the_cursor_moves_up_to_the_decode_bound_and_never_past_it`
  - `multipart::admission::admission_release::release_one_lowers_the_count_by_one_and_never_below_zero`
  - `multipart::stage::tests::{an_answer_ready_when_an_early_wait_finds_the_deadline_passed_is_judged_by_late, an_answer_ready_when_the_deadline_passes_during_a_renewal_is_judged_by_late, work_never_polled_is_not_started_past_its_deadline}`

  At base there are exactly 6 `#[test]`s after `multipart.rs:6441` and 3 after `stage.rs:2420`.
- **Scope.** `patch.diff` names exactly 14 paths, all under `crates/core/src/multipart.rs` or
  `crates/core/src/multipart/`. `git status` in the worktree shows nothing else changed.
  `git apply --check` and `git apply` onto a fresh extract of the base succeed, and the
  result is `diff -r`-identical to the worktree.
- **No crate outside the module needed an edit.** The workspace build, the workspace tests
  and the madsim DST build all compile the unchanged gateway-core, custodian, server, dst and
  core integration tests against the split.
- **Public paths unchanged (rustdoc, `--cap-lints=warn` so the pre-existing errors don't stop
  it).** Base: 330 pages under `wyrd_core/`. Patched: all 330 still present, 0 removed. The
  130 added pages are all `<meta http-equiv="refresh">` redirect stubs under
  `multipart/<private-module>/`, which rustdoc emits for items it inlines from a private
  module. `multipart/index.html` lists only the six existing `pub mod`s, so no new public
  module appears. With `src/` links normalised, the 130 public `multipart/*.html` item pages
  are byte-identical between base and patched, so every item's docs and intra-doc links
  render as before.
- **Intra-doc links.** `cargo doc -p wyrd-core --no-deps --document-private-items` gives the
  same 23 diagnostics on base and patched, all pre-existing. The only difference is the file
  name of the one that moved (`multipart.rs` → `multipart/knobs.rs`). No new broken link.
- **Move check.** I ran `git diff --color-moved=plain --color-moved-ws=allow-indentation-change
  c4644a2` with the new files added via `git add -N`. The only lines it does not paint as
  moved are:
  - on the `+` side, item 1's 22 `mod`/`pub use` lines and item 4's 22 `pub(super)` lines;
  - on the `-` side, 17 of those 22 widened lines in their original spelling (the other five,
    `Budget`'s fields, match identical `w_ref: u64`-style lines elsewhere, so git paints them
    as moved);
  - item 5's `mod tests {` / `mod tests;`.

  Items 2 and 3 (`use super::*;` and blank separators) are painted as moved only because
  identical lines were removed, which is why they are listed explicitly above.
- **Format.** `cargo fmt --all -- --check` is clean. That is the target's commit-time
  formatter; the repo has no `rustfmt.toml`, so rustfmt runs with its defaults.

## Refuting my own test (forced)

This is a move-only refactor. The brief's Verification posture (a) says it has "no red to
flip", and the regression net is the moved tests themselves.

- **(a) Genuine red?** Not in the usual sense, and I won't claim one. Reverting the split puts
  the tests back at their old paths, where they also pass. The success criterion is a
  structural property, and it does go red→green. At base `wc -l` reports
  `multipart.rs` 6773 and `stage.rs` 2617, both over 2,500. After the patch the largest file
  is `stage.rs` at 2,421. Every other red condition in the Falsifiability line was checked
  directly: compile, a crate outside scope needing an edit, a test failing in its new
  location, a non-moved hunk outside Scope.

  **Mutation probe (actually run).** To show the relocated net still binds production at
  its new location, I applied five one-line mutations to moved production code and ran
  the gate runner (`./engine/xtask.sh ci`) again. It went red, exit 1. In `wyrd-core --lib`,
  `test result: FAILED. 73 passed; 6 failed`. Each mutation turned exactly its own module's
  test red:
  - `session.rs:521`, `open_teardown`'s `checked_add(1)` → `(2)`: red
    `session::open_teardown::only_an_open_session_has_a_teardown_and_its_obligation_matches_its_key`,
    panic at `session.rs:834`.
  - `session.rs:656`, `completed`'s `checked_add(1)` → `(2)`: red
    `session::flip_records::only_a_completing_session_completes_one_epoch_on_with_its_attempts_kept`,
    panic at `session.rs:974`.
  - `session.rs:607`, `with_segments_written`'s bound `MAX_SEGMENT_INDEX + 1` →
    `MAX_SEGMENT_INDEX`: red `session::segment_cursor::the_cursor_moves_up_to_the_decode_bound_and_never_past_it`,
    panic at `session.rs:1086`.
  - `admission.rs:406`, `release_one`'s `checked_sub(1)` → `(2)`: red
    `admission::admission_release::release_one_lowers_the_count_by_one_and_never_below_zero`,
    panic at `admission.rs:488`.
  - `stage.rs:1967`, `Late::Refused` judged as `Some(output)`: red
    `stage::tests::an_answer_ready_when_an_early_wait_finds_the_deadline_passed_is_judged_by_late`
    and `…_when_the_deadline_passes_during_a_renewal_is_judged_by_late`, panics at
    `stage/tests.rs:158` and `:177`.

  The three tests these mutations do not touch stayed green: the other `open_teardown` test,
  the other `flip_records` test, and `stage::tests::work_never_polled_is_not_started_past_its_deadline`.
  The DST tier also went red as collateral (15 failures in `wyrd-dst --test custodian`). I
  then restored the tree by re-running `split.py`. `git diff c4644a2` is `cmp`-identical to
  `patch.diff`, the content the green gate run tested, and none of the mutated spellings
  remain.
- **(b) Production path?** Yes. The moved tests are the original test code, byte for byte.
  They call the production items in their new homes (`SessionRecord::open_teardown` /
  `completed` / `with_segments_written` in `session.rs`, `AdmissionRecord::release_one` in
  `admission.rs`, `Stager::renewing` in `stage.rs`), with no mock or copy. The mutation probe
  above shows each one binding that code.
- **(c) Fixture includes the fault?** Not applicable in the fault-injection sense: there is
  no fault, no nemesis and no backend here. The "fixture" is the whole workspace, and
  `cargo xtask ci` builds and tests every crate that names a `multipart` path (gateway-core,
  custodian, server, dst under madsim). Nothing is curated out.

## Out of scope, noticed (for the human)

- **Stale line citations in comments.** After the move these cite lines that no longer hold
  the code they name. Scope forbids comment rewrites, and the patch may not touch other
  crates, so they are left as is:
  - `crates/core/src/multipart/complete.rs:232` and `:1001`, `multipart.rs:2276-2285`
  - `crates/custodian/tests/staged_protection.rs:649`, `:675`, `:1715`
  - `crates/custodian/src/reconstruction/staged.rs:640`, `:642`
  - `docs/design/proposals/draft/0017-blackbox-validation-tool.md:938` (`multipart.rs:1139-1144`)

  Several of them were already off before this patch. A follow-up could repoint them to
  item names.
- **The root header (`multipart.rs:1-154`) still says "this file"** (`:5-6`, `:8`, `:16`,
  `:104`). Read now, that means "this module". Left verbatim per Scope ("comment rewrites"
  are not permitted).
- **Rustdoc already fails on the base**, with 23 pre-existing errors: `metadata.rs` 15,
  `write.rs` 3, `read.rs` 2, `erasure.rs` 1, `multipart/stage.rs` 1, `multipart.rs` 1. The
  `multipart.rs` one (`max_part_bytes` links to the private `one_value_bytes`) moves with
  its code to `knobs.rs`. `cargo doc` is not part of `cargo xtask ci`. The diagnostic set is
  identical before and after, apart from that relocated file name (see Verification).
- **Conflicts with #1098**, as the brief states. Any edit #1098 makes to `multipart.rs` will
  conflict with this move, so they belong in different waves.
