Name: mechrevocenterdistro
Version: %{mcd_version}
Release: 1%{?dist}
Summary: MECHREVO laptop control center
License: LicenseRef-Proprietary
Requires: /usr/bin/pkexec
Requires: /usr/bin/kscreen-doctor
Requires: /usr/bin/timeout
Requires: polkit
%global debug_package %{nil}

%description
Monitor and configure supported MECHREVO laptop features.

%install
mkdir -p %{buildroot}
cp -a %{mcd_image}/usr %{buildroot}/

%files
%{_bindir}/mechrevo
/usr/lib/mechrevo/
%{_datadir}/applications/io.github.Matvel007.MechrevoCenterDistro.desktop
%{_datadir}/icons/hicolor/scalable/apps/io.github.Matvel007.MechrevoCenterDistro.svg
%{_datadir}/polkit-1/actions/io.github.Matvel007.MechrevoCenterDistro.charge.policy
