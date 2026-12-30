#!/bin/sh
# Puts the example programs in EXAMPLES on the phone that start.sh started, and uses them: the test of the page, and a
# picture of the scripts and of the dark page. The pictures go to WORK/pictures.
# Usage: use.sh EXAMPLES WORK
set -eu
here=$(cd "$(dirname "$0")" && pwd)
examples=$1
work=$(cd "$2" && pwd)
device=$(cat "$work/device")
pictures=$work/pictures

install() {
    rm -rf "$work/Organza.app"
    mkdir "$work/Organza.app"
    cp "$here/Info.plist" "$work/Organza.app/"
    cp "$examples/$1" "$work/Organza.app/organza"
    codesign --force --sign - "$work/Organza.app"
    xcrun simctl install "$device" "$work/Organza.app"
}

picture() {
    xcrun simctl terminate "$device" org.organza.phone 2>/dev/null || true
    xcrun simctl launch "$device" org.organza.phone
    sleep 4
    xcrun simctl io "$device" screenshot "$pictures/$1.png"
}

install text
picture text
install window
xcrun simctl ui "$device" appearance dark
picture dark
xcrun simctl ui "$device" appearance light
xcrun simctl terminate "$device" org.organza.phone || true

TEST_RUNNER_PICTURES=$pictures xcodebuild test -quiet -project "$here/Phone.xcodeproj" -scheme PhoneTests \
    -destination "id=$device" -derivedDataPath "$work/build" -resultBundlePath "$work/result.xcresult" && exit
# It says only that a test failed.
xcrun xcresulttool get test-results tests --path "$work/result.xcresult" > "$work/result.json"
grep '"name"' "$work/result.json" | sort -u
# XCTest says these two when the simulator does not answer it. No assertion of the test does.
silent='Failed to (get screenshot: Timed out while requesting screenshot|set device orientation: Timed out waiting for confirmation of orientation change)'
unanswered=$(grep -cE "\"name\" : \"PhoneTests\.swift:[0-9]+: $silent" "$work/result.json" || true)
failures=$(grep -c '"nodeType" : "Failure Message"' "$work/result.json" || true)
if [ "$unanswered" -gt 0 ] && [ "$unanswered" = "$failures" ]; then
    echo "::error title=The simulator did not answer::No assertion failed, so this run does not say whether the app is right."
fi
exit 1
