#!/bin/sh
# Starts an iPhone in the simulator, without a window. Its id goes to WORK/device.
# Usage: start.sh WORK
set -eu
mkdir -p "$1/pictures"
kind=$(xcrun simctl list devicetypes | sed -n 's/^iPhone 1[67] (\(.*\))$/\1/p' | tail -1)
system=$(xcrun simctl list runtimes | sed -n 's/^iOS .* - \(com\.apple\.CoreSimulator\.SimRuntime\.iOS-[0-9-]*\)$/\1/p' | tail -1)
device=$(xcrun simctl create organza "$kind" "$system")
echo "$device" > "$1/device"
xcrun simctl bootstatus "$device" -b
# The stream of the log, push messages, widgets, shortcuts and health. The test needs none of them, and on a machine with
# three cores they keep the page and the keyboard waiting.
for service in diagnosticd apsd chronod siriactionsd healthd; do
    xcrun simctl spawn "$device" launchctl bootout "system/com.apple.$service" || echo "$service was not turned off"
done
echo "$kind on $system is started: $device"
