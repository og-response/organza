#!/bin/sh
# Makes an app for Android of a program that was built for it, with nothing but the tools of the Android SDK and a JDK.
# Usage: build.sh PROGRAM ABI APP.apk [MANIFEST]
#
#     sh build.sh target/aarch64-linux-android/release/my-app arm64-v8a my-app.apk my-app/AndroidManifest.xml
#
# ABI is that of the program: arm64-v8a, or x86_64 for an emulator on such a computer. Without a MANIFEST the one next to
# this file is used. SOURCES may name more files of Java for the app. ANDROID_HOME says where the SDK is. The app is signed
# with the key in KEYSTORE, whose password is in KEYSTORE_PASSWORD, or else with a key for tests that is made here: a shop
# does not take that one.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
[ $# -ge 3 ] || { sed -n 's/^# Usage: /usage: /p' "$0"; exit 1; }
program=$1 abi=$2 app=$3 manifest=${4:-$here/AndroidManifest.xml}
newest() { ls -d "$1"/* | sort -V | tail -1; }
tools=$(newest "$ANDROID_HOME/build-tools")
platform=$(ls -d "$ANDROID_HOME"/platforms/android-* | grep -E 'android-[0-9]+$' | sort -V | tail -1)/android.jar
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/classes" "$work/app/lib/$abi"
javac -nowarn -Xlint:-options -Xlint:-deprecation -source 11 -target 11 -classpath "$platform" -d "$work/classes" \
    "$here"/org/organza/*.java ${SOURCES:-}
"$tools/d8" --release --min-api 29 --lib "$platform" --output "$work/app" $(find "$work/classes" -name '*.class')
cp "$program" "$work/app/lib/$abi/liborganza.so"
"$tools/aapt2" link --manifest "$manifest" -I "$platform" -o "$work/plain.apk"
# The system reads the program where it lies in the app, so it is not compressed.
(cd "$work/app" && zip -q -0 -r ../plain.apk classes.dex lib)
"$tools/zipalign" -P 16 4 "$work/plain.apk" "$work/even.apk"
if [ -z "${KEYSTORE:-}" ]; then
    KEYSTORE=$work/test.keystore KEYSTORE_PASSWORD=for-tests
    keytool -genkeypair -keystore "$KEYSTORE" -storepass "$KEYSTORE_PASSWORD" -alias tests -keyalg EC \
        -dname "CN=Tests" -validity 10000 2>/dev/null
fi
export KEYSTORE_PASSWORD
"$tools/apksigner" sign --ks "$KEYSTORE" --ks-pass env:KEYSTORE_PASSWORD --out "$app" "$work/even.apk"
rm -f "$app.idsig"
