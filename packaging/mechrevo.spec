Name: mechrevocenterdistro
Version: %{mcd_version}
Release: 11%{?dist}
Summary: MECHREVO laptop control center
License: MIT AND GPL-2.0-only
Requires: gtk3
Requires: webkit2gtk4.1
Requires: gtk-layer-shell
Requires: glib2
Requires: coreutils
Requires: /usr/bin/pkexec
Requires: /usr/bin/kscreen-doctor
Requires: polkit
Requires: dkms
Requires: systemd
Requires: kmod
%global debug_package %{nil}

%description
Monitor and configure supported MECHREVO laptop features.

%install
mkdir -p %{buildroot}
cp -a %{mcd_image}/usr %{buildroot}/
cp -a %{mcd_image}/etc %{buildroot}/

%post
/usr/lib/mechrevo/dkms-helper install || :
/usr/lib/mechrevo/service-hooks install || :

%preun
if test "$1" = 0; then
    /usr/lib/mechrevo/service-hooks remove || :
    /usr/lib/mechrevo/dkms-helper remove || :
fi

%postun
systemctl daemon-reload 2>/dev/null || :

%files
%{_datadir}/licenses/mechrevocenterdistro/
%{_bindir}/mechrevo
/usr/lib/mechrevo/
/usr/lib/systemd/system/mechrevo-oem.service
/usr/lib/systemd/system/mechrevo-turbo.service
/etc/xdg/autostart/mechrevo-oem-osd.desktop
%{_usr}/share/mechrevo/locales/*.xml
%{_usr}/src/mechrevo-inou-0.1.0/
%{_datadir}/icons/hicolor/scalable/apps/mechrevo-mode-*.svg
%{_datadir}/applications/io.github.Matvel007.MechrevoCenterDistro.desktop
%{_datadir}/icons/hicolor/scalable/apps/io.github.Matvel007.MechrevoCenterDistro.svg
%{_datadir}/polkit-1/actions/io.github.Matvel007.MechrevoCenterDistro.charge.policy
%{_datadir}/polkit-1/actions/io.github.Matvel007.MechrevoCenterDistro.serial.policy
%{_datadir}/polkit-1/actions/io.github.Matvel007.MechrevoCenterDistro.turbo.policy
