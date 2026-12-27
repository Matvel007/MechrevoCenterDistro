#!/bin/sh
# Run inside the target distribution, so the binaries match its system ABI.
set -eu
cd "$(dirname "$0")/.."
. /etc/os-release
case "$ID" in
    debian|ubuntu) format=deb ;;
    fedora) format=rpm ;;
    arch|cachyos) format=arch ;;
    *) echo "Unsupported build host: $ID" >&2; exit 1 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
test -n "$version"
test -f driver/dkms.conf
test -f crates/oem/driver/dkms.conf
cmp -s driver/dkms.conf crates/oem/driver/dkms.conf
cmp -s driver/Makefile crates/oem/driver/Makefile
cmp -s driver/mechrevo_inou.c crates/oem/driver/mechrevo_inou.c
cmp -s driver/fan_guard.h crates/oem/driver/fan_guard.h
out="$PWD/target/packages"
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXX")
trap 'rm -rf "$work"' EXIT
stage="$work/image"
if [ "${1:-}" = --stage ]; then
    stage=${2:?missing package directory}
    test -d "$stage" && test "$stage" != / || exit 1
fi
id=io.github.Matvel007.MechrevoCenterDistro
if [ "${1:-}" != --stage ]; then
    cargo build --locked --release --workspace --bins --target-dir target
fi
install -Dm755 target/release/mechrevo "$stage/usr/bin/mechrevo"
install -Dm644 LICENSE "$stage/usr/share/licenses/mechrevocenterdistro/LICENSE"
install -Dm755 target/release/mechrevo-charge "$stage/usr/lib/mechrevo/charge"
install -Dm755 target/release/mechrevo-serial "$stage/usr/lib/mechrevo/serial"
install -Dm755 target/release/mechrevo-turbo "$stage/usr/lib/mechrevo/turbo"
install -Dm755 target/release/mechrevo-mux "$stage/usr/lib/mechrevo/mux"
install -Dm755 target/release/mechrevo-camera "$stage/usr/lib/mechrevo/camera"
install -Dm755 target/release/mechrevo-oem "$stage/usr/lib/mechrevo/oem"
install -Dm755 target/release/mechrevo-oem-osd "$stage/usr/lib/mechrevo/oem-osd"
install -Dm755 packaging/service-hooks.sh "$stage/usr/lib/mechrevo/service-hooks"
install -Dm644 packaging/mechrevo-oem-osd.desktop "$stage/etc/xdg/autostart/mechrevo-oem-osd.desktop"
install -Dm644 packaging/mechrevo-oem.service "$stage/usr/lib/systemd/system/mechrevo-oem.service"
install -Dm644 packaging/mechrevo-turbo.service "$stage/usr/lib/systemd/system/mechrevo-turbo.service"
install -Dm755 packaging/dkms-helper.sh "$stage/usr/lib/mechrevo/dkms-helper"
install -Dm644 packaging/mechrevo.desktop "$stage/usr/share/applications/$id.desktop"
install -Dm644 assets/mechrevo.svg "$stage/usr/share/icons/hicolor/scalable/apps/$id.svg"
for locale in en ru de es fr zh-CN; do
    install -Dm644 "locales/$locale.xml" "$stage/usr/share/mechrevo/locales/$locale.xml"
done
mkdir -p "$stage/usr/src/mechrevo-inou-0.1.0"
for source in dkms.conf Makefile mechrevo_inou.c fan_guard.h; do
    install -m644 "driver/$source" "$stage/usr/src/mechrevo-inou-0.1.0/"
done
for mode in power-saver balanced performance; do
    install -Dm644 "assets/mechrevo-mode-$mode.svg" "$stage/usr/share/icons/hicolor/scalable/apps/mechrevo-mode-$mode.svg"
done
install -Dm644 packaging/charge.policy "$stage/usr/share/polkit-1/actions/$id.charge.policy"
install -Dm644 packaging/serial.policy "$stage/usr/share/polkit-1/actions/$id.serial.policy"
install -Dm644 packaging/turbo.policy "$stage/usr/share/polkit-1/actions/$id.turbo.policy"
./packaging/smoke-check.sh "$stage"
if [ "${1:-}" = --stage ]; then exit 0; fi
case "$format" in
    arch)
        cp packaging/PKGBUILD "$work/"
        cp packaging/mechrevocenterdistro.install "$work/"
        cd "$work"
        export MCD_VERSION="$(echo "$version" | tr -d '-')"
        # Build in a clean host even when the host does not have the runtime
        # DKMS dependency; makepkg still records it in the package metadata.
        PKGDEST="$out" makepkg --force --nodeps --noconfirm
        ;;
    deb)
        arch=$(dpkg --print-architecture)
        version=$(echo "$version" | tr '-' '~')
        mkdir -p "$stage/DEBIAN" "$work/debian"
        cat > "$stage/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
/usr/lib/mechrevo/dkms-helper install
/usr/lib/mechrevo/service-hooks install
EOF
        cat > "$stage/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = remove ] || [ "$1" = upgrade ]; then
    /usr/lib/mechrevo/service-hooks remove
    /usr/lib/mechrevo/dkms-helper remove
fi
EOF
        cat > "$stage/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = remove ] || [ "$1" = purge ]; then
    modprobe -r mechrevo_inou 2>/dev/null || true
    if command -v dkms >/dev/null 2>&1; then
        dkms remove -m mechrevo-inou -v 0.1.0 --all 2>/dev/null || true
    fi
    systemctl daemon-reload 2>/dev/null || true
fi
EOF
        chmod 755 "$stage/DEBIAN/postinst" "$stage/DEBIAN/prerm" "$stage/DEBIAN/postrm"
        touch "$work/debian/control"
        libs=$(cd "$work" && dpkg-shlibdeps -O \
            image/usr/bin/mechrevo \
            image/usr/lib/mechrevo/charge \
            image/usr/lib/mechrevo/serial \
            image/usr/lib/mechrevo/turbo \
            image/usr/lib/mechrevo/mux \
            image/usr/lib/mechrevo/camera \
            image/usr/lib/mechrevo/oem \
            image/usr/lib/mechrevo/oem-osd)
        libs=${libs#shlibs:Depends=}
        test -n "$libs"
        cat > "$stage/DEBIAN/control" <<EOF
Package: mechrevocenterdistro
Version: $version-14
Architecture: $arch
Maintainer: Matvel007 <Matvel007@users.noreply.github.com>
Depends: $libs, pkexec, polkitd, dkms, coreutils, systemd, kmod
Recommends: libkscreen-bin | libkf6screen-bin | libkf5screen-bin
Description: MECHREVO laptop control center
EOF
        dpkg-deb --root-owner-group --build "$stage" "$out/"
        ;;
    rpm)
        rpmbuild -bb --define "_topdir $work" --define "_rpmdir $out" \
            --define "mcd_image $stage" --define "mcd_version $(echo "$version" | tr '-' '~')" \
            packaging/mechrevo.spec
        ;;
esac
