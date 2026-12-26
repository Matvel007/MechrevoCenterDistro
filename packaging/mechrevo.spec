Name: mechrevocenterdistro
Version: %{mcd_version}
Release: 1%{?dist}
Summary: MECHREVO laptop control center
License: LicenseRef-Proprietary
Requires: gtk3
Requires: webkit2gtk4.1
Requires: gtk-layer-shell
Requires: glib2
Requires: coreutils
Requires: /usr/bin/pkexec
Requires: /usr/bin/kscreen-doctor
Requires: polkit
%global debug_package %{nil}

%description
Monitor and configure supported MECHREVO laptop features.

%install
mkdir -p %{buildroot}
cp -a %{mcd_image}/usr %{buildroot}/
cp -a %{mcd_image}/etc %{buildroot}/

%files
%{_bindir}/mechrevo
/usr/lib/mechrevo/
/usr/lib/systemd/system/mechrevo-oem.service
/etc/xdg/autostart/mechrevo-oem-osd.desktop
%{_datadir}/icons/hicolor/scalable/apps/mechrevo-mode-*.svg
%{_datadir}/applications/io.github.Matvel007.MechrevoCenterDistro.desktop
%{_datadir}/icons/hicolor/scalable/apps/io.github.Matvel007.MechrevoCenterDistro.svg
%{_datadir}/polkit-1/actions/io.github.Matvel007.MechrevoCenterDistro.charge.policy
