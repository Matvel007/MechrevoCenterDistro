#!/bin/sh
# Safe, reproducible release/stability smoke checks. No system service,
# hardware control, or process outside this script is touched.
set -eu

root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
app=${MCD_APP:-${XDG_DATA_HOME:-"$HOME/.local/share"}/MechrevoCenterDistro/mechrevo}
timeout_cmd=${MCD_TIMEOUT:-timeout}
work=$(mktemp -d "${TMPDIR:-/tmp}/mechrevo-stability.XXXXXX")
state="$work/state"
data="$work/data"
config="$work/config"
mkdir -p "$state" "$data" "$config"
cleanup() {
    status=$?
    if [ -n "${pid:-}" ] && kill -0 "$pid" 2>/dev/null; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$work"
    exit "$status"
}
trap cleanup EXIT HUP INT TERM

fail() { echo "stability-check: $*" >&2; exit 1; }
require() { command -v "$1" >/dev/null 2>&1 || fail "missing command: $1"; }
require "$timeout_cmd"
test -x "$app" || fail "installed/user binary not found: $app (set MCD_APP to override)"

export XDG_STATE_HOME="$state" XDG_DATA_HOME="$data" XDG_CONFIG_HOME="$config"

echo "checking bounded startup and clean exit"
"$timeout_cmd" --preserve-status 10s sh -c 'exec "$1" probe' sh "$app" \
    >"$work/probe.out" 2>"$work/probe.err" || fail "probe did not exit cleanly"

echo "checking SIGTERM and repeat startup"
"$app" --stability-hold 30 >"$work/hold.out" 2>"$work/hold.err" &
pid=$!
sleep 0.2
kill -TERM "$pid"
if wait "$pid"; then
    :
else
    code=$?
    [ "$code" -eq 143 ] || fail "SIGTERM exit status was $code"
fi
unset pid
"$timeout_cmd" 10s "$app" probe >/dev/null 2>"$work/repeat.err" || fail "repeat startup failed"

echo "checking crash recovery and owned runtime artifacts"
"$app" --stability-hold 30 >"$work/crash.out" 2>"$work/crash.err" &
pid=$!
sleep 0.2
kill -KILL "$pid"
code=0
wait "$pid" 2>/dev/null || code=$?
unset pid
[ "$code" -eq 137 ] || fail "SIGKILL exit status was $code"
"$timeout_cmd" 10s "$app" probe >/dev/null || fail "restart after SIGKILL failed"
for artifact in "$state"/MechrevoCenterDistro/*.lock \
                "$state"/MechrevoCenterDistro/*.pid \
                "$state"/MechrevoCenterDistro/*.sock \
                "$data"/MechrevoCenterDistro/*.lock \
                "$data"/MechrevoCenterDistro/*.pid; do
    [ ! -e "$artifact" ] || fail "leftover runtime artifact: $artifact"
done

echo "checking private, bounded user logs"
logdir="$state/MechrevoCenterDistro/logs"
test -d "$logdir" || fail "user log directory was not created"
find "$logdir" -type f -print | while read -r file; do
    mode=$(stat -c '%a' "$file")
    [ "$mode" = 600 ] || fail "log is not private: $file ($mode)"
    size=$(stat -c '%s' "$file")
    [ "$size" -le 524288 ] || fail "log exceeds configured bound: $file"
done
count=$(find "$logdir" -type f -name 'ui.jsonl*' | wc -l)
[ "$count" -le 3 ] || fail "too many rotated logs: $count"

echo "checking atomic user replacement and package hook dry-run"
atomic="$work/atomic"
previous=${MCD_PREVIOUS_APP:-$app}
for binary in "$previous" "$app" "$previous"; do
    install -m755 "$binary" "$atomic.new"
    mv "$atomic.new" "$atomic"
    cmp "$binary" "$atomic"
    "$timeout_cmd" 10s "$atomic" probe >/dev/null || fail "replacement startup failed"
done
MECHREVO_DKMS_DRY_RUN=1 "$root/packaging/dkms-helper.sh" install >/dev/null
MECHREVO_DKMS_DRY_RUN=1 "$root/packaging/dkms-helper.sh" install >/dev/null
MECHREVO_DKMS_DRY_RUN=1 "$root/packaging/dkms-helper.sh" remove >/dev/null
MECHREVO_DKMS_DRY_RUN=1 "$root/packaging/dkms-helper.sh" remove >/dev/null
MECHREVO_SERVICE_HOOK_DRY_RUN=1 "$root/packaging/service-hooks.sh" install >/dev/null
MECHREVO_SERVICE_HOOK_DRY_RUN=1 "$root/packaging/service-hooks.sh" install >/dev/null
MECHREVO_SERVICE_HOOK_DRY_RUN=1 "$root/packaging/service-hooks.sh" remove >/dev/null
MECHREVO_SERVICE_HOOK_DRY_RUN=1 "$root/packaging/service-hooks.sh" remove >/dev/null

echo "checking service declarations and duplicate-daemon guard"
grep -q '^Restart=on-failure$' "$root/packaging/mechrevo-oem.service"
grep -q 'already running' "$root/crates/oem/src/main.rs"
if pgrep -x mechrevo-oem >/dev/null 2>&1; then
    fail "an OEM daemon already exists; refusing to inspect or kill it"
fi

echo "stability-check: PASS"
