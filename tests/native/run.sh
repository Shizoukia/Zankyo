#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
out=$(mktemp -d "${TMPDIR:-/tmp}/zankyo-tests.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
if [ "$(uname -s)" = Darwin ]; then
    sh drivers/macos/build.sh "$out"
    xcrun --sdk macosx clang -std=c11 -Wall -Wextra -Werror -O2 -framework CoreFoundation \
        tests/native/macos.c -o "$out/hal"
    "$out/hal" "$out/Zankyo.driver"
fi
"${CXX:-c++}" -std=c++17 -Wall -Wextra -Werror tests/native/windows.cpp -o "$out/audio"
"$out/audio"
