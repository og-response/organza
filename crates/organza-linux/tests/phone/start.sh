#!/bin/sh
# Starts a phone in the emulator of the Android SDK, without a window. It draws with the software rasterizer.
# Usage: start.sh WORK
set -eu
mkdir -p "$1/pictures"
image="system-images;android-35;default;x86_64"
manager=$ANDROID_HOME/cmdline-tools/latest/bin
yes 2>/dev/null | "$manager/sdkmanager" emulator platform-tools "$image" > "$1/sdk.log" || { tail "$1/sdk.log"; exit 1; }
echo no | "$manager/avdmanager" --silent create avd --force -n organza -k "$image" -d pixel_6
nohup "$ANDROID_HOME/emulator/emulator" -avd organza -no-window -no-audio -no-boot-anim -no-snapshot -no-metrics \
    -gpu swiftshader_indirect -memory 4096 > "$1/emulator.log" 2>&1 &
adb=$ANDROID_HOME/platform-tools/adb
"$adb" wait-for-device
for _ in $(seq 150); do
    [ "$("$adb" shell getprop sys.boot_completed | tr -d '\r')" = 1 ] && break
    sleep 2
done
[ "$("$adb" shell getprop sys.boot_completed | tr -d '\r')" = 1 ] || { tail -40 "$1/emulator.log"; exit 1; }
"$adb" shell settings put global window_animation_scale 0
"$adb" shell settings put global transition_animation_scale 0
"$adb" shell input keyevent KEYCODE_WAKEUP
"$adb" shell wm dismiss-keyguard
"$adb" shell getprop ro.build.fingerprint
