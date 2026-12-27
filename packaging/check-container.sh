#!/bin/bash
# Only for disposable containers in the package workflow.
set -euo pipefail
test -f /.dockerenv
cd /src
. /etc/os-release
case "$ID" in
    debian|ubuntu)
        export DEBIAN_FRONTEND=noninteractive
        apt-get update
        apt-get install -y --no-install-recommends build-essential ca-certificates pkg-config file \
            libgtk-3-dev libwebkit2gtk-4.1-dev libgtk-layer-shell-dev libsystemd-dev desktop-file-utils
        ;;
    fedora)
        dnf install -y --setopt=install_weak_deps=False gcc make file rpm-build pkgconf-pkg-config gtk3-devel \
            webkit2gtk4.1-devel gtk-layer-shell-devel systemd-devel desktop-file-utils
        ;;
    arch)
        pacman -Syu --noconfirm --needed base-devel gtk3 gtk-layer-shell webkit2gtk-4.1 \
            dkms linux-headers polkit desktop-file-utils
        ;;
    *) exit 1 ;;
esac
useradd -m builder
mkdir /build
cp -r Cargo.* LICENSE assets crates driver locales packaging /build/
cd /build
chown -R builder:builder .
export PATH="/opt/rust/bin:$PATH"
runuser -u builder -- sh packaging/build-package.sh
case "$ID" in
    debian|ubuntu) apt-get install -y --no-install-recommends ./target/packages/*.deb ;;
    fedora) dnf install -y --setopt=install_weak_deps=False ./target/packages/*/*.rpm ;;
    arch) pacman -U --noconfirm target/packages/*.pkg.tar.zst ;;
esac
sh packaging/smoke-check.sh /
test -L /etc/systemd/system/multi-user.target.wants/mechrevo-oem.service
test -L /etc/systemd/system/multi-user.target.wants/mechrevo-turbo.service
if [ "$ID" = arch ]; then
    # The container shares the runner kernel, so target the installed Arch headers.
    set -- /usr/lib/modules/*/build
    test "$#" -eq 1 && test -d "$1"
    kernel=${1%/build}
    kernel=${kernel##*/}
    if ! dkms status -m mechrevo-inou -k "$kernel" | grep -q ': installed'; then
        dkms install -m mechrevo-inou -v 0.1.0 -k "$kernel"
    fi
    set -- "/usr/lib/modules/$kernel/updates/dkms/mechrevo_inou.ko"*
    test "$#" -eq 1 && test -f "$1"
    test "$(modinfo -F vermagic "$1" | cut -d' ' -f1)" = "$kernel"
fi
if /usr/lib/mechrevo/oem --prepare-driver; then
    echo "Unexpected INOU activation in a hardware-free container" >&2
    exit 1
fi
desktop-file-validate /usr/share/applications/io.github.Matvel007.MechrevoCenterDistro.desktop
runuser -u builder -- timeout 20 /usr/bin/mechrevo probe >/dev/null
case "$ID" in
    debian|ubuntu) apt-get purge -y mechrevocenterdistro ;;
    fedora) dnf remove -y --noautoremove mechrevocenterdistro ;;
    arch) pacman -R --noconfirm mechrevocenterdistro ;;
esac
for path in /usr/bin/mechrevo /usr/lib/mechrevo/oem /usr/lib/systemd/system/mechrevo-turbo.service \
    /usr/src/mechrevo-inou-*/dkms.conf \
    /etc/systemd/system/multi-user.target.wants/mechrevo-oem.service \
    /etc/systemd/system/multi-user.target.wants/mechrevo-turbo.service \
    /usr/share/applications/io.github.Matvel007.MechrevoCenterDistro.desktop; do
    test ! -e "$path"
    test ! -L "$path"
done
find target/packages -type f -exec cp '{}' /out/ \;
