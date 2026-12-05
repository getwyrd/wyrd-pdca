# Adversarial review — issue 1143 / core-multipart-split

**Verdict: I could not refute this. I raise no NEEDS-HUMAN items.** The patch is move-only, and I checked that mechanically rather than trusting the gates. All references below are to the target at `$PDCA_TARGET`: the base commit `01b4857` (= origin/main `c4644a2`) with `patch.diff` applied. I applied `patch.diff` to a clean `git archive HEAD` copy and got a tree byte-identical to `$PDCA_TARGET/crates`, so the evidence below is about the patch itself.

## Refutation attempts (each failed)

- **Retyped or dropped code — not found.**
  - I compared the multiset of `+` lines against the `-` lines across all of `patch.diff`, normalising only `pub(super) `/`pub(crate) `.
  - Outside `stage.rs`, the match is **byte-exact**. The only unmatched lines are 11× `mod x;` and 11× `pub use x::*;` (`crates/core/src/multipart.rs:181-203`), 11× `use super::*;` (line 1 of each new file), two blank lines, and `mod tests;` (`crates/core/src/multipart/stage.rs:2421`).
  - Nothing was removed without being re-added.
- **Reordering within a moved block — not found.**
  - I aligned each new file against the old `multipart.rs` with `difflib`. Every file is one contiguous, in-order span, or two:
    - `error.rs` = old `:180-959`
    - `keys.rs` = `:960-1700`
    - `admission.rs` = `:1701-2170` + `:6744-6773`
    - `fence.rs` = `:2170-2283`
    - `session.rs` = `:2284-3094` + `:6441-6742`
    - `slot.rs` = `:3094-3220`
    - `part.rs` = `:3221-3533`
    - `retire.rs` = `:3534-4882`
    - `owned.rs` = `:4883-5171`
    - `answers.rs` = `:5172-5797`
    - `knobs.rs` = `:5798-6439`
  - Old `:1-179` stays as the module root. No line is lost, so no attribute or doc comment ended up attached to a different item.
- **Visibility widened beyond Scope — not found.**
  - There are 22 widenings, all private → `pub(super)`, e.g. `crates/core/src/multipart/admission.rs:19,42-46,100,212`, `crates/core/src/multipart/part.rs:14,75,108` and `crates/core/src/multipart/retire.rs:135,1178,1199`.
  - A `pub(super)` item in `multipart::<x>` is visible in exactly the scope a private item in `multipart` was: `multipart` and its descendants. So nothing became reachable that wasn't before.
  - Every `pub(crate)` in the new files was already `pub(crate)` on main.
- **A public path broke, or something became newly public — not found.**
  - I ran `cargo doc -p wyrd-core` before and after. `all.html` lists the **same 194** `multipart::*` items at the same paths. The extra HTML files after the patch are only rustdoc's redirect stubs for the private submodules.
  - The old file had no `#[doc(hidden)]`, `#[macro_export]` or `cfg`-gated public items that this check could miss.
- **The stage test dedent is not a pure move — refuted.**
  - `crates/core/src/multipart/stage/tests.rs:1-195` equals old `stage.rs:2422-2616` with exactly 4 leading spaces removed (`diff` is clean).
  - It contains no multi-line or raw string literals, so the dedent cannot change any string value.
  - The module path `multipart::stage::tests` is unchanged.
- **Tests pass for the wrong reason, or some went missing — not found.**
  - There are 11 multipart unit tests before and 11 after.
  - I re-ran `cargo test -p wyrd-core --lib multipart` on the patched copy: 11 passed, under the new paths `multipart::session::{open_teardown,flip_records,segment_cursor}::*` and `multipart::admission::admission_release::*`, with byte-identical bodies (`crates/core/src/multipart/session.rs:816-1114`, `crates/core/src/multipart/admission.rs:472-501`).
  - Nothing pins the old test paths: no nextest filter, no `.cargo/mutants.toml` entry for multipart, no `proptest-regressions/` and no insta snapshots.
- **Moved code depends on its file or module location — not found.**
  - The moved code has no `module_path!`, `file!`/`line!`, `type_name`, `include_str!`/`include_bytes!`, `#[path]`, `macro_rules!` or tracing macros.
  - The old `multipart.rs` had no inner `#![...]` lint attributes that would stop applying.
  - Name resolution is unchanged: no explicit `use` was added except `use super::*`, and the parent's private imports (`multipart.rs:156-172`) reach each child through it.
- **Intra-doc links broke — not found.**
  - CI does not run `cargo doc`, so I did, before and after, with and without `--document-private-items` and with `-W rustdoc::all`.
  - The warnings are identical (24/23 before, 24/23 after, all pre-existing). Two of them now point at the new locations (`knobs.rs:124`, `stage.rs:55`), with the same text.
- **Moved code escapes a repo guard — not found.**
  - The ADR-0035 statics gate scans `crates/core/src` recursively (`xtask/src/main.rs:1230-1231,1302-1314`), so the new `multipart/*.rs` files are covered.
  - No xtask guard hard-codes `multipart.rs`.
- **Success criterion:**
  - The largest file is `stage.rs` at 2,421 lines; the root is 203.
  - The largest inline test module is `flip_records`, about 133 lines.
  - The diff touches only `crates/core/src/multipart.rs` and `crates/core/src/multipart/`. ✓

## Where the gate rows claim more than they show (no action needed)

- **C4-verify "pass"** (`check-gates.json` row `C4-verify`) is **green-only**. Its own log says "PASS (green-only) … the per-fix RED can't be isolated". The brief already says there is no red by design. Treat it as a duplicate of C4-ci, not as red→green evidence. The behaviour-preservation claim actually rests on the byte-identity checks above.
- **T4-batch-review "0 blocking"** came from three passes of about 820–1,290 reasoning tokens each over a 689 KB diff. That is too little to have checked the move line by line, so it doesn't count as move evidence. The mechanical checks above stand in for it.

## Notes outside this diff's scope (not refutations, not NEEDS-HUMAN)

- **Stale citations into `multipart.rs`.** Comments still cite `multipart.rs:<line>`, e.g. `crates/custodian/src/reconstruction/staged.rs:640` (`:2491`), `crates/custodian/tests/staged_protection.rs:649,675,1715`, `crates/core/src/multipart/complete.rs:232,1001` (`:2276-2285`) and `docs/design/proposals/draft/0017-blackbox-validation-tool.md:938` (`:1139-1144`).
  - These were **already wrong on main**: old `:2491` is `WALL_CLOCK_SOURCE` and old `:2276-2285` is `require_canonical`.
  - After the move they all point past the end of the 203-line root.
  - The brief forbids edits outside the multipart paths, so this is a candidate follow-up issue (re-anchor the citations to item names), not a defect in this patch.
- **The module header still says "this file".** `crates/core/src/multipart.rs:5-8,104` says "This file is deliberately pure … use only what this file defines" and "This file is the key grammar plus the record shapes". It now describes the module, not the 203-line file. The brief's Scope forbids rewriting comments, so this is correct as shipped; a follow-up could reword it.

<!-- pdca:leaf-complete -->
