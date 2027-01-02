#!/bin/sh
# Tries the app in an emulator that's running, with a real Madara on this computer: links it, sends to
# it, fetches from it, and keeps pictures of the screens.
#   sh android/try.sh <the .apk> <a folder for the pictures>
# It uses the answering half of src/link.rs, which its test serves_an_emulator starts.
set -eu
apk=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
here=$(cd "$(dirname "$0")/.." && pwd)
app=com.youssef1timoumi.madara
tmp=$(mktemp -d)
export MADARA_CODE="$tmp/code" MADARA_STOP="$tmp/stop" MADARA_SHELF="$tmp/shelf" MADARA_GOT="$tmp/got"
mkdir "$MADARA_SHELF"
cp "$here/docs/phone.png" "$MADARA_SHELF/Island.png"
printf 'From the computer.\n' > "$MADARA_SHELF/Notes.txt"
(cd "$here" && cargo test --locked serves_an_emulator -- --ignored > "$out/computer.txt" 2>&1) &
trap 'touch "$MADARA_STOP"; adb logcat -d > "$out/logcat.txt" 2>&1 || true' EXIT

fail() {
    echo "FAILED: $1"
    adb exec-out screencap -p > "$out/failed.png" || true
    adb exec-out uiautomator dump /dev/tty > "$out/failed.xml" 2>&1 || true
    exit 1
}
shot() { sleep 1; adb exec-out screencap -p > "$out/$1.png"; }
screen() { adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1 || true; adb shell cat /sdcard/ui.xml 2> /dev/null || true; }
# The middle of the first thing on the screen with this text or name.
find() {
    screen | tr '>' '\n' | grep -iF -e " text=\"$1\"" -e "content-desc=\"$1\"" | head -1 | sed -n 's/.*bounds="\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]".*/\1 \2 \3 \4/p' | awk '{print int(($1 + $3) / 2), int(($2 + $4) / 2)}'
}
# A slow emulator's own launcher hangs at times, and Android's message about it is in the way. If it's
# about this app, the last check here finds it in the log.
clear_way() {
    at=$(find "Wait")
    # shellcheck disable=SC2086 # It's two numbers.
    [ -z "$at" ] || adb shell input tap $at
}
see() {
    for try in $(seq 30); do
        at=$(find "$1")
        [ -n "$at" ] && return
        clear_way
        # On a small screen it may be further down, or up.
        case $((try % 6)) in
            3) adb shell input swipe 500 1300 500 600 700 ;;
            0) adb shell input swipe 500 600 500 1500 700 ;;
        esac
        sleep 1
    done
    fail "\"$1\" isn't on the screen"
}
# shellcheck disable=SC2086 # It's two numbers.
tap() { see "$1"; adb shell input tap $at; }
# Presses the first of these that Android's question for a permission has.
allow() {
    for _ in $(seq 15); do
        for right in "$@"; do
            at=$(find "$right")
            # shellcheck disable=SC2086 # It's two numbers.
            if [ -n "$at" ]; then adb shell input tap $at; return; fi
        done
        clear_way
        sleep 1
    done
    fail "Android doesn't ask for \"$1\""
}

for _ in $(seq 300); do [ -s "$MADARA_CODE" ] && break; sleep 1; done
[ -s "$MADARA_CODE" ] || fail "the computer doesn't answer"
adb install -r "$apk" > /dev/null
adb logcat -c || true
adb shell settings put global window_animation_scale 0
adb shell settings put global transition_animation_scale 0

adb shell am start -W -n $app/.MainActivity > /dev/null
see "Scan the code"
shot 1-welcome
tap "Scan the code"
sleep 2
allow "While using the app" "Allow only while using the app" "Allow"
see "Point at the code on your computer"
sleep 3
shot 2-scan
adb shell input keyevent BACK

# As if the phone's camera had opened the code's link.
adb shell am start -W -a android.intent.action.VIEW -d "$(cat "$MADARA_CODE")" $app > /dev/null
see "Link this computer?"
shot 3-asks
tap "Link"
see "Connected"
see "Island.png"
sleep 3
shot 4-linked

# A screenshot, and the button for it.
adb shell mkdir -p /sdcard/Pictures/Screenshots
adb shell screencap -p /sdcard/Pictures/Screenshots/Screenshot_1.png
adb shell content call --uri content://media --method scan_volume --arg external_primary > /dev/null 2>&1 || true
adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file:///sdcard/Pictures/Screenshots/Screenshot_1.png > /dev/null
tap "Show my latest screenshot"
sleep 2
allow "Allow all" "Allow"
see "Latest screenshot"
tap "Send"
see "From this phone"
see "Screenshot_1.png"
shot 5-sent
for _ in $(seq 20); do [ -f "$MADARA_GOT/Screenshot_1.png" ] && break; sleep 1; done
adb exec-out cat /sdcard/Pictures/Screenshots/Screenshot_1.png | cmp - "$MADARA_GOT/Screenshot_1.png" || fail "the screenshot isn't the same on the computer"

# From the computer to Downloads.
tap "Save Notes.txt"
see "Share Notes.txt"
adb exec-out cat /sdcard/Download/Madara/Notes.txt | cmp - "$MADARA_SHELF/Notes.txt" || fail "the file isn't the same on the phone"
shot 6-saved

# What was copied on the computer: here it's copied again, and sent back.
tap "https://example.com/copied"
sleep 1
tap "Send what you copied"
texts() { grep -lx "$1" "$MADARA_GOT"/texts/*.txt 2> /dev/null | wc -l; }
for _ in $(seq 20); do [ "$(texts "https://example.com/copied")" = 2 ] && break; sleep 1; done
[ "$(texts "https://example.com/copied")" = 2 ] || fail "what was copied didn't come back"
sleep 2
shot 6-copied

# The share menu of another app.
adb shell am start -n $app/.ShareActivity -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT "Shared" > /dev/null
sleep 0.4
adb exec-out screencap -p > "$out/7-share.png"
for _ in $(seq 20); do [ "$(texts Shared)" = 1 ] && break; sleep 1; done
[ "$(texts Shared)" = 1 ] || fail "the shared text didn't come"

# Without the computer.
touch "$MADARA_STOP"
adb shell am start -W -n $app/.MainActivity > /dev/null
adb shell input keyevent HOME
sleep 1
adb shell am start -W -n $app/.MainActivity > /dev/null
see "Can't reach it"
shot 8-away
if adb logcat -d -b crash | grep -q "$app"; then
    adb logcat -d -b crash | head -40
    fail "it crashed"
fi
if adb logcat -d | grep -q "ANR in $app"; then fail "it hung"; fi
echo "It all works"
