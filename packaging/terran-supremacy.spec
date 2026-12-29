Name: terran-supremacy
Version: %{terran_version}
Release: 1%{?dist}
Summary: Terran Supremacy visual architecture editor
License: MIT AND OFL-1.1
Requires: bash, curl, util-linux-core, postgresql-server >= 18, postgresql, zenity
Requires: libX11, libXi, libXcursor, libXrandr, libxkbcommon-x11, libwayland-client, libwayland-cursor, vulkan-loader
Recommends: mesa-vulkan-drivers, bubblewrap
%global debug_package %{nil}

%description
Native and browser clients with a local project and preview server.

%install
mkdir -p "%{buildroot}"
cp -a "%{_topdir}/root/usr" "%{buildroot}/"

%files
/usr/bin/terran-supremacy
/usr/lib/terran-supremacy
/usr/share/applications/terran-supremacy.desktop
/usr/share/pixmaps/terran-supremacy.png
