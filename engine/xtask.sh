#!/usr/bin/env bash
# Delegate a PDCA gate to Wyrd's single-sourced gate runner, `cargo xtask` (ADR-0016).
#
# PDCA runs gate commands from THIS project's root (`pdca_harness.gates` uses
# `cwd=cfg.root`), but `cargo xtask` must run inside the Wyrd checkout. This wrapper is
# the one place that knows where that checkout is: it `cd`s there and execs
# `cargo xtask "$@"`. It re-declares NO gates — Wyrd owns every gate definition; PDCA
# only orchestrates this runner (`[gates] runner = "./engine/xtask.sh"`, subcmd = "ci").
#
# Where it runs, in priority order:
#   1. $PDCA_WORKTREE — the per-cycle git worktree the driver creates for Do/Check when
#      worktree isolation is on ([driver].worktree, native since eduralph/pdca-harness#94,
#      v0.30.0). The gate MUST test the SAME tree the builder edited, so this wins.
#   2. $WYRD_REPO — explicit override for a bespoke setup.
#   3. ../wyrd — the sibling primary checkout (isolation off, or a --working-tree run).
# A cycle never mutates the human's checkout: with isolation on, (1) is a throwaway
# worktree; only an explicit isolation-off run touches ../wyrd directly.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
wyrd_repo="${PDCA_WORKTREE:-"${WYRD_REPO:-"$(cd "$here/../../wyrd" 2>/dev/null && pwd || true)"}"}"

if [[ -z "$wyrd_repo" || ! -f "$wyrd_repo/Cargo.toml" ]]; then
  echo "xtask.sh: Wyrd checkout not found (looked for a Cargo.toml at '${wyrd_repo:-<unset>}')." >&2
  echo "          Expected \$PDCA_WORKTREE (set by the driver), \$WYRD_REPO, or a sibling ../wyrd." >&2
  exit 2
fi

# Resolve cargo even when launched without ~/.cargo/bin on PATH (CI, cron, the driver's
# non-interactive subprocess). See engine/lib/ensure-cargo.sh.
# shellcheck source=lib/ensure-cargo.sh
. "$here/lib/ensure-cargo.sh"
ensure_cargo || exit $?

cd "$wyrd_repo"

# The between-waves re-gate keeps no output (eduralph/pdca-harness#1251), so keep it here.
# It is the one `ci` run with a worktree and no bundle; a bundle's gates have gate-logs/.
# Remove this block once the harness version in use saves that output itself.
log=""
if [[ "${1:-}" == ci && -n "${PDCA_WORKTREE:-}" && -z "${PDCA_BUNDLE:-}" ]]; then
  log="${PDCA_REGATE_LOG_DIR:-$here/../logs/regate}/$(date -u +%Y%m%dT%H%M%SZ)-$$.log"
  mkdir -p "${log%/*}" && : >"$log" || log=""   # no log is no reason to fail the gate
fi
[[ -n "$log" ]] || exec cargo xtask "$@"

# Diagnostics only: nothing here may change the gate's exit code.
snapshot() {
  echo "--- $1: $(date -u +%FT%TZ)"
  echo "load: $(cat /proc/loadavg 2>/dev/null || true)"
  free -h 2>/dev/null || true
  df -h . "${TMPDIR:-/tmp}" 2>/dev/null || true
}
{
  echo "tree: $wyrd_repo"
  echo "commit: $(git log -1 --format='%H %s' 2>/dev/null || true)"
  echo "changed files: $(git status --porcelain 2>/dev/null | head -20 || true)"
  env | grep -E '^(PDCA_[A-Z_]+|TMPDIR|RUSTFLAGS|CARGO_TARGET_DIR|CARGO_BUILD_JOBS|MADSIM_[A-Z_]+)=' | sort || true
  snapshot start
} >>"$log" 2>&1

set +e
cargo xtask "$@" 2>&1 | tee -a "$log"
rc=${PIPESTATUS[0]}
set -e

# A run killed at the gate's timeout stops above this line: no "exit:" means it never ended.
{ snapshot end; echo "exit: $rc after ${SECONDS}s"; } >>"$log" 2>&1 || true
exit "$rc"
