#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ "$(id -u)" -ne 0 ]; then
    printf '%s\n' 'Administrator privileges are required for the system monitor.' >&2
    exit 1
fi
label=dev.shizoukia.audio-manager.monitor
plist=/Library/LaunchDaemons/$label.plist
tool=/Library/PrivilegedHelperTools/$label
stop_monitor() {
    if launchctl print "system/$label" >/dev/null 2>&1; then
        launchctl bootout "system/$label"
    fi
}
case "${1:-}" in
    install)
        app="target/release/Zankyo.app"
        codesign --verify --strict "$app"
        plutil -lint "packaging/$label.plist"
        stop_monitor
        mkdir -p /Library/PrivilegedHelperTools
        install -o root -g wheel -m 755 "$app/Contents/MacOS/zankyo" "$tool"
        install -o root -g wheel -m 644 "packaging/$label.plist" "$plist"
        launchctl bootstrap system "$plist"
        ;;
    uninstall)
        stop_monitor
        rm -f "$plist" "$tool"
        ;;
    *)
        printf '%s\n' 'Usage: service-macos.sh install|uninstall' >&2
        exit 2
        ;;
esac
