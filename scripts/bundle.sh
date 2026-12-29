#!/bin/zsh
# Baut Knips.app nach target/. Zusätzliche cargo-Optionen werden durchgereicht.
set -e
cd ${0:A:h}/..
[[ -x vendor/ffmpeg ]] || scripts/build_ffmpeg.sh
cargo build --release "$@"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); A="target/Knips.app"; rm -rf "$A"; mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"
cp target/release/knips vendor/ffmpeg "$A/Contents/MacOS/"; strip -Sx "$A/Contents/MacOS/knips"
I=$(mktemp -d)/AppIcon.iconset; mkdir -p $I
for s in 16 32 128 256 512; do sips -z $s $s assets/icon.png --out $I/icon_${s}x$s.png >/dev/null; d=$((s*2)); sips -z $d $d assets/icon.png --out $I/icon_${s}x$s@2x.png >/dev/null; done
iconutil -c icns $I -o "$A/Contents/Resources/AppIcon.icns"; cp LICENSE THIRD_PARTY.md assets/OFL.txt "$A/Contents/Resources/"; python3 scripts/lizenzen.py aarch64-apple-darwin "$A/Contents/Resources/LIZENZEN.txt" >/dev/null
cat > "$A/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleDevelopmentRegion</key><string>de</string>
<key>CFBundleLocalizations</key><array><string>de</string></array>
<key>CFBundleName</key><string>Knips</string>
<key>CFBundleDisplayName</key><string>Knips</string>
<key>CFBundleExecutable</key><string>knips</string>
<key>CFBundleIdentifier</key><string>com.cartaux.knips</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$V</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSUIElement</key><true/>
<key>LSMinimumSystemVersion</key><string>15.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.photography</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Damit deine Stimme in Bildschirmaufnahmen zu hören ist.</string>
<key>NSDesktopFolderUsageDescription</key><string>Knips legt Aufnahmen hier ab, wenn du das so eingestellt hast.</string>
<key>NSDocumentsFolderUsageDescription</key><string>Knips legt Aufnahmen hier ab, wenn du das so eingestellt hast.</string>
<key>NSDownloadsFolderUsageDescription</key><string>Knips legt Aufnahmen hier ab, wenn du das so eingestellt hast.</string>
<key>NSRemovableVolumesUsageDescription</key><string>Knips legt Aufnahmen hier ab, wenn du das so eingestellt hast.</string>
</dict></plist>
P
codesign --force --sign - "$A/Contents/MacOS/ffmpeg" 2>/dev/null; codesign --force --sign - "$A" 2>/dev/null; codesign --verify --strict "$A"; echo "$PWD/$A"
