#!/bin/bash
# factory/check.sh <task> [<base commit>]: runs a task's checks outside Sol's sandbox, in the current
# worktree: build, the default tests, clippy, fmt, and the `slow:` tests of each test file the task
# touched since <base>, each a module of the `it` binary (app: with the `driver` feature). Never
# `front:`, `timing:` or `real:` ones. An app task also runs the driver build's default tests
# (step `driver`): on the Mac directly, on Linux under `dbus-run-session xvfb-run -a` with an
# openbox ready (as app/scripts/linux-test.sh); with no display to be had (no `xvfb-run`) only
# `--features driver --lib`, and the log says the window tests were skipped.
# impl.sh runs it after every Sol run; a cloud foreman runs it after the implementer agent; a
# validator reruns it after its own fixes. Dev tasks first check and fixture-test the ignored
# allowlist vendor tree, before compiling, and run the durable library's `durable-test` step.
# Log: factory/runs/<task>.check.log of the main checkout.
# Prints `CHECK PASS <commit>` or `CHECK FAIL <commit>: <steps>`; exits 1 on a failure.
set -u
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
F=$(cd "$(dirname "$0")" && pwd); W=$(dirname "$F")
R=$(dirname "$(git -C "$W" rev-parse --path-format=absolute --git-common-dir)")/factory/runs
ID=$1 BASE=${2:-$(git -C "$W" merge-base HEAD main)} T=$F/tasks/$1.md  # no base: since main
SUB=$(sed -n 's/^Subsystem: *//p' "$T" | head -1)
[ -n "$SUB" ] && [ -d "$W/$SUB" ] || { echo "no Subsystem in $T" >&2; exit 2; }
mkdir -p "$R"; LOG=$R/$ID.check.log
# Tests never touch the person's real home (S58 created ~/.watane on the Mac).
WATANE_HOME=$(mktemp -d); export WATANE_HOME; trap 'rm -rf "$WATANE_HOME"' EXIT
cd "$W/$SUB" || exit 2
HEAD=$(git rev-parse --short HEAD); [ -n "$(git status --porcelain -- .)" ] && HEAD="$HEAD+dirty"
FAILED=()
echo "# $ID at $HEAD, base $BASE, $(date)" > "$LOG"
step() {  # step <name> <command...>: runs it, logs it, records a failure
  echo "== $1: ${*:2}" >> "$LOG"
  "${@:2}" >> "$LOG" 2>&1 || { FAILED+=("$1"); echo "== $1 FAILED" >> "$LOG"; }
}
# names of the tests in a file whose ignore reason starts with $2 (slow, front, ...)
names() { awk -v r="#[ignore = \"$2:" 'index($0,r){f=1;next} f&&/fn [a-z0-9_]+/{match($0,/fn [a-z0-9_]+/);print substr($0,RSTART+3,RLENGTH-3);f=0}' "$1"; }
CLIPPY=(cargo clippy --all-targets -- -D warnings); FEAT=(); GUI=()
if [ "$SUB" = dev ]; then
  step vendor-check python3 "$W/dev/scripts/check_vendor.py"
  if [ ${#FAILED[@]} -ne 0 ]; then
    echo "dev/allowlist/vendor is stale; run dev/scripts/vendor.sh" >&2
    echo "CHECK FAIL $HEAD: ${FAILED[*]} (log $LOG)" | tee -a "$LOG"
    exit 1
  fi
  step vendor-test python3 "$W/dev/scripts/test_check_vendor.py"
fi
case $SUB in
  app) CLIPPY=(cargo clippy --all-targets --features driver -- -D warnings); FEAT=(--features driver); GUI=(gui) ;;
  dev) CLIPPY=(cargo clippy --all-targets --all-features -- -D warnings)
       cargo build -q -p watane-host >> "$LOG" 2>&1; export WATANE_BIN=$W/target/debug/watane ;;
esac
# gui <command...>: runs it where windows can open: directly on the Mac or when a $DISPLAY exists,
# else on Linux in a private X server with a window manager ready, as app/scripts/linux-test.sh
gui() {
  if [ "$(uname)" = Darwin ] || [ -n "${DISPLAY:-}" ] || ! command -v xvfb-run >/dev/null 2>&1; then "$@"; return; fi
  dbus-run-session xvfb-run -a bash -c '
    openbox >/dev/null 2>&1 & wm=$!; end=$((SECONDS + 30))
    until xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null | grep -q "window id # 0x"; do
      kill -0 "$wm" 2>/dev/null && [ "$SECONDS" -lt "$end" ] || { echo "openbox failed to become ready" >&2; exit 1; }
      sleep 0.1
    done
    "$@"; r=$?; kill "$wm" 2>/dev/null; exit $r' bash "$@"
}
step build cargo build
step test cargo test --no-fail-fast
if [ "$SUB" = dev ]; then
  step durable-test cargo test -p watane-durable --lib
fi
if [ "$SUB" = dist ]; then
  step release-proof python3 -m unittest discover -s release-proof/tests -v
fi
if [ "$SUB" = app ]; then
  if [ "$(uname)" != Darwin ] && [ -z "${DISPLAY:-}" ] && ! command -v xvfb-run >/dev/null 2>&1; then
    echo "window tests skipped: no xvfb-run on this Linux, driver step runs --lib only" >> "$LOG"
    step driver cargo test --no-fail-fast --features driver --lib
  else
    step driver gui cargo test --no-fail-fast --features driver
  fi
fi
step clippy "${CLIPPY[@]}"
step fmt cargo +nightly fmt --check  # nightly: rustfmt.toml sets nightly-only options
# every source file opens with a `//!` line: what it is for, and its TECHNICAL section
step moddoc sh -c 'r=0; for f in $(find src -name "*.rs"); do head -1 "$f" | grep -q "^//!" || { echo "no //! module doc: $f"; r=1; }; done; exit $r'
# a new or changed dependency: licence, source and ban rules (deny.toml); advisories only on main
[ -n "$(git diff --name-only "$BASE" -- "$W/Cargo.lock")" ] && step deny cargo deny check bans licenses sources
# integration tests are modules of one binary, tests/it/main.rs (factory/README.md, test kinds)
step one-binary sh -c 'for f in tests/*.rs; do [ -e "$f" ] && { echo "$f: make it tests/it/$(basename "$f") with a mod line in tests/it/main.rs"; exit 1; }; done; exit 0'
for f in $(git diff --name-only "$BASE" -- tests/ | grep -E '^'"$SUB"'/tests/it/.+\.rs$' | grep -v '/it/main\.rs$'); do
  p=$W/$f; [ -f "$p" ] || continue
  [ -n "$(names "$p" slow)" ] || continue
  SKIP=(); for n in $(names "$p" front; names "$p" timing; names "$p" real); do SKIP+=(--skip "$n"); done
  # every ignored test of the file's module except front, timing and real: its slow ones
  m=${f#*/tests/it/}; m=${m%.rs}; m=${m//\//::}
  step "slow $m" ${GUI[@]+"${GUI[@]}"} cargo test ${FEAT[@]+"${FEAT[@]}"} --test it -- --ignored "$m::" ${SKIP[@]+"${SKIP[@]}"}
done
if [ ${#FAILED[@]} -eq 0 ]; then echo "CHECK PASS $HEAD"; echo "CHECK PASS $HEAD" >> "$LOG"; exit 0; fi
echo "CHECK FAIL $HEAD: ${FAILED[*]} (log $LOG)" | tee -a "$LOG"; exit 1
