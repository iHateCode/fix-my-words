#!/bin/sh
# Builds "Fix My Words POC.app" in ~/Applications and signs it: scripts/bundle-mac.sh [release|measure]
# Always the same path, bundle id and certificate: if one changes, macOS asks for the permission again.
set -eu
cd "$(dirname "$0")/.."
export PATH="$PATH:/opt/homebrew/opt/rustup/bin"
profile=${1:-release}
case $profile in release | measure) ;; *) echo "usage: bundle-mac.sh [release|measure]" >&2; exit 2 ;; esac
app="$HOME/Applications/Fix My Words POC.app"
id=com.ihatecode.FixMyWordsPOC

certificate=$(security find-identity -v -p codesigning | awk '/"Apple Development: / { print $2; exit }')
if [ -z "$certificate" ]; then
    echo "no Apple Development certificate found" >&2
    exit 1
fi
if [ -e "$app" ] && [ "$(defaults read "$app/Contents/Info" CFBundleIdentifier 2>/dev/null)" != "$id" ]; then
    echo "another app is at $app" >&2
    exit 1
fi
scripts/check-winit.sh
built=$(cargo build --locked --profile "$profile" --bin fix-my-words-poc --message-format=json-render-diagnostics)
# What build.rs made, so that the bundle says what the app says.
from_build() { printf '%s\n' "$built" | sed -n "s/.*\[\"$1\",\"\([^\"]*\)\"\].*/\1/p" | head -1; }
version=$(from_build FMW_VERSION)
number=$(from_build FMW_BUILD_NUMBER)
if [ -z "$version" ] || [ -z "$number" ]; then
    echo "the build did not name its version" >&2
    exit 1
fi

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
iconutil --convert icns --output "$app/Contents/Resources/AppIcon.icns" assets/AppIcon.iconset
cat > "$app/Contents/Info.plist" <<END
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>$id</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundleName</key><string>Fix My Words POC</string>
    <key>CFBundleExecutable</key><string>fix-my-words-poc</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>${version%%+*}</string>
    <key>CFBundleVersion</key><string>$number</string>
    <key>FMWBuild</key><string>$version</string>
    <key>LSEnvironment</key><dict><key>MallocSpaceEfficient</key><string>1</string></dict>
    <key>LSMinimumSystemVersion</key><string>26.6</string>
    <key>LSUIElement</key><true/>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
END
# Moved into place, not written over: macOS stops a running program whose file changes under it.
cp "target/$profile/fix-my-words-poc" "$app/Contents/MacOS/.new"
mv "$app/Contents/MacOS/.new" "$app/Contents/MacOS/fix-my-words-poc"
codesign --force --timestamp=none --sign "$certificate" "$app"
codesign --verify --strict "$app"
echo "$app"
