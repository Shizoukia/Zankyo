#!/bin/sh
set -eu
driver=/Library/Audio/Plug-Ins/HAL/Zankyo.driver
[ -d "$driver" ] && [ ! -L "$driver" ] || exit 1
[ "$(/usr/bin/plutil -extract CFBundleIdentifier raw "$driver/Contents/Info.plist")" = dev.shizoukia.zankyo.driver ] || exit 1
label=dev.shizoukia.audio-manager.monitor
if /bin/launchctl print "system/$label" >/dev/null 2>&1; then
    /bin/launchctl bootout "system/$label"
fi
/bin/rm -f "/Library/LaunchDaemons/$label.plist" "/Library/PrivilegedHelperTools/$label"
/bin/rm -rf "$driver"
/usr/bin/killall -TERM coreaudiod || printf 'restart'
