#!/bin/sh
set -eu
binary=$1
root=$2
install -Dm755 "$binary" "$root/usr/bin/zankyo"
install -Dm644 packaging/linux/zankyo.desktop "$root/usr/share/applications/zankyo.desktop"
install -Dm644 assets/Zankyo.png "$root/usr/share/icons/hicolor/128x128/apps/zankyo.png"
install -Dm644 LICENSE "$root/usr/share/licenses/zankyo/LICENSE"
install -Dm644 README.md "$root/usr/share/doc/zankyo/README.md"
install -Dm644 README.en.md "$root/usr/share/doc/zankyo/README.en.md"
