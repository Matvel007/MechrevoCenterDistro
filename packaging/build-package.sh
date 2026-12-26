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
if test -f crates/oem/driver/dkms.conf; then
    echo "Package build disabled: the INOU DKMS driver is not integrated into package installation yet." >&2
    echo "Do not ship OEM helpers or mechrevo-oem.service until DKMS install, upgrade, and removal are implemented." >&2
    exit 1
fi
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
test -n "$version"
out="$PWD/target/packages"
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXX")
trap 'rm -rf "$work"' EXIT
stage="$work/image"
id=io.github.Matvel007.MechrevoCenterDistro
cargo build --locked --release --workspace --bins --target-dir target
install -Dm755 target/release/mechrevo "$stage/usr/bin/mechrevo"
install -Dm755 target/release/mechrevo-charge "$stage/usr/lib/mechrevo/charge"
install -Dm755 target/release/mechrevo-mux "$stage/usr/lib/mechrevo/mux"
install -Dm755 target/release/mechrevo-camera "$stage/usr/lib/mechrevo/camera"
install -Dm755 target/release/mechrevo-oem "$stage/usr/lib/mechrevo/oem"
install -Dm755 target/release/mechrevo-oem-osd "$stage/usr/lib/mechrevo/oem-osd"
install -Dm644 packaging/mechrevo-oem-osd.desktop "$stage/etc/xdg/autostart/mechrevo-oem-osd.desktop"
install -Dm644 packaging/mechrevo-oem.service "$stage/usr/lib/systemd/system/mechrevo-oem.service"
install -Dm644 packaging/mechrevo.desktop "$stage/usr/share/applications/$id.desktop"
install -Dm644 assets/mechrevo.svg "$stage/usr/share/icons/hicolor/scalable/apps/$id.svg"
for mode in power-saver balanced performance; do
    install -Dm644 "assets/mechrevo-mode-$mode.svg" "$stage/usr/share/icons/hicolor/scalable/apps/mechrevo-mode-$mode.svg"
done
install -Dm644 packaging/charge.policy "$stage/usr/share/polkit-1/actions/$id.charge.policy"
case "$format" in
    arch)
        cp packaging/PKGBUILD "$work/"
        cd "$work"
        export MCD_VERSION="$(echo "$version" | tr -d '-')"
        PKGDEST="$out" makepkg --force --noconfirm
        ;;
    deb)
        arch=$(dpkg --print-architecture)
        version=$(echo "$version" | tr '-' '~')
        mkdir -p "$stage/DEBIAN" "$work/debian"
        touch "$work/debian/control"
        libs=$(cd "$work" && dpkg-shlibdeps -O \
            image/usr/bin/mechrevo \
            image/usr/lib/mechrevo/charge \
            image/usr/lib/mechrevo/mux \
            image/usr/lib/mechrevo/camera \
            image/usr/lib/mechrevo/oem \
            image/usr/lib/mechrevo/oem-osd)
        libs=${libs#shlibs:Depends=}
        test -n "$libs"
        cat > "$stage/DEBIAN/control" <<EOF
Package: mechrevocenterdistro
Version: $version
Architecture: $arch
Maintainer: Matvel007 <Matvel007@users.noreply.github.com>
Depends: $libs, pkexec, polkitd, coreutils, libkscreen-bin | libkf5screen-bin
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
