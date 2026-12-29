# Brief — issue 1183 / k3-steady-marks-ahead-of-the-lap

- **Slug:** k3-steady-marks-ahead-of-the-lap
- **Track:** alpha
- **Defect:** test K3 of the orphan-identity cleanup claims to check the cleanup's bound while new marks
  keep arriving ahead of it, but they stop arriving ahead. The cleanup walks the mark ledger in key order,
  `orphan:<server>:<chunk>:<index>`. The marks K3 adds before each pass sit on servers 0 to 2 with chunk
  ids below the stale ones (`crates/custodian/src/orphan_identity/tests.rs:594-635`), so once the walk
  passes a server they land behind it. Measured when the issue was filed: 6, 4, 2, 0 marks ahead on
  passes 1 to 4. The bound at `:618` assumes 6 on every pass, so it is not tested under steady load.
- **Success criterion:** in K3, exactly `K3_ADDED` marks land ahead of the walk's stored position before
  **every** pass, up to the one that writes the marker. The test asserts that number on each pass, by
  comparing the keys of the marks just added with the position stored in the lap record (the start of the
  ledger while there is none). The marker is written within `⌈L / (W − a)⌉ + 1` = 5 passes and **not**
  within the bound that ignores the added marks, `⌈L / W⌉ + 1` = 4. The test asserts both, for each of the
  two namespace sizes, and that both take the same number of passes. Every added mark still comes from a
  production delete and a production overwrite. `cargo xtask ci` is green.
- **Falsifiability:** the per-pass assertion is what can fail. Add it first with today's keys and it goes
  red on the second pass (4 ahead, not 6). Quote that red in `build-notes.md`. Second check: put the
  bound that ignores the marks (4) in place of the real one, and the test must fail. Quote that too. Four
  passes is no evidence: the defective fixture finishes in four already. With six marks ahead before every
  pass, four windows read exactly 40 + 4 × 6 = 64 entries, the fourth is full, and a full window does not
  end the lap (`crates/custodian/src/orphan_identity.rs:1159-1174`). So the lap ends on pass five. Any other
  count means that the marks do not land as described, or that this reasoning is wrong: say which.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** shares no file with another bundle of this batch (#1181 edits
  `orphan_identity.rs`, not its `tests.rs`). Intake cap: the human overrode the cap for this id on
  2026-12-28; it is bundle 11 of 6 in track alpha.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** the fixture and assertions of K3. / out of scope: any production change; the bound itself; the
  other tests of the module. If steady marks show that the documented bound does **not** hold, stop and say
  so in `build-notes.md` with the numbers: that is a new defect, not something to tune the constants around.
- **Repro instruction:** in `passes_to_the_marker`, before each pass, count the marks added in that round
  whose key sorts after the stored lap position.
- **External dependencies:** none
- **Test file:** `crates/custodian/src/orphan_identity/tests.rs` (existing, changed in place: K3 uses the
  module's private pass function and lap record, which a file under `tests/` cannot reach).
- **Verification posture:** test-only. Nothing in production changes, so the verify gate has no fix to
  revert and no added test file, and will report green only (its `--classify` on this file set names no
  added test). The red is the one Do demonstrates with today's keys, as above. The test itself runs at
  Check in `cargo xtask ci`. Nothing is deferred.
- **Citations expected:** path:line on the target branch for every change. The key order is that of
  `orphan_key` (`crates/core/src/metadata.rs:464`): the text of the key, so server 10 sorts before
  server 9. Note that all six positions must stay ahead: a chunk spread over several servers has marks the
  walk passes one server at a time.
- **Prior-art check (triage cycles):** by path. Found in the Check of #1176 (PR #1178). Later commits to
  the file did not touch K3's keys, no open PR touches it, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): the finding holds; brief revised. Four passes no longer counts as success. The test must assert
more than four and at most five passes at both sizes, and Do must show it failing with the bound of four.
