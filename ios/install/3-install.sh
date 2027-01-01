#!/bin/sh
# Step 3 of 3: signs Madara with your account and puts it on the iPhone that's plugged in.
#   sh 3-install.sh [another .ipa]
set -eu
. "$(dirname "$0")/lib.sh"
need_xtool
app=${1:-$here/Madara.ipa}
[ -f "$app" ] || stop "Madara.ipa isn't here." "Get the .zip with it: https://github.com/youssef1timoumi/Madara/releases"
patient
reach_phone

step "3 of 3 · Installing Madara"
"$xtool" auth status 2>&1 < /dev/null | grep -q '^Logged in' || stop "You aren't signed in yet." "Run 2-sign-in first."

look() { "$xtool" devices --usb < /dev/null > "$tmp/devices" 2>&1 & pid=$!; i=0
    while kill -0 $pid 2> /dev/null && [ $i -lt 10 ]; do sleep 1; i=$((i + 1)); done
    kill $pid 2> /dev/null || true; wait $pid 2> /dev/null || true
    phone=$(sed -n 's/^\(.*\) \[usb\]: .*/\1/p' "$tmp/devices" | head -1); [ -n "$phone" ]; }
tries=0
until look; do
    tries=$((tries + 1))
    [ $tries -gt 1 ] || say "Waiting for your iPhone. Plug it in, unlock it, and tap Trust if it asks."
    if [ $tries -ge 12 ]; then
        case $system in
            wsl) set -- "· Open the app \"Apple Devices\" on Windows (from the Microsoft Store), and look whether it shows the iPhone." ;;
            linux) set -- "· Is usbmuxd running? sudo systemctl start usbmuxd" ;;
            *) set -- "· Look whether Finder shows the iPhone." ;;
        esac
        stop "No iPhone found." "· Use a cable that carries data, and not only power." "· Unlock the iPhone, and tap Trust." "$@"
    fi
    sleep 2
done
good "Found $phone"

tries=0
until run_xtool install --usb "$app"; do
    tries=$((tries + 1))
    if said '0xe8008015|provisioning profile' && [ $tries -lt 4 ]; then
        # The first time, Apple takes a moment to know the iPhone.
        say "Apple just got to know this iPhone. Once more, in 15 seconds…"
        sleep 15
    elif said 'server busy|HTTP 50[0-9]' && [ $tries -lt 4 ]; then
        say "The sign-in server is busy. Once more…"
        sleep 5
    elif said 'password ?protected|device.*locked|PasscodeSet'; then
        stop "The iPhone is locked." "Unlock it, keep it open, and run this again."
    elif said 'pairing|InvalidHostID|trust'; then
        stop "The iPhone doesn't trust this computer yet." "Unlock it, tap Trust, and run this again."
    elif said 'maximum (number|app)|ApplicationVerificationFailed.*(maximum|0xe8008021)|too many apps'; then
        stop "Apple allows three apps like this on an iPhone at once." "Delete one of the others, and run this again."
    elif said 'DeviceOSVersionTooLow|MinimumOSVersion'; then
        stop "This iPhone's iOS is too old." "Madara needs iOS 17 or newer."
    else
        explain
        stop "That didn't work." "What it said is above. You can ask here: https://github.com/youssef1timoumi/Madara/issues"
    fi
done

good "Madara is on your iPhone"
step "On the iPhone, the first time"
say "1. Open Madara. If it says \"Untrusted Developer\": Settings › General › VPN & Device Management,"
say "   tap your account, and Trust."
say "2. If it asks for Developer Mode: Settings › Privacy & Security › Developer Mode, turn it on. The"
say "   iPhone restarts."
say "3. In Madara on your computer, open the Phone page, press \"Show code\", and scan it."
say ""
say "With a free account it works for 7 days. Then plug the iPhone in and run 3-install again: the link stays."
