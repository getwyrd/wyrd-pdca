# Wyrd PDCA — agent guidance

This file is the project guidance for every agent session at the repo root. Codex reads it
directly; `CLAUDE.md` imports it. It is **shared context, not a per-leaf role**. Each leaf's
role (planner / builder / reviewer / publisher / sign-off / act) comes from
`agents/<name>.md`, the canonical, vendor-neutral source for each role (Claude leaves get it
through the `.claude/agents/<name>.md` wrapper). Follow the role you are given there.

PDCA quality-cycle wrapping Wyrd's cargo xtask gates

This project runs the **PDCA quality cycle** ([PCDA/quality-cycle.md](PCDA/quality-cycle.md),
the reference model). Repo-specific concretizations are in [docs/INTEGRATION.md](docs/INTEGRATION.md) —
read it for tracker, branch targets, fixtures, and the conformance ruleset.

## The driver

`pdca` advances a result bundle through the cycle (`pdca status`, `pdca run <id>`,
`pdca signoff <id> --accept`, `pdca publish <id>`), or runs it as one continuous
Claude-driven flow (`pdca flow <id> [--from-csv …] [--no-publish] [--no-act]`). State is
the files in `results/issue_<id>/`; nothing is hidden in a database.

The driver is deterministic — **no model decides control flow**. The cycle has exactly
**four beats** (Plan · Do · Check · Act); models are invoked at **six leaves** *within*
them — review, sign-off and publish are all **steps of the Check beat**, not beats of
their own:

- **Plan** — planner (interactive): turns the human's documents into `brief.md`.
- **Do** — builder (headless): `patch.diff` + the named test + `build-notes.md`.
- **Check** — reviewer (headless, advisory) → sign-off (interactive, the human's OK)
  → publish (interactive, on accept: drafts the contribution artifacts; the driver
  then opens a **draft PR**).
- **Act** — act (interactive): cross-cycle process deltas.

The leaves fill *artifacts*; the state transitions, the gates, and the C6 accept-guard
stay deterministic code. Each leaf is configurable in `pdca.toml` (`[leaves.*]`,
`mode = stub|command`, `interactive`); `PDCA_LEAVES_MODE=stub` forces the offline
placeholders for CI / `make`. In `pdca flow`, an accept continues to publish then
optional Act; `--no-publish` stops at COMPLETE.

## STOP discipline (every leaf)

You may open a **draft** PR and `git push`, but you MUST NOT mark a PR ready, merge it, or
approve it — `gh pr ready`, `gh pr merge`, and `gh pr review --approve` are the human's
Check sign-off, not the model's. This is enforced mechanically too: the driver puts a
guarded `gh` shim first on `PATH` that refuses those calls (single-sourced from
`.claude/hooks/builder_guard.py`).
The Claude `builder` subagent (`.claude/agents/builder.md`) also runs that script as a
PreToolUse hook, which blocks `gh pr ready` / `gh pr merge`.

## One PR per issue

Each issue gets its own branch and its own PR, linked with one `Closes #N` line. Do not
bundle several issues into one PR, even when asked to work through a list of them. Where two
issues change the same code, stack the PRs (each built on the one before) or order them, and
state the merge order.

## Boundaries (for a leaf the driver started)

- Write only the artifacts your role names, where the prompt tells you to. The builder
  writes `patch.diff`, the test and `build-notes.md` into its own output directory
  (`$PDCA_DO_OUTPUT`), never into the bundle — the driver copies them in after it exits.
  Every other role writes into the bundle directory the prompt gives it (e.g.
  `check-review.md`, `commit-msg.txt`, `pr-description.md`). Do **not** branch, push, or
  open PRs yourself — the deterministic `pdca` steps do the git/PR mechanics after you
  finish.
- Ground `path:line` citations on `$PDCA_TARGET` / `$PDCA_WORKTREE` (the driver sets them);
  do not search unrelated checkouts on the machine.

## Do (the builder leaf) — your scope when implementing

- Read **`brief.md` only**. Produce `patch.diff`, the test the brief names, and
  `build-notes.md` (your rationale — withheld from the reviewer by the driver).
- The test must fail pre-fix and pass post-fix. Cite `path:line` on the target
  branch for every change.
- **STOP discipline:** you MAY push to a feature/draft branch and open a draft PR
  (useful for CI). You MUST NOT mark a PR ready or merge it (see *STOP discipline* above).

## Check sign-off (human) — not the model's to perform

The driver assembles `SUMMARY.md` and stops at AWAITING_SIGNOFF. The human clears
§6 NEEDS-HUMAN, weighs the advisory review, and records §9. `pdca signoff
--accept` refuses while §6 has open items (C6). On an accept, **publish** (Check's
closing step) drafts the commit-msg + PR description and the driver opens a **draft
PR** — it never marks ready or merges; that stays the human's. `pdca publish <id>`
runs it standalone; `pdca flow` does it automatically on accept (`--no-publish` to skip).

## Act (human) — separate, cross-cycle

Process improvement (ruleset/template/gate/skill deltas) runs across frozen
bundles on a cadence, recorded in `process/act-log.md`. It never
re-decides a contribution's disposition.

See `docs/INTEGRATION.md` (this repo's concretizations) and `PCDA/quality-cycle.md` (the
reference model) for the full contract.
