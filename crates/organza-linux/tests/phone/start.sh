#!/bin/sh
# Starts a phone in the emulator of the Android SDK, without a window. It draws with the software rasterizer.
# Usage: start.sh WORK
set -eu
mkdir -p "$1/pictures" "$1/avd"
work=$(cd "$1" && pwd)
# The two tools below do not agree on where a phone is kept.
export ANDROID_AVD_HOME="$work/avd"
image="system-images;android-35;default;x86_64"
manager=$ANDROID_HOME/cmdline-tools/latest/bin
yes 2>/dev/null | "$manager/sdkmanager" emulator platform-tools "$image" > "$work/sdk.log" || { tail "$work/sdk.log"; exit 1; }
echo no | "$manager/avdmanager" --silent create avd --force -n organza -k "$image" -d pixel_6
nohup "$ANDROID_HOME/emulator/emulator" -avd organza -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics \
    -gpu swiftshader_indirect -memory 4096 > "$work/emulator.log" 2>&1 &
adb=$ANDROID_HOME/platform-tools/adb
is_up() { [ "$(timeout 5 "$adb" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; }
turns=0
until is_up; do
    turns=$((turns + 1))
    [ $turns -lt 120 ] || { "$adb" devices; tail -40 "$work/emulator.log"; exit 1; }
    sleep 2
done
"$adb" shell settings put global window_animation_scale 0
"$adb" shell settings put global transition_animation_scale 0
"$adb" shell input keyevent KEYCODE_WAKEUP
"$adb" shell wm dismiss-keyguard
"$adb" shell getprop ro.build.fingerprint
