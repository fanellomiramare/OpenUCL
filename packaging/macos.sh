#!/usr/bin/env bash
# The .pkg: OpenUCL in Applications, and the command openucl in /usr/local/bin.
# packaging/macos.sh <folder> <file.pkg>, where <folder> holds the content of the cli zip in cli and
# that of the gui zip in gui.
set -euo pipefail

stage=$1 pkg=$2
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

version=$("$stage/cli/openucl" --version | cut -d' ' -f2)
app=$work/root/Applications/OpenUCL.app/Contents
mkdir -p "$app/MacOS" "$app/Resources/licenses" "$work/root/usr/local/bin"
install -m 755 "$stage/gui/openucl-gui" "$app/MacOS/openucl-gui"
install -m 755 "$stage/cli/openucl" "$work/root/usr/local/bin/openucl"
sips -s format icns "$here/../assets/openucl.png" --out "$app/Resources/openucl.icns" > /dev/null
cp "$stage/cli/LICENSE" "$stage/cli/RUST-LIBRARY-LICENSES.html" "$app/Resources/licenses/"
cp "$stage/cli/THIRD-PARTY-LICENSES.txt" "$app/Resources/licenses/THIRD-PARTY-LICENSES-openucl.txt"
cp "$stage/gui/THIRD-PARTY-LICENSES.txt" "$app/Resources/licenses/THIRD-PARTY-LICENSES-openucl-gui.txt"
cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>OpenUCL</string>
<key>CFBundleIdentifier</key><string>io.github.fanellomiramare.openucl</string>
<key>CFBundleExecutable</key><string>openucl-gui</string>
<key>CFBundleIconFile</key><string>openucl</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>${version%%-*}</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# No Apple certificate: this seal only lets the program start on Apple Silicon.
codesign --force --sign - "$work/root/Applications/OpenUCL.app"

pkgbuild --analyze --root "$work/root" "$work/parts.plist"
# Always in Applications, even with another copy elsewhere or a beta of the same number.
plutil -replace 0.BundleIsRelocatable -bool NO "$work/parts.plist"
plutil -replace 0.BundleIsVersionChecked -bool NO "$work/parts.plist"
pkgbuild --root "$work/root" --component-plist "$work/parts.plist" --install-location / \
  --identifier io.github.fanellomiramare.openucl --version "${version%%-*}" "$pkg"
