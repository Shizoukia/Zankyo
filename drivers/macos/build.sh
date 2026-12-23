#!/bin/sh
set -eu
src=$(dirname "$0")
bundle="${1:-target/release}/Zankyo.driver"
mkdir -p "$bundle/Contents/MacOS"
plutil -lint "$src/Info.plist"
install -m 644 "$src/Info.plist" "$bundle/Contents/Info.plist"
xcrun --sdk macosx clang -std=c11 -Wall -Wextra -Werror -Wno-unused-parameter -O2 \
    -mmacosx-version-min=14.2 -bundle -framework CoreFoundation \
    "$src/driver.c" -o "$bundle/Contents/MacOS/Zankyo"
codesign --force --sign "${SIGN_IDENTITY:--}" --options runtime "$bundle"
codesign --verify --strict "$bundle"
printf '%s\n' "$bundle"
