#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
profile=release
out=target/release
if [ "${DEBUG:-0}" = 1 ]; then
    profile=dev
    out=target/debug
fi
cargo build --locked --profile "$profile" --target-dir target --bin zankyo
app="$out/Zankyo.app"
mkdir -p "$app/Contents/MacOS"
mkdir -p "$app/Contents/Resources"
stage=$(mktemp -d "$out/pkg.XXXXXX")
trap 'rm -rf "$stage"' EXIT
xcrun actool assets/Zankyo.icon --platform macosx --minimum-deployment-target 14.2 \
    --app-icon Zankyo --compile "$app/Contents/Resources" \
    --output-partial-info-plist "$stage/icon.plist" --output-format human-readable-text
test -s "$app/Contents/Resources/Assets.car"
test -s "$app/Contents/Resources/Zankyo.icns"
install -m 755 "$out/zankyo" "$app/Contents/MacOS/zankyo"
rm -f "$app/Contents/MacOS/vst_worker"
install -m 644 packaging/LICENSE.Sonora "$app/Contents/Resources/LICENSE.Sonora"
install -m 644 packaging/Info.plist "$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Merge $stage/icon.plist" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
for lang in en zh-Hans zh-Hant ja ko; do
    dest="$app/Contents/Resources/$lang.lproj"
    mkdir -p "$dest"
    install -m 644 "packaging/$lang.lproj/InfoPlist.strings" "$dest/InfoPlist.strings"
    plutil -lint "$dest/InfoPlist.strings"
done
codesign --force --sign "${SIGN_IDENTITY:--}" --options runtime \
    --entitlements packaging/AudioManager.entitlements "$app"
codesign --verify --strict --verbose=2 "$app"
sh drivers/macos/build.sh "$out"
root="$stage/root"
hal="$root/Library/Audio/Plug-Ins/HAL"
mkdir -p "$hal" "$root/Applications" "$stage/scripts"
ditto "$app" "$root/Applications/Zankyo.app"
ditto "$out/Zankyo.driver" "$hal/Zankyo.driver"
install -m 755 packaging/macos-preinstall "$stage/scripts/preinstall"
install -m 755 packaging/macos-postinstall "$stage/scripts/postinstall"
components="$stage/components.plist"
pkgbuild --analyze --root "$root" "$components"
i=0
while plutil -extract "$i.RootRelativeBundlePath" raw "$components" >/dev/null 2>&1; do
    plutil -replace "$i.BundleIsRelocatable" -bool NO "$components"
    plutil -replace "$i.BundleOverwriteAction" -string upgrade "$components"
    i=$((i+1))
done
test "$i" -ge 2
version=$(plutil -extract CFBundleShortVersionString raw packaging/Info.plist)
set --
if [ -n "${INSTALLER_IDENTITY:-}" ]; then
    set -- --sign "$INSTALLER_IDENTITY"
fi
pkgbuild --root "$root" --component-plist "$components" --scripts "$stage/scripts" \
    --identifier dev.shizoukia.zankyo.pkg --version "$version" --install-location / \
    --ownership recommended "$stage/ZankyoCore.pkg"
pkgutil --payload-files "$stage/ZankyoCore.pkg" | grep -q 'Zankyo.driver/Contents/MacOS/Zankyo$'
productbuild --distribution packaging/Distribution.xml --package-path "$stage" \
    --resources packaging/installer \
    "$@" "$stage/Zankyo.pkg"
mv -f "$stage/Zankyo.pkg" "$out/Zankyo.pkg"
printf '%s\n' "$app" "$out/Zankyo.pkg"
