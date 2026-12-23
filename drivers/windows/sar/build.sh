#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
out=target/x86_64-pc-windows-gnu/release
mkdir -p "$out"
x86_64-w64-mingw32-windres -c 65001 -O coff drivers/windows/sar/check.rc -o "$out/sar-check.o"
x86_64-w64-mingw32-g++ -municode -mwindows -std=c++17 -DUNICODE -D_UNICODE \
    -O2 -Wall -Wextra -Werror -static -s drivers/windows/sar/check.cpp "$out/sar-check.o" \
    -o "$out/Zankyo-SAR-Check.exe" -lsetupapi -lcfgmgr32 -lole32 -luuid -lcrypt32 -lshell32 -ladvapi32 -lwevtapi
