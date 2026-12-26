#!/usr/bin/env bash
# engine/xtask.sh keeps the between-waves re-gate's output, and changes no verdict doing it.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin" "$tmp/wt"
touch "$tmp/wt/Cargo.toml"
printf '#!/bin/sh\necho "test boom ... FAILED"\necho "on stderr" >&2\nexit "${FAKE_RC:-0}"\n' >"$tmp/bin/cargo"
chmod +x "$tmp/bin/cargo"

fail() { echo "FAIL: $*" >&2; exit 1; }
run() {  # run <log dir> [VAR=value...] ; sets $rc and $out
  local dir="$1"; shift
  set +e
  out="$(env -u PDCA_BUNDLE PATH="$tmp/bin:$PATH" PDCA_WORKTREE="$tmp/wt" \
    PDCA_REGATE_LOG_DIR="$dir" "$@" "$here/../xtask.sh" ci 2>&1)"
  rc=$?
  set -e
}

run "$tmp/red" FAKE_RC=3
[[ $rc == 3 ]] || fail "red exit code not kept: $rc"
[[ "$out" == *"boom ... FAILED"* ]] || fail "output no longer reaches the driver"
grep -q "boom ... FAILED" "$tmp"/red/*.log || fail "failing test not logged"
grep -q "on stderr" "$tmp"/red/*.log || fail "stderr not logged"
grep -q "^exit: 3 " "$tmp"/red/*.log || fail "exit code not logged"

run "$tmp/green"
[[ $rc == 0 ]] || fail "green exit code not kept: $rc"

run "$tmp/bundle" PDCA_BUNDLE="$tmp"
[[ $rc == 0 && ! -e "$tmp/bundle" ]] || fail "a bundle's gate must not be logged here"

touch "$tmp/notadir"
run "$tmp/notadir/x" FAKE_RC=3
[[ $rc == 3 && "$out" == *"boom"* ]] || fail "an unwritable log must not stop the gate"
echo "ok"
