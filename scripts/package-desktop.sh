#!/bin/sh
# Stage the native desktop package without installing anything.
set -eu
cd "$(dirname "$0")/.."
os=$(uname -s)
case "$os" in
    Darwin|Linux) ;;
    *) echo 'Run this on macOS or Linux. Windows uses cargo build --release.' >&2; exit 1 ;;
esac

cargo build --locked --release --bin CrabMe --target-dir target
assets=assets/branding
release=target/release
if [ "$os" = Darwin ]; then
    app=$release/CrabMe.app
    version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    install -m 755 "$release/CrabMe" "$app/Contents/MacOS/CrabMe"
    install -m 644 "$assets/CrabMe.icns" "$app/Contents/Resources/CrabMe.icns"
    cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>CrabMe</string>
    <key>CFBundleDisplayName</key><string>CrabMe</string>
    <key>CFBundleExecutable</key><string>CrabMe</string>
    <key>CFBundleIdentifier</key><string>app.crabme.desktop</string>
    <key>CFBundleIconFile</key><string>CrabMe.icns</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
    plutil -lint "$app/Contents/Info.plist"
    echo "$app"
else
    prefix=$release/CrabMe-linux
    install -Dm755 "$release/CrabMe" "$prefix/bin/CrabMe"
    install -Dm644 assets/CrabMe.desktop "$prefix/share/applications/CrabMe.desktop"
    icons=$prefix/share/icons/hicolor
    install -Dm644 "$assets/app-icon.svg" "$icons/scalable/apps/CrabMe.svg"
    install -Dm644 "$assets/app-icon-512.png" "$icons/512x512/apps/CrabMe.png"
    install -Dm644 "$assets/app-icon-small-16.png" "$icons/16x16/apps/CrabMe.png"
    echo "$prefix"
    echo 'To route GroupMe sign-in links to CrabMe after installing the desktop entry, run:' >&2
    echo '  xdg-mime default CrabMe.desktop x-scheme-handler/crabme' >&2
fi
