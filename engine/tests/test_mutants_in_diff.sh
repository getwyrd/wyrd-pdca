#!/usr/bin/env bash
# Tests for scripts/mutants-in-diff's argument assembly (#303): the pinned --timeout, -j,
# the per-job memory caps scaled by MUTANTS_JOBS, input validation, and the unwrapped
# fallback when no user systemd exists. cargo, cargo-mutants and systemd-run are stubs that
# print their argv — nothing is built.
#
#   engine/tests/test_mutants_in_diff.sh   # exits 0 iff all cases pass
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MID="$HERE/../../scripts/mutants-in-diff"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
fail=0
check() { # <name> <expected-substring> <actual>
  if [[ "$3" == *"$2"* ]]; then echo "ok   - $1"; else
    echo "FAIL - $1"; echo "  expected to contain: [$2]"; echo "  actual: [$3]"; fail=1
  fi
}

mkdir -p "$TMP/bin" "$TMP/wyrd" "$TMP/bundle"
touch "$TMP/wyrd/Cargo.toml" "$TMP/bundle/patch.diff"
printf '#!/bin/sh\nexit 0\n' > "$TMP/bin/cargo-mutants"
printf '#!/bin/sh\necho "cargo $*"\n' > "$TMP/bin/cargo"
# systemd-run: the `-- true` probe succeeds unless NO_SYSTEMD is set; the real call echoes argv.
cat > "$TMP/bin/systemd-run" <<'EOF'
#!/bin/sh
for a; do last="$a"; done
if [ "$last" = true ]; then [ -z "${NO_SYSTEMD:-}" ]; exit $?; fi
echo "systemd-run $*"
EOF
chmod +x "$TMP/bin/"*

run() { env PATH="$TMP/bin:/usr/bin:/bin" PDCA_WORKTREE="$TMP/wyrd" PDCA_BUNDLE="$TMP/bundle" "$@" "$MID" 2>&1 || true; }

out="$(run)"
check "defaults: pinned 300s timeout"         "--timeout 300" "$out"
check "defaults: one job"                     "-j 1" "$out"
check "defaults: 8G/16G scope"                "MemoryHigh=8G -p MemoryMax=16G" "$out"
check "defaults: CARGO_BUILD_JOBS=4 announced" "CARGO_BUILD_JOBS=4" "$out"

out="$(run MUTANTS_JOBS=3 MUTANTS_MEMORY_HIGH=10G MUTANTS_MEMORY_MAX=20G MUTANTS_TIMEOUT=120 CARGO_BUILD_JOBS=8)"
check "3 jobs: caps scale per job"            "MemoryHigh=30G -p MemoryMax=60G" "$out"
check "3 jobs: -j 3"                          "-j 3" "$out"
check "override timeout"                      "--timeout 120" "$out"
check "override build jobs"                   "CARGO_BUILD_JOBS=8" "$out"

out="$(run MUTANTS_MEMORY_MAX=16GB)"
check "bad memory unit refused"               "must be <N>G" "$out"
out="$(run MUTANTS_JOBS=0)"
check "zero jobs refused"                     "not a positive integer" "$out"

out="$(run NO_SYSTEMD=1)"
check "no user systemd: unwrapped, warned"    "running WITHOUT a memory bound" "$out"
check "no user systemd: cargo runs directly"  "cargo mutants --in-diff" "$out"

printf -- '- **Slug:** s\n- **Move-only:** yes\n' > "$TMP/bundle/brief.md"
out="$(run)"
check "move-only brief: deferred"             "PDCA-DEFERRED: move-only refactor" "$out"
case "$out" in *"cargo mutants"*) echo "FAIL move-only brief still ran cargo mutants"; fail=1 ;; esac
printf -- '- **Slug:** s\n- **Move-only:** no\n' > "$TMP/bundle/brief.md"
out="$(run)"
check "Move-only: no still runs"              "cargo mutants --in-diff" "$out"

exit $fail
