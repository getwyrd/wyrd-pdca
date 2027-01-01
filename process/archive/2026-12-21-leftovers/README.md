# Leftover local work, archived

Kept for reference only. Nothing here is read by the driver.

- `results/`: the versions of the 670 and 1098 bundle files from a snapshot taken before the
  0.60 upgrade that differ from, or are missing in, the live `results/` folder. They carry a
  2026-12-16 sign-off (`discontinued`; landed by PR #1216 and #1220). The live records say
  `merged-wider` and have the fuller history. Commit `6cfb0f5a`.
- `size-logic-draft.patch`: uncommitted edits, an early draft of counting only logic toward
  the size budget. The live code does this differently. The patch applies to commit `2c9c9bec`.
