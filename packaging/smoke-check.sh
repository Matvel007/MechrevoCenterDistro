#!/bin/sh
set -eu
root=${1:?usage: smoke-check.sh STAGE}
id=io.github.Matvel007.MechrevoCenterDistro
test -x "$root/usr/bin/mechrevo"
test -s "$root/usr/share/licenses/mechrevocenterdistro/LICENSE"
for helper in charge mux camera oem oem-osd; do
    test -x "$root/usr/lib/mechrevo/$helper"
    file "$root/usr/lib/mechrevo/$helper" | grep -q ELF
done
test -f "$root/usr/share/applications/$id.desktop"
grep -q '^Exec=/usr/bin/mechrevo$' "$root/usr/share/applications/$id.desktop"
grep -q "^Icon=$id$" "$root/usr/share/applications/$id.desktop"
test -f "$root/usr/share/icons/hicolor/scalable/apps/$id.svg"
for locale in en ru zh-CN; do
    cmp "locales/$locale.xml" "$root/usr/share/mechrevo/locales/$locale.xml"
done
for file in dkms.conf Makefile mechrevo_inou.c fan_guard.h; do
    test -s "$root/usr/src/mechrevo-inou-0.1.0-beta.1/$file"
done
test -x "$root/usr/lib/mechrevo/dkms-helper"
