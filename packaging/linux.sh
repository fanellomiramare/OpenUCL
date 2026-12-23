#!/usr/bin/env bash
# The .deb: the window with its menu entry, and the command line.
# packaging/linux.sh <folder> <file.deb>, where <folder> holds the content of the cli zip in cli and
# that of the gui zip in gui.
set -euo pipefail

stage=$1 deb=$2
here=$(cd "$(dirname "$0")" && pwd)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"

version=$("$stage/cli/openucl" --version | cut -d' ' -f2)
# The window links the C library of the system that built it.
libc=$(objdump -T "$stage/gui/openucl-gui" | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1)

install -Dm755 "$stage/cli/openucl" "$root/usr/bin/openucl"
install -Dm755 "$stage/gui/openucl-gui" "$root/usr/bin/openucl-gui"
install -Dm644 "$here/../assets/openucl.svg" "$root/usr/share/icons/hicolor/scalable/apps/openucl.svg"
install -Dm644 "$here/../assets/openucl.png" "$root/usr/share/icons/hicolor/256x256/apps/openucl.png"
# Named as the window calls itself, or Wayland shows no icon.
install -Dm644 "$here/OpenUCL.desktop" "$root/usr/share/applications/OpenUCL.desktop"
doc=$root/usr/share/doc/openucl
install -Dm644 "$stage/cli/LICENSE" "$doc/copyright"
install -Dm644 "$stage/cli/RUST-LIBRARY-LICENSES.html" "$doc/RUST-LIBRARY-LICENSES.html"
install -Dm644 "$stage/cli/THIRD-PARTY-LICENSES.txt" "$doc/THIRD-PARTY-LICENSES-openucl.txt"
install -Dm644 "$stage/gui/THIRD-PARTY-LICENSES.txt" "$doc/THIRD-PARTY-LICENSES-openucl-gui.txt"

mkdir "$root/DEBIAN"
# "~": 1.0.0~beta.3 comes before 1.0.0. The libraries are loaded by the window when it opens.
cat > "$root/DEBIAN/control" <<CONTROL
Package: openucl
Version: ${version/-/\~}
Architecture: $(dpkg --print-architecture)
Maintainer: The OpenUCL contributors <fanellomiramare@users.noreply.github.com>
Homepage: https://github.com/fanellomiramare/OpenUCL
Section: science
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: libc6 (>= ${libc#GLIBC_}), libgcc-s1, libegl1, libgl1, libwayland-client0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0
Recommends: xdg-desktop-portal
Description: environmental statistics: UCLs, background values, tests, trends
 The statistical methods of the U.S. EPA ProUCL 5.2 software, in a window and on
 the command line. Not affiliated with or endorsed by the U.S. EPA.
CONTROL
dpkg-deb --root-owner-group --build "$root" "$deb"
