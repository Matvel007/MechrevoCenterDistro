#!/bin/sh
# Requires a static BusyBox, QEMU, iasl, cpio and matching kernel headers.
# Usage: BUSYBOX=/path/to/busybox sh tests/inou/run.sh [kernel-release]
set -eu
src=$(cd "$(dirname "$0")" && pwd)
release=${1:-$(uname -r)}
kdir=/usr/lib/modules/$release
oem=$src/../../target/release/mechrevo-oem
cargo build --locked --release --manifest-path "$src/../../Cargo.toml" --bin mechrevo-oem
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$src/holder.c" "$src/fan_writer.c" "$src/../../crates/oem/driver/mechrevo_inou.c" "$work/"
cp "$src/recovery.c" "$src/../../crates/oem/driver/fan_guard.h" "$work/"
cd "$work"
echo 'obj-m := holder.o mechrevo_inou.o recovery.o fan_writer.o' >Makefile
if grep -q '^CONFIG_CC_IS_CLANG=y' "$kdir/build/.config"; then export LLVM=1; fi
make -s -C "$kdir/build" M="$work" W=1 modules
iasl -p controller "$src/controller.asl"
sed 's/"SSDT"/"DSDT"/' "$src/controller.asl" >fixture.asl
iasl -p fixture fixture.asl
mkdir -p root/bin root/sys root/proc root/dev
cp "$oem" fixture.aml root/
ldd "$oem" | awk '/=> \// {print $3} /^[[:space:]]*\// {print $1}' | while read -r lib; do
    cp -L --parents "$lib" root/
done
zstd -dc "$(modinfo -k "$release" -F filename wmi)" >root/wmi.ko
cp "$BUSYBOX" root/bin/busybox
ln -s busybox root/bin/sh
cp "$src/init" "$src/recovery.sh" ./*.ko root/
gcc -static -O2 -o client "$src/client.c"
cp client root/
chmod +x root/init
(cd root && find . | cpio -o -H newc) >initrd
timeout 120 qemu-system-x86_64 ${QEMU_DATA:+-L "$QEMU_DATA"} \
    -accel kvm -cpu host -m 512M -nodefaults -display none -serial stdio \
    -no-reboot -kernel "$kdir/vmlinuz" -initrd initrd \
    -acpitable file=controller.aml -append 'console=ttyS0 quiet panic=1' >serial.log || {
    cat serial.log
    exit 1
}
cat serial.log
grep -q '^INOU-PASS' serial.log
