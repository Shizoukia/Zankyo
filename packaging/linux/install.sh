#!/bin/sh
set -eu
binary=$1
root=$2
install -Dm755 "$binary" "$root/usr/bin/zankyo"
install -Dm644 packaging/linux/zankyo.desktop "$root/usr/share/applications/zankyo.desktop"
install -Dm644 assets/Zankyo.png "$root/usr/share/icons/hicolor/128x128/apps/zankyo.png"
install -Dm644 LICENSE "$root/usr/share/licenses/zankyo/LICENSE"
for file in README.md assets/Zankyo.png docs/mixer-*.png docs/zh-CN/README.md; do
    install -Dm644 "$file" "$root/usr/share/doc/zankyo/$file"
done
