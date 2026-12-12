No findings on either advisory lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the diff against the target source, including GC gating, cleanup paging and conditional writes, restore races, and test fixtures. Validation evidence comes from the frozen gate logs; builds and tests were not rerun. The documented deferrals to #1085 and #660 were respected.

<!-- pdca:leaf-complete -->
