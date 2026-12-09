# Brief — issue 1083 / orphan-identity-cleanup-gate (split parent)

> The Plan artifact (docs 02 §PLAN), written by `split --accept` (issue #481):
> this bundle had no brief.md when its split was accepted — an iterate-to-Plan
> had archived it to `iteration-v9/brief.md`.

- **Slug:** orphan-identity-cleanup-gate
- **Track:** alpha
- **Defect:** decomposed instead of built as one cycle: the slice was judged to be more
  than one shippable outcome. The seams are set out in `split-proposal.md`; the
  original defect and scope are in `iteration-v9/brief.md`.
- **Success criterion:** the slice is decomposed, not built here — the child bundles
  issue_1175, issue_1176 each carry their own brief, and together they cover
  the goal of `iteration-v9/brief.md`. No patch lands in this bundle; each child is verified
  by its own cycle.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Scope:** decomposition only: no patch, test or gate run belongs to this bundle. / out
  of scope: building any part of the original slice here — the child bundles
  carry that work.
- **External dependencies:** none
- **Disposition hint:** split
