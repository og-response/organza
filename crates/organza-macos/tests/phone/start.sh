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
echo "$kind on $system is started: $device"
