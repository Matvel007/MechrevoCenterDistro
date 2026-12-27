#!/bin/sh
set -eu
root=${1:?usage: smoke-check.sh STAGE}
id=io.github.Matvel007.MechrevoCenterDistro
check_elf() {
    test -x "$1"
    test "$(od -An -tx1 -N4 "$1" | tr -d '[:space:]')" = 7f454c46
}
check_elf "$root/usr/bin/mechrevo"
test -s "$root/usr/share/licenses/mechrevocenterdistro/LICENSE"
for helper in charge serial turbo mux camera oem oem-osd; do
    check_elf "$root/usr/lib/mechrevo/$helper"
done
test -f "$root/usr/share/polkit-1/actions/$id.charge.policy"
test -f "$root/usr/share/polkit-1/actions/$id.serial.policy"
test -f "$root/usr/share/polkit-1/actions/$id.turbo.policy"
test -f "$root/usr/lib/systemd/system/mechrevo-turbo.service"
grep -q '^After=.*nvidia-powerd.service' "$root/usr/lib/systemd/system/mechrevo-turbo.service"
test -f "$root/usr/share/applications/$id.desktop"
grep -q '^Exec=/usr/bin/mechrevo$' "$root/usr/share/applications/$id.desktop"
grep -q "^Icon=$id$" "$root/usr/share/applications/$id.desktop"
test -f "$root/usr/share/icons/hicolor/scalable/apps/$id.svg"
for locale in en ru de es fr zh-CN; do
    cmp "locales/$locale.xml" "$root/usr/share/mechrevo/locales/$locale.xml"
done
for file in dkms.conf Makefile mechrevo_inou.c fan_guard.h; do
    test -s "$root/usr/src/mechrevo-inou-0.1.0/$file"
done
test -x "$root/usr/lib/mechrevo/dkms-helper"
