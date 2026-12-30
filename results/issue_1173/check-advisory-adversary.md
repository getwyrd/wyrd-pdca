# Adversarial review — issue 1173 / listing-order-across-pages

**Result: I could not refute the fix or its red→green proof.** One item is for the human: the class change is wider than the brief says.

Line numbers are for the patched files unless marked "base". I built the patch in a scratch clone at `6ee83b6` (main `40298bb` plus #1105), the tree the gates ran on. `$PDCA_TARGET` itself is unpatched main.

## For the human

- NEEDS-HUMAN [human] — `crates/validate/src/s3/document.rs:331`: more than one case moves from `oracle` to `protocol`. The brief says the patch "changes the class of one case" (a repeated key that also goes backwards) and puts how "an unknown key or a missing key is judged" out of scope. I ran the binary on the base and on the patch, with `s1/1` on page 1 of the sweep's `ListObjectsV2`. Each of these final second pages was `oracle` on the base and is `protocol` now:
  - `[s1/00-never]`, a key the run never wrote;
  - `[s1/0]` listed with size 5 instead of 0;
  - `[s1/0, s1/zz-never]`, where the FAIL line no longer names the never-written key; the base's did.

  All of them still end in FAIL, so no defect is hidden. The behaviour follows the brief's own rule ("judged before its entries are compared with what the run wrote"), and the patch documents that rule in `docs/design/architecture/05-building-block-view.md:346`. The decision is whether to accept the rule for every backwards page, not only for the repeated key named in the sign-off note.

## Tried and could not refute

- **Red→green, client.** Reproduced. With `crates/validate/src` reverted and the tests kept, 4 of 5 tests in `crates/validate/tests/s3_client_listing_order.rs` fail because the whole out-of-order listing comes back as `Ok`. The fifth, (d), is the pass-through control. All 5 pass with the fix. They drive the production `S3Client` over loopback.
- **Red→green, binary.** `C4-verify` never ran a red leg for the new legs in `crates/validate/tests/smoke_loopback.rs:2488`, `:2501` and `:2508`, so I did. All three fail on the base: the two order legs end INCONCLUSIVE on the cut third page, and the repeated-key leg has no `protocol` failure. All three pass with the fix.
- **Red `C4-diff-cov` row (67.4%).** Not a real gap. The gate measures only the new test file, and the 14 missed lines are the single-page methods and `smoke`'s use of them. For the lines that carry the fix, `smoke_loopback.rs` does the checking: passing `None` for `after` at `crates/validate/src/smoke.rs:788` (v2) or `:793` (v1) fails the matching legs.
- **Weak assertions.** Two more hand mutations were caught. Using the first key instead of the last in `crates/validate/src/smoke/observe.rs:308` fails all three smoke legs. Changing `<` to `<=` at `document.rs:331` fails (d) and the existing `oracle` leg at `smoke_loopback.rs:2330`. `C5-mutants` is still pending; I did not run a sweep.
- **Boundary repeat in version 1 through the binary.** `[s1/0, s1/1]` then `[s1/1]`, with a `NextMarker` that sorts before both, is still `oracle`, as on the base. A never-written key that keeps the order is also still `oracle`.
- **Empty pages and "last key" as the greatest.** Both walks take the last key from all entries so far (`crates/validate/src/s3/verbs.rs:779`, `observe.rs:308`), so an empty page does not reset it. Each accepted page ascends and starts no earlier than that key, so the last key is always the greatest.
- **Missed callers.** The other page calls, the run-prefix guard and the probe-bucket checks (`smoke.rs:331`, `:662`, `:821`), read one page and never follow it, so passing `None` is right.

## Note on merge order

- `docs/design/architecture/05-building-block-view.md:343`: the patch does not apply to main `40298bb` without #1105. Only this docs hunk fails; the code hunks apply. The brief lists #1105 as a conflict but also says "None needs another", so land #1105 first or rebase the docs hunk.

<!-- pdca:leaf-complete -->
