#!/bin/sh
set -eu
mount -t devtmpfs none /dev
insmod /recovery.ko
dev=/dev/inou-test
status=/sys/class/misc/inou-test/status
fault=/sys/module/recovery/parameters/fault
idle='idle 03 20 ok'
active='active 07 a0 ok'
pending='pending 07 a0 ok'
check() {
    actual=$(cat "$status")
    if test "$actual" != "$1"; then
        echo "Expected $1, got $actual"
        exit 1
    fi
}
check "$idle"
exec 3>"$dev"
check "$active"
if (echo ping >"$dev") 2>/dev/null; then exit 1; fi
exec 3>&-
check "$idle"
echo CLOSE-OK

sleep 30 >"$dev" &
owner=$!
usleep 100000
check "$active"
kill -9 "$owner"
wait "$owner" 2>/dev/null || :
check "$idle"
echo KILL-OK

exec 3>"$dev"
usleep 650000
echo ping >&3
usleep 650000
check "$active"
usleep 600000
check "$idle"
if echo ping >&3; then exit 1; fi
exec 3>&-
echo WATCHDOG-OK

echo 3 >"$fault"
if (echo ping >"$dev") 2>/dev/null; then exit 1; fi
check "$idle"
echo 0 >"$fault"
echo PARTIAL-ACTIVATION-OK

for error in 1 2; do
    exec 3>"$dev"
    echo "$error" >"$fault"
    if test "$error" = 1; then
        if echo ping >&3; then exit 1; fi
    fi
    exec 3>&-
    check "$pending"
    test "$(cat /sys/module/recovery/refcnt)" -gt 0
    rmmod recovery || :
    test -d /sys/module/recovery
    check "$pending"
    if (echo ping >"$dev") 2>/dev/null; then exit 1; fi
    echo 0 >"$fault"
    usleep 500000
    check "$idle"
    echo "FAULT-$error-OK"
done

# Exercise the guest kernel PM notifier chain, stopping at the freezer stage.
echo freezer >/sys/power/pm_test
exec 3>"$dev"
echo 2 >"$fault"
if echo freeze >/sys/power/state; then exit 1; fi
check "$pending"
echo 0 >"$fault"
usleep 500000
check "$idle"
exec 3>&-
exec 3>"$dev"
echo freeze >/sys/power/state
check "$idle"
if echo ping >&3; then exit 1; fi
exec 3>&-
exec 3>"$dev"
check "$active"
exec 3>&-
check "$idle"
rmmod recovery
echo PM-OK

writer=/sys/class/misc/inou-fan-write
staged=$writer/staged
active=$writer/active
commit=$writer/commit
fault=$writer/fault
status=$writer/status
dd if=/dev/zero of="$staged" bs=192 count=1 2>/dev/null
echo 1 >"$commit"
test "$(cat "$status")" = committed
test "$(dd if="$active" bs=192 count=1 2>/dev/null | wc -c)" = 192
echo WRITER-COMMIT-OK
cp "$active" /writer-before
printf '\377' | dd of="$staged" bs=1 seek=37 conv=notrunc 2>/dev/null
echo 1 >"$fault"
if echo 1 >"$commit" 2>/dev/null; then exit 1; fi
test "$(cat "$status")" = rollback
cmp "$active" /writer-before
echo 0 >"$fault"
echo WRITER-READBACK-ROLLBACK-OK
