No introduced correctness defects found in the diff. One low-priority efficiency finding:

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/retirement.rs:280`: The routed flat-map path clones the base batch and materializes every inline orphan mark before checking the budget, then discards those marks when installing the obligation. The 100-chunk RS(6,3) case therefore formats and allocates 900 unused entries on each delete or overwrite; the temporary allocation grows with the full fragment count. Count the candidate operations before expanding marks, or stop expansion when a budget is crossed, and finish constructing the inline batch only when that route is needed (including the no-marker fallback).

<!-- pdca:leaf-complete -->
