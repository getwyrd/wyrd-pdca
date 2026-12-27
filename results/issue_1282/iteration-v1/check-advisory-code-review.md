- NEEDS-HUMAN [impl] — `crates/metadata-conformance/src/lib.rs:1752`: The new shared clause rejects legal short, non-terminal pages. With limit 4 or 5, a backend may return only `ceiling:a` with `next = Some(ceiling:a)`; the assertion at line 1753 fails before following that cursor. A page containing A and the oversized K also fails the subsequent whole-population comparison, although B and C remain reachable. The contract only imposes an upper bound (`crates/traits/src/lib.rs:1592`, `crates/traits/src/lib.rs:1621`), and the existing short-page regression explicitly preserves this freedom (`crates/metadata-conformance/tests/scan_page_demonstrated_red.rs:306`). Validate these limits through the existing `assert_walk_past` helper and add a ceiling-aware short-paging test double, so conforming backends remain accepted.

The frozen T4 gate's separate scan-order finding is not supported: `ValueCeilingExceeded::admissible` explicitly requires key order for both scan operations (`crates/traits/src/lib.rs:362`). The comparisons at `crates/metadata-conformance/src/lib.rs:1742` and `crates/metadata-conformance/src/lib.rs:1841` enforce that existing requirement; sorting before comparison would weaken it.

No additional correctness, reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no gates were rerun.

<!-- pdca:leaf-complete -->
