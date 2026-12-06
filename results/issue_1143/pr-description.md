## Summary
**User impact:** none at runtime; this is a maintainer-facing change. Behaviour and every public
path are unchanged. Multipart changes become cheaper to review, because no file in the module is
over 2,500 lines anymore.

`crates/core/src/multipart.rs` had grown to 6,773 lines. Every change to the multipart
protocol meant reading all of it, both in review and whenever a tool loads the file for
context. This PR splits it into eleven modules along the section banners the file already
had. It changes no behaviour and no public path.

Reported in [#1143](https://github.com/getwyrd/wyrd/issues/1143). Part of #1139, which splits
the four largest source files one PR at a time.

## What to look at
- **`crates/core/src/multipart.rs`** (now 203 lines): the header docs, imports and the six
  existing `pub mod`s are untouched. Below them are 11 private `mod x;` and 11 `pub use x::*;`.
  The glob re-exports are what keep every `multipart::Foo` path resolving for callers.
- **Read the diff with moves highlighted:**
  `git diff --color-moved=plain --color-moved-ws=allow-indentation-change origin/main...`.
  Apart from moved blocks, the only lines are `mod`/`use` declarations, `pub use`
  re-exports and `pub(super)` visibility.
- **`crates/core/src/multipart/stage.rs`** was already 2,617 lines. Its inline `mod tests`
  moves to `stage/tests.rs`, which keeps the test path `multipart::stage::tests::*`.

| Was (`multipart.rs` on `main`) | Now |
|---|---|
| `:181-959` errors (`RecordError`) | `multipart/error.rs` |
| `:961-1700` validated components, keys, `retire:` grammar | `multipart/keys.rs` |
| `:1702-2169` admission ledger | `multipart/admission.rs` |
| `:2171-2283` restore-fence generation | `multipart/fence.rs` |
| `:2285-3093` session record (+ its three test modules) | `multipart/session.rs` |
| `:3095-3220` slot record | `multipart/slot.rs` |
| `:3222-3533` part record + summary | `multipart/part.rs` |
| `:3535-4882` retirement obligation | `multipart/retire.rs` |
| `:4884-5171` owned staging entry | `multipart/owned.rs` |
| `:5173-5797` ETag, typed outcomes, answer table | `multipart/answers.rs` |
| `:5799-6439` protocol numbers | `multipart/knobs.rs` |

## Verification
- **No caller changed.** The diff touches only `crates/core/src/multipart.rs` and
  `crates/core/src/multipart/`. The rest of the workspace and every integration test compiles
  against it unchanged.
- **Behaviour unchanged.** `cargo xtask ci` (fmt, clippy, build, test, deny, conformance) is
  green on the patched tree, with no test edited except in location.
- **The move is exact.** Each source span was checked line for line against its destination.
  The only base lines not carried over are blank separators between spans and the closing `}`
  of `stage.rs`'s old `mod tests`.
- **Sizes.** No file under `crates/core/src/multipart*` is over 2,500 lines (largest:
  `stage.rs`, 2,421), and no inline test module left in a production file is over 300 lines.

Fixes #1143
